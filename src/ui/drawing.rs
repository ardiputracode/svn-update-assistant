/**
 * Purpose: Drawing primitives on a tiny-skia Pixmap.
 * Responsibility: Loading the system font, measuring and rendering text,
 * painting filled/stroked rectangles and polylines, and clipping a paint
 * pass to a rectangle. Wraps tiny-skia and ab_glyph so the rest of the UI
 * toolkit does not depend on them directly.
 * Flow: `ui::widget` and `ui::layout` call these functions during the paint
 * pass. `main.rs` owns the Pixmap and Fonts and passes them in. All
 * coordinates and font sizes are logical pixels; `Fonts::scale` (the
 * window DPI scale factor) converts them to physical pixels here.
 */
use ab_glyph::{point, Font, FontRef};
use tiny_skia::PathBuilder;
use tiny_skia::{FillRule, Paint, Pixmap, Stroke, Transform};

/// Loaded system font plus helper metrics.
#[derive(Clone)]
pub struct Fonts {
    regular: FontRef<'static>,
    line_height_factor: f32,
    /// DPI scale factor: physical pixels per logical pixel.
    scale: f32,
}

impl Fonts {
    /// Loads the best available Windows system font (Segoe UI preferred).
    pub fn new() -> Result<Self, String> {
        let candidates: &[&str] = &[
            "C:/Windows/Fonts/segui.ttf",
            "C:/Windows/Fonts/segoeui.ttf",
            "C:/Windows/Fonts/arial.ttf",
            "C:/Windows/Fonts/tahoma.ttf",
        ];
        for path in candidates {
            match std::fs::read(path) {
                Ok(data) => {
                    // Leak the font data so it lives for 'static (required by FontRef).
                    let static_data: &'static [u8] = Box::leak(data.into_boxed_slice());
                    match FontRef::try_from_slice(static_data) {
                        Ok(font) => {
                            return Ok(Self {
                                regular: font,
                                line_height_factor: 1.2,
                                scale: 1.0,
                            });
                        }
                        Err(_) => continue,
                    }
                }
                Err(_) => continue,
            }
        }
        Err("No usable system font found in C:/Windows/Fonts".to_string())
    }

    /// Sets the DPI scale factor used when converting logical to physical
    /// pixels during painting. Layout and measurement stay in logical units.
    pub fn set_scale(&mut self, scale: f32) {
        self.scale = if scale > 0.0 { scale } else { 1.0 };
    }

    /// The current DPI scale factor (physical pixels per logical pixel).
    pub fn scale(&self) -> f32 {
        self.scale
    }

    /// Horizontal advance of one glyph in logical pixels at `font_size`.
    /// `h_advance_unscaled` is in font units, so it must be normalized by
    /// the font's units-per-em before multiplying by the pixel size.
    fn advance(&self, gid: ab_glyph::GlyphId, font_size: f32) -> f32 {
        let units_per_em = self.regular.units_per_em().unwrap_or(2048.0);
        self.regular.h_advance_unscaled(gid) * font_size / units_per_em
    }

    /// Width of `text` at `font_size` in logical pixels.
    pub fn text_width(&self, text: &str, font_size: f32) -> f32 {
        let mut w = 0.0;
        for ch in text.chars() {
            w += self.advance(self.regular.glyph_id(ch), font_size);
        }
        w
    }

    /// Approximate line height at `font_size` in logical pixels.
    pub fn line_height(&self, font_size: f32) -> f32 {
        font_size * self.line_height_factor
    }

    /// Shortens `text` with a trailing ellipsis so it fits within
    /// `max_width` logical pixels at `font_size`. Returns the original
    /// text unchanged when it already fits.
    pub fn truncate_to_width(&self, text: &str, font_size: f32, max_width: f32) -> String {
        if max_width <= 0.0 || self.text_width(text, font_size) <= max_width {
            return text.to_string();
        }
        let ellipsis = "…";
        let ellipsis_w = self.text_width(ellipsis, font_size);
        if ellipsis_w >= max_width {
            return String::new();
        }
        let mut out = String::new();
        let mut w = ellipsis_w;
        for ch in text.chars() {
            let cw = self.advance(self.regular.glyph_id(ch), font_size);
            if w + cw > max_width {
                break;
            }
            w += cw;
            out.push(ch);
        }
        out.push_str(ellipsis);
        out
    }

