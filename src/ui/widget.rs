/**
 * Purpose: Basic GUI widgets built on tiny-skia.
 * Responsibility: Defining the `Widget` trait, concrete widgets (text,
 * button, checkbox, text input, pick list), and the input event model.
 * Widgets are rebuilt by the app every frame; an interactive widget
 * carries a stable `WidgetKey` and its transient visual state (hovered,
 * pressed, focused, dropdown open) is injected by the app from its own
 * persistent interaction state, so state survives rebuilds.
 * Flow: `ui::layout` containers hold `WidgetNode`s. Each frame, layout
 * computes position/size for every node, paint renders them, and input
 * events are dispatched to the node under the cursor, which may return a
 * `WidgetEvent` carrying the widget's key for the app to handle.
 */
use crate::ui::drawing::{color, draw_polyline, fill_rect, fill_rounded_rect, stroke_rect, Fonts};
use std::path::PathBuf;
use tiny_skia::{Color, Pixmap};

/// Size in pixels (logical).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Size {
    pub width: f32,
    pub height: f32,
}

impl Size {
    pub fn new(width: f32, height: f32) -> Self {
        Size { width, height }
    }
}

/// Position in pixels (logical).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Point {
    pub x: f32,
    pub y: f32,
}

impl Point {
    pub fn new(x: f32, y: f32) -> Self {
        Point { x, y }
    }
}

/// A rectangular region.
#[derive(Debug, Clone, Copy)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

impl Rect {
    pub fn new(x: f32, y: f32, width: f32, height: f32) -> Self {
        Rect { x, y, width, height }
    }

    pub fn contains(&self, point: Point) -> bool {
        point.x >= self.x
            && point.x < self.x + self.width
            && point.y >= self.y
            && point.y < self.y + self.height
    }
}

/// Stable identity of an interactive widget. Every clickable/editable
/// widget built by the app carries one of these keys; widget events carry
/// the key back so the app can map them to actions without relying on
/// tree position.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum WidgetKey {
    None,
    Stop,
    ProjectsTab,
    SettingsTab,
    AddParentFolder,
    AddStandaloneFolder,
    Rescan,
    UpdateAll,
    UpdateSelected,
    RemoveParentFolder(PathBuf),
    RemoveStandaloneFolder(PathBuf),
    ProjectEnabled(PathBuf),
    ProjectUpdate(PathBuf),
    SearchInput,
    StatusFilter,
    CopyLog,
    ExportLog,
    ClearLog,
    StickToBottom,
    BrowseTortoisePath,
    TortoisePathInput,
    NotificationMode,
    WebhookEnabled,
    WebhookPlatform,
    WebhookUrlInput,
    TestWebhook,
    WebhookProjectEvents,
    WebhookRunEvents,
    AutoStart,
    StartMinimized,
    MinimizeToTray,
    AutoUpdateOnStartup,
    RetentionInput,
    AutoCheckUpdates,
    CheckUpdatesNow,
    InstallUpdate,
    ParentsScroll,
    ProjectsScroll,
    LogScroll,
    SettingsScroll,
}

/// Input events that flow from the window into the widget tree.
#[derive(Debug, Clone)]
pub enum Event {
    MouseMoved(Point),
    MousePressed(Point),
    MouseReleased(Point),
    /// Positive values scroll the content up (wheel rolled forward).
    MouseWheel(f32),
    Char(char),
    KeyDown(Key),
}

/// Keyboard keys the widgets handle.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Key {
    Left,
    Right,
    Home,
    End,
    Backspace,
    Delete,
    Enter,
    Escape,
    Tab,
}

/// Events a widget can produce back to the app. Interactive widgets
/// identify themselves with their `WidgetKey`; `TextInputChanged` also
/// carries the new caret position (char index) so the app can persist it.
#[derive(Debug, Clone, PartialEq)]
pub enum WidgetEvent {
    None,
    ButtonPressed(WidgetKey),
    CheckboxToggled(WidgetKey, bool),
    TextInputChanged(WidgetKey, String, usize),
    TextInputSubmitted(WidgetKey),
    TextInputFocused(WidgetKey, usize),
    WidgetPressed(WidgetKey),
    HoverChanged(WidgetKey, Option<usize>),
    PickListChanged(WidgetKey, usize),
    PickListToggled(WidgetKey, bool),
    PickListClosed(WidgetKey),
    Scrolled(WidgetKey, f32),
}

