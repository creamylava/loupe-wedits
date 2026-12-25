// Copyright (c) 2026 Loupe WEdits contributors
//
// SPDX-License-Identifier: GPL-3.0-or-later

//! Full-resolution image export pipeline combining geometric `glycin::Operations`,
//! freeform straightening, `ColorAdjustments`, mosaic pixelate redactions,
//! vector `MarkupState`, resize, format conversion, and clipboard export.

use anyhow::Context;
use glycin::{Creator, Editor, Loader, MemoryFormat, MimeType, Operations};
use gtk::prelude::*;

use super::color::ColorAdjustments;
use super::markup::{MarkupState, apply_redactions_rgba, draw_annotations};
use crate::deps::*;

#[derive(Debug, Clone)]
pub struct ExportOptions {
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub mime_type: Option<String>,
    pub quality: u8,
}

impl Default for ExportOptions {
    fn default() -> Self {
        Self {
            width: None,
            height: None,
            mime_type: None,
            quality: 92,
        }
    }
}

/// Determines the output MIME type based on explicit override, target file extension,
/// source file's MIME type, or `image/png`.
fn target_mime_type(
    new_file: Option<&gio::File>,
    explicit_mime: Option<&str>,
    fallback_mime: Option<&str>,
) -> MimeType {
    if let Some(m) = explicit_mime {
        return MimeType::new(m.to_string());
    }
    if let Some(ext) = new_file
        .and_then(|f| f.path())
        .and_then(|p| p.extension().map(|e| e.to_string_lossy().to_ascii_lowercase()))
    {
        let mime = match ext.as_str() {
            "jpg" | "jpeg" => Some("image/jpeg"),
            "png" => Some("image/png"),
            "webp" => Some("image/webp"),
            "bmp" => Some("image/bmp"),
            "tif" | "tiff" => Some("image/tiff"),
            "qoi" => Some("image/qoi"),
            "avif" => Some("image/avif"),
            "heic" => Some("image/heic"),
            "jxl" => Some("image/jxl"),
            _ => None,
        };
        if let Some(m) = mime {
            return MimeType::new(m.to_string());
        }
    }
    if let Some(m) = fallback_mime {
        return MimeType::new(m.to_string());
    }
    MimeType::new("image/png".to_string())
}

/// Converts a `gdk::Texture` into tightly-packed straight (un-premultiplied) RGBA8 bytes.
pub fn texture_to_straight_rgba(texture: &gdk::Texture) -> (u32, u32, Vec<u8>) {
    let width = texture.width() as u32;
    let height = texture.height() as u32;
    let stride = (width as usize) * 4;
    let mut bgra = vec![0u8; stride * height as usize];

    texture.download(&mut bgra, stride);

    let mut rgba = vec![0u8; stride * height as usize];
    for (src, dst) in bgra.chunks_exact(4).zip(rgba.chunks_exact_mut(4)) {
        let a = src[3];
        if a == 0 {
            dst.fill(0);
        } else if a == 255 {
            dst[0] = src[2];
            dst[1] = src[1];
            dst[2] = src[0];
            dst[3] = 255;
        } else {
            let af = a as f32 / 255.0;
            dst[0] = ((src[2] as f32 / 255.0 / af).clamp(0.0, 1.0) * 255.0).round() as u8;
            dst[1] = ((src[1] as f32 / 255.0 / af).clamp(0.0, 1.0) * 255.0).round() as u8;
            dst[2] = ((src[0] as f32 / 255.0 / af).clamp(0.0, 1.0) * 255.0).round() as u8;
            dst[3] = a;
        }
    }

    (width, height, rgba)
}

fn straight_rgba_to_cairo_argb(width: u32, height: u32, rgba: &[u8]) -> anyhow::Result<Vec<u8>> {
    let stride = cairo::Format::ARgb32
        .stride_for_width(width)
        .context("Failed to compute Cairo stride")? as usize;
    let mut buf = vec![0u8; stride * height as usize];
    for y in 0..(height as usize) {
        let src_row = y * (width as usize) * 4;
        let dst_row = y * stride;
        for x in 0..(width as usize) {
            let si = src_row + x * 4;
            let di = dst_row + x * 4;
            let a = rgba[si + 3];
            let af = a as f32 / 255.0;
            buf[di] = (rgba[si + 2] as f32 * af).round() as u8;
            buf[di + 1] = (rgba[si + 1] as f32 * af).round() as u8;
            buf[di + 2] = (rgba[si] as f32 * af).round() as u8;
            buf[di + 3] = a;
        }
    }
    Ok(buf)
}

