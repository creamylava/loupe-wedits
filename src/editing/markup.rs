// Copyright (c) 2026 Loupe WEdits contributors
//
// SPDX-License-Identifier: GPL-3.0-or-later

//! Vector markup annotation model with selection, bounds/handle hit-testing,
//! move/resize/recolor operations, blur/pixelate redaction, numbered step stamps,
//! undo/redo history, and Cairo rendering shared between live preview and export.

use crate::deps::*;

/// Active markup tool in the Markup sidebar tab.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, glib::Enum, glib::Variant)]
#[enum_type(name = "LpMarkupTool")]
pub enum MarkupTool {
    #[default]
    Select,
    Pen,
    Pencil,
    Highlighter,
    Eraser,
    ColorPicker,
    Line,
    Arrow,
    Rectangle,
    Ellipse,
    Text,
    Redact,
    StepStamp,
}

impl MarkupTool {
    pub fn default_size(self) -> f64 {
        match self {
            Self::Select => 4.0,
            Self::Pen => 5.0,
            Self::Pencil => 2.5,
            Self::Highlighter => 24.0,
            Self::Eraser => 20.0,
            Self::ColorPicker => 1.0,
            Self::Line | Self::Arrow | Self::Rectangle | Self::Ellipse => 4.0,
            Self::Text => 32.0,
            Self::Redact => 14.0,
            Self::StepStamp => 26.0,
        }
    }

    pub fn default_opacity(self) -> f64 {
        match self {
            Self::Highlighter => 0.42,
            Self::Pencil => 0.78,
            _ => 1.0,
        }
    }

    pub fn is_freehand(self) -> bool {
        matches!(self, Self::Pen | Self::Pencil | Self::Highlighter)
    }

    pub fn is_shape(self) -> bool {
        matches!(
            self,
            Self::Line | Self::Arrow | Self::Rectangle | Self::Ellipse | Self::Redact
        )
    }
}

/// Corner resize handles on a selected annotation's dashed bounding box.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HandleKind {
    TopLeft,
    TopRight,
    BottomRight,
    BottomLeft,
}

/// RGBA color in 0.0..=1.0 range.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StrokeColor {
    pub r: f64,
    pub g: f64,
    pub b: f64,
    pub a: f64,
}

impl Default for StrokeColor {
    fn default() -> Self {
        Self::new(0.91, 0.19, 0.25, 1.0)
    }
}

impl StrokeColor {
    pub const fn new(r: f64, g: f64, b: f64, a: f64) -> Self {
        Self { r, g, b, a }
    }

    pub fn from_rgba(rgba: &gdk::RGBA) -> Self {
        Self {
            r: rgba.red() as f64,
            g: rgba.green() as f64,
            b: rgba.blue() as f64,
            a: rgba.alpha() as f64,
        }
    }

    pub fn to_rgba(self) -> gdk::RGBA {
        gdk::RGBA::new(self.r as f32, self.g as f32, self.b as f32, self.a as f32)
    }

    pub fn to_hex(self) -> String {
        format!(
            "#{:02X}{:02X}{:02X}",
            (self.r.clamp(0.0, 1.0) * 255.0).round() as u8,
            (self.g.clamp(0.0, 1.0) * 255.0).round() as u8,
            (self.b.clamp(0.0, 1.0) * 255.0).round() as u8,
        )
    }

    pub fn to_rgb_tuple(self) -> (u8, u8, u8) {
        (
            (self.r.clamp(0.0, 1.0) * 255.0).round() as u8,
            (self.g.clamp(0.0, 1.0) * 255.0).round() as u8,
            (self.b.clamp(0.0, 1.0) * 255.0).round() as u8,
        )
    }

    pub fn to_hsl_tuple(self) -> (u16, u8, u8) {
        let r = self.r.clamp(0.0, 1.0);
        let g = self.g.clamp(0.0, 1.0);
        let b = self.b.clamp(0.0, 1.0);
        let max = r.max(g).max(b);
        let min = r.min(g).min(b);
        let l = (max + min) * 0.5;
        let d = max - min;
        if d.abs() < 1e-6 {
            return (0, 0, (l * 100.0).round() as u8);
        }
        let s = if l > 0.5 {
            d / (2.0 - max - min)
        } else {
            d / (max + min)
        };
        let h = if (max - r).abs() < 1e-6 {
            (g - b) / d + if g < b { 6.0 } else { 0.0 }
        } else if (max - g).abs() < 1e-6 {
            (b - r) / d + 2.0
        } else {
            (r - g) / d + 4.0
        };
        (
            (h * 60.0).round() as u16 % 360,
            (s * 100.0).round() as u8,
            (l * 100.0).round() as u8,
        )
    }
}

