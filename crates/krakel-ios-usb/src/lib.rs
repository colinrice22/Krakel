//! iOS USB sync scaffold (device enumeration and sync land in a later wave).
//!
//! Shared opt-in device configuration lives in `krakel-model`.

/// Marker for the crate scaffold until Wave 2 implementation lands.
pub const CRATE_NAME: &str = "krakel-ios-usb";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stub_crate_is_scaffolded() {
        assert_eq!(CRATE_NAME, "krakel-ios-usb");
    }
}
