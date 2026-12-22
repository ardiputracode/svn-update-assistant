/**
 * Purpose: Layout containers built on top of `ui::widget::Widget`.
 * Responsibility: Computing position/size for every widget in a tree
 * (column, row, scroll area), painting the tree (with per-scroll-area
 * clipping and offsets), and dispatching input events to the widget under
 * the cursor or to the keyboard-focused widget.
 * Flow: `main.rs` builds a `WidgetNode` tree each frame, calls
 * `layout_tree` to assign boxes, then `paint_tree` to render, and
 * `dispatch_event` / `dispatch_keyboard` for input. Events bubble up as
 * `WidgetEvent`s carrying the originating widget's `WidgetKey`.
 *
 * Coordinates are logical pixels. Scroll offsets are applied only during
 * paint/dispatch (children keep their natural layout positions), so the
 * same boxes serve both.
 */
use crate::ui::drawing::{color, fill_rect, fill_rounded_rect, stroke_rect, with_clipped_rect, Fonts};
use crate::ui::widget::{Event, PaintContext, Point, Rect, Size, Widget, WidgetEvent, WidgetKey};
use tiny_skia::Pixmap;

/// A node in the widget tree: either a leaf widget or a container.
#[allow(dead_code)]
pub enum WidgetNode {
    Leaf(Box<dyn Widget>),
    Column(Column),
    Row(Row),
    ScrollArea(Box<ScrollArea>),
    Spacer,
}

/// Pre-order index of a node in the tree; aligns `boxes` with traversals.
pub type NodeId = usize;

/// A layout box: where a widget sits on screen (logical pixels, before
/// any enclosing scroll offset is applied).
#[derive(Debug, Clone, Copy)]
pub struct LayoutBox {
    pub position: Point,
    pub size: Size,
}

/// Vertical stack: children are placed top to bottom.
pub struct Column {
    pub children: Vec<WidgetNode>,
    pub spacing: f32,
    pub padding: f32,
    pub align_center: bool,
    pub fill_width: bool,
}

impl Column {
    pub fn new() -> Self {
        Column {
            children: Vec::new(),
            spacing: 8.0,
            padding: 0.0,
            align_center: false,
            fill_width: false,
        }
    }

    pub fn push(mut self, child: WidgetNode) -> Self {
        self.children.push(child);
        self
    }

    pub fn spacing(mut self, spacing: f32) -> Self {
        self.spacing = spacing;
        self
    }

    pub fn padding(mut self, padding: f32) -> Self {
        self.padding = padding;
        self
    }

    pub fn align_center(mut self) -> Self {
        self.align_center = true;
        self
    }

    pub fn fill_width(mut self) -> Self {
        self.fill_width = true;
        self
    }
}

/// Horizontal stack: children are placed left to right. When the row has
/// a definite width, flexible children (`Widget::flexible`) absorb extra
/// space or shrink (truncating on paint) so the row fits.
pub struct Row {
    pub children: Vec<WidgetNode>,
    pub spacing: f32,
    pub padding: f32,
    pub align_center: bool,
    pub fill_height: bool,
}

impl Row {
    pub fn new() -> Self {
        Row {
            children: Vec::new(),
            spacing: 8.0,
            padding: 0.0,
            align_center: false,
            fill_height: false,
        }
    }

    pub fn push(mut self, child: WidgetNode) -> Self {
        self.children.push(child);
        self
    }

    pub fn spacing(mut self, spacing: f32) -> Self {
        self.spacing = spacing;
        self
    }

    pub fn align_center(mut self) -> Self {
        self.align_center = true;
        self
    }
}

/// A scrollable region: its child is laid out vertically at natural
/// size; `scroll_offset` shifts the painted/hit-tested child up inside
/// the fixed `height` viewport, and painting is clipped to the viewport.
pub struct ScrollArea {
    pub child: WidgetNode,
    pub height: f32,
    pub scroll_offset: f32,
    pub key: WidgetKey,
}

