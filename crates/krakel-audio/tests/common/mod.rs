#![allow(dead_code)]

use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

/// Build a 16-bit PCM WAV file in memory.
pub fn wav_bytes(sample_rate: u32, channels: u16, duration_ms: u32, freq: f32) -> Vec<u8> {
    let frames = (u64::from(sample_rate) * u64::from(duration_ms) / 1000) as usize;
    let data_len = frames * channels as usize * 2;
    let mut out = Vec::with_capacity(44 + data_len);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&((36 + data_len) as u32).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16_u32.to_le_bytes());
    out.extend_from_slice(&1_u16.to_le_bytes());
    out.extend_from_slice(&channels.to_le_bytes());
    out.extend_from_slice(&sample_rate.to_le_bytes());
    out.extend_from_slice(&(sample_rate * u32::from(channels) * 2).to_le_bytes());
    out.extend_from_slice(&(channels * 2).to_le_bytes());
    out.extend_from_slice(&16_u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&(data_len as u32).to_le_bytes());
    for frame in 0..frames {
        let t = frame as f32 / sample_rate as f32;
        let sample = (std::f32::consts::TAU * freq * t).sin() * 0.5;
        let pcm = (sample * i16::MAX as f32) as i16;
        for _ in 0..channels {
            out.extend_from_slice(&pcm.to_le_bytes());
        }
    }
    out
}

/// Write a WAV fixture to disk.
pub fn write_wav(
    path: &std::path::Path,
    sample_rate: u32,
    channels: u16,
    duration_ms: u32,
    freq: f32,
) {
    std::fs::write(path, wav_bytes(sample_rate, channels, duration_ms, freq)).unwrap();
}

/// Tiny local HTTP Range server used by offline tests.
pub struct RangeServer {
    pub url: String,
    pub requests: Arc<AtomicU64>,
    pub auth_all_ok: Arc<AtomicBool>,
    stop: Arc<AtomicBool>,
    handle: Option<thread::JoinHandle<()>>,
}

impl RangeServer {
    pub fn start(path: &str, body: Vec<u8>, expected_token: &str) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let stop = Arc::new(AtomicBool::new(false));
        let requests = Arc::new(AtomicU64::new(0));
        let auth_all_ok = Arc::new(AtomicBool::new(true));
        let expected_auth = format!("Bearer {expected_token}");
        let data = Arc::new(body);
        let handle = {
            let stop = stop.clone();
            let requests = requests.clone();
            let auth_all_ok = auth_all_ok.clone();
            thread::spawn(move || {
                listener.set_nonblocking(true).unwrap();
                while !stop.load(Ordering::Relaxed) {
                    match listener.accept() {
                        Ok((mut stream, _)) => {
                            stream.set_nonblocking(false).unwrap();
                            serve(&mut stream, &data, &requests, &auth_all_ok, &expected_auth);
                        }
                        Err(err) if err.kind() == std::io::ErrorKind::WouldBlock => {
                            thread::sleep(Duration::from_millis(2));
                        }
                        Err(_) => break,
                    }
                }
            })
        };
        Self {
            url: format!("http://{addr}{path}"),
            requests,
            auth_all_ok,
            stop,
            handle: Some(handle),
        }
    }

    pub fn stop(mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(handle) = self.handle.take() {
            handle.join().unwrap();
        }
    }
}

fn serve(
    stream: &mut std::net::TcpStream,
    data: &[u8],
    requests: &AtomicU64,
    auth_all_ok: &AtomicBool,
    expected_auth: &str,
) {
    let mut request = Vec::new();
    let mut buf = [0_u8; 1024];
    while !request.windows(4).any(|w| w == b"\r\n\r\n") {
        match stream.read(&mut buf) {
            Ok(0) | Err(_) => return,
            Ok(n) => request.extend_from_slice(&buf[..n]),
        }
    }
    requests.fetch_add(1, Ordering::SeqCst);
    let text = String::from_utf8_lossy(&request);
    let auth = text
        .lines()
        .find_map(|line| {
            let (name, value) = line.split_once(':')?;
            name.eq_ignore_ascii_case("authorization")
                .then(|| value.trim().to_string())
        })
        .unwrap_or_default();
    if auth != expected_auth {
        auth_all_ok.store(false, Ordering::SeqCst);
    }
    let range_header = text
        .lines()
        .find_map(|line| {
            let (name, value) = line.split_once(':')?;
            name.eq_ignore_ascii_case("range")
                .then(|| value.trim().to_string())
        })
        .unwrap_or_default();
    let (start, end) = parse_range(&range_header, data.len());
    let body = if start < data.len() {
        &data[start..=end.min(data.len() - 1)]
    } else {
        &[][..]
    };
    let actual_end = if body.is_empty() {
        start
    } else {
        start + body.len() - 1
    };
    let header = format!(
        "HTTP/1.1 206 Partial Content\r\nContent-Range: bytes {}-{}/{}\r\nContent-Length: {}\r\nAccept-Ranges: bytes\r\nConnection: close\r\n\r\n",
        start,
        actual_end,
        data.len(),
        body.len()
    );
    let _ = stream.write_all(header.as_bytes());
    let _ = stream.write_all(body);
    let _ = stream.flush();
}

fn parse_range(header: &str, total: usize) -> (usize, usize) {
    let spec = header
        .strip_prefix("bytes=")
        .unwrap_or("")
        .split(',')
        .next()
        .unwrap_or("");
    let (start, end) = spec.split_once('-').unwrap_or(("", ""));
    let start = start
        .parse::<usize>()
        .unwrap_or(0)
        .min(total.saturating_sub(1));
    let end = end
        .parse::<usize>()
        .unwrap_or(total.saturating_sub(1))
        .min(total.saturating_sub(1));
    (start, end.max(start))
}
