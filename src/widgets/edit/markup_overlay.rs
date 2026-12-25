// Copyright (c) 2026 Loupe WEdits contributors
//
// SPDX-License-Identifier: GPL-3.0-or-later

//! Interactive Cairo drawing overlay for vector markup annotations,
//! Photoshop-style dashed selection/move/resize box (including Text auto-select),
//! pinned exact-pixel Color Picker, mosaic Redact tool, numbered Step Stamps,
//! and Rule-of-Thirds grid overlay for Adjust/Straighten.

use std::cell::{Cell, OnceCell, RefCell};
use std::sync::LazyLock;

use adw::prelude::*;
use adw::subclass::prelude::*;
use glib::subclass::Signal;

use crate::deps::*;
use crate::editing::markup::{
    Annotation, HandleKind, MarkupState, MarkupTool, StrokeColor, draw_annotations,
    draw_selection_box,
};
use crate::widgets::LpImage;

#[derive(Debug, Clone)]
enum DragMode {
    Draw,
    Erase,
    MoveSelected {
        idx: usize,
        initial: Annotation,
    },
    ResizeSelected {
        idx: usize,
        handle: HandleKind,
        initial: Annotation,
    },
}

mod imp {
    use super::*;

    #[derive(Debug, Default)]
    pub struct LpEditMarkupOverlay {
        pub(super) image: OnceCell<LpImage>,
        pub(super) state: RefCell<MarkupState>,
        pub(super) active: RefCell<Option<Annotation>>,
        pub(super) selected_idx: Cell<Option<usize>>,
        pub(super) tool: Cell<MarkupTool>,
        pub(super) color: Cell<StrokeColor>,
        pub(super) brush_size: Cell<f64>,
        pub(super) opacity: Cell<f64>,
        pub(super) fill_shapes: Cell<bool>,
        pub(super) interactive: Cell<bool>,
        pub(super) show_grid: Cell<bool>,
        pub(super) compare_original: Cell<bool>,
        pub(super) drag_start_img: Cell<Option<(f64, f64)>>,
        pub(super) drag_mode: RefCell<Option<DragMode>>,
        pub(super) erased_this_drag: Cell<bool>,
        pub(super) hover_widget: Cell<Option<(f64, f64)>>,
        pub(super) hovered_color: Cell<Option<StrokeColor>>,
        /// Pinned Color Picker circle (stays right where clicked so user can move cursor to copy).
        pub(super) pinned_picker: Cell<Option<((f64, f64), StrokeColor)>>,
        /// Cached rendered image pixels (displayed size) for real live Pixelate/Redact preview.
        pub(super) redact_source: RefCell<Option<(u32, u32, Vec<u8>)>>,
        pub(super) text_popover: RefCell<Option<gtk::Popover>>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for LpEditMarkupOverlay {
        const NAME: &'static str = "LpEditMarkupOverlay";
        type Type = super::LpEditMarkupOverlay;
        type ParentType = gtk::DrawingArea;
    }

    impl ObjectImpl for LpEditMarkupOverlay {
        fn signals() -> &'static [Signal] {
            static SIGNALS: LazyLock<Vec<Signal>> = LazyLock::new(|| {
                vec![
                    Signal::builder("state-changed").build(),
                    Signal::builder("selection-changed")
                        .param_types([bool::static_type()])
                        .build(),
                    Signal::builder("color-picked")
                        .param_types([gdk::RGBA::static_type()])
                        .build(),
                    Signal::builder("color-hovered")
                        .param_types([gdk::RGBA::static_type()])
                        .build(),
                ]
            });
            SIGNALS.as_ref()
        }

