use std::sync::Arc;

use krakel_model::AppConfig;
use rodio::{OutputStream, OutputStreamBuilder, Sink};

use crate::control::SourceControl;
use crate::dsp::eq::BAND_COUNT;
use crate::dsp::replay_gain::ReplayGainMode;
use crate::error::AudioError;
use crate::media::PlayRequest;
use crate::meter::{MeterHandle, MeterSnapshot};
use crate::sfx::MechanicalSfx;
use crate::source::DecodedSource;
use crate::transport::AbLoop;

mod controls;

/// Events emitted by the local engine for the daemon/UI to consume.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AudioEvent {
    TrackEnded { local_id: String },
}

pub(super) struct OutputDevice {
    pub(super) stream: OutputStream,
    pub(super) sink: Sink,
}

pub(super) struct ActiveTrack {
    pub(super) local_id: String,
    pub(super) control: Arc<SourceControl>,
    pub(super) meter: MeterHandle,
    pub(super) reported_end: bool,
}

/// Local playback engine: rodio output, Symphonia decoding, DSP, metering, SFX.
pub struct AudioEngine {
    pub(super) device: Option<OutputDevice>,
    pub(super) active: Option<ActiveTrack>,
    pub(super) master_volume: f32,
    pub(super) speed: f32,
    pub(super) eq_gains_db: [f32; BAND_COUNT],
    pub(super) replay_gain_linear: f32,
    pub(super) ab_loop: AbLoop,
    pub(super) mechanical_sfx: MechanicalSfx,
}

impl Default for AudioEngine {
    fn default() -> Self {
        Self::new()
    }
}

impl AudioEngine {
    /// Construct a detached engine; the output device opens lazily on first play.
    pub fn new() -> Self {
        Self {
            device: None,
            active: None,
            master_volume: 1.0,
            speed: 1.0,
            eq_gains_db: [0.0; BAND_COUNT],
            replay_gain_linear: 1.0,
            ab_loop: AbLoop::default(),
            mechanical_sfx: MechanicalSfx::new(false),
        }
    }

    /// Construct from `AppConfig` (initial volume + opt-in mechanical SFX).
    pub fn from_config(config: &AppConfig) -> Self {
        let mut engine = Self::new();
        engine.master_volume = f32::from(config.initial_volume.min(100)) / 100.0;
        engine.mechanical_sfx = MechanicalSfx::from_config(config);
        engine
    }

    /// Play a local file or HTTP Range stream, replacing any current track.
    pub fn play(&mut self, request: PlayRequest) -> Result<(), AudioError> {
        self.ensure_device()?;
        let control = Arc::new(SourceControl::new());
        control.set_volume(self.master_volume);
        control.set_speed(self.speed);
        for (band, gain) in self.eq_gains_db.iter().enumerate() {
            control.set_eq_gain(band, *gain);
        }
        let replay_linear = match request.replay_gain {
            Some(gain) => gain.linear_gain(ReplayGainMode::Track),
            None => self.replay_gain_linear,
        };
        control.set_replay_gain(replay_linear);
        control.sync_ab_loop(&self.ab_loop);

        let meter = MeterHandle::new();
        let source = DecodedSource::open(&request, control.clone(), meter.clone())?;
        let local_id = request.local_id;

        if let Some(previous) = self.active.take() {
            previous.control.request_stop();
        }
        if let Some(device) = self.device.as_mut() {
            device.sink.stop();
        }
        let new_sink = {
            let device = self
                .device
                .as_ref()
                .ok_or_else(|| AudioError::OutputUnavailable("stream not opened".into()))?;
            let sink = Sink::connect_new(device.stream.mixer());
            sink.append(source);
            sink
        };
        if let Some(device) = self.device.as_mut() {
            device.sink = new_sink;
        }
        self.active = Some(ActiveTrack {
            local_id,
            control,
            meter,
            reported_end: false,
        });
        Ok(())
    }

    /// Convenience wrapper for the legacy local request type.
    pub fn play_local(&mut self, request: crate::LocalPlaybackRequest) -> Result<(), AudioError> {
        let play = PlayRequest::local(request.local_id, request.path)
            .with_start_ms(request.start_position_ms);
        self.play(play)
    }

    /// Convenience wrapper for an HTTP URL (plain HTTP Range streams).
    pub fn play_http(
        &mut self,
        local_id: impl Into<String>,
        url: impl Into<String>,
        bearer_token: Option<&str>,
    ) -> Result<(), AudioError> {
        let request = PlayRequest::remote(local_id, url).with_bearer_token(bearer_token);
        self.play(request)
    }

    pub fn pause(&mut self) {
        if let Some(active) = &self.active {
            active.control.set_paused(true);
        }
        if let Some(device) = &self.device {
            device.sink.pause();
        }
    }

    pub fn resume(&mut self) {
        if let Some(active) = &self.active {
            active.control.set_paused(false);
        }
        if let Some(device) = &self.device {
            device.sink.play();
        }
    }

    /// Toggle pause and return whether playback is now paused.
    pub fn toggle_pause(&mut self) -> bool {
        if self.is_paused() {
            self.resume();
            false
        } else {
            self.pause();
            true
        }
    }

    pub fn stop(&mut self) {
        if let Some(active) = self.active.take() {
            active.control.request_stop();
        }
        if let Some(device) = self.device.as_mut() {
            device.sink.stop();
        }
    }

    pub fn is_playing(&self) -> bool {
        self.active.as_ref().is_some_and(|active| {
            !active.control.is_paused()
                && !active.control.is_finished()
                && !active.control.stop_requested()
        })
    }

    pub fn is_paused(&self) -> bool {
        self.active
            .as_ref()
            .is_some_and(|active| active.control.is_paused())
    }

    pub fn is_finished(&self) -> bool {
        self.active
            .as_ref()
            .is_some_and(|active| active.control.is_finished())
    }

    pub fn current_local_id(&self) -> Option<&str> {
        self.active.as_ref().map(|active| active.local_id.as_str())
    }

    pub fn position_ms(&self) -> u64 {
        self.active
            .as_ref()
            .map(|active| active.control.position_ms())
            .unwrap_or(0)
    }

    pub fn duration_ms(&self) -> u64 {
        self.active
            .as_ref()
            .map(|active| active.control.duration_ms())
            .unwrap_or(0)
    }

    pub fn progress(&self) -> f32 {
        let duration = self.duration_ms();
        if duration == 0 {
            return 0.0;
        }
        (self.position_ms() as f32 / duration as f32).clamp(0.0, 1.0)
    }

    pub fn seek(&mut self, position_ms: u64) -> Result<(), AudioError> {
        let active = self.active.as_ref().ok_or(AudioError::NoActiveTrack)?;
        if active.control.is_finished() {
            return Err(AudioError::Finished);
        }
        let duration = active.control.duration_ms();
        let target = if duration > 0 {
            position_ms.min(duration)
        } else {
            position_ms
        };
        active.control.request_seek(target);
        Ok(())
    }

    pub fn meter_snapshot(&self) -> MeterSnapshot {
        self.active
            .as_ref()
            .map(|active| active.meter.snapshot())
            .unwrap_or_default()
    }

    pub(super) fn ensure_device(&mut self) -> Result<(), AudioError> {
        if self.device.is_none() {
            let stream = OutputStreamBuilder::open_default_stream()
                .map_err(|err| AudioError::OutputUnavailable(err.to_string()))?;
            let sink = Sink::connect_new(stream.mixer());
            self.device = Some(OutputDevice { stream, sink });
        }
        Ok(())
    }
}