impl ScrollArea {
    pub fn new(child: WidgetNode, height: f32) -> Self {
        ScrollArea {
            child,
            height,
            scroll_offset: 0.0,
            key: WidgetKey::None,
        }
    }

    pub fn key(mut self, key: WidgetKey) -> Self {
        self.key = key;
        self
    }

    pub fn scroll_offset(mut self, offset: f32) -> Self {
        self.scroll_offset = offset.max(0.0);
        self
    }

}

/// Whether a `Row` may resize this node when fitting its width budget.
fn node_flexible(node: &WidgetNode) -> bool {
    match node {
        WidgetNode::Leaf(widget) => widget.flexible(),
        WidgetNode::Column(col) => col.fill_width,
        WidgetNode::Row(_) | WidgetNode::ScrollArea(_) | WidgetNode::Spacer => false,
    }
}

/// Whether this node absorbs surplus row width (see `Widget::grow`).
fn node_grow(node: &WidgetNode) -> bool {
    match node {
        WidgetNode::Leaf(widget) => widget.grow(),
        WidgetNode::Column(col) => col.fill_width,
        WidgetNode::Row(_) | WidgetNode::ScrollArea(_) | WidgetNode::Spacer => false,
    }
}

/// Computes the preferred size of a node given constraints.
pub fn node_size(node: &WidgetNode, fonts: &Fonts, max_width: f32, max_height: f32) -> Size {
    match node {
        WidgetNode::Leaf(widget) => widget.size(fonts, max_width, max_height),
        WidgetNode::Column(col) => {
            let inner_w = (max_width - 2.0 * col.padding).max(0.0);
            let mut total_h = 2.0 * col.padding;
            let mut max_w: f32 = 0.0;
            for child in &col.children {
                let child_size = node_size(child, fonts, inner_w, 0.0);
                total_h += child_size.height + col.spacing;
                max_w = max_w.max(child_size.width);
            }
            if total_h > col.spacing && !col.children.is_empty() {
                total_h -= col.spacing;
            }
            let w = if col.fill_width && max_width > 0.0 {
                max_width
            } else {
                max_w + 2.0 * col.padding
            };
            Size::new(w, total_h)
        }
        WidgetNode::Row(row) => {
            let available = if max_width > 0.0 { Some(max_width) } else { None };
            let sizes = row_child_sizes(row, fonts, available, max_height);
            let total_w: f32 = sizes.iter().map(|s| s.width).sum::<f32>()
                + row.spacing * (row.children.len().saturating_sub(1) as f32)
                + 2.0 * row.padding;
            let max_h = sizes.iter().map(|s| s.height).fold(0.0f32, f32::max);
            let h = if row.fill_height && max_height > 0.0 {
                max_height
            } else {
                max_h + 2.0 * row.padding
            };
            Size::new(total_w, h)
        }
        WidgetNode::ScrollArea(scroll) => {
            let content = node_size(&scroll.child, fonts, max_width, 0.0);
            let w = if max_width > 0.0 { max_width } else { content.width };
            Size::new(w, scroll.height)
        }
        WidgetNode::Spacer => Size::new(0.0, 0.0),
    }
}

