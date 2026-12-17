use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

use crate::ios_sync::IosDeviceConfig;
use crate::types::{FaceplateId, WindowMode};

/// Feature toggles imported from SpotifyDeskController `bridge.config.json`.
///
/// Semantics: every toggle defaults to `true` except `largeText` and
/// `remainingTime`; an explicit `false` disables it, and a missing key keeps
/// the default (on).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct FeatureToggles {
    pub lyrics: bool,
    pub word_lyrics: bool,
    pub spotify_lyrics: bool,
    pub sleep_timer: bool,
    pub copy_link: bool,
    pub quick_play: bool,
    pub up_next: bool,
    pub recently_played: bool,
    pub track_toast: bool,
    pub keyboard_shortcuts: bool,
    pub persist_layout: bool,
    pub idle_dim: bool,
    pub smooth_motion: bool,
    pub glass_blur: bool,
    pub optimistic_ui: bool,
    pub art_preload: bool,
    pub power_saver: bool,
    pub haptics: bool,
    pub auto_lyrics_scroll: bool,
    pub large_text: bool,
    pub remaining_time: bool,
    pub accent_from_art: bool,
}

impl Default for FeatureToggles {
    fn default() -> Self {
        Self {
            lyrics: true,
            word_lyrics: true,
            spotify_lyrics: true,
            sleep_timer: true,
            copy_link: true,
            quick_play: true,
            up_next: true,
            recently_played: true,
            track_toast: true,
            keyboard_shortcuts: true,
            persist_layout: true,
            idle_dim: true,
            smooth_motion: true,
            glass_blur: true,
            optimistic_ui: true,
            art_preload: true,
            power_saver: true,
            haptics: true,
            auto_lyrics_scroll: true,
            large_text: false,
            remaining_time: false,
            accent_from_art: true,
        }
    }
}

impl FeatureToggles {
    /// Apply a bridge-style override map; unknown keys are ignored, missing keys
    /// keep their defaults, and explicit `false` always wins.
    pub fn apply_overrides(&mut self, overrides: &BTreeMap<String, bool>) {
        for (key, value) in overrides {
            match key.as_str() {
                "lyrics" => self.lyrics = *value,
                "wordLyrics" => self.word_lyrics = *value,
                "spotifyLyrics" => self.spotify_lyrics = *value,
                "sleepTimer" => self.sleep_timer = *value,
                "copyLink" => self.copy_link = *value,
                "quickPlay" => self.quick_play = *value,
                "upNext" => self.up_next = *value,
                "recentlyPlayed" => self.recently_played = *value,
                "trackToast" => self.track_toast = *value,
                "keyboardShortcuts" => self.keyboard_shortcuts = *value,
                "persistLayout" => self.persist_layout = *value,
                "idleDim" => self.idle_dim = *value,
                "smoothMotion" => self.smooth_motion = *value,
                "glassBlur" => self.glass_blur = *value,
                "optimisticUi" => self.optimistic_ui = *value,
                "artPreload" => self.art_preload = *value,
                "powerSaver" => self.power_saver = *value,
                "haptics" => self.haptics = *value,
                "autoLyricsScroll" => self.auto_lyrics_scroll = *value,
                "largeText" => self.large_text = *value,
                "remainingTime" => self.remaining_time = *value,
                "accentFromArt" => self.accent_from_art = *value,
                _ => {}
            }
        }
    }
}

