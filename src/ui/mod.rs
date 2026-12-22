/**
 * Purpose: Custom GUI toolkit built on winit + tiny-skia, replacing Iced.
 * Responsibility: Declaring the ui submodules (drawing primitives,
 * widgets, layout containers) the app composes its interface from.
 * Flow: `main.rs` owns the winit event loop and AppState; it calls into
 * `ui::layout` and `ui::widget` to build a widget tree each frame, paints
 * it with `ui::drawing` onto a tiny-skia Pixmap, and presents via
 * softbuffer. Widget events flow back to AppState as `WidgetEvent`s
 * carrying a stable `WidgetKey`.
 */

pub mod drawing;
pub mod layout;
pub mod widget;
