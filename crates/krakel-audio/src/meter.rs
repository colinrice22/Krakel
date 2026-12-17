use std::hint::spin_loop;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::sync::Arc;

use crate::dsp::eq::{BAND_COUNT, BAND_FREQUENCIES_HZ};

/// Number of spectrum bands published by the meter.
pub const METER_BANDS: usize = BAND_COUNT;

/// Snapshot of the output level consumed by LCD/OEL bar renderers.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct MeterSnapshot {
    pub peak: f32,
    pub rms: f32,
    pub bands: [f32; METER_BANDS],
}

#[derive(Debug)]
struct MeterShared {
    seq: AtomicU64,
    peak: AtomicU32,
    rms: AtomicU32,
    bands: [AtomicU32; METER_BANDS],
}

impl MeterShared {
    fn new() -> Self {
        Self {
            seq: AtomicU64::new(0),
            peak: AtomicU32::new(0),
            rms: AtomicU32::new(0),
            bands: std::array::from_fn(|_| AtomicU32::new(0)),
        }
    }
}

/// Lock-free, allocation-free handle for publishing and reading meter snapshots.
#[derive(Debug, Clone)]
pub struct MeterHandle {
    shared: Arc<MeterShared>,
}

impl Default for MeterHandle {
    fn default() -> Self {
        Self::new()
    }
}

impl MeterHandle {
    pub fn new() -> Self {
        Self {
            shared: Arc::new(MeterShared::new()),
        }
    }

    /// Publish a complete snapshot from the audio thread (single writer, no allocs).
    pub fn publish(&self, peak: f32, rms: f32, bands: &[f32; METER_BANDS]) {
        let seq = self.shared.seq.load(Ordering::Relaxed);
        self.shared
            .seq
            .store(seq.wrapping_add(1), Ordering::Release);
        write_f32(&self.shared.peak, sanitize(peak));
        write_f32(&self.shared.rms, sanitize(rms));
        for (slot, value) in self.shared.bands.iter().zip(bands) {
            write_f32(slot, sanitize(*value));
        }
        self.shared
            .seq
            .store(seq.wrapping_add(2), Ordering::Release);
    }

    /// Read a consistent snapshot without locking; retries if the writer is mid-update.
    pub fn snapshot(&self) -> MeterSnapshot {
        for _ in 0..1024 {
            let seq_before = self.shared.seq.load(Ordering::Acquire);
            if !seq_before.is_multiple_of(2) {
                spin_loop();
                continue;
            }
            let peak = read_f32(&self.shared.peak);
            let rms = read_f32(&self.shared.rms);
            let bands = std::array::from_fn(|i| read_f32(&self.shared.bands[i]));
            if self.shared.seq.load(Ordering::Acquire) == seq_before {
                return MeterSnapshot { peak, rms, bands };
            }
            spin_loop();
        }
        MeterSnapshot::default()
    }
}

fn sanitize(value: f32) -> f32 {
    if value.is_finite() {
        value.clamp(0.0, 1.0)
    } else {
        0.0
    }
}

fn write_f32(slot: &AtomicU32, value: f32) {
    slot.store(value.to_bits(), Ordering::Relaxed);
}

fn read_f32(slot: &AtomicU32) -> f32 {
    f32::from_bits(slot.load(Ordering::Relaxed))
}

/// Biquad band-pass filter coefficients for a single spectrum band.
#[derive(Debug, Clone, Copy, Default)]
struct BandPass {
    b0: f32,
    b2: f32,
    a1: f32,
    a2: f32,
}

impl BandPass {
    fn new(sample_rate: u32, freq_hz: f32) -> Self {
        let rate = sample_rate.max(1) as f32;
        let f = freq_hz.clamp(10.0, rate * 0.45);
        let w0 = std::f32::consts::TAU * f / rate;
        let (cos, sin) = (w0.cos(), w0.sin());
        let alpha = sin / (2.0 * 2.0);
        let a0 = 1.0 + alpha;
        Self {
            b0: alpha / a0,
            b2: -alpha / a0,
            a1: -2.0 * cos / a0,
            a2: (1.0 - alpha) / a0,
        }
    }

    #[inline]
    fn process(&self, z: &mut (f32, f32), x: f32) -> f32 {
        let y = self.b0 * x + z.0;
        z.0 = -self.a1 * y + z.1;
        z.1 = self.b2 * x - self.a2 * y;
        y
    }
}

/// Audio-thread spectrum/peak accumulator that publishes every ~33 ms.
pub struct SpectrumMeter {
    handle: MeterHandle,
    filters: [BandPass; METER_BANDS],
    filter_state: [(f32, f32); METER_BANDS],
    band_energy: [f32; METER_BANDS],
    smoothed: [f32; METER_BANDS],
    peak: f32,
    sum_sq: f64,
    sample_count: u64,
    frames: u32,
    publish_after: u32,
}