/// Axis-aligned bounding box in image coordinates `(x, y, width, height)`.
#[derive(Debug, Clone, Copy)]
pub struct ImageRect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

impl ImageRect {
    pub fn contains(&self, px: f64, py: f64, pad: f64) -> bool {
        px >= self.x - pad
            && px <= self.x + self.w + pad
            && py >= self.y - pad
            && py <= self.y + self.h + pad
    }

    pub fn corners(&self) -> [(HandleKind, (f64, f64)); 4] {
        [
            (HandleKind::TopLeft, (self.x, self.y)),
            (HandleKind::TopRight, (self.x + self.w, self.y)),
            (HandleKind::BottomRight, (self.x + self.w, self.y + self.h)),
            (HandleKind::BottomLeft, (self.x, self.y + self.h)),
        ]
    }
}

/// A single vector annotation stored in image-pixel coordinates.
#[derive(Debug, Clone)]
pub enum Annotation {
    Freehand {
        tool: MarkupTool,
        points: Vec<(f64, f64)>,
        color: StrokeColor,
        size: f64,
        opacity: f64,
    },
    Shape {
        tool: MarkupTool,
        start: (f64, f64),
        end: (f64, f64),
        color: StrokeColor,
        size: f64,
        opacity: f64,
        filled: bool,
    },
    Text {
        pos: (f64, f64),
        text: String,
        color: StrokeColor,
        font_size: f64,
        opacity: f64,
    },
    Redact {
        start: (f64, f64),
        end: (f64, f64),
        block_size: f64,
    },
    StepStamp {
        pos: (f64, f64),
        number: u32,
        color: StrokeColor,
        radius: f64,
        opacity: f64,
    },
}

impl Annotation {
    /// Tight axis-aligned bounding box in image coordinates.
    pub fn bounds(&self) -> ImageRect {
        match self {
            Self::Freehand { points, size, .. } => {
                if points.is_empty() {
                    return ImageRect {
                        x: 0.0,
                        y: 0.0,
                        w: 0.0,
                        h: 0.0,
                    };
                }
                let mut min_x = f64::INFINITY;
                let mut min_y = f64::INFINITY;
                let mut max_x = f64::NEG_INFINITY;
                let mut max_y = f64::NEG_INFINITY;
                for &(x, y) in points {
                    min_x = min_x.min(x);
                    min_y = min_y.min(y);
                    max_x = max_x.max(x);
                    max_y = max_y.max(y);
                }
                let pad = (*size * 0.5).max(4.0);
                ImageRect {
                    x: min_x - pad,
                    y: min_y - pad,
                    w: (max_x - min_x + pad * 2.0).max(8.0),
                    h: (max_y - min_y + pad * 2.0).max(8.0),
                }
            }
            Self::Shape {
                start, end, size, ..
            } => {
                let pad = (*size * 0.5).max(4.0);
                let x = start.0.min(end.0) - pad;
                let y = start.1.min(end.1) - pad;
                let w = ((end.0 - start.0).abs() + pad * 2.0).max(12.0);
                let h = ((end.1 - start.1).abs() + pad * 2.0).max(12.0);
                ImageRect { x, y, w, h }
            }
            Self::Redact { start, end, .. } => {
                let x = start.0.min(end.0);
                let y = start.1.min(end.1);
                let w = (end.0 - start.0).abs().max(8.0);
                let h = (end.1 - start.1).abs().max(8.0);
                ImageRect { x, y, w, h }
            }
            Self::Text {
                pos,
                text,
                font_size,
                ..
            } => {
                let max_chars = text
                    .lines()
                    .map(|l| l.chars().count())
                    .max()
                    .unwrap_or(1)
                    .max(1);
                let n_lines = text.lines().count().max(1);
                let w = (max_chars as f64 * font_size * 0.62).max(*font_size * 1.2);
                let h = n_lines as f64 * font_size * 1.25;
                ImageRect {
                    x: pos.0 - 4.0,
                    y: pos.1 - font_size - 2.0,
                    w: w + 8.0,
                    h: h + 6.0,
                }
            }
            Self::StepStamp { pos, radius, .. } => ImageRect {
                x: pos.0 - *radius,
                y: pos.1 - *radius,
                w: *radius * 2.0,
                h: *radius * 2.0,
            },
        }
    }

