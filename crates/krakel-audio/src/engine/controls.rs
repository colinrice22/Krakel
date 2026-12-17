use crate::dsp::eq::{EqPreset, Equalizer, BAND_COUNT};
use crate::dsp::replay_gain::{ReplayGain, ReplayGainMode};
use crate::engine::{AudioEngine, AudioEvent};
use crate::error::AudioError;
use crate::meter::MeterHandle;
use crate::sfx::{SfxKind, SfxSource};
use crate::transport::{clamp_speed, AbLoop};

impl AudioEngine {
    /// Set master volume in `0.0..=1.0`, returning the clamped value.
    pub fn set_volume(&mut self, volume: f32) -> f32 {
        let clamped = if volume.is_finite() {
            volume.clamp(0.0, 1.0)
        } else {
            0.0
        };
        self.master_volume = clamped;
        if let Some(active) = &self.active {
            active.control.set_volume(clamped);
        }
        clamped
    }

    pub fn volume(&self) -> f32 {
        self.master_volume
    }

    /// Set playback speed in `0.5..=2.0`, returning the clamped value.
    pub fn set_speed(&mut self, speed: f32) -> f32 {
        let clamped = clamp_speed(speed);
        self.speed = clamped;
        if let Some(active) = &self.active {
            active.control.set_speed(clamped);
        }
        clamped
    }

    pub fn speed(&self) -> f32 {
        self.speed
    }

    /// Set one 10-band EQ band gain in dB, returning the clamped value.
    pub fn set_eq_gain(&mut self, band: usize, gain_db: f32) -> Result<f32, AudioError> {
        if band >= BAND_COUNT {
            return Err(AudioError::InvalidRequest(format!(
                "EQ band {band} is out of range"
            )));
        }
        let clamped = Equalizer::clamp_gain_db(gain_db);
        self.eq_gains_db[band] = clamped;
        if let Some(active) = &self.active {
            active.control.set_eq_gain(band, clamped);
        }
        Ok(clamped)
    }

    pub fn set_eq_preset(&mut self, preset: EqPreset) {
        let gains = preset.gains_db();
        for (band, gain) in gains.into_iter().enumerate() {
            let clamped = Equalizer::clamp_gain_db(gain);
            self.eq_gains_db[band] = clamped;
            if let Some(active) = &self.active {
                active.control.set_eq_gain(band, clamped);
            }
        }
    }

    pub fn eq_gains_db(&self) -> [f32; BAND_COUNT] {
        self.eq_gains_db
    }

    /// Apply ReplayGain metadata, returning the clamped linear multiplier.
    pub fn set_replay_gain(&mut self, replay_gain: ReplayGain, mode: ReplayGainMode) -> f32 {
        self.set_replay_gain_linear(replay_gain.linear_gain(mode))
    }

    /// Apply a direct linear gain multiplier, returning the clamped value.
    pub fn set_replay_gain_linear(&mut self, linear: f32) -> f32 {
        let clamped = if linear.is_finite() {
            linear.clamp(0.0, 8.0)
        } else {
            1.0
        };
        self.replay_gain_linear = clamped;
        if let Some(active) = &self.active {
            active.control.set_replay_gain(clamped);
        }
        clamped
    }

    pub fn replay_gain_linear(&self) -> f32 {
        self.replay_gain_linear
    }

    pub fn set_ab_loop_points(&mut self, a_ms: u64, b_ms: u64) {
        self.ab_loop.set_points(a_ms, b_ms);
        self.sync_ab_loop();
    }

    pub fn set_ab_loop_enabled(&mut self, enabled: bool) {
        self.ab_loop.enabled = enabled;
        self.sync_ab_loop();
    }

    pub fn toggle_ab_loop(&mut self) -> bool {
        let enabled = self.ab_loop.toggle();
        self.sync_ab_loop();
        enabled
    }

    pub fn clear_ab_loop(&mut self) {
        self.ab_loop.clear();
        self.sync_ab_loop();
    }

    pub fn ab_loop(&self) -> AbLoop {
        self.ab_loop
    }

    fn sync_ab_loop(&self) {
        if let Some(active) = &self.active {
            active.control.sync_ab_loop(&self.ab_loop);
        }
    }

    pub fn set_mechanical_sfx(&mut self, enabled: bool) {
        self.mechanical_sfx.set_enabled(enabled);
    }

    pub fn mechanical_sfx_enabled(&self) -> bool {
        self.mechanical_sfx.is_enabled()
    }

    /// Play a short mechanical SFX if the opt-in toggle is enabled.
    pub fn trigger_sfx(&mut self, kind: SfxKind) -> Result<bool, AudioError> {
        let Some(clip) = self.mechanical_sfx.trigger(kind) else {
            return Ok(false);
        };
        self.ensure_device()?;
        if let Some(device) = &self.device {
            device.stream.mixer().add(SfxSource::new(clip));
        }
        Ok(true)
    }

    pub fn meter_handle(&self) -> Option<MeterHandle> {
        self.active.as_ref().map(|active| active.meter.clone())
    }

    /// Poll for one-shot events such as track completion.
    pub fn poll_event(&mut self) -> Option<AudioEvent> {
        let active = self.active.as_mut()?;
        if active.control.is_finished() && !active.reported_end {
            active.reported_end = true;
            Some(AudioEvent::TrackEnded {
                local_id: active.local_id.clone(),
            })
        } else {
            None
        }
    }
}
