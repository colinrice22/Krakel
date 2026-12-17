//! Global hotkey parsing, dispatch, and registration via `global-hotkey`.

use std::str::FromStr;

use global_hotkey::hotkey::{Code, HotKey, Modifiers};
use global_hotkey::{GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState};
use krakel_model::Command;

pub const DEFAULT_PLAY_PAUSE: &str = "MediaPlayPause";
pub const DEFAULT_NEXT: &str = "MediaTrackNext";
pub const DEFAULT_PREV: &str = "MediaTrackPrevious";
pub const DEFAULT_QUICK_GRAB: &str = "Ctrl+Alt+S";
pub const DEFAULT_QUICK_CLIP: &str = "Ctrl+Alt+B";

#[derive(Debug, thiserror::Error)]
pub enum HotkeyError {
    #[error("invalid shortcut '{shortcut}'")]
    InvalidShortcut { shortcut: String },
    #[error("global hotkey manager unavailable: {0}")]
    Manager(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum HotkeyAction {
    TogglePlay,
    Next,
    Prev,
    QuickGrab,
    QuickClip,
}

impl HotkeyAction {
    pub const ALL: [Self; 5] = [
        Self::TogglePlay,
        Self::Next,
        Self::Prev,
        Self::QuickGrab,
        Self::QuickClip,
    ];

    pub fn default_shortcut(self) -> &'static str {
        match self {
            Self::TogglePlay => DEFAULT_PLAY_PAUSE,
            Self::Next => DEFAULT_NEXT,
            Self::Prev => DEFAULT_PREV,
            Self::QuickGrab => DEFAULT_QUICK_GRAB,
            Self::QuickClip => DEFAULT_QUICK_CLIP,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::TogglePlay => "Play / Pause",
            Self::Next => "Next Track",
            Self::Prev => "Previous Track",
            Self::QuickGrab => "Quick-Grab",
            Self::QuickClip => "Quick Clip",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum HotkeyDispatch {
    Command(Command),
    QuickGrab,
    QuickClip,
}

pub fn dispatch_for(action: HotkeyAction) -> HotkeyDispatch {
    match action {
        HotkeyAction::TogglePlay => HotkeyDispatch::Command(Command::TogglePlay),
        HotkeyAction::Next => HotkeyDispatch::Command(Command::Next),
        HotkeyAction::Prev => HotkeyDispatch::Command(Command::Prev),
        HotkeyAction::QuickGrab => HotkeyDispatch::QuickGrab,
        HotkeyAction::QuickClip => HotkeyDispatch::QuickClip,
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HotkeyConfig {
    pub toggle_play: String,
    pub next: String,
    pub prev: String,
    pub quick_grab: String,
    pub quick_clip: String,
}

impl Default for HotkeyConfig {
    fn default() -> Self {
        Self {
            toggle_play: DEFAULT_PLAY_PAUSE.to_string(),
            next: DEFAULT_NEXT.to_string(),
            prev: DEFAULT_PREV.to_string(),
            quick_grab: DEFAULT_QUICK_GRAB.to_string(),
            quick_clip: DEFAULT_QUICK_CLIP.to_string(),
        }
    }
}

impl HotkeyConfig {
    pub fn shortcut(&self, action: HotkeyAction) -> &str {
        match action {
            HotkeyAction::TogglePlay => &self.toggle_play,
            HotkeyAction::Next => &self.next,
            HotkeyAction::Prev => &self.prev,
            HotkeyAction::QuickGrab => &self.quick_grab,
            HotkeyAction::QuickClip => &self.quick_clip,
        }
    }

    pub fn set_shortcut(&mut self, action: HotkeyAction, shortcut: impl Into<String>) {
        let value = shortcut.into();
        match action {
            HotkeyAction::TogglePlay => self.toggle_play = value,
            HotkeyAction::Next => self.next = value,
            HotkeyAction::Prev => self.prev = value,
            HotkeyAction::QuickGrab => self.quick_grab = value,
            HotkeyAction::QuickClip => self.quick_clip = value,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HotkeyBinding {
    pub action: HotkeyAction,
    pub hotkey: HotKey,
}

pub fn parse_shortcut(shortcut: &str) -> Result<HotKey, HotkeyError> {
    let trimmed = shortcut.trim();
    if trimmed.is_empty() {
        return Err(HotkeyError::InvalidShortcut {
            shortcut: shortcut.to_string(),
        });
    }
    HotKey::from_str(trimmed).map_err(|_| HotkeyError::InvalidShortcut {
        shortcut: shortcut.to_string(),
    })
}

pub fn parse_bindings(config: &HotkeyConfig) -> Result<Vec<HotkeyBinding>, HotkeyError> {
    HotkeyAction::ALL
        .into_iter()
        .map(|action| {
            let hotkey = parse_shortcut(config.shortcut(action))?;
            Ok(HotkeyBinding { action, hotkey })
        })
        .collect()
}

/// Bound shortcuts that parse successfully; invalid entries are skipped.
pub fn best_effort_bindings(config: &HotkeyConfig) -> Vec<HotkeyBinding> {
    HotkeyAction::ALL
        .into_iter()
        .filter_map(|action| {
            parse_shortcut(config.shortcut(action))
                .ok()
                .map(|hotkey| HotkeyBinding { action, hotkey })
        })
        .collect()
}

pub fn dispatch_event(
    event: &GlobalHotKeyEvent,
    bindings: &[HotkeyBinding],
) -> Option<HotkeyDispatch> {
    if event.state() != HotKeyState::Pressed {
        return None;
    }
    let binding = bindings
        .iter()
        .find(|binding| binding.hotkey.id() == event.id())?;
    Some(dispatch_for(binding.action))
}

/// Live global-hotkey registration. Creation failures degrade gracefully.
pub struct HotkeyManager {
    _manager: GlobalHotKeyManager,
    bindings: Vec<HotkeyBinding>,
}

impl HotkeyManager {
    pub fn try_start(config: &HotkeyConfig) -> Option<Self> {
        let manager = GlobalHotKeyManager::new().ok()?;
        let mut bindings = Vec::new();
        for binding in best_effort_bindings(config) {
            if manager.register(binding.hotkey).is_ok() {
                bindings.push(binding);
            }
        }
        Some(Self {
            _manager: manager,
            bindings,
        })
    }

    pub fn bindings(&self) -> &[HotkeyBinding] {
        &self.bindings
    }

    pub fn poll(&self) -> Option<HotkeyDispatch> {
        while let Ok(event) = GlobalHotKeyEvent::receiver().try_recv() {
            if let Some(dispatch) = dispatch_event(&event, &self.bindings) {
                return Some(dispatch);
            }
        }
        None
    }
}

pub fn modifiers_for(shortcut: &str) -> Result<Modifiers, HotkeyError> {
    parse_shortcut(shortcut).map(|hotkey| hotkey.mods)
}

pub fn key_code_for(shortcut: &str) -> Result<Code, HotkeyError> {
    parse_shortcut(shortcut).map(|hotkey| hotkey.key)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn binding_id(bindings: &[HotkeyBinding], action: HotkeyAction) -> u32 {
        bindings
            .iter()
            .find(|binding| binding.action == action)
            .map(|binding| binding.hotkey.id())
            .unwrap()
    }

    #[test]
    fn defaults_include_media_transport_and_quick_actions() {
        let config = HotkeyConfig::default();
        assert_eq!(config.shortcut(HotkeyAction::TogglePlay), "MediaPlayPause");
        assert_eq!(config.shortcut(HotkeyAction::Next), "MediaTrackNext");
        assert_eq!(config.shortcut(HotkeyAction::Prev), "MediaTrackPrevious");
        assert_eq!(config.shortcut(HotkeyAction::QuickGrab), "Ctrl+Alt+S");
        assert_eq!(config.shortcut(HotkeyAction::QuickClip), "Ctrl+Alt+B");
    }

    #[test]
    fn parses_quick_grab_and_quick_clip_shortcuts() {
        let grab = parse_shortcut("Ctrl+Alt+S").unwrap();
        assert!(grab.mods.contains(Modifiers::CONTROL));
        assert!(grab.mods.contains(Modifiers::ALT));
        assert_eq!(grab.key, Code::KeyS);

        let clip = parse_shortcut("Control+Alt+B").unwrap();
        assert!(clip.mods.contains(Modifiers::CONTROL));
        assert!(clip.mods.contains(Modifiers::ALT));
        assert_eq!(clip.key, Code::KeyB);
    }

    #[test]
    fn rejects_empty_or_unknown_shortcuts() {
        assert!(matches!(
            parse_shortcut("  "),
            Err(HotkeyError::InvalidShortcut { .. })
        ));
        assert!(matches!(
            parse_shortcut("Ctrl+Alt+NotAKey"),
            Err(HotkeyError::InvalidShortcut { .. })
        ));
    }

    #[test]
    fn best_effort_skips_invalid_entries() {
        let mut config = HotkeyConfig::default();
        config.set_shortcut(HotkeyAction::QuickClip, "Ctrl+Alt+Nope");
        let bindings = best_effort_bindings(&config);
        assert_eq!(bindings.len(), 4);
        assert!(!bindings
            .iter()
            .any(|binding| binding.action == HotkeyAction::QuickClip));
        assert!(parse_bindings(&config).is_err());
    }

    #[test]
    fn dispatches_pressed_bindings_and_ignores_releases() {
        let bindings = parse_bindings(&HotkeyConfig::default()).unwrap();
        let pressed = |action| GlobalHotKeyEvent {
            id: binding_id(&bindings, action),
            state: HotKeyState::Pressed,
        };
        assert_eq!(
            dispatch_event(&pressed(HotkeyAction::TogglePlay), &bindings),
            Some(HotkeyDispatch::Command(Command::TogglePlay))
        );
        assert_eq!(
            dispatch_event(&pressed(HotkeyAction::Next), &bindings),
            Some(HotkeyDispatch::Command(Command::Next))
        );
        assert_eq!(
            dispatch_event(&pressed(HotkeyAction::QuickGrab), &bindings),
            Some(HotkeyDispatch::QuickGrab)
        );
        assert_eq!(
            dispatch_event(&pressed(HotkeyAction::QuickClip), &bindings),
            Some(HotkeyDispatch::QuickClip)
        );
        let released = GlobalHotKeyEvent {
            id: binding_id(&bindings, HotkeyAction::Next),
            state: HotKeyState::Released,
        };
        assert_eq!(dispatch_event(&released, &bindings), None);
        let unknown = GlobalHotKeyEvent {
            id: u32::MAX,
            state: HotKeyState::Pressed,
        };
        assert_eq!(dispatch_event(&unknown, &bindings), None);
    }

    #[test]
    fn helper_accessors_return_modifiers_and_codes() {
        assert_eq!(key_code_for("Ctrl+Alt+S").unwrap(), Code::KeyS);
        assert!(modifiers_for("Ctrl+Alt+B")
            .unwrap()
            .contains(Modifiers::CONTROL));
        assert!(key_code_for("").is_err());
    }

    #[test]
    #[ignore = "registers real global hotkeys with the Windows message loop"]
    fn live_hotkey_registration() {
        let _ = HotkeyManager::try_start(&HotkeyConfig::default());
    }
}