    pub fn translate(&mut self, dx: f64, dy: f64) {
        match self {
            Self::Freehand { points, .. } => {
                for p in points.iter_mut() {
                    p.0 += dx;
                    p.1 += dy;
                }
            }
            Self::Shape { start, end, .. } | Self::Redact { start, end, .. } => {
                start.0 += dx;
                start.1 += dy;
                end.0 += dx;
                end.1 += dy;
            }
            Self::Text { pos, .. } | Self::StepStamp { pos, .. } => {
                pos.0 += dx;
                pos.1 += dy;
            }
        }
    }

    /// Resizes annotation cleanly by dragging `handle` from `initial` snapshot to delta `(dx, dy)`.
    pub fn resize_from(&mut self, initial: &Annotation, handle: HandleKind, dx: f64, dy: f64) {
        let ib = initial.bounds();
        let (ax, ay, old_w, old_h) = match handle {
            HandleKind::TopLeft => (ib.x + ib.w, ib.y + ib.h, -ib.w, -ib.h),
            HandleKind::TopRight => (ib.x, ib.y + ib.h, ib.w, -ib.h),
            HandleKind::BottomRight => (ib.x, ib.y, ib.w, ib.h),
            HandleKind::BottomLeft => (ib.x + ib.w, ib.y, -ib.w, ib.h),
        };
        let new_w = old_w + dx;
        let new_h = old_h + dy;
        let sx = (new_w / old_w.copysign(old_w.abs().max(1.0))).clamp(0.15, 12.0);
        let sy = (new_h / old_h.copysign(old_h.abs().max(1.0))).clamp(0.15, 12.0);
        let s_avg = ((sx + sy) * 0.5).clamp(0.18, 12.0);

        match (self, initial) {
            (
                Self::Text {
                    pos, font_size, ..
                },
                Annotation::Text {
                    pos: ipos,
                    font_size: ifont,
                    ..
                },
            ) => {
                *font_size = (ifont * s_avg).clamp(8.0, 420.0);
                let new_dx = match handle {
                    HandleKind::TopLeft | HandleKind::BottomLeft => (ib.x + ib.w) - (ipos.0 - 4.0),
                    _ => ipos.0 - ax,
                };
                match handle {
                    HandleKind::TopLeft | HandleKind::BottomLeft => {
                        pos.0 = ax - new_dx * s_avg;
                    }
                    _ => pos.0 = ipos.0,
                }
                match handle {
                    HandleKind::TopLeft | HandleKind::TopRight => {
                        pos.1 = (ib.y + ib.h) - ((ib.y + ib.h) - ipos.1) * s_avg;
                    }
                    _ => pos.1 = ipos.1 + (*font_size - *ifont),
                }
            }
            (
                Self::StepStamp { pos, radius, .. },
                Annotation::StepStamp {
                    pos: ipos,
                    radius: irad,
                    ..
                },
            ) => {
                *radius = (irad * s_avg).clamp(8.0, 260.0);
                pos.0 = ipos.0 + dx * 0.5;
                pos.1 = ipos.1 + dy * 0.5;
            }
            (
                Self::Freehand { points, size, .. },
                Annotation::Freehand {
                    points: ipoints,
                    size: isize,
                    ..
                },
            ) => {
                for (p, ip) in points.iter_mut().zip(ipoints.iter()) {
                    p.0 = ax + (ip.0 - ax) * sx;
                    p.1 = ay + (ip.1 - ay) * sy;
                }
                *size = (isize * s_avg).clamp(1.0, 200.0);
            }
            (
                Self::Shape { start, end, .. },
                Annotation::Shape {
                    start: istart,
                    end: iend,
                    ..
                },
            )
            | (
                Self::Redact { start, end, .. },
                Annotation::Redact {
                    start: istart,
                    end: iend,
                    ..
                },
            ) => {
                start.0 = ax + (istart.0 - ax) * sx;
                start.1 = ay + (istart.1 - ay) * sy;
                end.0 = ax + (iend.0 - ax) * sx;
                end.1 = ay + (iend.1 - ay) * sy;
            }
            _ => {}
        }
    }

    pub fn set_color(&mut self, c: StrokeColor) {
        match self {
            Self::Freehand { color, .. }
            | Self::Shape { color, .. }
            | Self::Text { color, .. }
            | Self::StepStamp { color, .. } => *color = c,
            Self::Redact { .. } => {}
        }
    }