/// Widths for a row's children. Without an available width, preferred
/// sizes are used. With one, flexible children first absorb any surplus
/// (split equally), then shrink proportionally (down to a 40px floor)
/// when the preferred sizes overflow.
fn row_child_sizes(
    row: &Row,
    fonts: &Fonts,
    available_width: Option<f32>,
    max_height: f32,
) -> Vec<Size> {
    let inner_h = (max_height - 2.0 * row.padding).max(0.0);
    let mut sizes: Vec<Size> = row
        .children
        .iter()
        .map(|child| node_size(child, fonts, 0.0, inner_h))
        .collect();

    let Some(available) = available_width else {
        return sizes;
    };
    let gaps = row.spacing * (row.children.len().saturating_sub(1) as f32) + 2.0 * row.padding;
    let budget = (available - gaps).max(0.0);
    let total: f32 = sizes.iter().map(|s| s.width).sum();
    let flexible: Vec<bool> = row.children.iter().map(node_flexible).collect();
    let flex_count = flexible.iter().filter(|f| **f).count();
    let grow: Vec<bool> = row.children.iter().map(node_grow).collect();
    let grow_count = grow.iter().filter(|g| **g).count();

    if total < budget && grow_count > 0 {
        // Only fill-width children absorb surplus; fixed-width labels
        // and checkboxes keep their preferred sizes.
        let extra_each = (budget - total) / grow_count as f32;
        for (size, grows) in sizes.iter_mut().zip(&grow) {
            if *grows {
                size.width += extra_each;
            }
        }
    } else if total > budget && flex_count > 0 {
        let mut deficit = total - budget;
        // Shrink flexible children proportionally to their shrinkable
        // range above the floor, in one pass.
        let floor = 40.0f32;
        let shrinkable_total: f32 = sizes
            .iter()
            .zip(&flexible)
            .filter(|(_, flex)| **flex)
            .map(|(s, _)| (s.width - floor).max(0.0))
            .sum();
        if shrinkable_total > 0.0 {
            for (size, flex) in sizes.iter_mut().zip(&flexible) {
                if !*flex {
                    continue;
                }
                let shrinkable = (size.width - floor).max(0.0);
                let cut = (deficit * shrinkable / shrinkable_total).min(shrinkable);
                size.width -= cut;
            }
            deficit = sizes.iter().map(|s| s.width).sum::<f32>() - budget;
            // Any remainder (rounding) is absorbed by the first flexible child.
            if deficit > 0.0 {
                if let Some(first) = sizes.iter_mut().zip(&flexible).find(|(_, f)| **f).map(|(s, _)| s) {
                    first.width = (first.width - deficit).max(floor);
                }
            }
        }
    }
    sizes
}

/// Assigns position/size to every node, filling `boxes` in pre-order.
fn layout_node(
    node: &WidgetNode,
    fonts: &Fonts,
    position: Point,
    size: Size,
    boxes: &mut Vec<(NodeId, LayoutBox)>,
    next_id: &mut NodeId,
) {
    let my_id = *next_id;
    *next_id += 1;
    boxes.push((my_id, LayoutBox { position, size }));

    match node {
        WidgetNode::Leaf(_) | WidgetNode::Spacer => {}
        WidgetNode::Column(col) => {
            let mut y = position.y + col.padding;
            let inner_w = (size.width - 2.0 * col.padding).max(0.0);
            for child in &col.children {
                let child_size = node_size(child, fonts, inner_w, 0.0);
                let child_width = if col.fill_width { inner_w } else { child_size.width };
                let x = if col.align_center {
                    position.x + col.padding + (inner_w - child_width) / 2.0
                } else {
                    position.x + col.padding
                };
                layout_node(
                    child,
                    fonts,
                    Point::new(x, y),
                    Size::new(child_width, child_size.height),
                    boxes,
                    next_id,
                );
                y += child_size.height + col.spacing;
            }
        }
        WidgetNode::Row(row) => {
            let inner_h = (size.height - 2.0 * row.padding).max(0.0);
            let sizes = row_child_sizes(row, fonts, Some(size.width), size.height);
            let mut x = position.x + row.padding;
            for (child, child_size) in row.children.iter().zip(sizes) {
                let child_height = if row.fill_height { inner_h } else { child_size.height };
                let y = if row.align_center {
                    position.y + row.padding + (inner_h - child_height) / 2.0
                } else {
                    position.y + row.padding
                };
                layout_node(
                    child,
                    fonts,
                    Point::new(x, y),
                    Size::new(child_size.width, child_height),
                    boxes,
                    next_id,
                );
                x += child_size.width + row.spacing;
            }
        }
        WidgetNode::ScrollArea(scroll) => {
            let child_size = node_size(&scroll.child, fonts, size.width, 0.0);
            layout_node(
                &scroll.child,
                fonts,
                Point::new(position.x, position.y),
                Size::new(size.width, child_size.height),
                boxes,
                next_id,
            );
        }
    }
}