/// Application configuration (never holds secrets; those live in Windows keyring).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct AppConfig {
    pub faceplate: FaceplateId,
    pub window_mode: WindowMode,
    pub soloist_device_name: String,
    pub soloist_ws_addr: String,
    pub web_api_redirect_uri: String,
    pub web_api_base_url: String,
    pub sync_base_url: String,
    pub desk_bind_addr: String,
    pub sync_faceplate_to_desk: bool,
    pub initial_volume: u8,
    pub local_music_dirs: Vec<String>,
    pub features: FeatureToggles,
    pub discord_rpc: bool,
    pub wasapi_visualizer: bool,
    pub auto_duck_apps: Vec<String>,
    pub per_device_volume: bool,
    pub mechanical_sfx: bool,
    pub krakel_sync_enabled: bool,
    pub desk_bridge_enabled: bool,
    pub ios_usb_devices: Vec<IosDeviceConfig>,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            faceplate: FaceplateId::OlivePoly,
            window_mode: WindowMode::Deck,
            soloist_device_name: "Krakel PC".to_string(),
            soloist_ws_addr: "127.0.0.1:0".to_string(),
            web_api_redirect_uri: "http://127.0.0.1:43821/callback".to_string(),
            web_api_base_url: "https://api.spotify.com/v1".to_string(),
            sync_base_url: "http://127.0.0.1:8788".to_string(),
            desk_bind_addr: "127.0.0.1:8787".to_string(),
            sync_faceplate_to_desk: true,
            initial_volume: 40,
            local_music_dirs: Vec::new(),
            features: FeatureToggles::default(),
            discord_rpc: true,
            wasapi_visualizer: false,
            auto_duck_apps: Vec::new(),
            per_device_volume: false,
            mechanical_sfx: false,
            krakel_sync_enabled: false,
            desk_bridge_enabled: false,
            ios_usb_devices: Vec::new(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn locked_defaults_match_krakel_identity() {
        let config = AppConfig::default();
        assert_eq!(config.faceplate, FaceplateId::OlivePoly);
        assert_eq!(config.window_mode, WindowMode::Deck);
        assert_eq!(config.soloist_device_name, "Krakel PC");
        assert_eq!(config.soloist_ws_addr, "127.0.0.1:0");
        assert_eq!(
            config.web_api_redirect_uri,
            "http://127.0.0.1:43821/callback"
        );
        assert_eq!(config.sync_base_url, "http://127.0.0.1:8788");
        assert_eq!(config.desk_bind_addr, "127.0.0.1:8787");
        assert_eq!(config.initial_volume, 40);
        assert!(config.sync_faceplate_to_desk);
    }

    #[test]
    fn feature_defaults_match_desk_controller() {
        let features = FeatureToggles::default();
        assert!(features.lyrics);
        assert!(features.word_lyrics);
        assert!(features.glass_blur);
        assert!(features.accent_from_art);
        assert!(!features.large_text);
        assert!(!features.remaining_time);
    }

    #[test]
    fn missing_feature_keys_keep_defaults_and_false_wins() {
        let features: FeatureToggles =
            serde_json::from_str(r#"{"lyrics":false,"largeText":true}"#).unwrap();
        assert!(!features.lyrics);
        assert!(features.word_lyrics);
        assert!(features.large_text);
        assert!(!features.remaining_time);
    }

    #[test]
    fn override_map_applies_known_keys_only() {
        let mut features = FeatureToggles::default();
        let mut overrides = BTreeMap::new();
        overrides.insert("sleepTimer".to_string(), false);
        overrides.insert("largeText".to_string(), true);
        overrides.insert("somethingNew".to_string(), false);
        features.apply_overrides(&overrides);
        assert!(!features.sleep_timer);
        assert!(features.large_text);
        assert!(features.up_next);
    }

    #[test]
    fn opt_in_defaults_are_off_for_clean_install() {
        let config = AppConfig::default();
        assert!(config.discord_rpc);
        assert!(!config.wasapi_visualizer);
        assert!(config.auto_duck_apps.is_empty());
        assert!(!config.per_device_volume);
        assert!(!config.mechanical_sfx);
        assert!(!config.krakel_sync_enabled);
        assert!(!config.desk_bridge_enabled);
        assert!(config.ios_usb_devices.is_empty());
    }

    #[test]
    fn new_config_fields_use_camel_case_json() {
        let config: AppConfig = serde_json::from_str(
            r#"{"wasapiVisualizer":true,"perDeviceVolume":true,"iosUsbDevices":[{"udid":"abc","enabled":true,"prune_deleted":true}]}"#,
        )
        .unwrap();
        assert!(config.wasapi_visualizer);
        assert!(config.per_device_volume);
        assert!(!config.krakel_sync_enabled);
        assert_eq!(config.ios_usb_devices.len(), 1);
        assert_eq!(config.ios_usb_devices[0].udid, "abc");
        assert!(config.ios_usb_devices[0].prune_deleted);
    }

    #[test]
    fn partial_app_config_merges_defaults() {
        let config: AppConfig = serde_json::from_str(
            r#"{"faceplate":"aquatic_oel","windowMode":"workbench","features":{"lyrics":false}}"#,
        )
        .unwrap();
        assert_eq!(config.faceplate, FaceplateId::AquaticOel);
        assert_eq!(config.window_mode, WindowMode::Workbench);
        assert_eq!(config.soloist_device_name, "Krakel PC");
        assert!(!config.features.lyrics);
        assert!(config.features.word_lyrics);
    }
}