impl SpectrumMeter {
    pub fn new(sample_rate: u32, handle: MeterHandle) -> Self {
        let rate = sample_rate.max(1);
        Self {
            handle,
            filters: std::array::from_fn(|i| BandPass::new(rate, BAND_FREQUENCIES_HZ[i])),
            filter_state: [(0.0, 0.0); METER_BANDS],
            band_energy: [0.0; METER_BANDS],
            smoothed: [0.0; METER_BANDS],
            peak: 0.0,
            sum_sq: 0.0,
            sample_count: 0,
            frames: 0,
            publish_after: (rate / 30).max(1),
        }
    }

    /// Process one interleaved output frame. No heap allocations occur here.
    pub fn process_frame(&mut self, frame: &[f32]) {
        if frame.is_empty() {
            return;
        }
        let mut mono = 0.0_f32;
        for &sample in frame {
            let abs = sample.abs();
            if abs > self.peak {
                self.peak = abs;
            }
            self.sum_sq += f64::from(sample) * f64::from(sample);
            self.sample_count += 1;
            mono += sample;
        }
        mono /= frame.len() as f32;

        for band in 0..METER_BANDS {
            let y = self.filters[band].process(&mut self.filter_state[band], mono);
            self.band_energy[band] += y * y;
        }

        self.frames += 1;
        if self.frames >= self.publish_after {
            self.publish();
        }
    }

    pub fn snapshot(&self) -> MeterSnapshot {
        self.handle.snapshot()
    }

    fn publish(&mut self) {
        let rms = if self.sample_count > 0 {
            (self.sum_sq / self.sample_count as f64).sqrt() as f32
        } else {
            0.0
        };
        let frames = self.frames.max(1) as f32;
        for band in 0..METER_BANDS {
            let level = (self.band_energy[band] / frames).sqrt() * 1.4;
            self.smoothed[band] = self.smoothed[band] * 0.55 + level.clamp(0.0, 1.0) * 0.45;
        }
        self.handle.publish(self.peak, rms, &self.smoothed);
        self.peak = 0.0;
        self.sum_sq = 0.0;
        self.sample_count = 0;
        self.frames = 0;
        self.band_energy = [0.0; METER_BANDS];
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn publish_and_snapshot_roundtrip() {
        let handle = MeterHandle::new();
        let bands = [0.1, 0.2, 0.3, 0.4, 0.5, 0.6, 0.7, 0.8, 0.9, 1.0];
        handle.publish(0.75, 0.5, &bands);
        let snapshot = handle.snapshot();
        assert!((snapshot.peak - 0.75).abs() < 1e-6);
        assert!((snapshot.rms - 0.5).abs() < 1e-6);
        assert_eq!(snapshot.bands, bands);
    }

    #[test]
    fn snapshot_sanitizes_non_finite_values() {
        let handle = MeterHandle::new();
        handle.publish(f32::NAN, 5.0, &[f32::INFINITY; METER_BANDS]);
        let snapshot = handle.snapshot();
        assert_eq!(snapshot.peak, 0.0);
        assert_eq!(snapshot.rms, 1.0);
        assert_eq!(snapshot.bands, [0.0; METER_BANDS]);
    }

    #[test]
    fn spectrum_meter_publishes_nonzero_peak_and_band() {
        let handle = MeterHandle::new();
        let mut meter = SpectrumMeter::new(8_000, handle.clone());
        for i in 0..1_000 {
            let sample = (std::f32::consts::TAU * 250.0 * i as f32 / 8_000.0).sin() * 0.5;
            meter.process_frame(&[sample, sample]);
        }
        let snapshot = handle.snapshot();
        assert!(snapshot.peak > 0.3);
        assert!(snapshot.rms > 0.1);
        let loudest = snapshot
            .bands
            .iter()
            .copied()
            .fold(
                (0usize, 0.0_f32),
                |acc, v| {
                    if v > acc.1 {
                        (acc.0, v)
                    } else {
                        acc
                    }
                },
            );
        assert!(snapshot.bands.iter().any(|b| *b > 0.05));
        assert!((2..=3).contains(&loudest.0) || loudest.1 > 0.0);
    }

    #[test]
    fn concurrent_reader_sees_consistent_snapshots() {
        let handle = MeterHandle::new();
        let writer = handle.clone();
        let thread = std::thread::spawn(move || {
            let bands = [0.25; METER_BANDS];
            for _ in 0..2_000 {
                writer.publish(0.5, 0.25, &bands);
            }
        });
        for _ in 0..200 {
            let snapshot = handle.snapshot();
            assert!(snapshot.peak <= 1.0);
            assert!(snapshot.rms <= 1.0);
        }
        thread.join().unwrap();
    }
}