    pub fn set_opacity(&mut self, op: f64) {
        match self {
            Self::Freehand { opacity, .. }
            | Self::Shape { opacity, .. }
            | Self::Text { opacity, .. }
            | Self::StepStamp { opacity, .. } => *opacity = op.clamp(0.05, 1.0),
            Self::Redact { .. } => {}
        }
    }

    pub fn set_size(&mut self, new_size: f64) {
        match self {
            Self::Freehand { size, .. } | Self::Shape { size, .. } => *size = new_size.max(1.0),
            Self::Text { font_size, .. } => *font_size = new_size.max(8.0),
            Self::StepStamp { radius, .. } => *radius = new_size.max(8.0),
            Self::Redact { block_size, .. } => *block_size = new_size.clamp(4.0, 80.0),
        }
    }

    pub fn set_filled(&mut self, fill: bool) {
        if let Self::Shape { filled, .. } = self {
            *filled = fill;
        }
    }

    pub fn color(&self) -> Option<StrokeColor> {
        match self {
            Self::Freehand { color, .. }
            | Self::Shape { color, .. }
            | Self::Text { color, .. }
            | Self::StepStamp { color, .. } => Some(*color),
            Self::Redact { .. } => None,
        }
    }

    /// Returns true if `(px, py)` in image coordinates hits this annotation within `radius`.
    pub fn hit_test(&self, px: f64, py: f64, radius: f64) -> bool {
        match self {
            Self::Freehand { points, size, .. } => {
                let tol = radius + size * 0.5;
                if points.len() == 1 {
                    return dist(px, py, points[0].0, points[0].1) <= tol;
                }
                points
                    .windows(2)
                    .any(|w| point_to_segment_dist(px, py, w[0], w[1]) <= tol)
            }
            Self::Shape {
                tool,
                start,
                end,
                size,
                filled,
                ..
            } => {
                let tol = radius + size * 0.5;
                match tool {
                    MarkupTool::Line | MarkupTool::Arrow => {
                        point_to_segment_dist(px, py, *start, *end) <= tol
                    }
                    MarkupTool::Rectangle => {
                        let x0 = start.0.min(end.0);
                        let x1 = start.0.max(end.0);
                        let y0 = start.1.min(end.1);
                        let y1 = start.1.max(end.1);
                        if *filled && px >= x0 - radius && px <= x1 + radius && py >= y0 - radius && py <= y1 + radius {
                            return true;
                        }
                        let edges = [
                            ((x0, y0), (x1, y0)),
                            ((x1, y0), (x1, y1)),
                            ((x1, y1), (x0, y1)),
                            ((x0, y1), (x0, y0)),
                        ];
                        edges
                            .iter()
                            .any(|(a, b)| point_to_segment_dist(px, py, *a, *b) <= tol)
                    }
                    MarkupTool::Ellipse => {
                        let cx = (start.0 + end.0) * 0.5;
                        let cy = (start.1 + end.1) * 0.5;
                        let rx = ((end.0 - start.0).abs() * 0.5).max(1.0);
                        let ry = ((end.1 - start.1).abs() * 0.5).max(1.0);
                        let nx = (px - cx) / rx;
                        let ny = (py - cy) / ry;
                        let d = (nx * nx + ny * ny).sqrt();
                        if *filled && d <= 1.0 + radius / rx.min(ry) {
                            return true;
                        }
                        let norm_tol = tol / rx.min(ry);
                        (d - 1.0).abs() <= norm_tol.max(0.18)
                    }
                    _ => false,
                }
            }
            Self::Redact { start, end, .. } => {
                let x0 = start.0.min(end.0);
                let x1 = start.0.max(end.0);
                let y0 = start.1.min(end.1);
                let y1 = start.1.max(end.1);
                px >= x0 - radius && px <= x1 + radius && py >= y0 - radius && py <= y1 + radius
            }
            Self::Text { .. } => self.bounds().contains(px, py, radius),
            Self::StepStamp { pos, radius: r, .. } => dist(px, py, pos.0, pos.1) <= *r + radius,
        }
    }
}

/// Undo/redo-capable collection of annotations.
#[derive(Debug, Default, Clone)]
pub struct MarkupState {
    annotations: Vec<Annotation>,
    undo_stack: Vec<Vec<Annotation>>,
    redo_stack: Vec<Vec<Annotation>>,
    next_stamp: u32,
}

impl MarkupState {
    pub fn annotations(&self) -> &[Annotation] {
        &self.annotations
    }

