/// Minimum supported playback speed factor.
pub const MIN_SPEED: f32 = 0.5;
/// Maximum supported playback speed factor.
pub const MAX_SPEED: f32 = 2.0;

/// Clamp a speed factor into the supported `0.5x..=2.0x` range.
pub fn clamp_speed(speed: f32) -> f32 {
    if speed.is_finite() {
        speed.clamp(MIN_SPEED, MAX_SPEED)
    } else {
        1.0
    }
}

/// A-B loop state. A loop is active only when both points are set, `a < b`,
/// and looping is enabled.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct AbLoop {
    pub a_ms: Option<u64>,
    pub b_ms: Option<u64>,
    pub enabled: bool,
}

impl AbLoop {
    pub fn set_a(&mut self, ms: u64) {
        self.a_ms = Some(ms);
    }

    pub fn set_b(&mut self, ms: u64) {
        self.b_ms = Some(ms);
    }

    pub fn set_points(&mut self, a_ms: u64, b_ms: u64) {
        self.a_ms = Some(a_ms.min(b_ms));
        self.b_ms = Some(a_ms.max(b_ms));
    }

    /// Toggle looping and return the new enabled state.
    pub fn toggle(&mut self) -> bool {
        self.enabled = !self.enabled;
        self.enabled
    }

    pub fn clear(&mut self) {
        *self = Self::default();
    }

    /// Return the active `(a_ms, b_ms)` span if looping is enabled and valid.
    pub fn active_range(&self) -> Option<(u64, u64)> {
        if !self.enabled {
            return None;
        }
        let a = self.a_ms?;
        let b = self.b_ms?;
        (a < b).then_some((a, b))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn speed_is_clamped_and_rejects_non_finite() {
        assert_eq!(clamp_speed(0.1), MIN_SPEED);
        assert_eq!(clamp_speed(9.0), MAX_SPEED);
        assert_eq!(clamp_speed(1.25), 1.25);
        assert_eq!(clamp_speed(f32::NAN), 1.0);
    }

    #[test]
    fn ab_loop_requires_ordered_points_and_enabled_flag() {
        let mut loop_state = AbLoop::default();
        assert_eq!(loop_state.active_range(), None);
        loop_state.set_points(500, 100);
        assert_eq!(loop_state.active_range(), None);
        assert!(loop_state.toggle());
        assert_eq!(loop_state.active_range(), Some((100, 500)));
        assert!(!loop_state.toggle());
        assert_eq!(loop_state.active_range(), None);
        loop_state.clear();
        assert_eq!(loop_state, AbLoop::default());
    }
}
