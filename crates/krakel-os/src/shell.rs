//! Facade wiring tray, SMTC, Discord presence, toasts, and global hotkeys.

use krakel_model::{Command, PlayerState};

use crate::discord::DiscordRpc;
use crate::hotkeys::{HotkeyConfig, HotkeyDispatch, HotkeyManager};
use crate::smtc::{SmtcAction, SmtcControls};
use crate::toast;
use crate::tray::TrayAction;
#[cfg(windows)]
use crate::tray::{KrakelTray, TrayEvent};

#[derive(Debug, Clone, PartialEq)]
pub enum OsAction {
    Command(Command),
    QuickGrab,
    QuickClip,
    ShowWindow,
    Quit,
}

#[derive(Debug, Clone)]
pub struct ShellConfig {
    pub hotkeys: HotkeyConfig,
    pub discord_client_id: String,
    pub enable_tray: bool,
    pub enable_smtc: bool,
    pub enable_hotkeys: bool,
    pub enable_toasts: bool,
}

impl Default for ShellConfig {
    fn default() -> Self {
        Self {
            hotkeys: HotkeyConfig::default(),
            discord_client_id: String::new(),
            enable_tray: true,
            enable_smtc: true,
            enable_hotkeys: true,
            enable_toasts: true,
        }
    }
}

pub fn action_from_hotkey(dispatch: HotkeyDispatch) -> OsAction {
    match dispatch {
        HotkeyDispatch::Command(command) => OsAction::Command(command),
        HotkeyDispatch::QuickGrab => OsAction::QuickGrab,
        HotkeyDispatch::QuickClip => OsAction::QuickClip,
    }
}

pub fn action_from_tray(action: TrayAction) -> Option<OsAction> {
    match action {
        TrayAction::TogglePlay => Some(OsAction::Command(Command::TogglePlay)),
        TrayAction::Next => Some(OsAction::Command(Command::Next)),
        TrayAction::Prev => Some(OsAction::Command(Command::Prev)),
        TrayAction::ShowWindow => Some(OsAction::ShowWindow),
        TrayAction::Quit => Some(OsAction::Quit),
    }
}

pub struct OsShell {
    #[cfg(windows)]
    tray: Option<KrakelTray>,
    smtc: Option<SmtcControls>,
    hotkeys: Option<HotkeyManager>,
    discord: DiscordRpc,
    toasts_enabled: bool,
    last_toast_uri: Option<String>,
}

impl OsShell {
    /// Starts each integration with graceful fallback; never panics.
    pub fn start(
        config: ShellConfig,
        on_smtc: impl Fn(SmtcAction) + Send + Sync + 'static,
    ) -> Self {
        #[cfg(windows)]
        let tray = if config.enable_tray {
            KrakelTray::new().ok()
        } else {
            None
        };
        #[cfg(windows)]
        let hwnd = tray.as_ref().and_then(KrakelTray::window_handle);
        #[cfg(not(windows))]
        let hwnd = None;

        let smtc = if config.enable_smtc {
            SmtcControls::try_start(hwnd, on_smtc)
        } else {
            None
        };
        let hotkeys = if config.enable_hotkeys {
            HotkeyManager::try_start(&config.hotkeys)
        } else {
            None
        };
        Self {
            #[cfg(windows)]
            tray,
            smtc,
            hotkeys,
            discord: DiscordRpc::new(config.discord_client_id),
            toasts_enabled: config.enable_toasts,
            last_toast_uri: None,
        }
    }

    pub fn publish(&mut self, state: &PlayerState, now_ms: u64, now_unix_secs: u64) {
        if let Some(smtc) = self.smtc.as_mut() {
            let _ = smtc.publish(state, now_ms);
        }
        let _ = self.discord.update_state(state, now_ms, now_unix_secs);

        let uri = state.track.as_ref().map(|track| track.uri.clone());
        if uri != self.last_toast_uri {
            self.last_toast_uri = uri;
            if self.toasts_enabled {
                if let Some(content) = toast::track_toast(state) {
                    let _ = toast::show_toast(&content);
                }
            }
        }

        #[cfg(windows)]
        if let Some(tray) = self.tray.as_ref() {
            let tooltip = match state.track.as_ref() {
                Some(track) => format!("Krakel — {}", track.title),
                None => "Krakel".to_string(),
            };
            let _ = tray.set_tooltip(&tooltip);
        }
    }

    pub fn poll_action(&self) -> Option<OsAction> {
        #[cfg(windows)]
        if let Some(tray) = self.tray.as_ref() {
            if let Some(event) = tray.poll_event() {
                match event {
                    TrayEvent::Action(action) => {
                        if let Some(action) = action_from_tray(action) {
                            return Some(action);
                        }
                    }
                    TrayEvent::ToggleWindow => return Some(OsAction::ShowWindow),
                }
            }
        }
        if let Some(hotkeys) = self.hotkeys.as_ref() {
            if let Some(dispatch) = hotkeys.poll() {
                return Some(action_from_hotkey(dispatch));
            }
        }
        None
    }

    pub fn clear_discord(&mut self) {
        let _ = self.discord.clear();
    }

    pub fn discord(&self) -> &DiscordRpc {
        &self.discord
    }

    pub fn smtc_active(&self) -> bool {
        self.smtc.is_some()
    }

    #[cfg(windows)]
    pub fn window_handle(&self) -> Option<u64> {
        self.tray.as_ref().and_then(KrakelTray::window_handle)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_tray_actions_to_os_actions() {
        assert_eq!(
            action_from_tray(TrayAction::TogglePlay),
            Some(OsAction::Command(Command::TogglePlay))
        );
        assert_eq!(
            action_from_tray(TrayAction::Next),
            Some(OsAction::Command(Command::Next))
        );
        assert_eq!(
            action_from_tray(TrayAction::Prev),
            Some(OsAction::Command(Command::Prev))
        );
        assert_eq!(
            action_from_tray(TrayAction::ShowWindow),
            Some(OsAction::ShowWindow)
        );
        assert_eq!(action_from_tray(TrayAction::Quit), Some(OsAction::Quit));
    }

    #[test]
    fn maps_hotkey_dispatch_to_os_actions() {
        assert_eq!(
            action_from_hotkey(HotkeyDispatch::Command(Command::TogglePlay)),
            OsAction::Command(Command::TogglePlay)
        );
        assert_eq!(
            action_from_hotkey(HotkeyDispatch::QuickGrab),
            OsAction::QuickGrab
        );
        assert_eq!(
            action_from_hotkey(HotkeyDispatch::QuickClip),
            OsAction::QuickClip
        );
    }

    #[test]
    fn unconfigured_discord_is_quiet() {
        let rpc = DiscordRpc::new("");
        assert!(!rpc.is_configured());
        assert!(!rpc.is_connected());
    }

    #[cfg(windows)]
    #[test]
    fn shell_starts_without_tray_window_and_publishes() {
        let config = ShellConfig {
            enable_tray: false,
            enable_hotkeys: false,
            enable_toasts: false,
            ..ShellConfig::default()
        };
        let mut shell = OsShell::start(config, |_| {});
        assert!(!shell.smtc_active());
        assert!(shell.window_handle().is_none());
        shell.publish(&PlayerState::default(), 0, 0);
        assert!(shell.poll_action().is_none());
    }
}