        fn constructed(&self) {
            self.parent_constructed();
            let obj = self.obj();

            self.tool.set(MarkupTool::Pen);
            self.color.set(StrokeColor::new(0.91, 0.19, 0.25, 1.0));
            self.brush_size.set(MarkupTool::Pen.default_size());
            self.opacity.set(MarkupTool::Pen.default_opacity());
            self.interactive.set(false);
            obj.set_can_target(false);
            obj.set_focusable(true);
            obj.set_hexpand(true);
            obj.set_vexpand(true);

            // Cairo draw callback
            obj.set_draw_func(glib::clone!(
                #[weak]
                obj,
                move |_, cr, _width, _height| {
                    obj.imp().draw(cr);
                }
            ));

            // Keyboard controller for Delete/Backspace/Escape on selected annotation
            let key_ctrl = gtk::EventControllerKey::new();
            key_ctrl.connect_key_pressed(glib::clone!(
                #[weak]
                obj,
                #[upgrade_or]
                glib::Propagation::Proceed,
                move |_, key, _, _| {
                    let imp = obj.imp();
                    if !imp.interactive.get() {
                        return glib::Propagation::Proceed;
                    }
                    match key {
                        gdk::Key::Delete | gdk::Key::BackSpace => {
                            if let Some(idx) = imp.selected_idx.get() {
                                if imp.state.borrow_mut().remove(idx) {
                                    imp.set_selected(None);
                                    obj.emit_by_name::<()>("state-changed", &[]);
                                    obj.queue_draw();
                                    return glib::Propagation::Stop;
                                }
                            }
                        }
                        gdk::Key::Escape => {
                            if imp.selected_idx.get().is_some() {
                                imp.set_selected(None);
                                obj.queue_draw();
                                return glib::Propagation::Stop;
                            }
                        }
                        _ => {}
                    }
                    glib::Propagation::Proceed
                }
            ));
            obj.add_controller(key_ctrl);

            // Motion controller for live cursor / hover color preview / handle resize cursors
            let motion = gtk::EventControllerMotion::new();
            motion.connect_motion(glib::clone!(
                #[weak]
                obj,
                move |_, x, y| {
                    let imp = obj.imp();
                    imp.hover_widget.set(Some((x, y)));
                    if !imp.interactive.get() {
                        return;
                    }

                    // Show resize/move cursor over selected box handles even outside Select tool
                    if let Some(idx) = imp.selected_idx.get() {
                        if let Some(img) = imp.image.get() {
                            let (ix, iy) = img.widget_to_img_coord((x, y));
                            let scale = img.img_to_draw_coord((1.0, 0.0)).0.max(0.05);
                            if let Some(handle) = imp.hit_selected_handle(idx, ix, iy, scale) {
                                let cname = match handle {
                                    HandleKind::TopLeft | HandleKind::BottomRight => "nwse-resize",
                                    HandleKind::TopRight | HandleKind::BottomLeft => "nesw-resize",
                                };
                                obj.set_cursor_from_name(Some(cname));
                                obj.queue_draw();
                                return;
                            }
                            if imp
                                .state
                                .borrow()
                                .annotations()
                                .get(idx)
                                .is_some_and(|a| a.bounds().contains(ix, iy, 8.0 / scale))
                                && imp.tool.get() == MarkupTool::Select
                            {
                                obj.set_cursor_from_name(Some("grab"));
                                obj.queue_draw();
                                return;
                            }
                        }
                    }
                    imp.update_cursor();

                    if imp.tool.get() == MarkupTool::ColorPicker && imp.pinned_picker.get().is_none()
                    {
                        if let Some(img) = imp.image.get() {
                            if let Some(c) = img.sample_pixel_at_widget(x, y) {
                                imp.hovered_color.set(Some(c));
                                obj.emit_by_name::<()>("color-hovered", &[&c.to_rgba()]);
                            }
                        }
                    }
                    obj.queue_draw();
                }
            ));
            motion.connect_leave(glib::clone!(
                #[weak]
                obj,
                move |_| {
                    obj.imp().hover_widget.set(None);
                    // Keep pinned color picker readout intact when moving cursor away!
                    if obj.imp().pinned_picker.get().is_none() {
                        obj.imp().hovered_color.set(None);
                    }
                    obj.queue_draw();
                }
            ));
            obj.add_controller(motion);

            // Click controller for ColorPicker (pins circle!), Text (create/edit), StepStamp
            let click = gtk::GestureClick::new();
            click.set_button(1);
            click.connect_pressed(glib::clone!(
                #[weak]
                obj,
                move |_, n_press, x, y| {
                    let imp = obj.imp();
                    if !imp.interactive.get() {
                        return;
                    }
                    obj.grab_focus();
                    let Some(img) = imp.image.get() else {
                        return;
                    };
                    let (ix, iy) = img.widget_to_img_coord((x, y));
                    let scale = img.img_to_draw_coord((1.0, 0.0)).0.max(0.05);

                    // Double-click any Text annotation to edit its text inline
                    if n_press == 2 {
                        if let Some(idx) = imp.state.borrow().hit_topmost(ix, iy, 10.0 / scale) {
                            let existing = imp.state.borrow().annotations().get(idx).cloned();
                            if let Some(Annotation::Text { pos, text, .. }) = existing {
                                imp.set_selected(Some(idx));
                                imp.show_text_popover(x, y, pos.0, pos.1, Some((idx, text)));
                                return;
                            }
                        }
                    }

                    match imp.tool.get() {
                        MarkupTool::ColorPicker => {
                            if let Some(c) = img.sample_pixel_at_widget(x, y) {
                                imp.color.set(c);
                                imp.hovered_color.set(Some(c));
                                // PIN the circle right at clicked image coordinate so it stays put!
                                imp.pinned_picker.set(Some(((ix, iy), c)));
                                obj.emit_by_name::<()>("color-picked", &[&c.to_rgba()]);
                                obj.queue_draw();
                            }
                        }
                        MarkupTool::Text => {
                            // If clicking inside already-selected text box, let drag handle moving/resizing
                            if let Some(idx) = imp.selected_idx.get() {
                                if imp.hit_selected_handle(idx, ix, iy, scale).is_some()
                                    || imp
                                        .state
                                        .borrow()
                                        .annotations()
                                        .get(idx)
                                        .is_some_and(|a| a.bounds().contains(ix, iy, 8.0 / scale))
                                {
                                    return;
                                }
                            }
                            imp.show_text_popover(x, y, ix, iy, None);
                        }
                        MarkupTool::StepStamp => {
                            let num = imp.state.borrow_mut().next_stamp_number();
                            let radius = (imp.brush_size.get() / scale).max(16.0);
                            let idx = imp.state.borrow_mut().push(Annotation::StepStamp {
                                pos: (ix, iy),
                                number: num,
                                color: imp.color.get(),
                                radius,
                                opacity: imp.opacity.get(),
                            });
                            imp.set_selected(Some(idx));
                            obj.emit_by_name::<()>("state-changed", &[]);
                            obj.queue_draw();
                        }
                        _ => {}
                    }
                }
            ));
            obj.add_controller(click);

            // Drag controller for moving/resizing selected box, drawing, shapes, and erasing
            let drag = gtk::GestureDrag::new();
            drag.set_button(1);
            drag.connect_drag_begin(glib::clone!(
                #[weak]
                obj,
                move |_, x, y| {
                    obj.imp().on_drag_begin(x, y);
                }
            ));
            drag.connect_drag_update(glib::clone!(
                #[weak]
                obj,
                move |_, dx, dy| {
                    obj.imp().on_drag_update(dx, dy);
                }
            ));
            drag.connect_drag_end(glib::clone!(
                #[weak]
                obj,
                move |_, _dx, _dy| {
                    obj.imp().on_drag_end();
                }
            ));
            obj.add_controller(drag);
        }
    }

