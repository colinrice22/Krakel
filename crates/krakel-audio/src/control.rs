use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};

use crate::dsp::eq::BAND_COUNT;
use crate::transport::clamp_speed;

const SEEK_NONE: u64 = u64::MAX;
const LOOP_NONE: u64 = u64::MAX;

/// Lock-free `f32` stored in an atomic `u32` via bit casting.
#[derive(Debug)]
pub(crate) struct AtomicF32(AtomicU32);

impl AtomicF32 {
    pub(crate) const fn new(value: f32) -> Self {
        Self(AtomicU32::new(value.to_bits()))
    }

    pub(crate) fn load(&self) -> f32 {
        f32::from_bits(self.0.load(Ordering::Relaxed))
    }

    pub(crate) fn store(&self, value: f32) {
        self.0.store(value.to_bits(), Ordering::Relaxed);
    }
}

/// Shared control block between the engine/UI and the audio-thread source.
#[derive(Debug)]
pub struct SourceControl {
    paused: AtomicBool,
    stopped: AtomicBool,
    finished: AtomicBool,
    volume: AtomicF32,
    speed: AtomicF32,
    replay_gain: AtomicF32,
    eq_gains: [AtomicF32; BAND_COUNT],
    loop_a_ms: AtomicU64,
    loop_b_ms: AtomicU64,
    loop_enabled: AtomicBool,
    seek_request_ms: AtomicU64,
    position_frames: AtomicU64,
    sample_rate: AtomicU32,
    duration_ms: AtomicU64,
}

impl Default for SourceControl {
    fn default() -> Self {
        Self::new()
    }
}

impl SourceControl {
    pub fn new() -> Self {
        Self {
            paused: AtomicBool::new(false),
            stopped: AtomicBool::new(false),
            finished: AtomicBool::new(false),
            volume: AtomicF32::new(1.0),
            speed: AtomicF32::new(1.0),
            replay_gain: AtomicF32::new(1.0),
            eq_gains: std::array::from_fn(|_| AtomicF32::new(0.0)),
            loop_a_ms: AtomicU64::new(LOOP_NONE),
            loop_b_ms: AtomicU64::new(LOOP_NONE),
            loop_enabled: AtomicBool::new(false),
            seek_request_ms: AtomicU64::new(SEEK_NONE),
            position_frames: AtomicU64::new(0),
            sample_rate: AtomicU32::new(44_100),
            duration_ms: AtomicU64::new(0),
        }
    }

    pub fn set_paused(&self, paused: bool) {
        self.paused.store(paused, Ordering::Release);
    }

    pub fn is_paused(&self) -> bool {
        self.paused.load(Ordering::Acquire)
    }

    pub fn request_stop(&self) {
        self.stopped.store(true, Ordering::Release);
    }

    pub fn stop_requested(&self) -> bool {
        self.stopped.load(Ordering::Acquire)
    }

    pub fn mark_finished(&self) {
        self.finished.store(true, Ordering::Release);
    }

    pub fn is_finished(&self) -> bool {
        self.finished.load(Ordering::Acquire)
    }

    pub fn set_volume(&self, volume: f32) {
        let clamped = if volume.is_finite() {
            volume.clamp(0.0, 1.0)
        } else {
            0.0
        };
        self.volume.store(clamped);
    }

    pub fn volume(&self) -> f32 {
        self.volume.load()
    }

    pub fn set_speed(&self, speed: f32) {
        self.speed.store(clamp_speed(speed));
    }

    pub fn speed(&self) -> f32 {
        clamp_speed(self.speed.load())
    }

    pub fn set_replay_gain(&self, linear_gain: f32) {
        let clamped = if linear_gain.is_finite() {
            linear_gain.clamp(0.0, 8.0)
        } else {
            1.0
        };
        self.replay_gain.store(clamped);
    }

    pub fn replay_gain(&self) -> f32 {
        self.replay_gain.load()
    }

    pub fn set_eq_gain(&self, band: usize, gain_db: f32) {
        if let Some(slot) = self.eq_gains.get(band) {
            slot.store(if gain_db.is_finite() { gain_db } else { 0.0 });
        }
    }