    /// Draws `text` with its baseline at logical position (`x`, `y`).
    /// Glyph coverage is alpha-blended over the existing pixels.
    pub fn draw_text(
        &self,
        pixmap: &mut Pixmap,
        text: &str,
        x: f32,
        y: f32,
        font_size: f32,
        color: tiny_skia::Color,
    ) {
        let scale = self.scale;
        let px = font_size * scale;
        let mut cx = x * scale;
        let cy = y * scale;
        // tiny-skia colors are premultiplied; coverage scales both the
        // channel values and the alpha before blending over the destination.
        let (sr, sg, sb, sa) = (color.red(), color.green(), color.blue(), color.alpha());
        for ch in text.chars() {
            let gid = self.regular.glyph_id(ch);
            let glyph = gid.with_scale_and_position(px, point(cx, cy));
            if let Some(outline) = self.regular.outline_glyph(glyph) {
                let bounds = outline.px_bounds();
                let origin_x = bounds.min.x.floor() as i32;
                let origin_y = bounds.min.y.floor() as i32;
                let w = pixmap.width() as i32;
                let h = pixmap.height() as i32;
                outline.draw(|gx, gy, coverage| {
                    if coverage <= 0.001 {
                        return;
                    }
                    let sx = origin_x + gx as i32;
                    let sy = origin_y + gy as i32;
                    if sx < 0 || sy < 0 || sx >= w || sy >= h {
                        return;
                    }
                    let idx = ((sy as u32) * w as u32 + sx as u32) as usize * 4;
                    let src_a = coverage * sa;
                    let inv = 1.0 - src_a;
                    let data = pixmap.data_mut();
                    if idx + 3 >= data.len() {
                        return;
                    }
                    // Source-over blend of premultiplied values.
                    for (channel, src) in [
                        (0usize, sr * coverage),
                        (1usize, sg * coverage),
                        (2usize, sb * coverage),
                    ] {
                        let dst = data[idx + channel] as f32 / 255.0;
                        let out = (src + dst * inv).clamp(0.0, 1.0);
                        data[idx + channel] = (out * 255.0).round() as u8;
                    }
                    let dst_a = data[idx + 3] as f32 / 255.0;
                    let out_a = (src_a + dst_a * inv).clamp(0.0, 1.0);
                    data[idx + 3] = (out_a * 255.0).round() as u8;
                });
            }
            cx += self.advance(gid, font_size) * scale;
        }
    }
}

/// Solid RGBA color helpers used by the widget paint pass. The values
/// reproduce the previous Iced `Theme::Dark` appearance (the project's
/// only defined theme mode, see `docs/ui/APP-MAP.md` section 8).
pub mod color {
    use tiny_skia::Color;

    pub fn bg() -> Color {
        Color::from_rgba8(35, 36, 40, 255)
    }
    pub fn surface() -> Color {
        Color::from_rgba8(46, 48, 54, 255)
    }
    pub fn surface_raised() -> Color {
        Color::from_rgba8(58, 61, 69, 255)
    }
    pub fn surface_hover() -> Color {
        Color::from_rgba8(69, 73, 82, 255)
    }
    pub fn border() -> Color {
        Color::from_rgba8(90, 94, 107, 255)
    }
    pub fn text() -> Color {
        Color::from_rgba8(236, 238, 242, 255)
    }
    pub fn text_muted() -> Color {
        Color::from_rgba8(168, 173, 184, 255)
    }
    pub fn primary() -> Color {
        Color::from_rgba8(53, 116, 232, 255)
    }
    pub fn primary_hover() -> Color {
        Color::from_rgba8(74, 134, 240, 255)
    }
    pub fn primary_press() -> Color {
        Color::from_rgba8(41, 96, 199, 255)
    }
    pub fn danger() -> Color {
        Color::from_rgba8(200, 60, 60, 255)
    }
    pub fn danger_hover() -> Color {
        Color::from_rgba8(214, 74, 74, 255)
    }
    pub fn danger_press() -> Color {
        Color::from_rgba8(170, 48, 48, 255)
    }
    pub fn error() -> Color {
        Color::from_rgba8(230, 110, 110, 255)
    }
    pub fn success() -> Color {
        Color::from_rgba8(80, 200, 120, 255)
    }
    pub fn checkbox_check() -> Color {
        Color::from_rgba8(53, 116, 232, 255)
    }
}

/// Paints a filled axis-aligned rectangle. Coordinates are logical pixels;
/// `scale` is the DPI factor converting them to physical pixels.
pub fn fill_rect(
    pixmap: &mut Pixmap,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    color: tiny_skia::Color,
    scale: f32,
) {
    let (x, y, w, h) = (x * scale, y * scale, w * scale, h * scale);
    let mut paint = Paint::default();
    paint.set_color(color);
    let mut builder = PathBuilder::new();
    builder.move_to(x, y);
    builder.line_to(x + w, y);
    builder.line_to(x + w, y + h);
    builder.line_to(x, y + h);
    builder.close();
    if let Some(path) = builder.finish() {
        pixmap.fill_path(&path, &paint, FillRule::default(), Transform::identity(), None);
    }
}

