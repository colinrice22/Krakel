use super::biquad::{BiquadCoeffs, BiquadState};

/// Number of EQ bands / meter spectrum bands.
pub const BAND_COUNT: usize = 10;
/// Center frequencies of the 10-band graphic EQ.
pub const BAND_FREQUENCIES_HZ: [f32; BAND_COUNT] = [
    31.0, 62.0, 125.0, 250.0, 500.0, 1_000.0, 2_000.0, 4_000.0, 8_000.0, 16_000.0,
];
/// Maximum boost/cut in dB for a single band.
pub const MAX_GAIN_DB: f32 = 12.0;

/// Built-in EQ presets tuned for the hardware faceplates.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum EqPreset {
    Flat,
    BassBoost,
    Loudness,
    Vocal,
    Rock,
    Electronic,
}

impl EqPreset {
    pub const ALL: [Self; 6] = [
        Self::Flat,
        Self::BassBoost,
        Self::Loudness,
        Self::Vocal,
        Self::Rock,
        Self::Electronic,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Flat => "FLAT",
            Self::BassBoost => "BASS",
            Self::Loudness => "LOUD",
            Self::Vocal => "VOCAL",
            Self::Rock => "ROCK",
            Self::Electronic => "ELEC",
        }
    }

    pub fn next(self) -> Self {
        let idx = Self::ALL.iter().position(|p| *p == self).unwrap_or(0);
        Self::ALL[(idx + 1) % Self::ALL.len()]
    }

    pub fn gains_db(self) -> [f32; BAND_COUNT] {
        match self {
            Self::Flat => [0.0; BAND_COUNT],
            //      31    62   125   250   500    1k    2k    4k    8k   16k
            Self::BassBoost => [6.0, 5.0, 3.5, 1.5, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0],
            Self::Loudness => [4.0, 3.0, 1.0, 0.0, -1.0, 0.0, 1.5, 2.5, 3.5, 4.0],
            Self::Vocal => [-2.0, -1.5, 0.0, 2.5, 4.0, 4.0, 2.5, 1.0, 0.0, -1.0],
            Self::Rock => [4.5, 3.5, 1.5, -1.0, -2.0, 0.5, 2.0, 3.5, 4.0, 3.0],
            Self::Electronic => [5.0, 4.0, 1.5, 0.0, -1.5, 1.0, 2.0, 3.0, 4.0, 4.5],
        }
    }
}

/// 10-band peaking/shelving biquad filter bank with per-channel state.
#[derive(Debug, Clone)]
pub struct Equalizer {
    sample_rate: u32,
    channels: usize,
    gains_db: [f32; BAND_COUNT],
    coeffs: [BiquadCoeffs; BAND_COUNT],
    states: Vec<[BiquadState; BAND_COUNT]>,
}

impl Equalizer {
    pub fn new(sample_rate: u32, channels: usize) -> Self {
        let channels = channels.max(1);
        let mut eq = Self {
            sample_rate: sample_rate.max(1),
            channels,
            gains_db: [0.0; BAND_COUNT],
            coeffs: [BiquadCoeffs::identity(); BAND_COUNT],
            states: vec![[BiquadState::default(); BAND_COUNT]; channels],
        };
        eq.rebuild();
        eq
    }

    pub fn sample_rate(&self) -> u32 {
        self.sample_rate
    }

    pub fn channels(&self) -> usize {
        self.channels
    }

    pub fn gains_db(&self) -> [f32; BAND_COUNT] {
        self.gains_db
    }

    pub fn clamp_gain_db(gain_db: f32) -> f32 {
        if gain_db.is_finite() {
            gain_db.clamp(-MAX_GAIN_DB, MAX_GAIN_DB)
        } else {
            0.0
        }
    }

    /// Set one band gain (0..BAND_COUNT) in dB, returning the clamped value.
    pub fn set_gain(&mut self, band: usize, gain_db: f32) -> Option<f32> {
        if band >= BAND_COUNT {
            return None;
        }
        let gain = Self::clamp_gain_db(gain_db);
        self.gains_db[band] = gain;
        self.coeffs[band] = Self::band_coeffs(self.sample_rate, band, gain);
        Some(gain)
    }

