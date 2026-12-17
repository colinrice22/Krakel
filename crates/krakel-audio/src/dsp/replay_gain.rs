/// Which stored ReplayGain value to prefer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ReplayGainMode {
    Track,
    Album,
}

/// ReplayGain metadata plus target-loudness normalization parameters.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ReplayGain {
    pub track_gain_db: Option<f32>,
    pub track_peak: Option<f32>,
    pub album_gain_db: Option<f32>,
    pub album_peak: Option<f32>,
    pub preamp_db: f32,
    pub prevent_clipping: bool,
}

impl Default for ReplayGain {
    fn default() -> Self {
        Self {
            track_gain_db: None,
            track_peak: None,
            album_gain_db: None,
            album_peak: None,
            preamp_db: 0.0,
            prevent_clipping: true,
        }
    }
}

impl ReplayGain {
    /// Build a track-gain entry from a decibel value (and optional peak).
    pub fn from_track_gain(gain_db: f32, peak: Option<f32>) -> Self {
        Self {
            track_gain_db: Some(gain_db),
            track_peak: peak,
            ..Self::default()
        }
    }

    /// Build a target-loudness normalization entry from a measured LUFS value.
    pub fn from_loudness(measured_lufs: f32, target_lufs: f32, peak: Option<f32>) -> Self {
        let gain_db = if measured_lufs.is_finite() && target_lufs.is_finite() {
            target_lufs - measured_lufs
        } else {
            0.0
        };
        Self::from_track_gain(gain_db, peak)
    }

    pub fn with_album_gain(mut self, gain_db: f32, peak: Option<f32>) -> Self {
        self.album_gain_db = Some(gain_db);
        self.album_peak = peak;
        self
    }

    pub fn with_preamp_db(mut self, preamp_db: f32) -> Self {
        self.preamp_db = if preamp_db.is_finite() {
            preamp_db
        } else {
            0.0
        };
        self
    }

    /// Selected gain in dB for the requested mode.
    pub fn gain_db(&self, mode: ReplayGainMode) -> Option<f32> {
        let gain = match mode {
            ReplayGainMode::Track => self.track_gain_db,
            ReplayGainMode::Album => self.album_gain_db.or(self.track_gain_db),
        }?;
        gain.is_finite().then_some(gain + self.preamp_db)
    }

    pub fn peak(&self, mode: ReplayGainMode) -> Option<f32> {
        match mode {
            ReplayGainMode::Track => self.track_peak,
            ReplayGainMode::Album => self.album_peak.or(self.track_peak),
        }
    }

    /// Linear gain multiplier, optionally limited so `peak * gain <= 1.0`.
    pub fn linear_gain(&self, mode: ReplayGainMode) -> f32 {
        let Some(gain_db) = self.gain_db(mode) else {
            return 1.0;
        };
        let mut linear = db_to_linear(gain_db);
        if self.prevent_clipping {
            if let Some(peak) = self.peak(mode) {
                if peak.is_finite() && peak > 0.0 {
                    linear = linear.min(0.999 / peak);
                }
            }
        }
        linear.clamp(0.0, 8.0)
    }
}

/// Convert decibels to a linear amplitude multiplier.
pub fn db_to_linear(db: f32) -> f32 {
    if db.is_finite() {
        10.0_f32.powf(db / 20.0)
    } else {
        1.0
    }
}

/// Parse a ReplayGain tag value such as `"-6.50 dB"`.
pub fn parse_replaygain_db(value: &str) -> Option<f32> {
    let trimmed = value.trim();
    let number = trimmed
        .strip_suffix("dB")
        .or_else(|| trimmed.strip_suffix("db"))
        .unwrap_or(trimmed)
        .trim();
    let parsed: f32 = number.parse().ok()?;
    parsed.is_finite().then_some(parsed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn computes_track_and_album_gain_with_preamp() {
        let rg = ReplayGain::from_track_gain(-6.0, None)
            .with_album_gain(-4.0, None)
            .with_preamp_db(2.0);
        assert_eq!(rg.gain_db(ReplayGainMode::Track), Some(-4.0));
        assert_eq!(rg.gain_db(ReplayGainMode::Album), Some(-2.0));
        assert!((rg.linear_gain(ReplayGainMode::Track) - db_to_linear(-4.0)).abs() < 1e-6);
    }

    #[test]
    fn peak_prevents_clipping_boost() {
        let rg = ReplayGain::from_track_gain(12.0, Some(0.9));
        let linear = rg.linear_gain(ReplayGainMode::Track);
        assert!(linear * 0.9 <= 1.0);
        let no_limit = ReplayGain {
            prevent_clipping: false,
            ..rg
        };
        assert!(no_limit.linear_gain(ReplayGainMode::Track) > linear);
    }

    #[test]
    fn target_loudness_and_parser() {
        let rg = ReplayGain::from_loudness(-20.0, -14.0, None);
        assert!((rg.gain_db(ReplayGainMode::Track).unwrap() - 6.0).abs() < 1e-6);
        assert_eq!(parse_replaygain_db("-6.50 dB"), Some(-6.5));
        assert_eq!(parse_replaygain_db(" 3 db "), Some(3.0));
        assert_eq!(parse_replaygain_db("nope"), None);
    }
}