    pub fn annotations_mut(&mut self) -> &mut [Annotation] {
        &mut self.annotations
    }

    pub fn is_empty(&self) -> bool {
        self.annotations.is_empty()
    }

    pub fn can_undo(&self) -> bool {
        !self.undo_stack.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo_stack.is_empty()
    }

    pub fn next_stamp_number(&mut self) -> u32 {
        self.next_stamp = self.next_stamp.saturating_add(1).max(1);
        self.next_stamp
    }

    pub fn peek_next_stamp(&self) -> u32 {
        self.next_stamp.saturating_add(1).max(1)
    }

    pub fn reset_stamp_counter(&mut self) {
        self.next_stamp = 0;
    }

    pub fn save_undo_snapshot(&mut self) {
        self.undo_stack.push(self.annotations.clone());
        if self.undo_stack.len() > 64 {
            self.undo_stack.remove(0);
        }
        self.redo_stack.clear();
    }

    pub fn push(&mut self, annotation: Annotation) -> usize {
        self.save_undo_snapshot();
        self.annotations.push(annotation);
        self.annotations.len() - 1
    }

    pub fn remove(&mut self, idx: usize) -> bool {
        if idx >= self.annotations.len() {
            return false;
        }
        self.save_undo_snapshot();
        self.annotations.remove(idx);
        true
    }

    pub fn hit_topmost(&self, px: f64, py: f64, radius: f64) -> Option<usize> {
        self.annotations
            .iter()
            .enumerate()
            .rev()
            .find(|(_, a)| a.hit_test(px, py, radius))
            .map(|(i, _)| i)
    }

    pub fn erase_at(&mut self, px: f64, py: f64, radius: f64, snapshot_if_hit: bool) -> bool {
        let hit = self.annotations.iter().any(|a| a.hit_test(px, py, radius));
        if !hit {
            return false;
        }
        if snapshot_if_hit {
            self.save_undo_snapshot();
        }
        self.annotations.retain(|a| !a.hit_test(px, py, radius));
        true
    }

    pub fn undo(&mut self) -> bool {
        if let Some(prev) = self.undo_stack.pop() {
            self.redo_stack
                .push(std::mem::replace(&mut self.annotations, prev));
            true
        } else {
            false
        }
    }

    pub fn redo(&mut self) -> bool {
        if let Some(next) = self.redo_stack.pop() {
            self.undo_stack
                .push(std::mem::replace(&mut self.annotations, next));
            true
        } else {
            false
        }
    }

    pub fn clear(&mut self) -> bool {
        if self.annotations.is_empty() {
            return false;
        }
        self.save_undo_snapshot();
        self.annotations.clear();
        true
    }

    pub fn reset_all(&mut self) {
        self.annotations.clear();
        self.undo_stack.clear();
        self.redo_stack.clear();
        self.next_stamp = 0;
    }
}

/// Applies real mosaic pixelation to all `Annotation::Redact` regions directly on straight RGBA8 pixels.
pub fn apply_redactions_rgba(width: u32, height: u32, rgba: &mut [u8], annotations: &[Annotation]) {
    let w = width as i32;
    let h = height as i32;
    if w <= 0 || h <= 0 {
        return;
    }
    for ann in annotations {
        let Annotation::Redact {
            start,
            end,
            block_size,
        } = ann
        else {
            continue;
        };
        let x0 = start.0.min(end.0).floor().clamp(0.0, (w - 1) as f64) as i32;
        let x1 = start.0.max(end.0).ceil().clamp(0.0, w as f64) as i32;
        let y0 = start.1.min(end.1).floor().clamp(0.0, (h - 1) as f64) as i32;
        let y1 = start.1.max(end.1).ceil().clamp(0.0, h as f64) as i32;
        let bs = (*block_size).round().clamp(4.0, 80.0) as i32;

        let mut by = y0;
        while by < y1 {
            let ey = (by + bs).min(y1);
            let mut bx = x0;
            while bx < x1 {
                let ex = (bx + bs).min(x1);
                let mut sr = 0u64;
                let mut sg = 0u64;
                let mut sb = 0u64;
                let mut sa = 0u64;
                let mut cnt = 0u64;
                for y in by..ey {
                    let row = (y * w * 4) as usize;
                    for x in bx..ex {
                        let i = row + (x * 4) as usize;
                        sr += rgba[i] as u64;
                        sg += rgba[i + 1] as u64;
                        sb += rgba[i + 2] as u64;
                        sa += rgba[i + 3] as u64;
                        cnt += 1;
                    }
                }
                if cnt > 0 {
                    let r = (sr / cnt) as u8;
                    let g = (sg / cnt) as u8;
                    let b = (sb / cnt) as u8;
                    let a = (sa / cnt) as u8;
                    for y in by..ey {
                        let row = (y * w * 4) as usize;
                        for x in bx..ex {
                            let i = row + (x * 4) as usize;
                            rgba[i] = r;
                            rgba[i + 1] = g;
                            rgba[i + 2] = b;
                            rgba[i + 3] = a;
                        }
                    }
                }
                bx += bs;
            }
            by += bs;
        }
    }
}