    pub fn set_gains(&mut self, gains_db: [f32; BAND_COUNT]) {
        for (band, gain) in gains_db.into_iter().enumerate() {
            let clamped = Self::clamp_gain_db(gain);
            self.gains_db[band] = clamped;
            self.coeffs[band] = Self::band_coeffs(self.sample_rate, band, clamped);
        }
    }

    pub fn apply_preset(&mut self, preset: EqPreset) {
        self.set_gains(preset.gains_db());
    }

    pub fn reset_state(&mut self) {
        for states in &mut self.states {
            *states = [BiquadState::default(); BAND_COUNT];
        }
    }

    /// Filter one interleaved frame in place.
    pub fn process_frame(&mut self, frame: &mut [f32]) {
        let channels = frame.len().min(self.channels);
        for (ch, sample) in frame.iter_mut().enumerate().take(channels) {
            let mut value = *sample;
            for band in 0..BAND_COUNT {
                let coeffs = &self.coeffs[band];
                if !coeffs.is_identity() {
                    value = coeffs.process(&mut self.states[ch][band], value);
                }
            }
            *sample = value;
        }
    }

    fn rebuild(&mut self) {
        for band in 0..BAND_COUNT {
            self.coeffs[band] = Self::band_coeffs(self.sample_rate, band, self.gains_db[band]);
        }
    }

    fn band_coeffs(sample_rate: u32, band: usize, gain_db: f32) -> BiquadCoeffs {
        let freq = BAND_FREQUENCIES_HZ[band];
        match band {
            0 => BiquadCoeffs::low_shelf(sample_rate, freq, gain_db),
            b if b == BAND_COUNT - 1 => BiquadCoeffs::high_shelf(sample_rate, freq, gain_db),
            _ => BiquadCoeffs::peaking(sample_rate, freq, 1.41, gain_db),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f32::consts::TAU;

    fn sine_rms(sample_rate: u32, freq: f32, frames: usize) -> f32 {
        let mut eq = Equalizer::new(sample_rate, 1);
        eq.set_gain(4, 12.0);
        let mut sum = 0.0;
        for i in 0..frames {
            let x = (TAU * freq * i as f32 / sample_rate as f32).sin();
            let mut frame = [x];
            eq.process_frame(&mut frame);
            sum += frame[0] * frame[0];
        }
        (sum / frames as f32).sqrt()
    }

    #[test]
    fn presets_cover_ten_bands_and_cycle() {
        for preset in EqPreset::ALL {
            assert_eq!(preset.gains_db().len(), BAND_COUNT);
            assert!(!preset.label().is_empty());
            assert_eq!(preset.next().next().next().next().next().next(), preset);
        }
        assert_eq!(EqPreset::Flat.gains_db(), [0.0; BAND_COUNT]);
    }

    #[test]
    fn flat_preset_passes_signal_unchanged() {
        let mut eq = Equalizer::new(48_000, 2);
        eq.apply_preset(EqPreset::Flat);
        let mut frame = [0.25, -0.5];
        eq.process_frame(&mut frame);
        assert_eq!(frame, [0.25, -0.5]);
    }

    #[test]
    fn peaking_band_boosts_its_center_frequency() {
        let boosted = sine_rms(48_000, 500.0, 4_800);
        let untouched = sine_rms(48_000, 8_000.0, 4_800);
        assert!(boosted > 1.5, "expected boost at 500 Hz, got {boosted}");
        assert!(
            boosted > untouched,
            "500 Hz ({boosted}) should exceed 8 kHz ({untouched})"
        );
    }

    #[test]
    fn rejects_out_of_range_bands() {
        let mut eq = Equalizer::new(44_100, 2);
        assert_eq!(eq.set_gain(BAND_COUNT, 3.0), None);
        assert_eq!(eq.set_gain(2, 99.0), Some(MAX_GAIN_DB));
        assert_eq!(eq.set_gain(2, f32::NAN), Some(0.0));
    }
}