/// Paints a filled rounded rectangle. Coordinates are logical pixels.
pub fn fill_rounded_rect(
    pixmap: &mut Pixmap,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    radius: f32,
    color: tiny_skia::Color,
    scale: f32,
) {
    let (x, y, w, h) = (x * scale, y * scale, w * scale, h * scale);
    let radius = (radius * scale).min(w / 2.0).min(h / 2.0).max(0.0);
    let mut paint = Paint::default();
    paint.set_color(color);
    let mut builder = PathBuilder::new();
    builder.move_to(x + radius, y);
    builder.line_to(x + w - radius, y);
    builder.quad_to(x + w, y, x + w, y + radius);
    builder.line_to(x + w, y + h - radius);
    builder.quad_to(x + w, y + h, x + w - radius, y + h);
    builder.line_to(x + radius, y + h);
    builder.quad_to(x, y + h, x, y + h - radius);
    builder.line_to(x, y + radius);
    builder.quad_to(x, y, x + radius, y);
    builder.close();
    if let Some(path) = builder.finish() {
        pixmap.fill_path(&path, &paint, FillRule::default(), Transform::identity(), None);
    }
}

/// Paints a rounded-rectangle outline. Coordinates are logical pixels.
#[allow(clippy::too_many_arguments)]
pub fn stroke_rect(
    pixmap: &mut Pixmap,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    radius: f32,
    color: tiny_skia::Color,
    width: f32,
    scale: f32,
) {
    let (x, y, w, h) = (x * scale, y * scale, w * scale, h * scale);
    let radius = (radius * scale).min(w / 2.0).min(h / 2.0).max(0.0);
    let mut paint = Paint::default();
    paint.set_color(color);
    let stroke = Stroke {
        width: width * scale,
        ..Default::default()
    };
    let mut builder = PathBuilder::new();
    builder.move_to(x + radius, y);
    builder.line_to(x + w - radius, y);
    builder.quad_to(x + w, y, x + w, y + radius);
    builder.line_to(x + w, y + h - radius);
    builder.quad_to(x + w, y + h, x + w - radius, y + h);
    builder.line_to(x + radius, y + h);
    builder.quad_to(x, y + h, x, y + h - radius);
    builder.line_to(x, y + radius);
    builder.quad_to(x, y, x + radius, y);
    builder.close();
    if let Some(path) = builder.finish() {
        pixmap.stroke_path(&path, &paint, &stroke, Transform::identity(), None);
    }
}

/// Paints an open polyline through logical-pixel points (check marks,
/// dropdown chevrons).
pub fn draw_polyline(
    pixmap: &mut Pixmap,
    points: &[(f32, f32)],
    width: f32,
    color: tiny_skia::Color,
    scale: f32,
) {
    if points.len() < 2 {
        return;
    }
    let mut paint = Paint::default();
    paint.set_color(color);
    let stroke = Stroke {
        width: width * scale,
        line_cap: tiny_skia::LineCap::Round,
        line_join: tiny_skia::LineJoin::Round,
        ..Default::default()
    };
    let mut builder = PathBuilder::new();
    builder.move_to(points[0].0 * scale, points[0].1 * scale);
    for &(px, py) in &points[1..] {
        builder.line_to(px * scale, py * scale);
    }
    if let Some(path) = builder.finish() {
        pixmap.stroke_path(&path, &paint, &stroke, Transform::identity(), None);
    }
}

/// Runs `paint` with all output clipped to the logical-pixel rectangle.
/// tiny-skia has no clip stack, so the pixmap is snapshotted first and
/// every pixel outside the rectangle is restored afterwards.
pub fn with_clipped_rect<F: FnOnce(&mut Pixmap)>(
    pixmap: &mut Pixmap,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    scale: f32,
    paint: F,
) {
    let snapshot = pixmap.data().to_vec();
    paint(pixmap);

    let width = pixmap.width() as i32;
    let rx0 = (x * scale).floor().max(0.0) as i32;
    let ry0 = (y * scale).floor().max(0.0) as i32;
    let rx1 = ((x + w) * scale).ceil().min(width as f32) as i32;
    let ry1 = ((y + h) * scale).ceil().min(pixmap.height() as f32) as i32;
    let height = pixmap.height() as i32;
    let data = pixmap.data_mut();
    for py in 0..height {
        for px in 0..width {
            if px >= rx0 && px < rx1 && py >= ry0 && py < ry1 {
                continue;
            }
            let idx = ((py as u32) * width as u32 + px as u32) as usize * 4;
            if idx + 3 < data.len() {
                let s = &snapshot[idx..idx + 4];
                data[idx..idx + 4].copy_from_slice(s);
            }
        }
    }
}