/// Everything a widget needs to paint.
pub struct PaintContext<'a> {
    pub pixmap: &'a mut Pixmap,
    pub fonts: &'a Fonts,
    /// DPI scale factor (physical pixels per logical pixel).
    pub scale: f32,
}

/// Returns the baseline y for single-line text vertically centered in
/// `size` at `position`. `draw_text` takes a baseline, not a top edge.
pub fn baseline_y(position: Point, size: Size, font_size: f32) -> f32 {
    position.y + size.height / 2.0 + font_size * 0.35
}

/// The `Widget` trait: size, paint, event.
pub trait Widget {
    /// Preferred size given the fonts. `max_width`/`max_height` are
    /// constraints from the parent container (0 = unconstrained).
    fn size(&self, fonts: &Fonts, max_width: f32, max_height: f32) -> Size;

    /// Paints the widget at `position` occupying `size` (which the parent
    /// already assigned during layout).
    fn paint(&self, ctx: PaintContext, position: Point, size: Size);

    /// Handles an input event. `position`/`size` are the widget's current
    /// layout box. Returns a `WidgetEvent` if the widget produced one.
    fn event(&mut self, event: &Event, position: Point, size: Size) -> WidgetEvent;

    /// Stable identity of this widget, or `WidgetKey::None` when the
    /// widget is not interactive.
    fn widget_key(&self) -> WidgetKey {
        WidgetKey::None
    }

    /// Whether a `Row` layout may shrink this widget below its preferred
    /// width when space is tight (labels/values are truncated on paint).
    fn flexible(&self) -> bool {
        false
    }

    /// Whether this widget absorbs surplus row width (fill-width text
    /// and inputs). Distinct from `flexible`: a fixed-width label may
    /// shrink when truncated but must never grow.
    fn grow(&self) -> bool {
        false
    }

    /// Area used for hit-testing. Defaults to the layout box; an opened
    /// pick list extends it over its option list.
    fn hit_size(&self, size: Size) -> Size {
        size
    }

    /// Extra painting done after the whole tree (dropdown options), so
    /// overlays are not covered by following siblings. Default: none.
    fn paint_overlay(&self, _ctx: PaintContext, _position: Point, _size: Size) {}
}

/// ------------------------------------------------------------------------
/// Text widget: renders a string at a given font size and color.
/// ------------------------------------------------------------------------

pub struct Text {
    pub content: String,
    pub font_size: f32,
    pub color: Color,
    /// When true, the widget takes the full width offered by the parent
    /// and is eligible for shrinking in a `Row`.
    pub fill_width: bool,
    /// Explicit width override; when set, the widget always reports it
    /// and truncates longer content on paint.
    pub explicit_width: Option<f32>,
}

impl Text {
    pub fn new(content: impl Into<String>) -> Self {
        Text {
            content: content.into(),
            font_size: 14.0,
            color: color::text(),
            fill_width: false,
            explicit_width: None,
        }
    }

    pub fn size(mut self, font_size: f32) -> Self {
        self.font_size = font_size;
        self
    }

    pub fn color(mut self, color: Color) -> Self {
        self.color = color;
        self
    }

    pub fn fill_width(mut self) -> Self {
        self.fill_width = true;
        self
    }

    pub fn width(mut self, width: f32) -> Self {
        self.explicit_width = Some(width);
        self
    }
}

impl Widget for Text {
    fn size(&self, fonts: &Fonts, max_width: f32, _max_height: f32) -> Size {
        let w = if let Some(w) = self.explicit_width {
            w
        } else if self.fill_width && max_width > 0.0 {
            max_width
        } else {
            fonts.text_width(&self.content, self.font_size)
        };
        Size::new(w, fonts.line_height(self.font_size))
    }

    fn paint(&self, ctx: PaintContext, position: Point, size: Size) {
        let displayed = if size.width > 0.0 {
            ctx.fonts
                .truncate_to_width(&self.content, self.font_size, size.width)
        } else {
            self.content.clone()
        };
        ctx.fonts.draw_text(
            ctx.pixmap,
            &displayed,
            position.x,
            baseline_y(position, size, self.font_size),
            self.font_size,
            self.color,
        );
    }