/// Computes layout boxes for the whole tree. Returns `(boxes, root_size)`.
pub fn layout_tree(
    root: &WidgetNode,
    fonts: &Fonts,
    window_size: Size,
) -> (Vec<(NodeId, LayoutBox)>, Size) {
    let mut boxes = Vec::new();
    let mut next_id: NodeId = 0;
    let root_size = node_size(root, fonts, window_size.width, window_size.height);
    layout_node(root, fonts, Point::new(0.0, 0.0), root_size, &mut boxes, &mut next_id);
    (boxes, root_size)
}

/// Natural (unscrolled) height of a scroll area's content, used to clamp
/// scroll offsets. `scroll_box_index` is the scroll node's index in
/// `boxes`; its child follows immediately in pre-order.
pub fn scroll_content_height(boxes: &[(NodeId, LayoutBox)], scroll_box_index: usize) -> f32 {
    boxes
        .get(scroll_box_index + 1)
        .map(|(_, b)| b.size.height)
        .unwrap_or(0.0)
}

/// Paints the whole tree using precomputed layout boxes, then runs a
/// second overlay pass (`Widget::paint_overlay`, e.g. opened pick-list
/// options) so overlays are not covered by following siblings.
pub fn paint_tree(
    node: &WidgetNode,
    fonts: &Fonts,
    boxes: &[(NodeId, LayoutBox)],
    pixmap: &mut Pixmap,
    index: &mut usize,
    scroll_y: f32,
) {
    paint_node(node, fonts, boxes, pixmap, index, scroll_y);
    let mut overlay_index = 0;
    paint_overlays(node, fonts, boxes, pixmap, &mut overlay_index, scroll_y);
}

fn paint_overlays(
    node: &WidgetNode,
    fonts: &Fonts,
    boxes: &[(NodeId, LayoutBox)],
    pixmap: &mut Pixmap,
    index: &mut usize,
    scroll_y: f32,
) {
    let my_index = *index;
    *index += 1;

    match node {
        WidgetNode::Leaf(widget) => {
            if let Some((_, box_)) = boxes.get(my_index) {
                let ctx = PaintContext {
                    pixmap,
                    fonts,
                    scale: fonts.scale(),
                };
                let pos = Point::new(box_.position.x, box_.position.y + scroll_y);
                widget.paint_overlay(ctx, pos, box_.size);
            }
        }
        WidgetNode::Column(col) => {
            for child in &col.children {
                paint_overlays(child, fonts, boxes, pixmap, index, scroll_y);
            }
        }
        WidgetNode::Row(row) => {
            for child in &row.children {
                paint_overlays(child, fonts, boxes, pixmap, index, scroll_y);
            }
        }
        WidgetNode::ScrollArea(scroll) => {
            // No clipping in the overlay pass: an opened dropdown paints
            // over whatever follows its viewport (pixmap bounds apply).
            paint_overlays(
                &scroll.child,
                fonts,
                boxes,
                pixmap,
                index,
                scroll_y - scroll.scroll_offset,
            );
        }
        WidgetNode::Spacer => {}
    }
}