    impl WidgetImpl for LpEditMarkupOverlay {}
    impl DrawingAreaImpl for LpEditMarkupOverlay {}

    impl LpEditMarkupOverlay {
        pub(super) fn set_selected(&self, idx: Option<usize>) {
            if self.selected_idx.get() != idx {
                self.selected_idx.set(idx);
                self.obj()
                    .emit_by_name::<()>("selection-changed", &[&idx.is_some()]);
            }
        }

        fn hit_selected_handle(&self, idx: usize, ix: f64, iy: f64, scale: f64) -> Option<HandleKind> {
            let state = self.state.borrow();
            let ann = state.annotations().get(idx)?;
            let tol = 12.0 / scale;
            for (kind, (cx, cy)) in ann.bounds().corners() {
                if ((ix - cx).powi(2) + (iy - cy).powi(2)).sqrt() <= tol {
                    return Some(kind);
                }
            }
            None
        }

        fn image_transform(&self) -> Option<(f64, f64, f64, f64, f64)> {
            let img = self.image.get()?;
            let scale = img.img_to_draw_coord((1.0, 0.0)).0;
            if scale <= 1e-6 {
                return None;
            }
            let ox = img.image_rendering_x() - img.hadj().value();
            let oy = img.image_rendering_y() - img.vadj().value();
            let w = img.image_rendering_width();
            let h = img.image_rendering_height();
            Some((ox, oy, w, h, scale))
        }

        fn draw(&self, cr: &cairo::Context) {
            if self.compare_original.get() {
                return;
            }
            let Some((ox, oy, w, h, scale)) = self.image_transform() else {
                return;
            };

            // Optional Rule-of-Thirds grid (for Adjust / Straightening)
            if self.show_grid.get() && w > 20.0 && h > 20.0 {
                let _ = cr.save();
                cr.set_source_rgba(1.0, 1.0, 1.0, 0.45);
                cr.set_line_width(1.0);
                for frac in [1.0 / 3.0, 2.0 / 3.0] {
                    cr.move_to(ox + w * frac, oy);
                    cr.line_to(ox + w * frac, oy + h);
                    cr.move_to(ox, oy + h * frac);
                    cr.line_to(ox + w, oy + h * frac);
                }
                let _ = cr.stroke();
                let _ = cr.restore();
            }

            let _ = cr.save();
            cr.rectangle(ox, oy, w, h);
            cr.clip();

            let state = self.state.borrow();
            let active = self.active.borrow();

            // Check if any Redact/Pixelate annotation needs live mosaic blocks from the real image.
            let has_redact = state
                .annotations()
                .iter()
                .chain(active.iter())
                .any(|a| matches!(a, Annotation::Redact { .. }));

            if has_redact {
                let target_w = w.round().max(1.0) as u32;
                let target_h = h.round().max(1.0) as u32;
                let stale = self
                    .redact_source
                    .borrow()
                    .as_ref()
                    .is_none_or(|(rw, rh, _)| {
                        rw.abs_diff(target_w) > 2 || rh.abs_diff(target_h) > 2
                    });
                if stale {
                    if let Some(img) = self.image.get() {
                        if let Some(captured) = img.capture_rendered_image_rgba() {
                            self.redact_source.replace(Some(captured));
                        }
                    }
                }
                if let Some((rw, rh, ref src_rgba)) = *self.redact_source.borrow() {
                    for ann in state.annotations().iter().chain(active.iter()) {
                        if let Annotation::Redact {
                            start,
                            end,
                            block_size,
                        } = ann
                        {
                            let is_active_drag = matches!(active.as_ref(), Some(Annotation::Redact { .. }))
                                && std::ptr::eq(ann, active.as_ref().unwrap());
                            Self::draw_real_pixelate(
                                cr,
                                rw,
                                rh,
                                src_rgba,
                                ox,
                                oy,
                                scale,
                                *start,
                                *end,
                                *block_size,
                                is_active_drag,
                            );
                        }
                    }
                }
            }

            draw_annotations(
                cr,
                state.annotations(),
                active.as_ref(),
                ox,
                oy,
                scale,
                false,
            );
            let _ = cr.restore();

            // Draw Photoshop-style dashed bounding box for selected annotation
            if self.interactive.get() {
                if let Some(idx) = self.selected_idx.get() {
                    if let Some(ann) = state.annotations().get(idx) {
                        draw_selection_box(cr, ann.bounds(), ox, oy, scale);
                    }
                }
            }
            drop(state);

            // Pinned Color Picker circle stays locked right where clicked!
            if self.interactive.get() && self.tool.get() == MarkupTool::ColorPicker {
                if let Some(((pix, piy), pc)) = self.pinned_picker.get() {
                    let px = ox + pix * scale;
                    let py = oy + piy * scale;
                    Self::draw_picker_loupe(cr, px, py, pc, true);
                    return;
                }
                if let Some((hx, hy)) = self.hover_widget.get() {
                    let c = self.hovered_color.get().unwrap_or_default();
                    Self::draw_picker_loupe(cr, hx, hy, c, false);
                }
                return;
            }

            // Brush / eraser live cursor ring
            if self.interactive.get() {
                if let Some((hx, hy)) = self.hover_widget.get() {
                    match self.tool.get() {
                        MarkupTool::Eraser => {
                            let r = (self.brush_size.get() * scale * 0.5).max(6.0);
                            let _ = cr.save();
                            cr.set_source_rgba(1.0, 1.0, 1.0, 0.9);
                            cr.set_line_width(1.5);
                            cr.arc(hx, hy, r, 0.0, std::f64::consts::TAU);
                            let _ = cr.stroke();
                            cr.set_source_rgba(0.0, 0.0, 0.0, 0.45);
                            cr.set_line_width(1.0);
                            cr.arc(hx, hy, r + 1.5, 0.0, std::f64::consts::TAU);
                            let _ = cr.stroke();
                            let _ = cr.restore();
                        }
                        tool if tool.is_freehand() => {
                            let r = (self.brush_size.get() * scale * 0.5).max(3.0);
                            let c = self.color.get();
                            let _ = cr.save();
                            cr.set_source_rgba(c.r, c.g, c.b, self.opacity.get().clamp(0.3, 0.9));
                            cr.arc(hx, hy, r, 0.0, std::f64::consts::TAU);
                            let _ = cr.fill();
                            cr.set_source_rgba(1.0, 1.0, 1.0, 0.8);
                            cr.set_line_width(1.0);
                            cr.arc(hx, hy, r + 0.5, 0.0, std::f64::consts::TAU);
                            let _ = cr.stroke();
                            let _ = cr.restore();
                        }
                        _ => {}
                    }
                }
            }
        }

