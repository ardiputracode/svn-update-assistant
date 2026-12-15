/**
 * Purpose: System tray integration for the resident mode.
 * Responsibility: Creating the tray icon with a Show/Quit menu, exposing the
 * embedded icon, and mapping tray clicks plus menu events to plain
 * `TrayAction`s. The module has no Iced dependency.
 * Flow: `main.rs` owns a `Tray` for the app lifetime (dropping it removes the
 * icon, decoded from `assets/icon.ico` by `icon.rs`) and runs
 * `spawn_event_forwarder` inside an Iced subscription. The
 * forwarder threads block on tray-icon's global receivers and send actions
 * into a tokio channel.
 */

/// Menu item IDs used to recognize the two tray menu commands.
pub const SHOW_MENU_ID: &str = "svn-update-assistant.show";
pub const QUIT_MENU_ID: &str = "svn-update-assistant.quit";

/// User intent produced by the tray icon or its menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayAction {
    Show,
    Quit,
}

/// The embedded ICO used for the tray icon (decoded by `icon.rs`).
const ICON_BYTES: &[u8] = crate::icon::ICON_BYTES;

/// Owns the live tray icon; dropping it removes the icon from the tray.
#[cfg(windows)]
pub struct Tray {
    /// `None` only in tests, which need an "available" state without a real
    /// notification-area icon.
    _icon: Option<tray_icon::TrayIcon>,
}

/// Non-Windows placeholder so the app state type stays portable.
#[cfg(not(windows))]
pub struct Tray;

impl Tray {
    /// Creates the tray icon with a Show/Quit menu.
    ///
    /// Left click is reserved for Show, so the menu opens on right click.
    #[cfg(windows)]
    pub fn new() -> Result<Self, String> {
        use tray_icon::menu::{Menu, MenuItem, PredefinedMenuItem};
        use tray_icon::TrayIconBuilder;

        let icon = load_icon()?;
        let show_item = MenuItem::with_id(SHOW_MENU_ID, "Show", true, None);
        let quit_item = MenuItem::with_id(QUIT_MENU_ID, "Quit", true, None);
        let separator = PredefinedMenuItem::separator();
        let menu = Menu::new();
        menu.append_items(&[&show_item, &separator, &quit_item])
            .map_err(|err| format!("Cannot build the tray menu: {err}"))?;

        let icon = TrayIconBuilder::new()
            .with_icon(icon)
            .with_tooltip("SVN Update Assistant")
            .with_menu(Box::new(menu))
            .with_menu_on_left_click(false)
            .build()
            .map_err(|err| format!("Cannot create the tray icon: {err}"))?;
        Ok(Self { _icon: Some(icon) })
    }

    /// Creates an available tray state without a real icon; for app
    /// transition tests only.
    #[cfg(all(test, windows))]
    pub fn test_stub() -> Self {
        Self { _icon: None }
    }

    /// Reports that the tray is unavailable on this platform.
    #[cfg(not(windows))]
    pub fn new() -> Result<Self, String> {
        Err("The system tray is only available on Windows.".to_string())
    }
}

/// Builds the tray icon from the embedded ICO bytes.
#[cfg(windows)]
fn load_icon() -> Result<tray_icon::Icon, String> {
    let (rgba, width, height) = crate::icon::decode_ico_rgba(ICON_BYTES)?;
    tray_icon::Icon::from_rgba(rgba, width, height)
        .map_err(|err| format!("Invalid tray icon: {err}"))
}

/// Maps a tray mouse event to a user intent.
///
/// Left click (on release) and left double click reopen the window. Right
/// clicks are left to the native context menu.
#[cfg(windows)]
pub fn action_from_tray_event(event: &tray_icon::TrayIconEvent) -> Option<TrayAction> {
    use tray_icon::{MouseButton, MouseButtonState, TrayIconEvent};

    match event {
        TrayIconEvent::Click {
            button: MouseButton::Left,
            button_state: MouseButtonState::Up,
            ..
        }
        | TrayIconEvent::DoubleClick {
            button: MouseButton::Left,
            ..
        } => Some(TrayAction::Show),
        _ => None,
    }
}

/// Maps a menu event ID to a user intent.
#[cfg(windows)]
pub fn action_from_menu_id(id: &tray_icon::menu::MenuId) -> Option<TrayAction> {
    match id.0.as_str() {
        SHOW_MENU_ID => Some(TrayAction::Show),
        QUIT_MENU_ID => Some(TrayAction::Quit),
        _ => None,
    }
}

/// Starts the tray/menu event bridge and returns the action receiver.
///
/// tray-icon delivers events through global blocking crossbeam channels, so
/// two background threads forward them into one tokio channel. Iced polls the
/// returned receiver from its subscription stream.
#[cfg(windows)]
pub fn spawn_event_forwarder() -> tokio::sync::mpsc::UnboundedReceiver<TrayAction> {
    use tray_icon::menu::MenuEvent;
    use tray_icon::TrayIconEvent;

    let (sender, receiver) = tokio::sync::mpsc::unbounded_channel();
    let tray_sender = sender.clone();
    let tray_events = TrayIconEvent::receiver().clone();
    std::thread::spawn(move || {
        while let Ok(event) = tray_events.recv() {
            if let Some(action) = action_from_tray_event(&event) {
                if tray_sender.send(action).is_err() {
                    break;
                }
            }
        }
    });

    let menu_events = MenuEvent::receiver().clone();
    std::thread::spawn(move || {
        while let Ok(event) = menu_events.recv() {
            if let Some(action) = action_from_menu_id(event.id()) {
                if sender.send(action).is_err() {
                    break;
                }
            }
        }
    });

    receiver
}

/// Non-Windows stub: no tray exists, so the event stream is empty.
#[cfg(not(windows))]
pub fn spawn_event_forwarder() -> tokio::sync::mpsc::UnboundedReceiver<TrayAction> {
    tokio::sync::mpsc::unbounded_channel().1
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(windows)]
    #[test]
    fn menu_ids_map_to_show_and_quit() {
        use tray_icon::menu::MenuId;

        assert_eq!(
            action_from_menu_id(&MenuId::new(SHOW_MENU_ID)),
            Some(TrayAction::Show)
        );
        assert_eq!(
            action_from_menu_id(&MenuId::new(QUIT_MENU_ID)),
            Some(TrayAction::Quit)
        );
        assert_eq!(action_from_menu_id(&MenuId::new("unknown")), None);
    }

    #[cfg(windows)]
    #[test]
    fn left_click_and_double_click_show_while_right_click_is_ignored() {
        use tray_icon::{MouseButton, MouseButtonState, Rect, TrayIconEvent, TrayIconId};

        let id = TrayIconId::new("test");
        let position = tray_icon::dpi::PhysicalPosition::new(10.0, 10.0);
        let click = |button, button_state| TrayIconEvent::Click {
            id: id.clone(),
            position,
            rect: Rect::default(),
            button,
            button_state,
        };

        assert_eq!(
            action_from_tray_event(&click(MouseButton::Left, MouseButtonState::Up)),
            Some(TrayAction::Show)
        );
        assert_eq!(
            action_from_tray_event(&click(MouseButton::Left, MouseButtonState::Down)),
            None
        );
        assert_eq!(
            action_from_tray_event(&click(MouseButton::Right, MouseButtonState::Up)),
            None
        );
        assert_eq!(
            action_from_tray_event(&TrayIconEvent::DoubleClick {
                id,
                position,
                rect: Rect::default(),
                button: MouseButton::Left,
            }),
            Some(TrayAction::Show)
        );
    }
}
