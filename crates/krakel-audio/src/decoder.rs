use std::fs::File;
use std::path::Path;

use symphonia::core::audio::SampleBuffer;
use symphonia::core::codecs::{CodecParameters, Decoder, DecoderOptions};
use symphonia::core::errors::Error as SymphoniaError;
use symphonia::core::formats::{FormatOptions, FormatReader, SeekMode, SeekTo};
use symphonia::core::io::{MediaSource, MediaSourceStream, MediaSourceStreamOptions};
use symphonia::core::meta::MetadataOptions;
use symphonia::core::probe::Hint;
use symphonia::core::units::Time;

use crate::error::AudioError;
use crate::http_range::HttpRangeReader;
use crate::media::{PlayRequest, TrackOrigin};

/// Symphonia demuxer + decoder state for one local or remote track.
pub struct DecodedTrack {
    format: Box<dyn FormatReader>,
    decoder: Box<dyn Decoder>,
    track_id: u32,
    sample_rate: u32,
    channels: u16,
    duration_ms: u64,
    sample_buf: Option<SampleBuffer<f32>>,
    pcm: Vec<f32>,
    pcm_pos: usize,
}

impl DecodedTrack {
    /// Probe and open the request's local file or HTTP Range stream.
    pub fn open(request: &PlayRequest) -> Result<Self, AudioError> {
        let (source, extension): (Box<dyn MediaSource>, Option<String>) = match &request.origin {
            TrackOrigin::Local { path } => {
                let file = File::open(path)?;
                let ext = path
                    .extension()
                    .and_then(|ext| ext.to_str())
                    .map(str::to_ascii_lowercase);
                (Box::new(file), ext)
            }
            TrackOrigin::Remote { url } => {
                let reader = HttpRangeReader::open(url, request.bearer_token.as_deref())?;
                (Box::new(reader), url_extension(url))
            }
        };

        let mss = MediaSourceStream::new(source, MediaSourceStreamOptions::default());
        let mut hint = Hint::new();
        if let Some(ext) = extension {
            hint.with_extension(&ext);
        }
        let probed = symphonia::default::get_probe()
            .format(
                &hint,
                mss,
                &FormatOptions::default(),
                &MetadataOptions::default(),
            )
            .map_err(|err| AudioError::Decode(format!("unsupported or corrupt media: {err}")))?;
        let format = probed.format;
        let (track_id, params) = {
            let track = format
                .default_track()
                .ok_or_else(|| AudioError::Decode("no audio track found".into()))?;
            (track.id, track.codec_params.clone())
        };
        let decoder = symphonia::default::get_codecs()
            .make(&params, &DecoderOptions::default())
            .map_err(|err| AudioError::Decode(err.to_string()))?;

        let sample_rate = params.sample_rate.unwrap_or(44_100).max(1);
        let channels = params
            .channels
            .map(|channels| channels.count())
            .unwrap_or(2)
            .clamp(1, 32) as u16;
        let duration_ms = duration_ms_from_params(&params, sample_rate);

        Ok(Self {
            format,
            decoder,
            track_id,
            sample_rate,
            channels,
            duration_ms,
            sample_buf: None,
            pcm: Vec::new(),
            pcm_pos: 0,
        })
    }

    pub fn sample_rate(&self) -> u32 {
        self.sample_rate
    }

    pub fn channels(&self) -> u16 {
        self.channels
    }

    pub fn duration_ms(&self) -> u64 {
        self.duration_ms
    }

    /// Copy the next interleaved frame into `dest` (length >= channels).
    pub fn next_frame(&mut self, dest: &mut [f32]) -> bool {
        let channels = self.channels as usize;
        if dest.len() < channels {
            return false;
        }
        if self.pcm_pos + channels > self.pcm.len() && !self.decode_next_packet() {
            return false;
        }
        dest[..channels].copy_from_slice(&self.pcm[self.pcm_pos..self.pcm_pos + channels]);
        self.pcm_pos += channels;
        true
    }

    /// Seek to a position in milliseconds and reset decoder state.
    pub fn seek_ms(&mut self, position_ms: u64) -> Result<(), AudioError> {
        let time = Time::new(position_ms / 1000, (position_ms % 1000) as f64 / 1000.0);
        let track_id = self.track_id;
        self.format
            .seek(
                SeekMode::Accurate,
                SeekTo::Time {
                    time,
                    track_id: Some(track_id),
                },
            )
            .map_err(|err| AudioError::Decode(format!("seek failed: {err}")))?;
        self.decoder.reset();
        self.pcm.clear();
        self.pcm_pos = 0;
        Ok(())
    }

    fn decode_next_packet(&mut self) -> bool {
        loop {
            match self.format.next_packet() {
                Ok(packet) => {
                    if packet.track_id() != self.track_id {
                        continue;
                    }
                    match self.decoder.decode(&packet) {
                        Ok(buffer) => {
                            let spec = *buffer.spec();
                            let needed = buffer.capacity().saturating_mul(spec.channels.count());
                            let recreate = self
                                .sample_buf
                                .as_ref()
                                .is_none_or(|buf| buf.capacity() < needed);
                            if recreate {
                                self.sample_buf =
                                    Some(SampleBuffer::new(buffer.capacity() as u64, spec));
                            }
                            if let Some(sample_buf) = self.sample_buf.as_mut() {
                                sample_buf.clear();
                                sample_buf.copy_interleaved_ref(buffer);
                                self.pcm.clear();
                                self.pcm.extend_from_slice(sample_buf.samples());
                                self.pcm_pos = 0;
                                if !self.pcm.is_empty() {
                                    return true;
                                }
                            }
                        }
                        Err(SymphoniaError::ResetRequired) => {
                            self.decoder.reset();
                            continue;
                        }
                        Err(_) => return false,
                    }
                }
                Err(SymphoniaError::ResetRequired) => {
                    self.decoder.reset();
                    continue;
                }
                Err(SymphoniaError::IoError(err))
                    if err.kind() == std::io::ErrorKind::UnexpectedEof =>
                {
                    return false;
                }
                Err(_) => return false,
            }
        }
    }
}

fn duration_ms_from_params(params: &CodecParameters, sample_rate: u32) -> u64 {
    let Some(frames) = params.n_frames else {
        return 0;
    };
    if let Some(time_base) = params.time_base {
        let time = time_base.calc_time(frames);
        let ms = time
            .seconds
            .saturating_mul(1000)
            .saturating_add((time.frac * 1000.0) as u64);
        if ms > 0 {
            return ms;
        }
    }
    frames.saturating_mul(1000) / u64::from(sample_rate.max(1))
}

fn url_extension(url: &str) -> Option<String> {
    let path_part = url.split(['?', '#']).next().unwrap_or(url);
    Path::new(path_part)
        .extension()
        .and_then(|ext| ext.to_str())
        .map(str::to_ascii_lowercase)
}
