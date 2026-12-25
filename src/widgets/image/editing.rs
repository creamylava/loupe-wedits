// Copyright (c) 2024-2025 Sophie Herold
//
// This program is free software: you can redistribute it and/or modify
// it under the terms of the GNU General Public License as published by
// the Free Software Foundation, either version 3 of the License, or
// (at your option) any later version.
//
// This program is distributed in the hope that it will be useful,
// but WITHOUT ANY WARRANTY; without even the implied warranty of
// MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the
// GNU General Public License for more details.
//
// You should have received a copy of the GNU General Public License
// along with this program.  If not, see <http://www.gnu.org/licenses/>.
//
// SPDX-License-Identifier: GPL-3.0-or-later

use glycin::Operations;
use tiling::RenderOptions;

use super::*;
use crate::editing::color::ColorAdjustments;
use crate::editing::export::texture_to_straight_rgba;
use crate::editing::markup::StrokeColor;
use crate::editing::preview::EditingError;

impl imp::LpImage {
    pub(super) fn apply_operations(
        &self,
        node: gsk::RenderNode,
        snapshot: &gtk::Snapshot,
    ) -> Result<(), crate::editing::preview::EditingError> {
        let (width, height) = self.original_dimensions();

        let initial_operations = if let Some(orientation) = self.original_orientation.get() {
            Operations::new_orientation(orientation)
        } else {
            Operations::new(Vec::new())
        };

        let new_dimensions = crate::editing::preview::apply_operations(
            node,
            width as u32,
            height as u32,
            self.operations.borrow().as_ref().map(|x| x.as_ref()),
            snapshot,
            self.applicable_zoom(),
            &initial_operations,
        )?;

        self.overwrite_dimensions.set(Some(new_dimensions));

        Ok(())
    }
}

impl LpImage {
    pub fn set_operations(
        &self,
        operations: Option<Arc<glycin::Operations>>,
    ) -> Result<(), EditingError> {
        let imp = self.imp();

        imp.overwrite_dimensions.set(None);
        imp.operations.replace(operations);

        // Let dimension rewrite by calculating the new image
        let tmp_snapshot = gtk::Snapshot::new();
        imp.active_frame_buffer().add_to_snapshot(
            &tmp_snapshot,
            1.,
            &RenderOptions {
                background_color: None,
                scaling: 1.,
                scaling_filter: gsk::ScalingFilter::Nearest,
            },
        );

        if let Some(node) = tmp_snapshot.to_node() {
            imp.apply_operations(node, &gtk::Snapshot::new())?;
        } else {
            tracing::error!("Render node is empty");
        }

        imp.configure_best_fit();
        self.queue_draw();

        Ok(())
    }

    pub fn color_adjustments(&self) -> ColorAdjustments {
        self.imp().color_adjustments.borrow().clone()
    }

    pub fn set_color_adjustments(&self, adjustments: ColorAdjustments) {
        let imp = self.imp();
        let needs_tonal = adjustments.has_spatial_or_tonal_ops();
        imp.color_adjustments.replace(adjustments.clone());

        if needs_tonal {
            imp.rebuild_tonal_preview(&adjustments);
        } else {
            imp.tonal_cache.replace(None);
        }

        self.queue_draw();
    }

    pub fn set_compare_original(&self, compare: bool) {
        self.imp().compare_original.set(compare);
        self.queue_draw();
    }

    pub fn straighten_deg(&self) -> f64 {
        self.imp().straighten_deg.get()
    }

    pub fn set_straighten_deg(&self, deg: f64) {
        self.imp().straighten_deg.set(deg.clamp(-45.0, 45.0));
        self.queue_draw();
    }