        #[allow(clippy::too_many_arguments)]
        fn draw_real_pixelate(
            cr: &cairo::Context,
            src_w: u32,
            src_h: u32,
            src_rgba: &[u8],
            ox: f64,
            oy: f64,
            scale: f64,
            start: (f64, f64),
            end: (f64, f64),
            block_size: f64,
            show_drag_outline: bool,
        ) {
            if src_w == 0 || src_h == 0 || src_rgba.len() < (src_w as usize) * (src_h as usize) * 4 {
                return;
            }
            let x0 = (start.0.min(end.0) * scale).floor().clamp(0.0, (src_w - 1) as f64) as i32;
            let x1 = (start.0.max(end.0) * scale).ceil().clamp(0.0, src_w as f64) as i32;
            let y0 = (start.1.min(end.1) * scale).floor().clamp(0.0, (src_h - 1) as f64) as i32;
            let y1 = (start.1.max(end.1) * scale).ceil().clamp(0.0, src_h as f64) as i32;
            let bs = (block_size * scale).round().clamp(5.0, 72.0) as i32;

            if x1 <= x0 || y1 <= y0 {
                return;
            }

            let _ = cr.save();
            let mut by = y0;
            while by < y1 {
                let ey = (by + bs).min(y1);
                let mut bx = x0;
                while bx < x1 {
                    let ex = (bx + bs).min(x1);
                    let mut sr = 0u64;
                    let mut sg = 0u64;
                    let mut sb = 0u64;
                    let mut cnt = 0u64;
                    for y in by..ey {
                        let row = (y as usize) * (src_w as usize) * 4;
                        for x in bx..ex {
                            let i = row + (x as usize) * 4;
                            sr += src_rgba[i] as u64;
                            sg += src_rgba[i + 1] as u64;
                            sb += src_rgba[i + 2] as u64;
                            cnt += 1;
                        }
                    }
                    if cnt > 0 {
                        let r = (sr / cnt) as f64 / 255.0;
                        let g = (sg / cnt) as f64 / 255.0;
                        let b = (sb / cnt) as f64 / 255.0;
                        cr.set_source_rgba(r, g, b, 1.0);
                        cr.rectangle(
                            ox + bx as f64,
                            oy + by as f64,
                            (ex - bx) as f64 + 0.5,
                            (ey - by) as f64 + 0.5,
                        );
                        let _ = cr.fill();
                    }
                    bx += bs;
                }
                by += bs;
            }

            if show_drag_outline {
                cr.set_source_rgba(1.0, 1.0, 1.0, 0.85);
                cr.set_line_width(1.2);
                cr.set_dash(&[4.0, 3.0], 0.0);
                cr.rectangle(
                    ox + x0 as f64,
                    oy + y0 as f64,
                    (x1 - x0) as f64,
                    (y1 - y0) as f64,
                );
                let _ = cr.stroke();
            }
            let _ = cr.restore();
        }

