//! Local playback engine: Symphonia decoding, rodio output, 10-band EQ,
//! ReplayGain, A-B loop/speed, lock-free metering, and opt-in mechanical SFX.

mod control;
pub mod decoder;
pub mod dsp;
pub mod engine;
pub mod error;
mod http_parse;
pub mod http_range;
pub mod media;
pub mod meter;
pub mod sfx;
pub mod source;
pub mod transport;

pub use control::SourceControl;
pub use dsp::eq::{EqPreset, Equalizer, BAND_COUNT, BAND_FREQUENCIES_HZ, MAX_GAIN_DB};
pub use dsp::replay_gain::{db_to_linear, parse_replaygain_db, ReplayGain, ReplayGainMode};
pub use engine::{AudioEngine, AudioEvent};
pub use error::AudioError;
pub use media::{resolve_music_path, sync_track_url, PlayRequest, TrackOrigin};
pub use meter::{MeterHandle, MeterSnapshot, SpectrumMeter, METER_BANDS};
pub use sfx::{MechanicalSfx, SfxBank, SfxClip, SfxKind, SfxSource, SFX_SAMPLE_RATE};
pub use source::DecodedSource;
pub use transport::{clamp_speed, AbLoop, MAX_SPEED, MIN_SPEED};

/// Human-readable backend note for status surfaces.
pub const BACKEND_PLACEHOLDER: &str = "local audio engine placeholder";

/// Logical local output request; decoded audio is added later.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocalPlaybackRequest {
    pub local_id: String,
    pub path: String,
    pub start_position_ms: u64,
}

impl LocalPlaybackRequest {
    pub fn new(local_id: impl Into<String>, path: impl Into<String>) -> Self {
        Self {
            local_id: local_id.into(),
            path: path.into(),
            start_position_ms: 0,
        }
    }
}

impl From<LocalPlaybackRequest> for PlayRequest {
    fn from(request: LocalPlaybackRequest) -> Self {
        PlayRequest::local(request.local_id, request.path).with_start_ms(request.start_position_ms)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn constructs_local_request() {
        let request = LocalPlaybackRequest::new("7", "C:/Music/7.mp3");
        assert_eq!(request.local_id, "7");
        assert_eq!(request.start_position_ms, 0);
    }

    #[test]
    fn legacy_local_request_converts_to_play_request() {
        let mut legacy = LocalPlaybackRequest::new("7", "C:/Music/7.mp3");
        legacy.start_position_ms = 1_200;
        let play: PlayRequest = legacy.into();
        assert_eq!(play.local_id, "7");
        assert_eq!(play.start_position_ms, 1_200);
        assert!(!play.is_remote());
    }
}