    fn event(&mut self, _event: &Event, _position: Point, _size: Size) -> WidgetEvent {
        WidgetEvent::None
    }

    fn flexible(&self) -> bool {
        self.fill_width || self.explicit_width.is_some()
    }

    fn grow(&self) -> bool {
        self.fill_width
    }
}

/// ------------------------------------------------------------------------
/// Button widget: clickable, changes color on hover/press.
/// ------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ButtonKind {
    Primary,
    Secondary,
    Danger,
}

pub struct Button {
    pub id: WidgetKey,
    pub label: String,
    pub font_size: f32,
    pub enabled: bool,
    pub hovered: bool,
    pub pressed: bool,
    pub kind: ButtonKind,
}

impl Button {
    pub fn new(label: impl Into<String>) -> Self {
        Button {
            id: WidgetKey::None,
            label: label.into(),
            font_size: 14.0,
            enabled: true,
            hovered: false,
            pressed: false,
            kind: ButtonKind::Primary,
        }
    }

    pub fn id(mut self, id: WidgetKey) -> Self {
        self.id = id;
        self
    }

    pub fn kind(mut self, kind: ButtonKind) -> Self {
        self.kind = kind;
        self
    }

    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    pub fn hovered(mut self, hovered: bool) -> Self {
        self.hovered = hovered;
        self
    }

    pub fn pressed(mut self, pressed: bool) -> Self {
        self.pressed = pressed;
        self
    }
}

impl Widget for Button {
    fn size(&self, fonts: &Fonts, _max_width: f32, _max_height: f32) -> Size {
        let text_w = fonts.text_width(&self.label, self.font_size);
        Size::new(text_w + 24.0, fonts.line_height(self.font_size) + 12.0)
    }

    fn paint(&self, ctx: PaintContext, position: Point, size: Size) {
        let (bg, fg) = if !self.enabled {
            (color::surface(), color::text_muted())
        } else {
            match self.kind {
                ButtonKind::Primary => {
                    let bg = if self.pressed {
                        color::primary_press()
                    } else if self.hovered {
                        color::primary_hover()
                    } else {
                        color::primary()
                    };
                    (bg, Color::from_rgba8(255, 255, 255, 255))
                }
                ButtonKind::Danger => {
                    let bg = if self.pressed {
                        color::danger_press()
                    } else if self.hovered {
                        color::danger_hover()
                    } else {
                        color::danger()
                    };
                    (bg, Color::from_rgba8(255, 255, 255, 255))
                }
                ButtonKind::Secondary => {
                    let bg = if self.pressed {
                        color::surface()
                    } else if self.hovered {
                        color::surface_hover()
                    } else {
                        color::surface_raised()
                    };
                    (bg, color::text())
                }
            }
        };
        fill_rounded_rect(
            ctx.pixmap,
            position.x,
            position.y,
            size.width,
            size.height,
            6.0,
            bg,
            ctx.scale,
        );
        if self.kind == ButtonKind::Secondary && self.enabled {
            stroke_rect(
                ctx.pixmap,
                position.x,
                position.y,
                size.width,
                size.height,
                6.0,
                color::border(),
                1.0,
                ctx.scale,
            );
        }
        let label = ctx
            .fonts
            .truncate_to_width(&self.label, self.font_size, (size.width - 16.0).max(0.0));
        let text_w = ctx.fonts.text_width(&label, self.font_size);
        let tx = position.x + (size.width - text_w) / 2.0;
        ctx.fonts.draw_text(
            ctx.pixmap,
            &label,
            tx,
            baseline_y(position, size, self.font_size),
            self.font_size,
            fg,
        );
    }

    fn event(&mut self, event: &Event, position: Point, size: Size) -> WidgetEvent {
        if self.id == WidgetKey::None {
            return WidgetEvent::None;
        }
        let rect = Rect::new(position.x, position.y, size.width, size.height);
        match event {
            Event::MouseMoved(p) if rect.contains(*p) => {
                WidgetEvent::HoverChanged(self.id.clone(), None)
            }
            Event::MousePressed(p) if self.enabled && rect.contains(*p) => {
                WidgetEvent::WidgetPressed(self.id.clone())
            }
            Event::MouseReleased(p) if self.enabled && rect.contains(*p) => {
                WidgetEvent::ButtonPressed(self.id.clone())
            }
            _ => WidgetEvent::None,
        }
    }