/// Renders annotations onto a Cairo context.
/// When `draw_redact_preview` is true (live overlay), redaction regions draw a frosted mosaic preview;
/// during full-res export, `apply_redactions_rgba` handles pixelation losslessly on the buffer first.
pub fn draw_annotations(
    cr: &cairo::Context,
    annotations: &[Annotation],
    active: Option<&Annotation>,
    offset_x: f64,
    offset_y: f64,
    scale: f64,
    draw_redact_preview: bool,
) {
    let _ = cr.save();
    cr.translate(offset_x, offset_y);
    cr.scale(scale, scale);

    for ann in annotations {
        draw_single(cr, ann, draw_redact_preview);
    }
    if let Some(ann) = active {
        draw_single(cr, ann, draw_redact_preview);
    }

    let _ = cr.restore();
}

/// Draws a Photoshop-style dashed bounding box with 4 corner resize handles around `rect`.
pub fn draw_selection_box(
    cr: &cairo::Context,
    rect: ImageRect,
    offset_x: f64,
    offset_y: f64,
    scale: f64,
) {
    let x = offset_x + rect.x * scale;
    let y = offset_y + rect.y * scale;
    let w = rect.w * scale;
    let h = rect.h * scale;

    let _ = cr.save();
    // Dark backing dash for contrast on light images
    cr.set_line_width(1.5);
    cr.set_dash(&[5.0, 4.0], 0.0);
    cr.set_source_rgba(0.0, 0.0, 0.0, 0.72);
    cr.rectangle(x, y, w, h);
    let _ = cr.stroke();

    // Bright marching-ant style white dash offset over it
    cr.set_dash(&[5.0, 4.0], 4.5);
    cr.set_source_rgba(1.0, 1.0, 1.0, 0.96);
    cr.rectangle(x, y, w, h);
    let _ = cr.stroke();

    // Corner resize handles
    cr.set_dash(&[], 0.0);
    let hs = 9.0;
    let corners = [(x, y), (x + w, y), (x + w, y + h), (x, y + h)];
    for (cx, cy) in corners {
        cr.set_source_rgba(1.0, 1.0, 1.0, 0.98);
        cr.rectangle(cx - hs * 0.5, cy - hs * 0.5, hs, hs);
        let _ = cr.fill_preserve();
        cr.set_source_rgba(0.15, 0.45, 0.95, 1.0);
        cr.set_line_width(1.5);
        let _ = cr.stroke();
    }
    let _ = cr.restore();
}

