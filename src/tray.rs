/**
 * Purpose: System tray integration for the resident mode.
 * Responsibility: Creating the tray icon with a Show/Quit menu, exposing the
 * embedded icon, and mapping tray clicks plus menu events to plain
 * `TrayAction`s. The module has no Iced dependency.
 * Flow: `main.rs` owns a `Tray` for the app lifetime (dropping it removes the
 * icon) and runs `spawn_event_forwarder` inside an Iced subscription. The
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

/// The embedded ICO used for the tray icon.
const ICON_BYTES: &[u8] = include_bytes!("../assets/icon.ico");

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
    let (rgba, width, height) = decode_ico_rgba(ICON_BYTES)?;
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

/// Decodes a 32-bpp uncompressed ICO frame into RGBA pixels.
///
/// Only the format of the embedded asset is supported: one frame,
/// `BITMAPINFOHEADER`, no compression or palette. Keeping the decoder here
/// avoids writing the icon to disk and avoids another image dependency.
fn decode_ico_rgba(bytes: &[u8]) -> Result<(Vec<u8>, u32, u32), String> {
    if bytes.len() < 22 || bytes[0] != 0 || bytes[1] != 0 || bytes[2] != 1 || bytes[3] != 0 {
        return Err("Icon bytes are not a valid ICO image.".to_string());
    }
    let count = u16::from_le_bytes([bytes[4], bytes[5]]);
    if count == 0 {
        return Err("Icon file contains no images.".to_string());
    }

    let entry = &bytes[6..22];
    let width = if entry[0] == 0 {
        256
    } else {
        u32::from(entry[0])
    };
    let height = if entry[1] == 0 {
        256
    } else {
        u32::from(entry[1])
    };
    let bpp = u16::from_le_bytes([entry[6], entry[7]]);
    let image_size = u32::from_le_bytes([entry[8], entry[9], entry[10], entry[11]]) as usize;
    let offset = u32::from_le_bytes([entry[12], entry[13], entry[14], entry[15]]) as usize;
    let end = offset
        .checked_add(image_size)
        .ok_or_else(|| "Icon image offset overflows.".to_string())?;
    if bpp != 32 || image_size < 40 || end > bytes.len() {
        return Err("Unsupported icon image; expected 32-bpp ICO data.".to_string());
    }

    let dib = &bytes[offset..end];
    let header_size = u32::from_le_bytes([dib[0], dib[1], dib[2], dib[3]]) as usize;
    let dib_width = i32::from_le_bytes([dib[4], dib[5], dib[6], dib[7]]);
    let dib_height = i32::from_le_bytes([dib[8], dib[9], dib[10], dib[11]]);
    let planes = u16::from_le_bytes([dib[12], dib[13]]);
    let dib_bpp = u16::from_le_bytes([dib[14], dib[15]]);
    let compression = u32::from_le_bytes([dib[16], dib[17], dib[18], dib[19]]);
    if header_size < 40
        || header_size > image_size
        || planes != 1
        || dib_bpp != 32
        || compression != 0
        || dib_width != width as i32
        || dib_height != (height * 2) as i32
    {
        return Err("Unsupported icon header; expected one uncompressed frame.".to_string());
    }

    let pixel_size = (width as usize)
        .checked_mul(height as usize)
        .and_then(|pixels| pixels.checked_mul(4))
        .ok_or_else(|| "Icon dimensions are too large.".to_string())?;
    let pixel_offset = offset + header_size;
    let pixel_end = pixel_offset
        .checked_add(pixel_size)
        .ok_or_else(|| "Icon pixel offset overflows.".to_string())?;
    if pixel_end > bytes.len() {
        return Err("Icon pixel data is truncated.".to_string());
    }

    let mut rgba = vec![0u8; pixel_size];
    let row_bytes = width as usize * 4;
    for y in 0..height as usize {
        // ICO stores BGRA rows bottom-up; convert to top-down RGBA.
        let src_row = pixel_offset + (height as usize - 1 - y) * row_bytes;
        let dst_row = y * row_bytes;
        for x in 0..width as usize {
            let src = src_row + x * 4;
            let dst = dst_row + x * 4;
            rgba[dst] = bytes[src + 2];
            rgba[dst + 1] = bytes[src + 1];
            rgba[dst + 2] = bytes[src];
            rgba[dst + 3] = bytes[src + 3];
        }
    }
    Ok((rgba, width, height))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_icon_decodes_to_a_32px_rgba_frame() {
        let (rgba, width, height) = decode_ico_rgba(ICON_BYTES).unwrap();
        assert_eq!((width, height), (32, 32));
        assert_eq!(rgba.len(), 32 * 32 * 4);
        assert!(
            rgba.chunks_exact(4).any(|pixel| pixel[3] == 255),
            "icon must contain opaque pixels"
        );
        assert!(
            rgba.chunks_exact(4).any(|pixel| pixel[3] == 0),
            "rounded corners must stay transparent"
        );
    }

    #[test]
    fn decode_rejects_non_ico_and_truncated_data() {
        assert!(decode_ico_rgba(b"not an icon").is_err());
        assert!(decode_ico_rgba(&ICON_BYTES[..40]).is_err());
    }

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
