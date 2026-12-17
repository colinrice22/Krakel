use std::f32::consts::TAU;

/// Normalized second-order IIR filter coefficients (a0 is folded into the rest).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BiquadCoeffs {
    pub b0: f32,
    pub b1: f32,
    pub b2: f32,
    pub a1: f32,
    pub a2: f32,
}

/// Per-channel transposed direct-form-II filter state.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct BiquadState {
    pub z1: f32,
    pub z2: f32,
}

impl BiquadCoeffs {
    /// Pass-through coefficients that leave the signal untouched.
    pub const fn identity() -> Self {
        Self {
            b0: 1.0,
            b1: 0.0,
            b2: 0.0,
            a1: 0.0,
            a2: 0.0,
        }
    }

    pub fn is_identity(&self) -> bool {
        *self == Self::identity()
    }

    /// RBJ audio-EQ-cookbook peaking EQ.
    pub fn peaking(sample_rate: u32, freq_hz: f32, q: f32, gain_db: f32) -> Self {
        if sample_rate == 0 || !gain_db.is_finite() || gain_db.abs() < 0.001 {
            return Self::identity();
        }
        let (_, cos, sin) = angle(sample_rate, freq_hz);
        let a = 10.0_f32.powf(gain_db.clamp(-24.0, 24.0) / 40.0);
        let alpha = sin / (2.0 * q.max(0.05));
        normalize(
            1.0 + alpha * a,
            -2.0 * cos,
            1.0 - alpha * a,
            1.0 + alpha / a,
            -2.0 * cos,
            1.0 - alpha / a,
        )
        .unwrap_or(Self::identity())
    }

    /// RBJ low-shelf filter with slope 1.
    pub fn low_shelf(sample_rate: u32, freq_hz: f32, gain_db: f32) -> Self {
        if sample_rate == 0 || !gain_db.is_finite() || gain_db.abs() < 0.001 {
            return Self::identity();
        }
        let (_, cos, sin) = angle(sample_rate, freq_hz);
        let a = 10.0_f32.powf(gain_db.clamp(-24.0, 24.0) / 40.0);
        let sqrt_a = a.sqrt();
        let alpha = sin / 2.0 * std::f32::consts::SQRT_2;
        let two_sqrt_alpha = 2.0 * sqrt_a * alpha;
        let ap1 = a + 1.0;
        let am1 = a - 1.0;
        normalize(
            a * (ap1 - am1 * cos + two_sqrt_alpha),
            2.0 * a * (am1 - ap1 * cos),
            a * (ap1 - am1 * cos - two_sqrt_alpha),
            ap1 + am1 * cos + two_sqrt_alpha,
            -2.0 * (am1 + ap1 * cos),
            ap1 + am1 * cos - two_sqrt_alpha,
        )
        .unwrap_or(Self::identity())
    }

    /// RBJ high-shelf filter with slope 1.
    pub fn high_shelf(sample_rate: u32, freq_hz: f32, gain_db: f32) -> Self {
        if sample_rate == 0 || !gain_db.is_finite() || gain_db.abs() < 0.001 {
            return Self::identity();
        }
        let (_, cos, sin) = angle(sample_rate, freq_hz);
        let a = 10.0_f32.powf(gain_db.clamp(-24.0, 24.0) / 40.0);
        let sqrt_a = a.sqrt();
        let alpha = sin / 2.0 * std::f32::consts::SQRT_2;
        let two_sqrt_alpha = 2.0 * sqrt_a * alpha;
        let ap1 = a + 1.0;
        let am1 = a - 1.0;
        normalize(
            a * (ap1 + am1 * cos + two_sqrt_alpha),
            -2.0 * a * (am1 + ap1 * cos),
            a * (ap1 + am1 * cos - two_sqrt_alpha),
            ap1 - am1 * cos + two_sqrt_alpha,
            2.0 * (am1 - ap1 * cos),
            ap1 - am1 * cos - two_sqrt_alpha,
        )
        .unwrap_or(Self::identity())
    }

    /// Process one sample through the filter.
    #[inline]
    pub fn process(&self, state: &mut BiquadState, x: f32) -> f32 {
        let y = self.b0.mul_add(x, state.z1);
        state.z1 = self.b1.mul_add(x, state.z2) - self.a1 * y;
        state.z2 = self.b2 * x - self.a2 * y;
        y
    }
}

fn angle(sample_rate: u32, freq_hz: f32) -> (f32, f32, f32) {
    let nyquist = sample_rate as f32 * 0.5;
    let f = freq_hz.clamp(10.0, nyquist * 0.9);
    let w0 = TAU * f / sample_rate as f32;
    (w0, w0.cos(), w0.sin())
}

fn normalize(b0: f32, b1: f32, b2: f32, a0: f32, a1: f32, a2: f32) -> Option<BiquadCoeffs> {
    if !a0.is_finite() || a0.abs() < f32::EPSILON {
        return None;
    }
    Some(BiquadCoeffs {
        b0: b0 / a0,
        b1: b1 / a0,
        b2: b2 / a0,
        a1: a1 / a0,
        a2: a2 / a0,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identity_leaves_state_and_signal_unchanged() {
        let mut state = BiquadState::default();
        let coeffs = BiquadCoeffs::identity();
        for i in 0..16 {
            let x = i as f32 * 0.1;
            assert!((coeffs.process(&mut state, x) - x).abs() < 1e-6);
        }
        assert_eq!(state, BiquadState::default());
    }

    #[test]
    fn filters_stay_finite_across_extreme_inputs() {
        for coeffs in [
            BiquadCoeffs::low_shelf(44_100, 31.0, 12.0),
            BiquadCoeffs::peaking(44_100, 1_000.0, 1.41, -9.0),
            BiquadCoeffs::high_shelf(44_100, 16_000.0, 6.0),
        ] {
            let mut state = BiquadState::default();
            for i in 0..512 {
                let x = if i % 37 == 0 { 1.0 } else { -0.25 };
                assert!(coeffs.process(&mut state, x).is_finite());
            }
        }
    }
}