fn draw_single(cr: &cairo::Context, annotation: &Annotation, draw_redact_preview: bool) {
    let _ = cr.save();
    match annotation {
        Annotation::Freehand {
            tool,
            points,
            color,
            size,
            opacity,
        } => {
            if points.is_empty() {
                let _ = cr.restore();
                return;
            }
            let alpha = (color.a * opacity).clamp(0.0, 1.0);
            cr.set_source_rgba(color.r, color.g, color.b, alpha);
            cr.set_line_width((*size).max(0.5));
            cr.set_line_join(cairo::LineJoin::Round);

            match tool {
                MarkupTool::Highlighter => {
                    cr.set_line_cap(cairo::LineCap::Square);
                    cr.set_operator(cairo::Operator::Multiply);
                }
                _ => {
                    cr.set_line_cap(cairo::LineCap::Round);
                }
            }

            if points.len() == 1 {
                let p = points[0];
                cr.arc(p.0, p.1, (*size * 0.5).max(0.5), 0.0, std::f64::consts::TAU);
                let _ = cr.fill();
            } else {
                cr.move_to(points[0].0, points[0].1);
                if points.len() == 2 {
                    cr.line_to(points[1].0, points[1].1);
                } else {
                    for i in 1..(points.len() - 1) {
                        let p0 = points[i];
                        let p1 = points[i + 1];
                        let mx = (p0.0 + p1.0) * 0.5;
                        let my = (p0.1 + p1.1) * 0.5;
                        cr.curve_to(p0.0, p0.1, p0.0, p0.1, mx, my);
                    }
                    let last = points[points.len() - 1];
                    cr.line_to(last.0, last.1);
                }
                let _ = cr.stroke();
            }
        }
        Annotation::Shape {
            tool,
            start,
            end,
            color,
            size,
            opacity,
            filled,
        } => {
            let alpha = (color.a * opacity).clamp(0.0, 1.0);
            cr.set_source_rgba(color.r, color.g, color.b, alpha);
            cr.set_line_width((*size).max(0.5));
            cr.set_line_cap(cairo::LineCap::Round);
            cr.set_line_join(cairo::LineJoin::Round);

            match tool {
                MarkupTool::Line => {
                    cr.move_to(start.0, start.1);
                    cr.line_to(end.0, end.1);
                    let _ = cr.stroke();
                }
                MarkupTool::Arrow => {
                    cr.move_to(start.0, start.1);
                    cr.line_to(end.0, end.1);
                    let _ = cr.stroke();

                    let dx = end.0 - start.0;
                    let dy = end.1 - start.1;
                    let len = (dx * dx + dy * dy).sqrt();
                    if len > 2.0 {
                        let angle = dy.atan2(dx);
                        let head_len = (*size * 4.2).max(14.0).min(len * 0.6);
                        let spread = 0.45f64;
                        let p1x = end.0 - head_len * (angle - spread).cos();
                        let p1y = end.1 - head_len * (angle - spread).sin();
                        let p2x = end.0 - head_len * (angle + spread).cos();
                        let p2y = end.1 - head_len * (angle + spread).sin();
                        cr.move_to(p1x, p1y);
                        cr.line_to(end.0, end.1);
                        cr.line_to(p2x, p2y);
                        let _ = cr.stroke();
                    }
                }
                MarkupTool::Rectangle => {
                    let x = start.0.min(end.0);
                    let y = start.1.min(end.1);
                    let w = (end.0 - start.0).abs();
                    let h = (end.1 - start.1).abs();
                    cr.rectangle(x, y, w, h);
                    if *filled {
                        cr.set_source_rgba(color.r, color.g, color.b, alpha * 0.35);
                        let _ = cr.fill_preserve();
                        cr.set_source_rgba(color.r, color.g, color.b, alpha);
                    }
                    let _ = cr.stroke();
                }
                MarkupTool::Ellipse => {
                    let cx = (start.0 + end.0) * 0.5;
                    let cy = (start.1 + end.1) * 0.5;
                    let rx = (end.0 - start.0).abs() * 0.5;
                    let ry = (end.1 - start.1).abs() * 0.5;
                    if rx > 0.5 && ry > 0.5 {
                        cr.translate(cx, cy);
                        cr.scale(rx, ry);
                        cr.arc(0.0, 0.0, 1.0, 0.0, std::f64::consts::TAU);
                        let _ = cr.restore();
                        let _ = cr.save();
                        if *filled {
                            cr.set_source_rgba(color.r, color.g, color.b, alpha * 0.35);
                            let _ = cr.fill_preserve();
                        }
                        cr.set_source_rgba(color.r, color.g, color.b, alpha);
                        cr.set_line_width((*size).max(0.5));
                        let _ = cr.stroke();
                    }
                }
                _ => {}
            }
        }
        Annotation::Redact {
            start,
            end,
            block_size,
        } => {
            if draw_redact_preview {
                let x = start.0.min(end.0);
                let y = start.1.min(end.1);
                let w = (end.0 - start.0).abs();
                let h = (end.1 - start.1).abs();
                let bs = (*block_size).max(6.0);
                cr.rectangle(x, y, w, h);
                cr.clip();
                let mut by = y;
                let mut row_i = 0u32;
                while by < y + h {
                    let mut bx = x;
                    let mut col_i = 0u32;
                    while bx < x + w {
                        let checker = (row_i + col_i) % 2 == 0;
                        if checker {
                            cr.set_source_rgba(0.16, 0.16, 0.19, 0.88);
                        } else {
                            cr.set_source_rgba(0.28, 0.28, 0.32, 0.88);
                        }
                        cr.rectangle(bx, by, bs, bs);
                        let _ = cr.fill();
                        bx += bs;
                        col_i += 1;
                    }
                    by += bs;
                    row_i += 1;
                }
                cr.set_source_rgba(1.0, 1.0, 1.0, 0.45);
                cr.set_line_width(1.5);
                cr.rectangle(x, y, w, h);
                let _ = cr.stroke();
            }
        }
        Annotation::Text {
            pos,
            text,
            color,
            font_size,
            opacity,
        } => {
            if !text.is_empty() {
                let alpha = (color.a * opacity).clamp(0.0, 1.0);
                cr.select_font_face("Sans", cairo::FontSlant::Normal, cairo::FontWeight::Bold);
                cr.set_font_size((*font_size).max(8.0));

                let mut y = pos.1;
                for line in text.lines() {
                    cr.set_source_rgba(0.0, 0.0, 0.0, alpha * 0.48);
                    cr.move_to(pos.0 + 1.5, y + 1.5);
                    let _ = cr.show_text(line);

                    cr.set_source_rgba(color.r, color.g, color.b, alpha);
                    cr.move_to(pos.0, y);
                    let _ = cr.show_text(line);
                    y += font_size * 1.25;
                }
            }
        }
        Annotation::StepStamp {
            pos,
            number,
            color,
            radius,
            opacity,
        } => {
            let alpha = (color.a * opacity).clamp(0.0, 1.0);
            let r = (*radius).max(8.0);

            // Drop shadow
            cr.set_source_rgba(0.0, 0.0, 0.0, alpha * 0.35);
            cr.arc(pos.0 + 1.5, pos.1 + 2.0, r, 0.0, std::f64::consts::TAU);
            let _ = cr.fill();

            // Filled badge
            cr.set_source_rgba(color.r, color.g, color.b, alpha);
            cr.arc(pos.0, pos.1, r, 0.0, std::f64::consts::TAU);
            let _ = cr.fill_preserve();

            // Crisp white outline
            cr.set_source_rgba(1.0, 1.0, 1.0, alpha * 0.95);
            cr.set_line_width((r * 0.12).max(1.5));
            let _ = cr.stroke();

            // Centered number (auto-contrast dark vs white ink)
            let lum = 0.299 * color.r + 0.587 * color.g + 0.114 * color.b;
            if lum > 0.62 {
                cr.set_source_rgba(0.08, 0.08, 0.10, alpha);
            } else {
                cr.set_source_rgba(1.0, 1.0, 1.0, alpha);
            }
            cr.select_font_face("Sans", cairo::FontSlant::Normal, cairo::FontWeight::Bold);
            cr.set_font_size(r * 1.15);
            let label = number.to_string();
            if let Ok(ext) = cr.text_extents(&label) {
                cr.move_to(
                    pos.0 - ext.width() * 0.5 - ext.x_bearing(),
                    pos.1 - ext.height() * 0.5 - ext.y_bearing(),
                );
                let _ = cr.show_text(&label);
            }
        }
    }
    let _ = cr.restore();
}