        fn draw_picker_loupe(cr: &cairo::Context, x: f64, y: f64, c: StrokeColor, pinned: bool) {
            let r = 18.0;
            let ly = y - 28.0;
            let _ = cr.save();

            // Exact sampled point dot
            cr.set_source_rgba(0.0, 0.0, 0.0, 0.85);
            cr.arc(x, y, 4.5, 0.0, std::f64::consts::TAU);
            let _ = cr.fill();
            cr.set_source_rgba(1.0, 1.0, 1.0, 0.98);
            cr.arc(x, y, 2.8, 0.0, std::f64::consts::TAU);
            let _ = cr.fill();

            // Connecting line when pinned
            if pinned {
                cr.set_source_rgba(1.0, 1.0, 1.0, 0.85);
                cr.set_line_width(1.5);
                cr.move_to(x, y - 4.0);
                cr.line_to(x, ly + r + 2.0);
                let _ = cr.stroke();
            }

            // Filled center swatch + crisp dual ring
            cr.set_source_rgba(c.r, c.g, c.b, 1.0);
            cr.arc(x, ly, r, 0.0, std::f64::consts::TAU);
            let _ = cr.fill();

            cr.set_source_rgba(1.0, 1.0, 1.0, 0.98);
            cr.set_line_width(2.5);
            cr.arc(x, ly, r + 1.0, 0.0, std::f64::consts::TAU);
            let _ = cr.stroke();

            if pinned {
                cr.set_source_rgba(0.20, 0.56, 0.98, 1.0);
                cr.set_line_width(2.0);
                cr.arc(x, ly, r + 3.5, 0.0, std::f64::consts::TAU);
                let _ = cr.stroke();
            } else {
                cr.set_source_rgba(0.0, 0.0, 0.0, 0.55);
                cr.set_line_width(1.0);
                cr.arc(x, ly, r + 2.8, 0.0, std::f64::consts::TAU);
                let _ = cr.stroke();
            }

            let _ = cr.restore();
        }

        fn on_drag_begin(&self, x: f64, y: f64) {
            if !self.interactive.get() {
                return;
            }
            let Some(img) = self.image.get() else {
                return;
            };
            let (ix, iy) = img.widget_to_img_coord((x, y));
            let scale = img.img_to_draw_coord((1.0, 0.0)).0.max(0.05);
            self.drag_start_img.set(Some((ix, iy)));

            // 1. Always allow grabbing corner resize handles on currently selected annotation!
            if let Some(idx) = self.selected_idx.get() {
                if let Some(handle) = self.hit_selected_handle(idx, ix, iy, scale) {
                    let initial = self.state.borrow().annotations().get(idx).cloned();
                    if let Some(initial) = initial {
                        self.state.borrow_mut().save_undo_snapshot();
                        self.drag_mode
                            .replace(Some(DragMode::ResizeSelected { idx, handle, initial }));
                        return;
                    }
                }
                // On Select, Text, or StepStamp tool, allow dragging inside selected annotation to move it
                if matches!(self.tool.get(), MarkupTool::Select | MarkupTool::Text | MarkupTool::StepStamp) {
                    let initial = {
                        let st = self.state.borrow();
                        st.annotations()
                            .get(idx)
                            .filter(|a| a.bounds().contains(ix, iy, 8.0 / scale))
                            .cloned()
                    };
                    if let Some(initial) = initial {
                        self.state.borrow_mut().save_undo_snapshot();
                        self.drag_mode
                            .replace(Some(DragMode::MoveSelected { idx, initial }));
                        self.obj().set_cursor_from_name(Some("grabbing"));
                        return;
                    }
                }
            }

            let tool = self.tool.get();
            if tool == MarkupTool::Select {
                let hit = self.state.borrow().hit_topmost(ix, iy, 10.0 / scale);
                self.set_selected(hit);
                if let Some(idx) = hit {
                    let initial = self.state.borrow().annotations().get(idx).cloned();
                    if let Some(initial) = initial {
                        self.state.borrow_mut().save_undo_snapshot();
                        self.drag_mode
                            .replace(Some(DragMode::MoveSelected { idx, initial }));
                        self.obj().set_cursor_from_name(Some("grabbing"));
                    }
                }
                self.obj().queue_draw();
                return;
            }

            let img_size = (self.brush_size.get() / scale).max(1.0);

            if tool.is_freehand() {
                self.set_selected(None);
                self.active.replace(Some(Annotation::Freehand {
                    tool,
                    points: vec![(ix, iy)],
                    color: self.color.get(),
                    size: img_size,
                    opacity: self.opacity.get(),
                }));
                self.drag_mode.replace(Some(DragMode::Draw));
                self.obj().queue_draw();
            } else if tool == MarkupTool::Redact {
                self.set_selected(None);
                // Refresh cached rendered pixels so live mosaic matches current zoom/color/crop!
                self.redact_source.replace(None);
                if let Some(captured) = img.capture_rendered_image_rgba() {
                    self.redact_source.replace(Some(captured));
                }
                self.active.replace(Some(Annotation::Redact {
                    start: (ix, iy),
                    end: (ix, iy),
                    block_size: (self.brush_size.get() / scale).clamp(8.0, 64.0),
                }));
                self.drag_mode.replace(Some(DragMode::Draw));
                self.obj().queue_draw();
            } else if tool.is_shape() {
                self.set_selected(None);
                self.active.replace(Some(Annotation::Shape {
                    tool,
                    start: (ix, iy),
                    end: (ix, iy),
                    color: self.color.get(),
                    size: img_size,
                    opacity: self.opacity.get(),
                    filled: self.fill_shapes.get(),
                }));
                self.drag_mode.replace(Some(DragMode::Draw));
                self.obj().queue_draw();
            } else if tool == MarkupTool::Eraser {
                self.set_selected(None);
                self.erased_this_drag.set(false);
                self.drag_mode.replace(Some(DragMode::Erase));
                let radius = (self.brush_size.get() * 0.65 / scale).max(6.0);
                if self.state.borrow_mut().erase_at(ix, iy, radius, true) {
                    self.erased_this_drag.set(true);
                    self.obj().emit_by_name::<()>("state-changed", &[]);
                    self.obj().queue_draw();
                }
            }
        }

