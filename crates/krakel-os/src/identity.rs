//! Locked product identities. Change only with an explicit product decision.

pub const BRAND: &str = "Krakel";
pub const DESKTOP_EXE: &str = "krakel.exe";
pub const AUMID: &str = "ColinRice.Krakel.Desktop";
pub const START_MENU_LINK: &str = "Krakel.lnk";
pub const SOLOIST_DEVICE_NAME: &str = "Krakel PC";
pub const SYNC_SERVICE_NAME: &str = "Krakel Sync";
pub const DESK_APP_NAME: &str = "Krakel Desk";
pub const MOBILE_BUNDLE_ID: &str = "xyz.colinrice.krakel";
pub const MOBILE_APP_NAME: &str = "Krakel Mobile";
pub const SYNC_LOOPBACK_PORT: u16 = 8788;
pub const DESK_BIND_ADDR: &str = "127.0.0.1:8787";
pub const WEB_API_REDIRECT_URI: &str = "http://127.0.0.1:43821/callback";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn locked_identity_values_are_stable() {
        assert_eq!(BRAND, "Krakel");
        assert_eq!(DESKTOP_EXE, "krakel.exe");
        assert_eq!(AUMID, "ColinRice.Krakel.Desktop");
        assert_eq!(START_MENU_LINK, "Krakel.lnk");
        assert_eq!(SOLOIST_DEVICE_NAME, "Krakel PC");
        assert_eq!(MOBILE_BUNDLE_ID, "xyz.colinrice.krakel");
        assert_eq!(DESK_BIND_ADDR, "127.0.0.1:8787");
        assert_eq!(SYNC_LOOPBACK_PORT, 8788);
    }
}