fn dist(x0: f64, y0: f64, x1: f64, y1: f64) -> f64 {
    ((x1 - x0).powi(2) + (y1 - y0).powi(2)).sqrt()
}

fn point_to_segment_dist(px: f64, py: f64, a: (f64, f64), b: (f64, f64)) -> f64 {
    let dx = b.0 - a.0;
    let dy = b.1 - a.1;
    let len_sq = dx * dx + dy * dy;
    if len_sq <= 1e-6 {
        return dist(px, py, a.0, a.1);
    }
    let t = (((px - a.0) * dx + (py - a.1) * dy) / len_sq).clamp(0.0, 1.0);
    let proj_x = a.0 + t * dx;
    let proj_y = a.1 + t * dy;
    dist(px, py, proj_x, proj_y)
}

/// Default Windows Photos-inspired markup color palette.
pub const PRESET_COLORS: &[StrokeColor] = &[
    StrokeColor::new(0.91, 0.19, 0.25, 1.0), // Red
    StrokeColor::new(0.98, 0.50, 0.12, 1.0), // Orange
    StrokeColor::new(1.00, 0.85, 0.16, 1.0), // Yellow
    StrokeColor::new(0.20, 0.78, 0.35, 1.0), // Green
    StrokeColor::new(0.20, 0.65, 0.98, 1.0), // Blue
    StrokeColor::new(0.68, 0.38, 0.96, 1.0), // Purple
    StrokeColor::new(1.00, 1.00, 1.00, 1.0), // White
    StrokeColor::new(0.08, 0.08, 0.10, 1.0), // Black
];