    /// Captures the currently displayed image region (crop/rotate/flip/straighten/color,
    /// without markup) as straight RGBA8 pixels for real live Pixelate/Redact previews.
    pub fn capture_rendered_image_rgba(&self) -> Option<(u32, u32, Vec<u8>)> {
        let imp = self.imp();
        let renderer = self.native().and_then(|n| n.renderer())?;
        let snapshot = gtk::Snapshot::new();
        imp.snapshot(&snapshot);
        let node = snapshot.to_node()?;

        let ox = (self.image_rendering_x() - imp.hadj_value()) as f32;
        let oy = (self.image_rendering_y() - imp.vadj_value()) as f32;
        let rw = self.image_rendering_width().max(1.0) as f32;
        let rh = self.image_rendering_height().max(1.0) as f32;

        let rect = graphene::Rect::new(ox, oy, rw, rh);
        let tex = renderer.render_texture(&node, Some(&rect));
        Some(texture_to_straight_rgba(&tex))
    }

    /// Samples the exact rendered pixel color at widget coordinates `(wx, wy)`
    /// (including current crop, rotate, flip, and color adjustments).
    pub fn sample_pixel_at_widget(&self, wx: f64, wy: f64) -> Option<StrokeColor> {
        let imp = self.imp();
        let renderer = self.native().and_then(|n| n.renderer())?;
        let snapshot = gtk::Snapshot::new();
        imp.snapshot(&snapshot);
        let node = snapshot.to_node()?;

        let rect = graphene::Rect::new(wx as f32, wy as f32, 1.0, 1.0);
        let tex = renderer.render_texture(&node, Some(&rect));
        let mut bgra = [0u8; 4];
        tex.download(&mut bgra, 4);

        let a = bgra[3];
        if a == 0 {
            return Some(StrokeColor::new(0., 0., 0., 0.));
        }
        let af = a as f64 / 255.0;
        let r = (bgra[2] as f64 / 255.0 / af).clamp(0.0, 1.0);
        let g = (bgra[1] as f64 / 255.0 / af).clamp(0.0, 1.0);
        let b = (bgra[0] as f64 / 255.0 / af).clamp(0.0, 1.0);
        Some(StrokeColor::new(r, g, b, af))
    }
}

impl imp::LpImage {
    /// Lazily captures a downscaled (max 1024px) straight-RGBA copy of the base frame
    /// and applies highlights/shadows/sharpness into `tonal_cache`.
    pub(super) fn rebuild_tonal_preview(&self, adjustments: &ColorAdjustments) {
        let obj = self.obj();
        if self.tonal_source_rgba.borrow().is_none() {
            let (ow, oh) = self.original_dimensions();
            let ow = ow as f64;
            let oh = oh as f64;
            if ow <= 0.0 || oh <= 0.0 {
                return;
            }
            let max_dim = 1024.0;
            let scale = (max_dim / ow.max(oh)).min(1.0);
            let pw = (ow * scale).round().max(1.0) as f32;
            let ph = (oh * scale).round().max(1.0) as f32;

            let Some(renderer) = obj.native().and_then(|n| n.renderer()) else {
                return;
            };
            let snap = gtk::Snapshot::new();
            self.active_frame_buffer().add_to_snapshot(
                &snap,
                scale,
                &RenderOptions {
                    background_color: None,
                    scaling: 1.,
                    scaling_filter: gsk::ScalingFilter::Linear,
                },
            );
            let Some(node) = snap.to_node() else {
                return;
            };
            let tex = renderer.render_texture(&node, Some(&graphene::Rect::new(0., 0., pw, ph)));
            let (tw, th, rgba) = texture_to_straight_rgba(&tex);
            self.tonal_source_rgba.replace(Some((tw, th, rgba)));
        }

        let source = self.tonal_source_rgba.borrow();
        let Some((w, h, base_rgba)) = source.as_ref() else {
            return;
        };

        let mut out = base_rgba.clone();
        adjustments.apply_tonal_and_sharpness_rgba(*w, *h, &mut out);

        let bytes = glib::Bytes::from_owned(out);
        let mem_tex = gdk::MemoryTexture::new(
            *w as i32,
            *h as i32,
            gdk::MemoryFormat::R8g8b8a8,
            &bytes,
            (*w as usize) * 4,
        );
        self.tonal_cache.replace(Some(mem_tex));
    }
}