    fn widget_key(&self) -> WidgetKey {
        self.id.clone()
    }
}

/// ------------------------------------------------------------------------
/// Checkbox widget: togglable boolean with a label.
/// ------------------------------------------------------------------------

pub struct Checkbox {
    pub id: WidgetKey,
    pub label: String,
    pub checked: bool,
    pub enabled: bool,
    pub hovered: bool,
    pub pressed: bool,
    pub font_size: f32,
}

impl Checkbox {
    pub fn new(label: impl Into<String>) -> Self {
        Checkbox {
            id: WidgetKey::None,
            label: label.into(),
            checked: false,
            enabled: true,
            hovered: false,
            pressed: false,
            font_size: 14.0,
        }
    }

    pub fn id(mut self, id: WidgetKey) -> Self {
        self.id = id;
        self
    }

    pub fn checked(mut self, checked: bool) -> Self {
        self.checked = checked;
        self
    }

    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    pub fn hovered(mut self, hovered: bool) -> Self {
        self.hovered = hovered;
        self
    }

    pub fn pressed(mut self, pressed: bool) -> Self {
        self.pressed = pressed;
        self
    }
}

impl Widget for Checkbox {
    fn size(&self, fonts: &Fonts, max_width: f32, _max_height: f32) -> Size {
        let text_w = fonts.text_width(&self.label, self.font_size);
        let desired = 20.0 + 8.0 + text_w;
        let w = if max_width > 0.0 { desired.min(max_width) } else { desired };
        Size::new(w, fonts.line_height(self.font_size) + 4.0)
    }

    fn paint(&self, ctx: PaintContext, position: Point, size: Size) {
        // Checkbox box
        let box_size = self.font_size * 1.2;
        let box_x = position.x;
        let box_y = position.y + (size.height - box_size) / 2.0;
        let fill = if self.checked {
            if self.pressed && self.enabled {
                color::primary_press()
            } else {
                color::checkbox_check()
            }
        } else if self.pressed && self.enabled {
            color::surface_raised()
        } else {
            color::surface()
        };
        fill_rounded_rect(ctx.pixmap, box_x, box_y, box_size, box_size, 3.0, fill, ctx.scale);
        stroke_rect(
            ctx.pixmap,
            box_x,
            box_y,
            box_size,
            box_size,
            3.0,
            if self.hovered && self.enabled {
                color::primary_hover()
            } else {
                color::border()
            },
            1.0,
            ctx.scale,
        );
        if self.checked {
            // Check mark drawn as a short polyline inside the box.
            let inset = box_size * 0.22;
            draw_polyline(
                ctx.pixmap,
                &[
                    (box_x + inset, box_y + box_size * 0.52),
                    (box_x + box_size * 0.42, box_y + box_size * 0.74),
                    (box_x + box_size - inset, box_y + box_size * 0.28),
                ],
                2.0,
                Color::from_rgba8(255, 255, 255, 255),
                ctx.scale,
            );
        }
        // Label text, truncated to the assigned width.
        let label_x = box_x + box_size + 8.0;
        let label_w = (position.x + size.width - label_x).max(0.0);
        let label = ctx.fonts.truncate_to_width(&self.label, self.font_size, label_w);
        ctx.fonts.draw_text(
            ctx.pixmap,
            &label,
            label_x,
            baseline_y(position, size, self.font_size),
            self.font_size,
            if self.enabled { color::text() } else { color::text_muted() },
        );
    }

    fn event(&mut self, event: &Event, position: Point, size: Size) -> WidgetEvent {
        if self.id == WidgetKey::None {
            return WidgetEvent::None;
        }
        let rect = Rect::new(position.x, position.y, size.width, size.height);
        match event {
            Event::MouseMoved(p) if rect.contains(*p) => {
                WidgetEvent::HoverChanged(self.id.clone(), None)
            }
            Event::MousePressed(p) if self.enabled && rect.contains(*p) => {
                WidgetEvent::WidgetPressed(self.id.clone())
            }
            Event::MouseReleased(p) if self.enabled && self.pressed && rect.contains(*p) => {
                WidgetEvent::CheckboxToggled(self.id.clone(), !self.checked)
            }
            _ => WidgetEvent::None,
        }
    }