        fn on_drag_update(&self, dx: f64, dy: f64) {
            if !self.interactive.get() {
                return;
            }
            let Some(img) = self.image.get() else {
                return;
            };
            let Some((sx, sy)) = self.drag_start_img.get() else {
                return;
            };
            let scale = img.img_to_draw_coord((1.0, 0.0)).0.max(0.05);
            let idx_dx = dx / scale;
            let idx_dy = dy / scale;
            let ix = sx + idx_dx;
            let iy = sy + idx_dy;

            let mode = self.drag_mode.borrow().clone();
            match mode {
                Some(DragMode::MoveSelected { idx, initial }) => {
                    let mut moved = initial;
                    moved.translate(idx_dx, idx_dy);
                    if let Some(slot) = self.state.borrow_mut().annotations_mut().get_mut(idx) {
                        *slot = moved;
                    }
                    self.obj().emit_by_name::<()>("state-changed", &[]);
                    self.obj().queue_draw();
                }
                Some(DragMode::ResizeSelected {
                    idx,
                    handle,
                    initial,
                }) => {
                    let mut resized = initial.clone();
                    resized.resize_from(&initial, handle, idx_dx, idx_dy);
                    if let Some(slot) = self.state.borrow_mut().annotations_mut().get_mut(idx) {
                        *slot = resized;
                    }
                    self.obj().emit_by_name::<()>("state-changed", &[]);
                    self.obj().queue_draw();
                }
                Some(DragMode::Erase) => {
                    let radius = (self.brush_size.get() * 0.65 / scale).max(6.0);
                    let need_snapshot = !self.erased_this_drag.get();
                    if self
                        .state
                        .borrow_mut()
                        .erase_at(ix, iy, radius, need_snapshot)
                    {
                        self.erased_this_drag.set(true);
                        self.obj().emit_by_name::<()>("state-changed", &[]);
                        self.obj().queue_draw();
                    }
                }
                Some(DragMode::Draw) => {
                    let mut active = self.active.borrow_mut();
                    match active.as_mut() {
                        Some(Annotation::Freehand { points, .. }) => {
                            if let Some(last) = points.last() {
                                let d = ((ix - last.0).powi(2) + (iy - last.1).powi(2)).sqrt();
                                if d * scale >= 1.5 {
                                    points.push((ix, iy));
                                }
                            }
                        }
                        Some(Annotation::Shape { end, .. })
                        | Some(Annotation::Redact { end, .. }) => {
                            *end = (ix, iy);
                        }
                        _ => {}
                    }
                    drop(active);
                    self.obj().queue_draw();
                }
                None => {}
            }
        }

        fn on_drag_end(&self) {
            self.drag_start_img.set(None);
            self.erased_this_drag.set(false);
            let mode = self.drag_mode.borrow_mut().take();
            self.update_cursor();

            if matches!(mode, Some(DragMode::Draw)) {
                if let Some(ann) = self.active.borrow_mut().take() {
                    let valid = match &ann {
                        Annotation::Freehand { points, .. } => !points.is_empty(),
                        Annotation::Shape { start, end, .. }
                        | Annotation::Redact { start, end, .. } => {
                            ((end.0 - start.0).powi(2) + (end.1 - start.1).powi(2)).sqrt() > 2.0
                        }
                        Annotation::Text { text, .. } => !text.trim().is_empty(),
                        Annotation::StepStamp { .. } => true,
                    };
                    if valid {
                        let is_selectable = matches!(&ann, Annotation::Redact { .. } | Annotation::Shape { .. });
                        let idx = self.state.borrow_mut().push(ann);
                        if is_selectable && self.tool.get() == MarkupTool::Redact {
                            self.set_selected(Some(idx));
                        }
                        self.obj().emit_by_name::<()>("state-changed", &[]);
                    }
                    self.obj().queue_draw();
                }
            }
        }