fn cairo_argb_to_straight_rgba(width: u32, height: u32, stride: usize, bgra: &[u8]) -> Vec<u8> {
    let mut rgba = vec![0u8; (width as usize) * (height as usize) * 4];
    for y in 0..(height as usize) {
        let src_row = y * stride;
        let dst_row = y * (width as usize) * 4;
        for x in 0..(width as usize) {
            let si = src_row + x * 4;
            let di = dst_row + x * 4;
            let a = bgra[si + 3];
            if a == 0 {
                rgba[di..di + 4].fill(0);
            } else if a == 255 {
                rgba[di] = bgra[si + 2];
                rgba[di + 1] = bgra[si + 1];
                rgba[di + 2] = bgra[si];
                rgba[di + 3] = 255;
            } else {
                let af = a as f32 / 255.0;
                rgba[di] = ((bgra[si + 2] as f32 / 255.0 / af).clamp(0.0, 1.0) * 255.0).round() as u8;
                rgba[di + 1] =
                    ((bgra[si + 1] as f32 / 255.0 / af).clamp(0.0, 1.0) * 255.0).round() as u8;
                rgba[di + 2] =
                    ((bgra[si] as f32 / 255.0 / af).clamp(0.0, 1.0) * 255.0).round() as u8;
                rgba[di + 3] = a;
            }
        }
    }
    rgba
}

/// Applies freeform straightening angle (degrees) with Cairo around the image center.
fn straighten_rgba(width: u32, height: u32, rgba: &mut [u8], angle_deg: f64) -> anyhow::Result<()> {
    if angle_deg.abs() < 0.05 {
        return Ok(());
    }
    let w = width as i32;
    let h = height as i32;
    let stride = cairo::Format::ARgb32
        .stride_for_width(width)
        .context("Failed to compute stride")? as usize;

    let src_buf = straight_rgba_to_cairo_argb(width, height, rgba)?;
    let src_surface =
        cairo::ImageSurface::create_for_data(src_buf, cairo::Format::ARgb32, w, h, stride as i32)?;

    let dst_surface = cairo::ImageSurface::create(cairo::Format::ARgb32, w, h)?;
    {
        let cr = cairo::Context::new(&dst_surface)?;
        cr.set_source_rgba(0.0, 0.0, 0.0, 0.0);
        let _ = cr.paint();

        let rad = angle_deg.to_radians();
        let abs_cos = rad.cos().abs();
        let abs_sin = rad.sin().abs();
        // Auto-zoom just enough so corners stay completely filled (no black triangles).
        let scale = (abs_cos + abs_sin * (height as f64 / width.max(1) as f64))
            .max(abs_cos + abs_sin * (width as f64 / height.max(1) as f64));

        cr.translate(width as f64 * 0.5, height as f64 * 0.5);
        cr.rotate(rad);
        cr.scale(scale, scale);
        cr.translate(-(width as f64) * 0.5, -(height as f64) * 0.5);
        cr.set_source_surface(&src_surface, 0.0, 0.0)?;
        cr.source().set_filter(cairo::Filter::Bilinear);
        let _ = cr.paint();
    }

    dst_surface.flush();
    let dst_stride = dst_surface.stride() as usize;
    let out_buf = dst_surface.take_data()?;
    let converted = cairo_argb_to_straight_rgba(width, height, dst_stride, &out_buf);
    rgba.copy_from_slice(&converted);
    Ok(())
}

/// Resizes straight RGBA8 pixels using Cairo high-quality filtering.
fn resize_rgba(
    src_w: u32,
    src_h: u32,
    rgba: Vec<u8>,
    dst_w: u32,
    dst_h: u32,
) -> anyhow::Result<(u32, u32, Vec<u8>)> {
    if src_w == dst_w && src_h == dst_h {
        return Ok((src_w, src_h, rgba));
    }
    let dst_w = dst_w.max(1);
    let dst_h = dst_h.max(1);
    let src_stride = cairo::Format::ARgb32.stride_for_width(src_w)? as usize;
    let src_buf = straight_rgba_to_cairo_argb(src_w, src_h, &rgba)?;
    let src_surface = cairo::ImageSurface::create_for_data(
        src_buf,
        cairo::Format::ARgb32,
        src_w as i32,
        src_h as i32,
        src_stride as i32,
    )?;

    let dst_surface = cairo::ImageSurface::create(cairo::Format::ARgb32, dst_w as i32, dst_h as i32)?;
    {
        let cr = cairo::Context::new(&dst_surface)?;
        cr.scale(dst_w as f64 / src_w.max(1) as f64, dst_h as f64 / src_h.max(1) as f64);
        cr.set_source_surface(&src_surface, 0.0, 0.0)?;
        cr.source().set_filter(cairo::Filter::Best);
        let _ = cr.paint();
    }

    dst_surface.flush();
    let dst_stride = dst_surface.stride() as usize;
    let out_buf = dst_surface.take_data()?;
    Ok((
        dst_w,
        dst_h,
        cairo_argb_to_straight_rgba(dst_w, dst_h, dst_stride, &out_buf),
    ))
}