    fn widget_key(&self) -> WidgetKey {
        self.id.clone()
    }

    fn flexible(&self) -> bool {
        true
    }
}

/// ------------------------------------------------------------------------
/// Text input widget: editable single-line text field. The caret
/// (`cursor`) is a char index into `value`, matching `Char`/`KeyDown`
/// editing; painting converts it to a byte index for slicing.
/// ------------------------------------------------------------------------

pub struct TextInput {
    pub id: WidgetKey,
    pub placeholder: String,
    pub value: String,
    pub cursor: usize, // char index into value
    pub focused: bool,
    pub hovered: bool,
    pub font_size: f32,
    pub width: f32, // explicit width if set, else computed
    pub has_explicit_width: bool,
}

impl TextInput {
    pub fn new(placeholder: impl Into<String>, value: impl Into<String>) -> Self {
        TextInput {
            id: WidgetKey::None,
            placeholder: placeholder.into(),
            value: value.into(),
            cursor: 0,
            focused: false,
            hovered: false,
            font_size: 14.0,
            width: 200.0,
            has_explicit_width: true,
        }
    }

    pub fn id(mut self, id: WidgetKey) -> Self {
        self.id = id;
        self
    }

    pub fn width(mut self, width: f32) -> Self {
        self.width = width;
        self.has_explicit_width = true;
        self
    }

    pub fn fill_width(mut self) -> Self {
        self.has_explicit_width = false;
        self
    }

    pub fn cursor(mut self, cursor: usize) -> Self {
        self.cursor = cursor;
        self
    }

    pub fn focused(mut self, focused: bool) -> Self {
        self.focused = focused;
        self
    }

    pub fn hovered(mut self, hovered: bool) -> Self {
        self.hovered = hovered;
        self
    }

    /// Number of chars in the current value.
    fn char_count(&self) -> usize {
        self.value.chars().count()
    }

    /// Byte index of the char at `char_index` (clamped to the end).
    fn char_to_byte_index(&self, char_index: usize) -> usize {
        self.value
            .char_indices()
            .nth(char_index)
            .map(|(b, _)| b)
            .unwrap_or(self.value.len())
    }

    /// First char index to draw so the caret stays visible: when the
    /// value is wider than the field, the text scrolls left.
    fn visible_start(&self, fonts: &Fonts, avail_width: f32) -> usize {
        if fonts.text_width(&self.value, self.font_size) <= avail_width {
            return 0;
        }
        let cursor = self.cursor.min(self.char_count());
        let mut start = 0;
        while start < cursor {
            let slice = &self.value[self.char_to_byte_index(start)..];
            // Width from `start` to the caret must fit the field.
            let caret_byte = self.char_to_byte_index(cursor);
            let visible = &slice[..caret_byte - self.char_to_byte_index(start)];
            if fonts.text_width(visible, self.font_size) <= avail_width {
                break;
            }
            start += 1;
        }
        start
    }
}

impl Widget for TextInput {
    fn size(&self, fonts: &Fonts, max_width: f32, _max_height: f32) -> Size {
        let w = if self.has_explicit_width {
            self.width
        } else if max_width > 0.0 {
            max_width
        } else {
            let text_w = if self.value.is_empty() {
                fonts.text_width(&self.placeholder, self.font_size)
            } else {
                fonts.text_width(&self.value, self.font_size)
            };
            text_w + 24.0
        };
        Size::new(w, fonts.line_height(self.font_size) + 8.0)
    }