        fn show_text_popover(
            &self,
            wx: f64,
            wy: f64,
            ix: f64,
            iy: f64,
            editing: Option<(usize, String)>,
        ) {
            let obj = self.obj();
            if let Some(old) = self.text_popover.borrow_mut().take() {
                old.popdown();
                old.unparent();
            }

            let popover = gtk::Popover::new();
            popover.set_parent(&*obj);
            popover.set_pointing_to(Some(&gdk::Rectangle::new(wx as i32, wy as i32, 1, 1)));
            popover.set_has_arrow(true);

            let row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
            row.set_margin_top(6);
            row.set_margin_bottom(6);
            row.set_margin_start(6);
            row.set_margin_end(6);

            let entry = gtk::Entry::new();
            entry.set_placeholder_text(Some("Type text…"));
            entry.set_width_chars(22);
            if let Some((_, ref txt)) = editing {
                entry.set_text(txt);
                entry.select_region(0, -1);
            }

            let add_btn = gtk::Button::with_label(if editing.is_some() { "Update" } else { "Add" });
            add_btn.add_css_class("suggested-action");

            row.append(&entry);
            row.append(&add_btn);
            popover.set_child(Some(&row));

            let scale = self
                .image
                .get()
                .map(|i| i.img_to_draw_coord((1.0, 0.0)).0.max(0.05))
                .unwrap_or(1.0);
            let font_size = (self.brush_size.get() / scale).max(20.0);
            let color = self.color.get();
            let opacity = self.opacity.get();
            let edit_idx = editing.map(|(i, _)| i);

            let commit = {
                let obj = obj.clone();
                let entry = entry.clone();
                let popover = popover.clone();
                move || {
                    let text = entry.text().to_string();
                    if !text.trim().is_empty() {
                        let imp = obj.imp();
                        if let Some(idx) = edit_idx {
                            imp.state.borrow_mut().save_undo_snapshot();
                            if let Some(Annotation::Text { text: t, .. }) =
                                imp.state.borrow_mut().annotations_mut().get_mut(idx)
                            {
                                *t = text;
                            }
                            imp.set_selected(Some(idx));
                        } else {
                            let idx = imp.state.borrow_mut().push(Annotation::Text {
                                pos: (ix, iy),
                                text,
                                color,
                                font_size,
                                opacity,
                            });
                            // Auto-select newly added text with Photoshop-style dashed box!
                            imp.set_selected(Some(idx));
                        }
                        obj.emit_by_name::<()>("state-changed", &[]);
                        obj.queue_draw();
                    }
                    popover.popdown();
                }
            };

            let commit_btn = commit.clone();
            add_btn.connect_clicked(move |_| commit_btn());
            entry.connect_activate(move |_| commit());

            popover.connect_closed(glib::clone!(
                #[weak]
                obj,
                move |p| {
                    let is_current = obj
                        .imp()
                        .text_popover
                        .borrow()
                        .as_ref()
                        .is_some_and(|cur| cur == p);
                    if is_current {
                        obj.imp().text_popover.borrow_mut().take();
                    }
                    p.unparent();
                }
            ));

            self.text_popover.replace(Some(popover.clone()));
            popover.popup();
            entry.grab_focus();
        }

        pub(super) fn update_cursor(&self) {
            let obj = self.obj();
            if !self.interactive.get() {
                obj.set_cursor(None);
                return;
            }
            let name = match self.tool.get() {
                MarkupTool::Select => "default",
                MarkupTool::ColorPicker => "crosshair",
                MarkupTool::Text => "text",
                MarkupTool::Eraser => "cell",
                _ => "crosshair",
            };
            obj.set_cursor_from_name(Some(name));
        }
    }
}

glib::wrapper! {
    pub struct LpEditMarkupOverlay(ObjectSubclass<imp::LpEditMarkupOverlay>)
    @extends gtk::Widget, gtk::DrawingArea,
    @implements gtk::Buildable, gtk::Accessible, gtk::ConstraintTarget;
}

impl LpEditMarkupOverlay {
    pub fn new() -> Self {
        glib::Object::builder().build()
    }

    pub fn set_image(&self, image: &LpImage) {
        let _ = self.imp().image.set(image.clone());
    }

    pub fn set_interactive(&self, interactive: bool) {
        let imp = self.imp();
        imp.interactive.set(interactive);
        self.set_can_target(interactive);
        if !interactive {
            imp.set_selected(None);
        }
        imp.update_cursor();
        self.queue_draw();
    }

    pub fn invalidate_redact_cache(&self) {
        self.imp().redact_source.replace(None);
        self.queue_draw();
    }

    pub fn set_show_grid(&self, show: bool) {
        self.imp().show_grid.set(show);
        self.queue_draw();
    }

    pub fn set_compare_original(&self, compare: bool) {
        self.imp().compare_original.set(compare);
        self.queue_draw();
    }

    pub fn set_tool(&self, tool: MarkupTool) {
        let imp = self.imp();
        imp.tool.set(tool);
        if tool != MarkupTool::ColorPicker {
            imp.pinned_picker.set(None);
        }
        if !matches!(tool, MarkupTool::Select | MarkupTool::Text | MarkupTool::StepStamp) {
            imp.set_selected(None);
        }
        imp.update_cursor();
        self.queue_draw();
    }

    pub fn tool(&self) -> MarkupTool {
        self.imp().tool.get()
    }