/// Composites vector `markup` annotations onto straight RGBA8 pixel data at full resolution.
fn composite_markup_rgba(
    width: u32,
    height: u32,
    rgba: &mut [u8],
    markup: &MarkupState,
) -> anyhow::Result<()> {
    if markup.is_empty() {
        return Ok(());
    }

    // Apply pixelate redaction blocks first directly on image pixels.
    apply_redactions_rgba(width, height, rgba, markup.annotations());

    let stride = cairo::Format::ARgb32.stride_for_width(width)? as usize;
    let cairo_buf = straight_rgba_to_cairo_argb(width, height, rgba)?;
    let surface = cairo::ImageSurface::create_for_data(
        cairo_buf,
        cairo::Format::ARgb32,
        width as i32,
        height as i32,
        stride as i32,
    )?;

    {
        let cr = cairo::Context::new(&surface)?;
        draw_annotations(&cr, markup.annotations(), None, 0.0, 0.0, 1.0, false);
    }

    surface.flush();
    let out_buf = surface.take_data()?;
    let converted = cairo_argb_to_straight_rgba(width, height, stride, &out_buf);
    rgba.copy_from_slice(&converted);
    Ok(())
}

/// Shared internal render producing straight RGBA8 pixels with all edits applied.
pub async fn render_edited_rgba(
    current_file: &gio::File,
    operations: Option<&Operations>,
    straighten_deg: f64,
    color: &ColorAdjustments,
    markup: &MarkupState,
    options: &ExportOptions,
    cancellable: &gio::Cancellable,
) -> anyhow::Result<(u32, u32, Vec<u8>)> {
    let has_geom = operations.is_some_and(|o| !o.operations().is_empty());

    let frame = if has_geom {
        let ops = operations.unwrap();
        let mut editor = Editor::new(current_file.clone());
        editor.cancellable(cancellable.clone());
        let editable = editor.edit().await.context("Failed to open image editor")?;
        let edited = editable
            .apply_complete(ops)
            .await
            .context("Failed to apply geometric edits")?;
        let bytes = edited.data().to_vec();

        let mut loader = Loader::new_vec(bytes);
        loader.cancellable(cancellable.clone());
        let mut image = loader.load().await.context("Failed to reload edited image")?;
        image
            .next_frame()
            .await
            .context("Failed to decode edited frame")?
    } else {
        let mut loader = Loader::new(current_file.clone());
        loader.cancellable(cancellable.clone());
        let mut image = loader.load().await.context("Failed to load image")?;
        image.next_frame().await.context("Failed to decode frame")?
    };

    let (mut width, mut height, mut rgba) = texture_to_straight_rgba(&frame.texture());

    if straighten_deg.abs() >= 0.05 {
        straighten_rgba(width, height, &mut rgba, straighten_deg)?;
    }

    if !color.is_default() {
        color.apply_to_rgba(width, height, &mut rgba);
    }

    if !markup.is_empty() {
        composite_markup_rgba(width, height, &mut rgba, markup)?;
    }

    if let (Some(tw), Some(th)) = (options.width, options.height) {
        let res = resize_rgba(width, height, rgba, tw, th)?;
        width = res.0;
        height = res.1;
        rgba = res.2;
    }

    Ok((width, height, rgba))
}

/// Applies all edits and encodes final image bytes ready to save to disk.
#[allow(clippy::too_many_arguments)]
pub async fn render_edited_bytes(
    current_file: &gio::File,
    new_file: &gio::File,
    operations: Option<&Operations>,
    straighten_deg: f64,
    color: &ColorAdjustments,
    markup: &MarkupState,
    options: &ExportOptions,
    fallback_mime: Option<&str>,
    cancellable: &gio::Cancellable,
) -> anyhow::Result<Vec<u8>> {
    let (width, height, rgba) = render_edited_rgba(
        current_file,
        operations,
        straighten_deg,
        color,
        markup,
        options,
        cancellable,
    )
    .await?;

    let mime_type = target_mime_type(
        Some(new_file),
        options.mime_type.as_deref(),
        fallback_mime,
    );
    let mut creator = match Creator::new(mime_type).await {
        Ok(c) => c,
        Err(_) => Creator::new(MimeType::new("image/png".to_string()))
            .await
            .context("Failed to initialize image encoder")?,
    };
    creator.cancellable(cancellable.clone());
    let _ = creator.set_encoding_quality(options.quality.clamp(10, 100));

    creator
        .add_frame(width, height, MemoryFormat::R8g8b8a8, rgba)
        .context("Failed to add edited frame to encoder")?;

    let encoded = creator.create().await.context("Failed to encode image")?;
    Ok(encoded.data_full())
}

/// Renders the edited image directly to a `gdk::MemoryTexture` for clipboard copy (`Ctrl+Shift+C`).
pub async fn render_edited_texture(
    current_file: &gio::File,
    operations: Option<&Operations>,
    straighten_deg: f64,
    color: &ColorAdjustments,
    markup: &MarkupState,
    cancellable: &gio::Cancellable,
) -> anyhow::Result<gdk::MemoryTexture> {
    let (width, height, rgba) = render_edited_rgba(
        current_file,
        operations,
        straighten_deg,
        color,
        markup,
        &ExportOptions::default(),
        cancellable,
    )
    .await?;
    let bytes = glib::Bytes::from_owned(rgba);
    Ok(gdk::MemoryTexture::new(
        width as i32,
        height as i32,
        gdk::MemoryFormat::R8g8b8a8,
        &bytes,
        (width as usize) * 4,
    ))
}