fn paint_node(
    node: &WidgetNode,
    fonts: &Fonts,
    boxes: &[(NodeId, LayoutBox)],
    pixmap: &mut Pixmap,
    index: &mut usize,
    scroll_y: f32,
) {
    let my_index = *index;
    *index += 1;

    match node {
        WidgetNode::Leaf(widget) => {
            if let Some((_, box_)) = boxes.get(my_index) {
                let ctx = PaintContext {
                    pixmap,
                    fonts,
                    scale: fonts.scale(),
                };
                let pos = Point::new(box_.position.x, box_.position.y + scroll_y);
                widget.paint(ctx, pos, box_.size);
            }
        }
        WidgetNode::Column(col) => {
            for child in &col.children {
                paint_node(child, fonts, boxes, pixmap, index, scroll_y);
            }
        }
        WidgetNode::Row(row) => {
            for child in &row.children {
                paint_node(child, fonts, boxes, pixmap, index, scroll_y);
            }
        }
        WidgetNode::ScrollArea(scroll) => {
            if let Some((_, box_)) = boxes.get(my_index) {
                let rect = Rect::new(
                    box_.position.x,
                    box_.position.y + scroll_y,
                    box_.size.width,
                    box_.size.height,
                );
                fill_rect(
                    pixmap,
                    rect.x,
                    rect.y,
                    rect.width,
                    rect.height,
                    color::surface(),
                    fonts.scale(),
                );
                stroke_rect(
                    pixmap,
                    rect.x,
                    rect.y,
                    rect.width,
                    rect.height,
                    4.0,
                    color::border(),
                    1.0,
                    fonts.scale(),
                );
                // Paint the child shifted by the scroll offset, clipped
                // to the viewport rectangle.
                let child_scroll_y = scroll_y - scroll.scroll_offset;
                with_clipped_rect(
                    pixmap,
                    rect.x,
                    rect.y,
                    rect.width,
                    rect.height,
                    fonts.scale(),
                    |pm| {
                        paint_node(&scroll.child, fonts, boxes, pm, index, child_scroll_y);
                    },
                );
                // Scrollbar thumb when the content overflows the viewport.
                let content_h = boxes
                    .get(my_index + 1)
                    .map(|(_, b)| b.size.height)
                    .unwrap_or(0.0);
                if content_h > rect.height && rect.height > 0.0 {
                    let thumb_h = (rect.height * rect.height / content_h).max(24.0);
                    let max_offset = content_h - rect.height;
                    let thumb_y = rect.y
                        + (rect.height - thumb_h) * (scroll.scroll_offset / max_offset);
                    fill_rounded_rect(
                        pixmap,
                        rect.x + rect.width - 9.0,
                        thumb_y,
                        5.0,
                        thumb_h,
                        2.5,
                        color::border(),
                        fonts.scale(),
                    );
                }
            } else {
                paint_node(&scroll.child, fonts, boxes, pixmap, index, scroll_y);
            }
        }
        WidgetNode::Spacer => {}
    }
}

/// Dispatches a pointer/wheel event to the leaf widget under the cursor
/// (scroll areas clip hit-testing to their viewport and handle wheel
/// scrolling themselves).
pub fn dispatch_event(
    node: &mut WidgetNode,
    boxes: &[(NodeId, LayoutBox)],
    event: &Event,
    mouse: Point,
    index: &mut usize,
    scroll_y: f32,
) -> WidgetEvent {
    dispatch_node(node, boxes, event, mouse, index, scroll_y)
}