    fn paint(&self, ctx: PaintContext, position: Point, size: Size) {
        // Background: pure white when focused (dark theme: raised surface).
        fill_rounded_rect(
            ctx.pixmap,
            position.x,
            position.y,
            size.width,
            size.height,
            4.0,
            if self.focused {
                color::surface_hover()
            } else {
                color::surface()
            },
            ctx.scale,
        );
        stroke_rect(
            ctx.pixmap,
            position.x,
            position.y,
            size.width,
            size.height,
            4.0,
            if self.focused || self.hovered {
                color::primary()
            } else {
                color::border()
            },
            1.0,
            ctx.scale,
        );
        let avail = (size.width - 16.0).max(0.0);
        let ty = baseline_y(position, size, self.font_size);
        if self.value.is_empty() {
            let display = ctx.fonts.truncate_to_width(&self.placeholder, self.font_size, avail);
            ctx.fonts.draw_text(
                ctx.pixmap,
                &display,
                position.x + 8.0,
                ty,
                self.font_size,
                color::text_muted(),
            );
        } else {
            let start = self.visible_start(ctx.fonts, avail);
            let visible_full = &self.value[self.char_to_byte_index(start)..];
            let display = ctx.fonts.truncate_to_width(visible_full, self.font_size, avail);
            ctx.fonts.draw_text(
                ctx.pixmap,
                &display,
                position.x + 8.0,
                ty,
                self.font_size,
                color::text(),
            );
            if self.focused {
                let cursor = self.cursor.min(self.char_count());
                let caret = if cursor > start {
                    let from = self.char_to_byte_index(start);
                    let to = self.char_to_byte_index(cursor);
                    ctx.fonts.text_width(&self.value[from..to], self.font_size)
                } else {
                    0.0
                };
                let cursor_x = position.x + 8.0 + caret;
                fill_rect(
                    ctx.pixmap,
                    cursor_x,
                    position.y + 4.0,
                    1.5,
                    size.height - 8.0,
                    color::text(),
                    ctx.scale,
                );
            }
        }
    }

    fn event(&mut self, event: &Event, position: Point, size: Size) -> WidgetEvent {
        let rect = Rect::new(position.x, position.y, size.width, size.height);
        match event {
            Event::MouseMoved(p) if self.id != WidgetKey::None && rect.contains(*p) => {
                WidgetEvent::HoverChanged(self.id.clone(), None)
            }
            Event::MousePressed(p) => {
                if rect.contains(*p) && self.id != WidgetKey::None {
                    // Set the caret from the click x (approximate average
                    // char width, good enough for a single-line field).
                    let click_x = p.x - (position.x + 8.0);
                    let avg_char_w = (self.font_size * 0.55).max(1.0);
                    let caret =
                        ((click_x / avg_char_w).round() as i64).clamp(0, self.char_count() as i64)
                            as usize;
                    self.cursor = caret;
                    self.focused = true;
                    WidgetEvent::TextInputFocused(self.id.clone(), caret)
                } else {
                    WidgetEvent::None
                }
            }
            Event::Char(c) => {
                if self.focused && self.id != WidgetKey::None && !c.is_control() {
                    let byte_idx = self.char_to_byte_index(self.cursor);
                    self.value.insert(byte_idx, *c);
                    self.cursor += 1;
                    WidgetEvent::TextInputChanged(self.id.clone(), self.value.clone(), self.cursor)
                } else {
                    WidgetEvent::None
                }
            }
            Event::KeyDown(key) => {
                if !self.focused || self.id == WidgetKey::None {
                    return WidgetEvent::None;
                }
                let cursor = self.cursor.min(self.char_count());
                match key {
                    Key::Backspace => {
                        if cursor > 0 {
                            let prev_byte = self.char_to_byte_index(cursor - 1);
                            self.value.remove(prev_byte);
                            self.cursor = cursor - 1;
                            return WidgetEvent::TextInputChanged(
                                self.id.clone(),
                                self.value.clone(),
                                self.cursor,
                            );
                        }
                    }
                    Key::Delete => {
                        if cursor < self.char_count() {
                            let byte_idx = self.char_to_byte_index(cursor);
                            self.value.remove(byte_idx);
                            return WidgetEvent::TextInputChanged(
                                self.id.clone(),
                                self.value.clone(),
                                self.cursor,
                            );
                        }
                    }
                    Key::Left => {
                        if cursor > 0 {
                            self.cursor = cursor - 1;
                        }
                    }
                    Key::Right => {
                        if cursor < self.char_count() {
                            self.cursor = cursor + 1;
                        }
                    }
                    Key::Home => self.cursor = 0,
                    Key::End => self.cursor = self.char_count(),
                    Key::Enter => {
                        return WidgetEvent::TextInputSubmitted(self.id.clone());
                    }
                    _ => {}
                }
                WidgetEvent::None
            }
            _ => WidgetEvent::None,
        }
    }