    pub fn set_color(&self, color: StrokeColor) {
        let imp = self.imp();
        imp.color.set(color);
        // Live recolor currently selected annotation (e.g. Text, Stamp, Shape)!
        if let Some(idx) = imp.selected_idx.get() {
            if let Some(ann) = imp.state.borrow_mut().annotations_mut().get_mut(idx) {
                ann.set_color(color);
            }
            self.emit_by_name::<()>("state-changed", &[]);
        }
        self.queue_draw();
    }

    pub fn color(&self) -> StrokeColor {
        self.imp().color.get()
    }

    pub fn set_brush_size(&self, size: f64) {
        let imp = self.imp();
        let size = size.max(1.0);
        imp.brush_size.set(size);
        // Live resize currently selected annotation!
        if let Some(idx) = imp.selected_idx.get() {
            let scale = imp
                .image
                .get()
                .map(|i| i.img_to_draw_coord((1.0, 0.0)).0.max(0.05))
                .unwrap_or(1.0);
            if let Some(ann) = imp.state.borrow_mut().annotations_mut().get_mut(idx) {
                ann.set_size((size / scale).max(1.0));
            }
            self.emit_by_name::<()>("state-changed", &[]);
        }
        self.queue_draw();
    }

    pub fn set_opacity(&self, opacity: f64) {
        let imp = self.imp();
        let opacity = opacity.clamp(0.05, 1.0);
        imp.opacity.set(opacity);
        // Live opacity update on currently selected annotation!
        if let Some(idx) = imp.selected_idx.get() {
            if let Some(ann) = imp.state.borrow_mut().annotations_mut().get_mut(idx) {
                ann.set_opacity(opacity);
            }
            self.emit_by_name::<()>("state-changed", &[]);
        }
        self.queue_draw();
    }

    pub fn set_fill_shapes(&self, fill: bool) {
        let imp = self.imp();
        imp.fill_shapes.set(fill);
        if let Some(idx) = imp.selected_idx.get() {
            if let Some(ann) = imp.state.borrow_mut().annotations_mut().get_mut(idx) {
                ann.set_filled(fill);
            }
            self.emit_by_name::<()>("state-changed", &[]);
        }
        self.queue_draw();
    }

    pub fn delete_selected(&self) {
        let imp = self.imp();
        if let Some(idx) = imp.selected_idx.get() {
            if imp.state.borrow_mut().remove(idx) {
                imp.set_selected(None);
                self.emit_by_name::<()>("state-changed", &[]);
                self.queue_draw();
            }
        }
    }

    pub fn has_selection(&self) -> bool {
        self.imp().selected_idx.get().is_some()
    }

    pub fn reset_stamp_counter(&self) {
        self.imp().state.borrow_mut().reset_stamp_counter();
    }

    pub fn state(&self) -> MarkupState {
        self.imp().state.borrow().clone()
    }

    pub fn is_empty(&self) -> bool {
        self.imp().state.borrow().is_empty()
    }

    pub fn can_undo(&self) -> bool {
        self.imp().state.borrow().can_undo()
    }

    pub fn can_redo(&self) -> bool {
        self.imp().state.borrow().can_redo()
    }

    pub fn undo(&self) {
        if self.imp().state.borrow_mut().undo() {
            self.imp().set_selected(None);
            self.emit_by_name::<()>("state-changed", &[]);
            self.queue_draw();
        }
    }

    pub fn redo(&self) {
        if self.imp().state.borrow_mut().redo() {
            self.imp().set_selected(None);
            self.emit_by_name::<()>("state-changed", &[]);
            self.queue_draw();
        }
    }

    pub fn clear(&self) {
        if self.imp().state.borrow_mut().clear() {
            self.imp().set_selected(None);
            self.emit_by_name::<()>("state-changed", &[]);
            self.queue_draw();
        }
    }

    pub fn reset_all(&self) {
        self.imp().state.borrow_mut().reset_all();
        self.imp().active.replace(None);
        self.imp().set_selected(None);
        self.imp().pinned_picker.set(None);
        self.emit_by_name::<()>("state-changed", &[]);
        self.queue_draw();
    }

    pub fn connect_state_changed<F: Fn(&Self) + 'static>(&self, f: F) {
        self.connect_local("state-changed", false, move |values| {
            let obj = values[0].get::<Self>().unwrap();
            f(&obj);
            None
        });
    }

    pub fn connect_selection_changed<F: Fn(&Self, bool) + 'static>(&self, f: F) {
        self.connect_local("selection-changed", false, move |values| {
            let obj = values[0].get::<Self>().unwrap();
            let has_sel = values[1].get::<bool>().unwrap();
            f(&obj, has_sel);
            None
        });
    }

    pub fn connect_color_picked<F: Fn(&Self, gdk::RGBA) + 'static>(&self, f: F) {
        self.connect_local("color-picked", false, move |values| {
            let obj = values[0].get::<Self>().unwrap();
            let rgba = values[1].get::<gdk::RGBA>().unwrap();
            f(&obj, rgba);
            None
        });
    }

    pub fn connect_color_hovered<F: Fn(&Self, gdk::RGBA) + 'static>(&self, f: F) {
        self.connect_local("color-hovered", false, move |values| {
            let obj = values[0].get::<Self>().unwrap();
            let rgba = values[1].get::<gdk::RGBA>().unwrap();
            f(&obj, rgba);
            None
        });
    }
}