fn dispatch_node(
    node: &mut WidgetNode,
    boxes: &[(NodeId, LayoutBox)],
    event: &Event,
    mouse: Point,
    index: &mut usize,
    scroll_y: f32,
) -> WidgetEvent {
    let my_index = *index;
    *index += 1;

    match node {
        WidgetNode::Leaf(widget) => {
            if let Some((_, box_)) = boxes.get(my_index) {
                let pos = Point::new(box_.position.x, box_.position.y + scroll_y);
                let hit = widget.hit_size(box_.size);
                let rect = Rect::new(pos.x, pos.y, hit.width, hit.height);
                if rect.contains(mouse) {
                    return widget.event(event, pos, box_.size);
                }
            }
            WidgetEvent::None
        }
        WidgetNode::Column(col) => {
            for child in &mut col.children {
                let result = dispatch_node(child, boxes, event, mouse, index, scroll_y);
                if result != WidgetEvent::None {
                    return result;
                }
            }
            WidgetEvent::None
        }
        WidgetNode::Row(row) => {
            for child in &mut row.children {
                let result = dispatch_node(child, boxes, event, mouse, index, scroll_y);
                if result != WidgetEvent::None {
                    return result;
                }
            }
            WidgetEvent::None
        }
        WidgetNode::ScrollArea(scroll) => {
            if let Some((_, box_)) = boxes.get(my_index) {
                let rect = Rect::new(
                    box_.position.x,
                    box_.position.y + scroll_y,
                    box_.size.width,
                    box_.size.height,
                );
                if rect.contains(mouse) {
                    if matches!(event, Event::MouseWheel(_)) {
                        let Event::MouseWheel(delta) = event else {
                            unreachable!()
                        };
                        let content_h = scroll_content_height(boxes, my_index);
                        let max_offset = (content_h - box_.size.height).max(0.0);
                        let new_offset =
                            (scroll.scroll_offset - delta * 48.0).clamp(0.0, max_offset);
                        scroll.scroll_offset = new_offset;
                        if scroll.key != WidgetKey::None {
                            return WidgetEvent::Scrolled(scroll.key.clone(), new_offset);
                        }
                        return WidgetEvent::None;
                    }
                    let child_scroll_y = scroll_y - scroll.scroll_offset;
                    return dispatch_node(
                        &mut scroll.child,
                        boxes,
                        event,
                        mouse,
                        index,
                        child_scroll_y,
                    );
                }
                skip_subtree(&scroll.child, index);
            } else {
                skip_subtree(&scroll.child, index);
            }
            WidgetEvent::None
        }
        WidgetNode::Spacer => WidgetEvent::None,
    }
}

/// Dispatches a keyboard event (`Char`/`KeyDown`) to the widget carrying
/// `focused_key`, wherever it sits in the tree. Pointer position and
/// scroll clipping do not apply.
pub fn dispatch_keyboard(
    node: &mut WidgetNode,
    boxes: &[(NodeId, LayoutBox)],
    event: &Event,
    focused_key: &WidgetKey,
    index: &mut usize,
) -> WidgetEvent {
    let my_index = *index;
    *index += 1;

    match node {
        WidgetNode::Leaf(widget) => {
            if *focused_key != WidgetKey::None && widget.widget_key() == *focused_key {
                let pos = boxes
                    .get(my_index)
                    .map(|(_, b)| b.position)
                    .unwrap_or(Point::new(0.0, 0.0));
                let size = boxes
                    .get(my_index)
                    .map(|(_, b)| b.size)
                    .unwrap_or(Size::new(0.0, 0.0));
                return widget.event(event, pos, size);
            }
            WidgetEvent::None
        }
        WidgetNode::Column(col) => {
            for child in &mut col.children {
                let result = dispatch_keyboard(child, boxes, event, focused_key, index);
                if result != WidgetEvent::None {
                    return result;
                }
            }
            WidgetEvent::None
        }
        WidgetNode::Row(row) => {
            for child in &mut row.children {
                let result = dispatch_keyboard(child, boxes, event, focused_key, index);
                if result != WidgetEvent::None {
                    return result;
                }
            }
            WidgetEvent::None
        }
        WidgetNode::ScrollArea(scroll) => {
            dispatch_keyboard(&mut scroll.child, boxes, event, focused_key, index)
        }
        WidgetNode::Spacer => WidgetEvent::None,
    }
}

fn skip_subtree(node: &WidgetNode, index: &mut usize) {
    *index += 1;
    match node {
        WidgetNode::Leaf(_) | WidgetNode::Spacer => {}
        WidgetNode::Column(col) => {
            for child in &col.children {
                skip_subtree(child, index);
            }
        }
        WidgetNode::Row(row) => {
            for child in &row.children {
                skip_subtree(child, index);
            }
        }
        WidgetNode::ScrollArea(scroll) => {
            skip_subtree(&scroll.child, index);
        }
    }
}
