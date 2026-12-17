use std::sync::Arc;
use std::time::Duration;

use krakel_model::AppConfig;
use rodio::Source;

/// Sample rate of the generated mechanical UI sounds.
pub const SFX_SAMPLE_RATE: u32 = 44_100;
/// Hard cap for the generated SFX bank (the generated bank is well under this).
pub const MAX_SFX_BYTES: usize = 50 * 1024;

/// Mechanical UI sound variants.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SfxKind {
    Click,
    Latch,
    Detent,
}

impl SfxKind {
    pub const ALL: [Self; 3] = [Self::Click, Self::Latch, Self::Detent];

    pub fn label(self) -> &'static str {
        match self {
            Self::Click => "click",
            Self::Latch => "latch",
            Self::Detent => "detent",
        }
    }

    pub fn duration_ms(self) -> u32 {
        match self {
            Self::Click => 18,
            Self::Latch => 45,
            Self::Detent => 28,
        }
    }
}

/// One pre-synthesized mono SFX clip.
#[derive(Debug, Clone)]
pub struct SfxClip {
    kind: SfxKind,
    sample_rate: u32,
    samples: Arc<[f32]>,
}

impl SfxClip {
    pub fn kind(&self) -> SfxKind {
        self.kind
    }

    pub fn sample_rate(&self) -> u32 {
        self.sample_rate
    }

    pub fn len(&self) -> usize {
        self.samples.len()
    }

    pub fn is_empty(&self) -> bool {
        self.samples.is_empty()
    }

    pub fn byte_len(&self) -> usize {
        self.samples.len() * std::mem::size_of::<f32>()
    }

    pub fn duration_ms(&self) -> u64 {
        (self.len() as u64).saturating_mul(1000) / u64::from(self.sample_rate.max(1))
    }

    pub fn samples(&self) -> &[f32] {
        &self.samples
    }
}

/// Pre-generated click/latch/detent bank shared by the engine.
#[derive(Debug, Clone)]
pub struct SfxBank {
    clips: [SfxClip; 3],
}

impl Default for SfxBank {
    fn default() -> Self {
        Self::generate()
    }
}

impl SfxBank {
    pub fn generate() -> Self {
        Self {
            clips: std::array::from_fn(|index| {
                let kind = SfxKind::ALL[index];
                let samples = synth(kind);
                SfxClip {
                    kind,
                    sample_rate: SFX_SAMPLE_RATE,
                    samples: Arc::from(samples),
                }
            }),
        }
    }

    pub fn clip(&self, kind: SfxKind) -> &SfxClip {
        let index = SfxKind::ALL.iter().position(|k| *k == kind).unwrap_or(0);
        &self.clips[index]
    }

    pub fn total_bytes(&self) -> usize {
        self.clips.iter().map(SfxClip::byte_len).sum()
    }
}

/// Opt-in mechanical SFX gate honoring `AppConfig::mechanical_sfx`.
#[derive(Debug, Clone)]
pub struct MechanicalSfx {
    enabled: bool,
    bank: SfxBank,
}

impl MechanicalSfx {
    pub fn new(enabled: bool) -> Self {
        Self {
            enabled,
            bank: SfxBank::generate(),
        }
    }

    pub fn from_config(config: &AppConfig) -> Self {
        Self::new(config.mechanical_sfx)
    }

    pub fn set_enabled(&mut self, enabled: bool) {
        self.enabled = enabled;
    }

    pub fn is_enabled(&self) -> bool {
        self.enabled
    }

    pub fn bank(&self) -> &SfxBank {
        &self.bank
    }

    /// Return a playable clip when enabled; disabled SFX are silently ignored.
    pub fn trigger(&self, kind: SfxKind) -> Option<SfxClip> {
        self.enabled.then(|| self.bank.clip(kind).clone())
    }
}

