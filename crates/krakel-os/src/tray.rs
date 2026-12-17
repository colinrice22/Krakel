//! System tray icon, menu, and event mapping (`tray-icon`).

pub const MENU_TOGGLE_PLAY: &str = "krakel.togglePlay";
pub const MENU_NEXT: &str = "krakel.next";
pub const MENU_PREV: &str = "krakel.prev";
pub const MENU_SHOW: &str = "krakel.show";
pub const MENU_QUIT: &str = "krakel.quit";
pub const TRAY_ICON_SIZE: u32 = 16;

#[derive(Debug, thiserror::Error)]
pub enum TrayError {
    #[error("tray backend unavailable: {0}")]
    Backend(String),
    #[error("tray icons are only supported on Windows")]
    Unsupported,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TrayAction {
    TogglePlay,
    Next,
    Prev,
    ShowWindow,
    Quit,
}

impl TrayAction {
    pub const ALL: [Self; 5] = [
        Self::TogglePlay,
        Self::Next,
        Self::Prev,
        Self::ShowWindow,
        Self::Quit,
    ];

    pub fn menu_id(self) -> &'static str {
        match self {
            Self::TogglePlay => MENU_TOGGLE_PLAY,
            Self::Next => MENU_NEXT,
            Self::Prev => MENU_PREV,
            Self::ShowWindow => MENU_SHOW,
            Self::Quit => MENU_QUIT,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::TogglePlay => "Play / Pause",
            Self::Next => "Next Track",
            Self::Prev => "Previous Track",
            Self::ShowWindow => "Show Krakel",
            Self::Quit => "Quit Krakel",
        }
    }

    pub fn from_menu_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|action| action.menu_id() == id)
    }
}

/// 16x16 olive-polycarbonate jagged tray pixel icon.
pub fn tray_icon_rgba() -> Vec<u8> {
    let size = TRAY_ICON_SIZE as i32;
    let mut pixels = Vec::with_capacity((TRAY_ICON_SIZE * TRAY_ICON_SIZE * 4) as usize);
    for y in 0..size {
        for x in 0..size {
            let border = x == 0 || y == 0 || x == size - 1 || y == size - 1;
            let notch = (x - y).abs() <= 1 && (x + y) % 4 == 0;
            let (r, g, b) = if border {
                (50, 56, 38)
            } else if notch {
                (176, 184, 116)
            } else if (x + y) % 3 == 0 {
                (122, 130, 80)
            } else {
                (94, 102, 62)
            };
            pixels.extend_from_slice(&[r, g, b, 255]);
        }
    }
    pixels
}

#[cfg(windows)]
mod platform {
    use super::{tray_icon_rgba, TrayAction, TrayError, TRAY_ICON_SIZE};
    use tray_icon::menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem};
    use tray_icon::{
        Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent,
    };

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum TrayEvent {
        Action(TrayAction),
        ToggleWindow,
    }

    pub struct KrakelTray {
        icon: TrayIcon,
        _menu: Menu,
        _items: Vec<MenuItem>,
        _separator: PredefinedMenuItem,
    }

    fn backend(error: impl std::fmt::Display) -> TrayError {
        TrayError::Backend(error.to_string())
    }

    impl KrakelTray {
        pub fn new() -> Result<Self, TrayError> {
            let menu = Menu::new();
            let mut items = Vec::new();
            for action in [
                TrayAction::TogglePlay,
                TrayAction::Next,
                TrayAction::Prev,
                TrayAction::ShowWindow,
            ] {
                let item = MenuItem::with_id(action.menu_id(), action.label(), true, None);
                menu.append(&item).map_err(backend)?;
                items.push(item);
            }
            let separator = PredefinedMenuItem::separator();
            menu.append(&separator).map_err(backend)?;
            let quit = MenuItem::with_id(
                TrayAction::Quit.menu_id(),
                TrayAction::Quit.label(),
                true,
                None,
            );
            menu.append(&quit).map_err(backend)?;
            items.push(quit);

            let icon = Icon::from_rgba(tray_icon_rgba(), TRAY_ICON_SIZE, TRAY_ICON_SIZE)
                .map_err(backend)?;
            let icon = TrayIconBuilder::new()
                .with_menu(Box::new(menu.clone()))
                .with_tooltip("Krakel")
                .with_icon(icon)
                .with_menu_on_left_click(false)
                .build()
                .map_err(backend)?;
            Ok(Self {
                icon,
                _menu: menu,
                _items: items,
                _separator: separator,
            })
        }

        /// Hidden message-window handle, suitable for attaching SMTC.
        pub fn window_handle(&self) -> Option<u64> {
            let hwnd = self.icon.window_handle();
            let raw = hwnd as usize;
            (raw != 0).then_some(raw as u64)
        }

        pub fn set_tooltip(&self, tooltip: &str) -> Result<(), TrayError> {
            self.icon.set_tooltip(Some(tooltip)).map_err(backend)
        }

        pub fn poll_event(&self) -> Option<TrayEvent> {
            while let Ok(event) = MenuEvent::receiver().try_recv() {
                if let Some(action) = TrayAction::from_menu_id(event.id.0.as_str()) {
                    return Some(TrayEvent::Action(action));
                }
            }
            while let Ok(event) = TrayIconEvent::receiver().try_recv() {
                if let TrayIconEvent::Click {
                    button: MouseButton::Left,
                    button_state: MouseButtonState::Up,
                    ..
                } = event
                {
                    return Some(TrayEvent::ToggleWindow);
                }
            }
            None
        }
    }
}

#[cfg(windows)]
pub use platform::{KrakelTray, TrayEvent};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn menu_ids_roundtrip_to_actions() {
        for action in TrayAction::ALL {
            assert_eq!(TrayAction::from_menu_id(action.menu_id()), Some(action));
            assert!(!action.label().is_empty());
        }
        assert_eq!(TrayAction::from_menu_id("krakel.unknown"), None);
    }

    #[test]
    fn tray_icon_pixels_are_sixteen_rgba() {
        let rgba = tray_icon_rgba();
        assert_eq!(rgba.len(), (TRAY_ICON_SIZE * TRAY_ICON_SIZE * 4) as usize);
        assert!(rgba.as_chunks::<4>().0.iter().all(|pixel| pixel[3] == 255));
    }

    #[test]
    #[ignore = "creates a real Windows tray icon and requires a message loop"]
    fn live_tray_creation() {
        #[cfg(windows)]
        {
            let _ = KrakelTray::new();
        }
    }
}