    fn widget_key(&self) -> WidgetKey {
        self.id.clone()
    }

    fn flexible(&self) -> bool {
        !self.has_explicit_width
    }

    fn grow(&self) -> bool {
        !self.has_explicit_width
    }
}

/// ------------------------------------------------------------------------
/// PickList widget: dropdown selection (shows selected value; click to open).
/// ------------------------------------------------------------------------

pub struct PickList<T: Clone + ToString> {
    pub id: WidgetKey,
    pub options: Vec<T>,
    pub selected: usize,
    pub placeholder: String,
    pub font_size: f32,
    pub width: f32,
    pub opened: bool,
    pub hovered: bool,
    pub hover_index: Option<usize>,
}

/// Height of one dropdown option row.
const OPTION_HEIGHT: f32 = 28.0;

impl<T: Clone + ToString> PickList<T> {
    pub fn new(options: Vec<T>, selected: usize, placeholder: impl Into<String>) -> Self {
        PickList {
            id: WidgetKey::None,
            options,
            selected,
            placeholder: placeholder.into(),
            font_size: 14.0,
            width: 200.0,
            opened: false,
            hovered: false,
            hover_index: None,
        }
    }

    pub fn id(mut self, id: WidgetKey) -> Self {
        self.id = id;
        self
    }

    pub fn width(mut self, width: f32) -> Self {
        self.width = width;
        self
    }

    pub fn opened(mut self, opened: bool) -> Self {
        self.opened = opened;
        self
    }

    pub fn hovered(mut self, hovered: bool) -> Self {
        self.hovered = hovered;
        self
    }

    pub fn hover_index(mut self, hover_index: Option<usize>) -> Self {
        self.hover_index = hover_index;
        self
    }

    pub fn selected_value(&self) -> Option<&T> {
        self.options.get(self.selected)
    }

    /// Paints just the option list below the header. Called during the
    /// normal paint pass and again in the overlay pass (see
    /// `Widget::paint_overlay`) so the list stays on top.
    fn paint_options(&self, ctx: PaintContext, position: Point, size: Size) {
        if self.opened {
            let list_y = position.y + size.height;
            let list_h = self.options.len() as f32 * OPTION_HEIGHT;
            fill_rect(
                ctx.pixmap,
                position.x,
                list_y,
                size.width,
                list_h,
                color::surface_raised(),
                ctx.scale,
            );
            stroke_rect(
                ctx.pixmap,
                position.x,
                list_y,
                size.width,
                list_h,
                4.0,
                color::border(),
                1.0,
                ctx.scale,
            );
            for (i, option) in self.options.iter().enumerate() {
                let oy = list_y + i as f32 * OPTION_HEIGHT;
                let is_hover = self.hover_index == Some(i);
                let is_selected = i == self.selected;
                if is_hover || is_selected {
                    fill_rect(
                        ctx.pixmap,
                        position.x,
                        oy,
                        size.width,
                        OPTION_HEIGHT,
                        if is_hover {
                            color::surface_hover()
                        } else {
                            color::primary()
                        },
                        ctx.scale,
                    );
                }
                let opt_text = ctx.fonts.truncate_to_width(
                    &option.to_string(),
                    self.font_size,
                    (size.width - 16.0).max(0.0),
                );
                ctx.fonts.draw_text(
                    ctx.pixmap,
                    &opt_text,
                    position.x + 8.0,
                    oy + OPTION_HEIGHT / 2.0 + self.font_size * 0.35,
                    self.font_size,
                    if is_hover || is_selected {
                        Color::from_rgba8(255, 255, 255, 255)
                    } else {
                        color::text()
                    },
                );
            }
        }
    }