fn synth(kind: SfxKind) -> Vec<f32> {
    let count = (u64::from(SFX_SAMPLE_RATE) * u64::from(kind.duration_ms()) / 1000) as usize;
    let mut samples = Vec::with_capacity(count);
    let mut rng: u32 = match kind {
        SfxKind::Click => 0x1234_5678,
        SfxKind::Latch => 0x9e37_79b9,
        SfxKind::Detent => 0x51ed_270b,
    };
    let tau = std::f32::consts::TAU;
    for index in 0..count {
        let t = index as f32 / SFX_SAMPLE_RATE as f32;
        rng = rng.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        let noise = (rng >> 8) as f32 / 8_388_608.0 - 1.0;
        let value = match kind {
            SfxKind::Click => {
                (tau * 1_850.0 * t).sin() * (-t * 180.0).exp() + noise * 0.30 * (-t * 420.0).exp()
            }
            SfxKind::Latch => {
                let first = (tau * 240.0 * t).sin() * 0.80 * (-t * 90.0).exp()
                    + (tau * 1_400.0 * t).sin() * 0.50 * (-t * 220.0).exp();
                let second_t = (t - 0.012).max(0.0);
                let second = if t >= 0.012 {
                    (tau * 900.0 * second_t).sin() * 0.45 * (-second_t * 160.0).exp()
                } else {
                    0.0
                };
                first + second + noise * 0.15 * (-t * 150.0).exp()
            }
            SfxKind::Detent => {
                (tau * 1_100.0 * t).sin() * 0.50 * (-t * 160.0).exp()
                    + (tau * 2_900.0 * t).sin() * 0.25 * (-t * 260.0).exp()
                    + noise * 0.20 * (-t * 300.0).exp()
            }
        };
        samples.push((value * 0.7).clamp(-0.95, 0.95));
    }
    samples
}

/// One-shot rodio source for playing an SFX clip on the mixer.
pub struct SfxSource {
    clip: SfxClip,
    index: usize,
}

impl SfxSource {
    pub fn new(clip: SfxClip) -> Self {
        Self { clip, index: 0 }
    }
}

impl Iterator for SfxSource {
    type Item = f32;

    fn next(&mut self) -> Option<f32> {
        let sample = self.clip.samples.get(self.index).copied()?;
        self.index += 1;
        Some(sample)
    }
}

impl Source for SfxSource {
    fn current_span_len(&self) -> Option<usize> {
        None
    }

    fn channels(&self) -> u16 {
        1
    }

    fn sample_rate(&self) -> u32 {
        self.clip.sample_rate
    }

    fn total_duration(&self) -> Option<Duration> {
        Some(Duration::from_millis(self.clip.duration_ms()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generated_bank_is_small_and_non_silent() {
        let bank = SfxBank::generate();
        assert!(bank.total_bytes() < MAX_SFX_BYTES);
        assert!(bank.total_bytes() > 0);
        for kind in SfxKind::ALL {
            let clip = bank.clip(kind);
            assert!(!clip.is_empty());
            assert_eq!(clip.kind(), kind);
            assert_eq!(clip.sample_rate(), SFX_SAMPLE_RATE);
            assert!(clip.duration_ms() > 0);
            assert!(clip
                .samples()
                .iter()
                .all(|sample| sample.is_finite() && sample.abs() <= 0.95));
            let peak = clip
                .samples()
                .iter()
                .fold(0.0_f32, |max, sample| max.max(sample.abs()));
            assert!(peak > 0.05, "{kind:?} should be audible, peak={peak}");
        }
    }

    #[test]
    fn mechanical_sfx_respects_toggle_and_config() {
        let default = MechanicalSfx::from_config(&AppConfig::default());
        assert!(!default.is_enabled());
        assert!(default.trigger(SfxKind::Click).is_none());

        let mut sfx = MechanicalSfx::new(true);
        assert!(sfx.trigger(SfxKind::Latch).is_some());
        sfx.set_enabled(false);
        assert!(sfx.trigger(SfxKind::Detent).is_none());
    }
}
