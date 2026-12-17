use std::fmt;
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::net::TcpStream;
use std::time::Duration;

use symphonia::core::io::MediaSource;
use url::Url;

use crate::error::AudioError;
use crate::http_parse::{content_range_total, read_http_response, HttpResponse};

const CHUNK_SIZE: u64 = 128 * 1024;

/// Seekable HTTP/1.1 `Range` reader usable as a Symphonia `MediaSource`.
pub struct HttpRangeReader {
    host: String,
    port: u16,
    target: String,
    host_header: String,
    bearer_token: Option<String>,
    total_len: Option<u64>,
    pos: u64,
    buf: Vec<u8>,
    buf_pos: usize,
}

impl fmt::Debug for HttpRangeReader {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("HttpRangeReader")
            .field("host", &self.host)
            .field("port", &self.port)
            .field("target", &self.target)
            .field(
                "bearer_token",
                &self.bearer_token.as_ref().map(|_| "<redacted>"),
            )
            .field("total_len", &self.total_len)
            .field("pos", &self.pos)
            .finish()
    }
}

impl HttpRangeReader {
    /// Open a remote audio stream, issuing an initial `Range: bytes=0-...` request.
    pub fn open(url: &str, bearer_token: Option<&str>) -> Result<Self, AudioError> {
        let parsed = Url::parse(url)
            .map_err(|err| AudioError::InvalidRequest(format!("invalid url: {err}")))?;
        if parsed.scheme() != "http" {
            return Err(AudioError::Unsupported(format!(
                "only http range streams are supported (got {})",
                parsed.scheme()
            )));
        }
        let host = parsed
            .host_str()
            .ok_or_else(|| AudioError::InvalidRequest("url has no host".into()))?
            .to_string();
        let port = parsed.port_or_known_default().unwrap_or(80);
        let target = match parsed.query() {
            Some(query) => format!("{}?{}", parsed.path(), query),
            None => parsed.path().to_string(),
        };
        let host_header = if port == 80 {
            host.clone()
        } else {
            format!("{host}:{port}")
        };
        let mut reader = Self {
            host,
            port,
            target,
            host_header,
            bearer_token: bearer_token.map(str::to_owned),
            total_len: None,
            pos: 0,
            buf: Vec::new(),
            buf_pos: 0,
        };
        let response = reader.fetch_range(0, CHUNK_SIZE - 1)?;
        match response.status {
            200 => {
                reader.total_len = Some(response.body.len() as u64);
                reader.buf = response.body;
            }
            206 => {
                reader.total_len = content_range_total(&response.headers);
                if reader.total_len.is_none() {
                    reader.total_len = Some(response.body.len() as u64);
                }
                reader.buf = response.body;
            }
            416 => reader.total_len = Some(0),
            status => return Err(AudioError::HttpStatus(status)),
        }
        reader.buf_pos = 0;
        Ok(reader)
    }

    pub fn total_len(&self) -> Option<u64> {
        self.total_len
    }

    fn fetch_range(&self, start: u64, end: u64) -> io::Result<HttpResponse> {
        let mut stream = TcpStream::connect((self.host.as_str(), self.port))?;
        stream.set_read_timeout(Some(Duration::from_secs(15)))?;
        stream.set_write_timeout(Some(Duration::from_secs(15)))?;
        let auth_header = match &self.bearer_token {
            Some(token) => format!("Authorization: Bearer {token}\r\n"),
            None => String::new(),
        };
        let request = format!(
            "GET {} HTTP/1.1\r\nHost: {}\r\nRange: bytes={}-{}\r\nAccept-Encoding: identity\r\nConnection: close\r\n{}\r\n",
            self.target, self.host_header, start, end, auth_header
        );
        stream.write_all(request.as_bytes())?;
        stream.flush()?;
        read_http_response(&mut stream)
    }

    fn ensure_buffer(&mut self) -> io::Result<()> {
        if self.buf_pos < self.buf.len() {
            return Ok(());
        }
        if let Some(total) = self.total_len {
            if self.pos >= total {
                return Ok(());
            }
        }
        let end = match self.total_len {
            Some(total) => (self.pos + CHUNK_SIZE - 1).min(total.saturating_sub(1)),
            None => self.pos + CHUNK_SIZE - 1,
        };
        if end < self.pos {
            return Ok(());
        }
        let response = self.fetch_range(self.pos, end)?;
        match response.status {
            206 => {
                if let Some(total) = content_range_total(&response.headers) {
                    self.total_len = Some(total);
                }
                self.buf = response.body;
                self.buf_pos = 0;
            }
            200 => {
                let body = response.body;
                let len = body.len() as u64;
                self.total_len = Some(len);
                if self.pos >= len {
                    self.buf.clear();
                    self.buf_pos = 0;
                } else {
                    self.buf = body[self.pos as usize..].to_vec();
                    self.buf_pos = 0;
                }
            }
            416 => {
                self.buf.clear();
                self.buf_pos = 0;
            }
            status => {
                return Err(io::Error::other(format!("HTTP status {status}")));
            }
        }
        Ok(())
    }
}

impl Read for HttpRangeReader {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        if out.is_empty() {
            return Ok(0);
        }
        self.ensure_buffer()?;
        let available = self.buf.len().saturating_sub(self.buf_pos);
        if available == 0 {
            return Ok(0);
        }
        let count = available.min(out.len());
        out[..count].copy_from_slice(&self.buf[self.buf_pos..self.buf_pos + count]);
        self.buf_pos += count;
        self.pos += count as u64;
        Ok(count)
    }
}

impl Seek for HttpRangeReader {
    fn seek(&mut self, from: SeekFrom) -> io::Result<u64> {
        let base: i128 = match from {
            SeekFrom::Start(offset) => offset as i128,
            SeekFrom::Current(offset) => self.pos as i128 + offset as i128,
            SeekFrom::End(offset) => {
                let len = self
                    .total_len
                    .ok_or_else(|| io::Error::new(io::ErrorKind::Unsupported, "unknown length"))?;
                len as i128 + offset as i128
            }
        };
        if base < 0 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "negative seek position",
            ));
        }
        self.pos = base as u64;
        self.buf.clear();
        self.buf_pos = 0;
        Ok(self.pos)
    }
}

impl MediaSource for HttpRangeReader {
    fn is_seekable(&self) -> bool {
        true
    }

    fn byte_len(&self) -> Option<u64> {
        self.total_len
    }
}