    pub fn eq_gains(&self) -> [f32; BAND_COUNT] {
        std::array::from_fn(|i| self.eq_gains[i].load())
    }

    pub fn set_loop_a(&self, a_ms: Option<u64>) {
        self.loop_a_ms
            .store(a_ms.unwrap_or(LOOP_NONE), Ordering::Relaxed);
    }

    pub fn set_loop_b(&self, b_ms: Option<u64>) {
        self.loop_b_ms
            .store(b_ms.unwrap_or(LOOP_NONE), Ordering::Relaxed);
    }

    pub fn set_loop_enabled(&self, enabled: bool) {
        self.loop_enabled.store(enabled, Ordering::Release);
    }

    pub fn ab_loop(&self) -> Option<(u64, u64)> {
        if !self.loop_enabled.load(Ordering::Acquire) {
            return None;
        }
        let a = self.loop_a_ms.load(Ordering::Relaxed);
        let b = self.loop_b_ms.load(Ordering::Relaxed);
        if a == LOOP_NONE || b == LOOP_NONE || a >= b {
            None
        } else {
            Some((a, b))
        }
    }

    pub fn sync_ab_loop(&self, loop_state: &crate::transport::AbLoop) {
        self.set_loop_a(loop_state.a_ms);
        self.set_loop_b(loop_state.b_ms);
        self.set_loop_enabled(loop_state.enabled);
    }

    pub fn request_seek(&self, position_ms: u64) {
        let rate = self.sample_rate();
        self.position_frames.store(
            position_ms.saturating_mul(u64::from(rate)) / 1000,
            Ordering::Relaxed,
        );
        self.seek_request_ms.store(position_ms, Ordering::Release);
    }

    pub fn take_seek_request(&self) -> Option<u64> {
        let requested = self.seek_request_ms.swap(SEEK_NONE, Ordering::AcqRel);
        (requested != SEEK_NONE).then_some(requested)
    }

    pub fn set_sample_rate(&self, sample_rate: u32) {
        self.sample_rate
            .store(sample_rate.max(1), Ordering::Relaxed);
    }

    pub fn sample_rate(&self) -> u32 {
        self.sample_rate.load(Ordering::Relaxed).max(1)
    }

    pub fn set_duration_ms(&self, duration_ms: u64) {
        self.duration_ms.store(duration_ms, Ordering::Relaxed);
    }

    pub fn duration_ms(&self) -> u64 {
        self.duration_ms.load(Ordering::Relaxed)
    }

    pub fn set_position_frames(&self, frames: u64) {
        self.position_frames.store(frames, Ordering::Relaxed);
    }

    pub fn position_ms(&self) -> u64 {
        self.position_frames
            .load(Ordering::Relaxed)
            .saturating_mul(1000)
            / self.sample_rate() as u64
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::transport::AbLoop;

    #[test]
    fn control_clamps_volume_speed_and_gain() {
        let control = SourceControl::new();
        control.set_volume(3.0);
        assert_eq!(control.volume(), 1.0);
        control.set_volume(f32::NAN);
        assert_eq!(control.volume(), 0.0);
        control.set_speed(99.0);
        assert_eq!(control.speed(), 2.0);
        control.set_replay_gain(-1.0);
        assert_eq!(control.replay_gain(), 0.0);
    }

    #[test]
    fn seek_updates_position_immediately_and_is_take_once() {
        let control = SourceControl::new();
        control.set_sample_rate(1_000);
        control.set_duration_ms(10_000);
        control.request_seek(2_500);
        assert_eq!(control.position_ms(), 2_500);
        assert_eq!(control.take_seek_request(), Some(2_500));
        assert_eq!(control.take_seek_request(), None);
    }

    #[test]
    fn ab_loop_roundtrip_through_control() {
        let control = SourceControl::new();
        let mut loop_state = AbLoop::default();
        loop_state.set_points(1_000, 2_000);
        loop_state.enabled = true;
        control.sync_ab_loop(&loop_state);
        assert_eq!(control.ab_loop(), Some((1_000, 2_000)));
        loop_state.clear();
        control.sync_ab_loop(&loop_state);
        assert_eq!(control.ab_loop(), None);
    }
}