    /// Option index under logical point `p`, if `p` is inside the opened
    /// option list below the header.
    fn option_at(&self, p: Point, position: Point, size: Size) -> Option<usize> {
        if !self.opened {
            return None;
        }
        let list_y = position.y + size.height;
        if p.x < position.x || p.x >= position.x + size.width {
            return None;
        }
        if p.y < list_y || p.y >= list_y + self.options.len() as f32 * OPTION_HEIGHT {
            return None;
        }
        Some(((p.y - list_y) / OPTION_HEIGHT) as usize)
    }
}

impl<T: Clone + ToString> Widget for PickList<T> {
    fn size(&self, _fonts: &Fonts, _max_width: f32, _max_height: f32) -> Size {
        Size::new(self.width, 32.0)
    }

    fn paint(&self, ctx: PaintContext, position: Point, size: Size) {
        // Header background
        fill_rounded_rect(
            ctx.pixmap,
            position.x,
            position.y,
            size.width,
            size.height,
            4.0,
            if self.opened || self.hovered {
                color::surface_hover()
            } else {
                color::surface()
            },
            ctx.scale,
        );
        stroke_rect(
            ctx.pixmap,
            position.x,
            position.y,
            size.width,
            size.height,
            4.0,
            if self.opened || self.hovered {
                color::primary()
            } else {
                color::border()
            },
            1.0,
            ctx.scale,
        );
        // Selected text
        let label = self
            .selected_value()
            .map(|v| v.to_string())
            .unwrap_or_else(|| self.placeholder.clone());
        let label = ctx
            .fonts
            .truncate_to_width(&label, self.font_size, (size.width - 32.0).max(0.0));
        ctx.fonts.draw_text(
            ctx.pixmap,
            &label,
            position.x + 8.0,
            baseline_y(position, size, self.font_size),
            self.font_size,
            color::text(),
        );
        // Chevron (points down closed, up when opened).
        let cx = position.x + size.width - 14.0;
        let cy = position.y + size.height / 2.0;
        let (y1, y2) = if self.opened { (cy + 3.0, cy - 3.0) } else { (cy - 3.0, cy + 3.0) };
        draw_polyline(
            ctx.pixmap,
            &[(cx - 5.0, y1), (cx, y2), (cx + 5.0, y1)],
            1.8,
            color::text_muted(),
            ctx.scale,
        );
        if self.opened {
            self.paint_options(ctx, position, size);
        }
    }

    fn paint_overlay(&self, ctx: PaintContext, position: Point, size: Size) {
        if self.opened {
            self.paint_options(ctx, position, size);
        }
    }

    fn event(&mut self, event: &Event, position: Point, size: Size) -> WidgetEvent {
        if self.id == WidgetKey::None {
            return WidgetEvent::None;
        }
        let rect = Rect::new(position.x, position.y, size.width, size.height);
        match event {
            Event::MouseMoved(p) => {
                if let Some(idx) = self.option_at(*p, position, size) {
                    self.hover_index = Some(idx);
                    WidgetEvent::HoverChanged(self.id.clone(), Some(idx))
                } else if rect.contains(*p) {
                    WidgetEvent::HoverChanged(self.id.clone(), None)
                } else {
                    WidgetEvent::None
                }
            }
            Event::MousePressed(p) => {
                if rect.contains(*p) {
                    WidgetEvent::PickListToggled(self.id.clone(), !self.opened)
                } else if let Some(idx) = self.option_at(*p, position, size) {
                    // Pressing an option keeps the list open; the
                    // selection itself happens on release.
                    WidgetEvent::HoverChanged(self.id.clone(), Some(idx))
                } else {
                    WidgetEvent::None
                }
            }
            Event::MouseReleased(p) => {
                if self.opened {
                    if let Some(idx) = self.option_at(*p, position, size) {
                        if idx < self.options.len() {
                            self.selected = idx;
                            return WidgetEvent::PickListChanged(self.id.clone(), idx);
                        }
                    }
                    if !rect.contains(*p) {
                        return WidgetEvent::PickListClosed(self.id.clone());
                    }
                }
                WidgetEvent::None
            }
            _ => WidgetEvent::None,
        }
    }

    fn widget_key(&self) -> WidgetKey {
        self.id.clone()
    }

    fn hit_size(&self, size: Size) -> Size {
        if self.opened {
            Size::new(
                size.width,
                size.height + self.options.len() as f32 * OPTION_HEIGHT,
            )
        } else {
            size
        }
    }
}
