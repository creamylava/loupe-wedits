// Copyright (c) 2026 Loupe WEdits contributors
//
// SPDX-License-Identifier: GPL-3.0-or-later

//! Color adjustment model, GPU color matrix builder, and CPU pixel processor.

use crate::deps::*;

/// All color & light adjustments exposed in the Color tab.
#[derive(Debug, Clone, PartialEq)]
pub struct ColorAdjustments {
    /// -1.0 ..= 1.0
    pub brightness: f32,
    /// -1.0 ..= 1.0 (maps to -1.5 ..= +1.5 EV stops)
    pub exposure: f32,
    /// -1.0 ..= 1.0
    pub contrast: f32,
    /// -1.0 ..= 1.0
    pub highlights: f32,
    /// -1.0 ..= 1.0
    pub shadows: f32,
    /// -1.0 ..= 1.0
    pub saturation: f32,
    /// -1.0 ..= 1.0 (cool blue <-> warm amber)
    pub warmth: f32,
    /// -1.0 ..= 1.0 (green <-> magenta)
    pub tint: f32,
    /// -1.0 ..= 1.0 (maps to -180deg ..= +180deg)
    pub hue: f32,
    /// 0.0 ..= 1.0
    pub sharpness: f32,
    /// 0.0 ..= 1.0
    pub vignette: f32,
    pub grayscale: bool,
    pub sepia: bool,
}

/// Named color filter preset (built-in or user-saved).
#[derive(Debug, Clone, PartialEq)]
pub struct FilterPreset {
    pub name: String,
    pub adjustments: ColorAdjustments,
    pub is_custom: bool,
}

impl FilterPreset {
    pub fn builtins() -> Vec<Self> {
        vec![
            Self {
                name: "Original".into(),
                adjustments: ColorAdjustments::default(),
                is_custom: false,
            },
            Self {
                name: "Vivid".into(),
                adjustments: ColorAdjustments {
                    contrast: 0.20,
                    saturation: 0.34,
                    sharpness: 0.22,
                    shadows: 0.08,
                    ..Default::default()
                },
                is_custom: false,
            },
            Self {
                name: "Cool".into(),
                adjustments: ColorAdjustments {
                    warmth: -0.35,
                    tint: -0.06,
                    contrast: 0.12,
                    highlights: -0.08,
                    ..Default::default()
                },
                is_custom: false,
            },
            Self {
                name: "Warm".into(),
                adjustments: ColorAdjustments {
                    warmth: 0.38,
                    tint: 0.06,
                    saturation: 0.12,
                    brightness: 0.04,
                    ..Default::default()
                },
                is_custom: false,
            },
            Self {
                name: "Dramatic".into(),
                adjustments: ColorAdjustments {
                    exposure: -0.06,
                    contrast: 0.42,
                    highlights: -0.22,
                    shadows: -0.20,
                    saturation: -0.10,
                    vignette: 0.38,
                    sharpness: 0.25,
                    ..Default::default()
                },
                is_custom: false,
            },
            Self {
                name: "Matte".into(),
                adjustments: ColorAdjustments {
                    contrast: -0.22,
                    shadows: 0.30,
                    highlights: -0.18,
                    saturation: -0.18,
                    warmth: 0.10,
                    ..Default::default()
                },
                is_custom: false,
            },
            Self {
                name: "B&W High".into(),
                adjustments: ColorAdjustments {
                    grayscale: true,
                    contrast: 0.45,
                    shadows: -0.12,
                    highlights: 0.10,
                    sharpness: 0.30,
                    ..Default::default()
                },
                is_custom: false,
            },
        ]
    }

    fn custom_presets_path() -> Option<std::path::PathBuf> {
        let base = std::env::var_os("XDG_CONFIG_HOME")
            .map(std::path::PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|h| std::path::PathBuf::from(h).join(".config")))?;
        Some(base.join("loupe-wedits").join("presets.tsv"))
    }

    pub fn load_custom() -> Vec<Self> {
        let Some(path) = Self::custom_presets_path() else {
            return Vec::new();
        };
        let Ok(content) = std::fs::read_to_string(path) else {
            return Vec::new();
        };
        content
            .lines()
            .filter_map(|line| {
                let parts: Vec<&str> = line.split('\t').collect();
                if parts.len() < 14 {
                    return None;
                }
                let p = |i: usize| parts[i].parse::<f32>().ok().unwrap_or(0.0);
                Some(Self {
                    name: parts[0].to_string(),
                    adjustments: ColorAdjustments {
                        exposure: p(1),
                        brightness: p(2),
                        contrast: p(3),
                        highlights: p(4),
                        shadows: p(5),
                        saturation: p(6),
                        warmth: p(7),
                        tint: p(8),
                        hue: p(9),
                        sharpness: p(10),
                        vignette: p(11),
                        grayscale: parts[12] == "1",
                        sepia: parts[13] == "1",
                    },
                    is_custom: true,
                })
            })
            .collect()
    }

    pub fn save_custom(name: &str, adj: &ColorAdjustments) -> anyhow::Result<()> {
        let clean_name = name.trim().replace(['\t', '\n', '\r'], " ");
        if clean_name.is_empty() {
            return Ok(());
        }
        let Some(path) = Self::custom_presets_path() else {
            return Ok(());
        };
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let mut all = Self::load_custom();
        all.retain(|p| p.name != clean_name);
        all.push(Self {
            name: clean_name,
            adjustments: adj.clone(),
            is_custom: true,
        });
        let mut out = String::new();
        for p in &all {
            let a = &p.adjustments;
            out.push_str(&format!(
                "{}\t{:.4}\t{:.4}\t{:.4}\t{:.4}\t{:.4}\t{:.4}\t{:.4}\t{:.4}\t{:.4}\t{:.4}\t{:.4}\t{}\t{}\n",
                p.name,
                a.exposure,
                a.brightness,
                a.contrast,
                a.highlights,
                a.shadows,
                a.saturation,
                a.warmth,
                a.tint,
                a.hue,
                a.sharpness,
                a.vignette,
                if a.grayscale { "1" } else { "0" },
                if a.sepia { "1" } else { "0" },
            ));
        }
        std::fs::write(path, out)?;
        Ok(())
    }

    pub fn delete_custom(name: &str) -> anyhow::Result<()> {
        let Some(path) = Self::custom_presets_path() else {
            return Ok(());
        };
        let mut all = Self::load_custom();
        all.retain(|p| p.name != name);
        let mut out = String::new();
        for p in &all {
            let a = &p.adjustments;
            out.push_str(&format!(
                "{}\t{:.4}\t{:.4}\t{:.4}\t{:.4}\t{:.4}\t{:.4}\t{:.4}\t{:.4}\t{:.4}\t{:.4}\t{:.4}\t{}\t{}\n",
                p.name,
                a.exposure,
                a.brightness,
                a.contrast,
                a.highlights,
                a.shadows,
                a.saturation,
                a.warmth,
                a.tint,
                a.hue,
                a.sharpness,
                a.vignette,
                if a.grayscale { "1" } else { "0" },
                if a.sepia { "1" } else { "0" },
            ));
        }
        std::fs::write(path, out)?;
        Ok(())
    }
}

impl Default for ColorAdjustments {
    fn default() -> Self {
        Self {
            brightness: 0.0,
            exposure: 0.0,
            contrast: 0.0,
            highlights: 0.0,
            shadows: 0.0,
            saturation: 0.0,
            warmth: 0.0,
            tint: 0.0,
            hue: 0.0,
            sharpness: 0.0,
            vignette: 0.0,
            grayscale: false,
            sepia: false,
        }
    }
}

impl ColorAdjustments {
    pub fn is_default(&self) -> bool {
        const EPS: f32 = 1e-4;
        self.brightness.abs() < EPS
            && self.exposure.abs() < EPS
            && self.contrast.abs() < EPS
            && self.highlights.abs() < EPS
            && self.shadows.abs() < EPS
            && self.saturation.abs() < EPS
            && self.warmth.abs() < EPS
            && self.tint.abs() < EPS
            && self.hue.abs() < EPS
            && self.sharpness.abs() < EPS
            && self.vignette.abs() < EPS
            && !self.grayscale
            && !self.sepia
    }

    /// True if any adjustment that uses the 4x5 color matrix is active.
    pub fn has_matrix_ops(&self) -> bool {
        const EPS: f32 = 1e-4;
        self.brightness.abs() >= EPS
            || self.exposure.abs() >= EPS
            || self.contrast.abs() >= EPS
            || self.saturation.abs() >= EPS
            || self.warmth.abs() >= EPS
            || self.tint.abs() >= EPS
            || self.hue.abs() >= EPS
            || self.grayscale
            || self.sepia
    }

    /// True if pixel-level (non-linear / spatial) preview pass is needed.
    pub fn has_spatial_or_tonal_ops(&self) -> bool {
        const EPS: f32 = 1e-4;
        self.highlights.abs() >= EPS || self.shadows.abs() >= EPS || self.sharpness.abs() >= EPS
    }

    /// Windows Photos-style one-click "Auto Enhance" preset.
    pub fn auto_enhance() -> Self {
        Self {
            exposure: 0.08,
            brightness: 0.04,
            contrast: 0.16,
            highlights: -0.10,
            shadows: 0.18,
            saturation: 0.14,
            sharpness: 0.22,
            ..Self::default()
        }
    }

    /// Builds a row-major 4x4 matrix and 4-element offset representing:
    /// `out = M * in + offset` in linear-ish normalized [0, 1] RGB space.
    ///
    /// Order: exposure/brightness -> contrast -> warmth/tint -> hue -> saturation -> grayscale/sepia.
    pub fn matrix_and_offset(&self) -> ([f32; 16], [f32; 4]) {
        let mut m = mat4_identity();
        let mut o = [0.0f32; 4];

        // 1. Exposure (EV gain)
        if self.exposure.abs() >= 1e-4 {
            let gain = 2.0f32.powf(self.exposure * 1.5);
            let e = [
                gain, 0.0, 0.0, 0.0, //
                0.0, gain, 0.0, 0.0, //
                0.0, 0.0, gain, 0.0, //
                0.0, 0.0, 0.0, 1.0,
            ];
            apply_affine(&mut m, &mut o, &e, &[0.0; 4]);
        }

        // 2. Brightness (additive shift)
        if self.brightness.abs() >= 1e-4 {
            let b = self.brightness * 0.45;
            apply_affine(&mut m, &mut o, &mat4_identity(), &[b, b, b, 0.0]);
        }

        // 3. Contrast (scale around mid-gray 0.5)
        if self.contrast.abs() >= 1e-4 {
            let c = if self.contrast >= 0.0 {
                1.0 + self.contrast * 1.5
            } else {
                1.0 + self.contrast * 0.75
            };
            let t = 0.5 * (1.0 - c);
            let cm = [
                c, 0.0, 0.0, 0.0, //
                0.0, c, 0.0, 0.0, //
                0.0, 0.0, c, 0.0, //
                0.0, 0.0, 0.0, 1.0,
            ];
            apply_affine(&mut m, &mut o, &cm, &[t, t, t, 0.0]);
        }

        // 4. Warmth & Tint (white balance gains)
        if self.warmth.abs() >= 1e-4 || self.tint.abs() >= 1e-4 {
            let r = 1.0 + self.warmth * 0.22 + self.tint * 0.12;
            let g = 1.0 - self.tint * 0.16;
            let b = 1.0 - self.warmth * 0.22 + self.tint * 0.12;
            let wm = [
                r, 0.0, 0.0, 0.0, //
                0.0, g, 0.0, 0.0, //
                0.0, 0.0, b, 0.0, //
                0.0, 0.0, 0.0, 1.0,
            ];
            apply_affine(&mut m, &mut o, &wm, &[0.0; 4]);
        }

        // 5. Hue rotation (-180..+180 deg)
        if self.hue.abs() >= 1e-4 {
            let angle = self.hue * std::f32::consts::PI;
            let cos = angle.cos();
            let sin = angle.sin();
            let lum_r = 0.213f32;
            let lum_g = 0.715f32;
            let lum_b = 0.072f32;
            let hm = [
                lum_r + cos * (1.0 - lum_r) + sin * (-lum_r),
                lum_g + cos * (-lum_g) + sin * (-lum_g),
                lum_b + cos * (-lum_b) + sin * (1.0 - lum_b),
                0.0,
                lum_r + cos * (-lum_r) + sin * 0.143,
                lum_g + cos * (1.0 - lum_g) + sin * 0.140,
                lum_b + cos * (-lum_b) + sin * (-0.283),
                0.0,
                lum_r + cos * (-lum_r) + sin * (-(1.0 - lum_r)),
                lum_g + cos * (-lum_g) + sin * lum_g,
                lum_b + cos * (1.0 - lum_b) + sin * lum_b,
                0.0,
                0.0,
                0.0,
                0.0,
                1.0,
            ];
            apply_affine(&mut m, &mut o, &hm, &[0.0; 4]);
        }

        // 6. Saturation (or forced grayscale)
        let sat = if self.grayscale {
            0.0
        } else {
            (1.0 + self.saturation).max(0.0)
        };
        if (sat - 1.0).abs() >= 1e-4 {
            let lr = 0.2126f32 * (1.0 - sat);
            let lg = 0.7152f32 * (1.0 - sat);
            let lb = 0.0722f32 * (1.0 - sat);
            let sm = [
                lr + sat,
                lg,
                lb,
                0.0,
                lr,
                lg + sat,
                lb,
                0.0,
                lr,
                lg,
                lb + sat,
                0.0,
                0.0,
                0.0,
                0.0,
                1.0,
            ];
            apply_affine(&mut m, &mut o, &sm, &[0.0; 4]);
        }

        // 7. Sepia tone filter
        if self.sepia {
            let sep = [
                0.393, 0.769, 0.189, 0.0, //
                0.349, 0.686, 0.168, 0.0, //
                0.272, 0.534, 0.131, 0.0, //
                0.0, 0.0, 0.0, 1.0,
            ];
            apply_affine(&mut m, &mut o, &sep, &[0.0; 4]);
        }

        (m, o)
    }

    /// Converts our row-major matrix into `graphene::Matrix` (column-major) + `graphene::Vec4`
    /// for `gtk::Snapshot::append_color_matrix`.
    pub fn graphene_color_matrix(&self) -> (graphene::Matrix, graphene::Vec4) {
        let (m, o) = self.matrix_and_offset();
        // Graphene expects column-major floats (transpose of row-major).
        let col_major = [
            m[0], m[4], m[8], m[12], //
            m[1], m[5], m[9], m[13], //
            m[2], m[6], m[10], m[14], //
            m[3], m[7], m[11], m[15],
        ];
        (
            graphene::Matrix::from_float(col_major),
            graphene::Vec4::new(o[0], o[1], o[2], o[3]),
        )
    }

    /// Applies ALL adjustments (matrix + highlights/shadows + sharpness + vignette)
    /// to straight (un-premultiplied) RGBA8 pixel data.
    pub fn apply_to_rgba(&self, width: u32, height: u32, rgba: &mut [u8]) {
        if self.is_default() {
            return;
        }

        let (m, o) = self.matrix_and_offset();
        let do_matrix = self.has_matrix_ops();
        let do_shadows = self.shadows.abs() >= 1e-4;
        let do_highlights = self.highlights.abs() >= 1e-4;

        if do_matrix || do_shadows || do_highlights {
            for px in rgba.chunks_exact_mut(4) {
                let mut r = px[0] as f32 / 255.0;
                let mut g = px[1] as f32 / 255.0;
                let mut b = px[2] as f32 / 255.0;

                if do_shadows || do_highlights {
                    let lum = (0.2126 * r + 0.7152 * g + 0.0722 * b).clamp(0.0, 1.0);
                    let mut delta = 0.0f32;
                    if do_shadows {
                        // Strongest on dark pixels (lum -> 0), fades out cleanly above midtones.
                        let w = (1.0 - lum).powi(2);
                        delta += self.shadows * 0.45 * w;
                    }
                    if do_highlights {
                        // Strongest on bright pixels (lum -> 1), fades out cleanly below midtones.
                        let w = lum.powi(2);
                        delta += self.highlights * 0.45 * w;
                    }
                    r = (r + delta).clamp(0.0, 1.0);
                    g = (g + delta).clamp(0.0, 1.0);
                    b = (b + delta).clamp(0.0, 1.0);
                }

                if do_matrix {
                    let nr = m[0] * r + m[1] * g + m[2] * b + o[0];
                    let ng = m[4] * r + m[5] * g + m[6] * b + o[1];
                    let nb = m[8] * r + m[9] * g + m[10] * b + o[2];
                    r = nr;
                    g = ng;
                    b = nb;
                }

                px[0] = (r.clamp(0.0, 1.0) * 255.0).round() as u8;
                px[1] = (g.clamp(0.0, 1.0) * 255.0).round() as u8;
                px[2] = (b.clamp(0.0, 1.0) * 255.0).round() as u8;
            }
        }

        if self.sharpness >= 1e-4 {
            apply_sharpness_rgba(width, height, rgba, self.sharpness);
        }

        if self.vignette >= 1e-4 {
            apply_vignette_rgba(width, height, rgba, self.vignette);
        }
    }

    /// Applies only the tonal/spatial ops (highlights, shadows, sharpness) to straight RGBA8 pixels.
    /// Used for the debounced live preview when the GPU color matrix & radial vignette handle the rest.
    pub fn apply_tonal_and_sharpness_rgba(&self, width: u32, height: u32, rgba: &mut [u8]) {
        let do_shadows = self.shadows.abs() >= 1e-4;
        let do_highlights = self.highlights.abs() >= 1e-4;

        if do_shadows || do_highlights {
            for px in rgba.chunks_exact_mut(4) {
                let r = px[0] as f32 / 255.0;
                let g = px[1] as f32 / 255.0;
                let b = px[2] as f32 / 255.0;
                let lum = (0.2126 * r + 0.7152 * g + 0.0722 * b).clamp(0.0, 1.0);
                let mut delta = 0.0f32;
                if do_shadows {
                    delta += self.shadows * 0.45 * (1.0 - lum).powi(2);
                }
                if do_highlights {
                    delta += self.highlights * 0.45 * lum.powi(2);
                }
                px[0] = ((r + delta).clamp(0.0, 1.0) * 255.0).round() as u8;
                px[1] = ((g + delta).clamp(0.0, 1.0) * 255.0).round() as u8;
                px[2] = ((b + delta).clamp(0.0, 1.0) * 255.0).round() as u8;
            }
        }

        if self.sharpness >= 1e-4 {
            apply_sharpness_rgba(width, height, rgba, self.sharpness);
        }
    }
}

fn mat4_identity() -> [f32; 16] {
    [
        1.0, 0.0, 0.0, 0.0, //
        0.0, 1.0, 0.0, 0.0, //
        0.0, 0.0, 1.0, 0.0, //
        0.0, 0.0, 0.0, 1.0,
    ]
}

/// Composes `out = next_m * (m * x + o) + next_o`.
fn apply_affine(m: &mut [f32; 16], o: &mut [f32; 4], next_m: &[f32; 16], next_o: &[f32; 4]) {
    let mut res_m = [0.0f32; 16];
    let mut res_o = [0.0f32; 4];

    for r in 0..4 {
        for c in 0..4 {
            let mut sum = 0.0f32;
            for k in 0..4 {
                sum += next_m[r * 4 + k] * m[k * 4 + c];
            }
            res_m[r * 4 + c] = sum;
        }
        let mut osum = next_o[r];
        for k in 0..4 {
            osum += next_m[r * 4 + k] * o[k];
        }
        res_o[r] = osum;
    }

    *m = res_m;
    *o = res_o;
}

/// 3x3 unsharp mask on straight RGBA8 pixels.
pub fn apply_sharpness_rgba(width: u32, height: u32, rgba: &mut [u8], amount: f32) {
    let w = width as usize;
    let h = height as usize;
    if w < 3 || h < 3 || rgba.len() < w * h * 4 {
        return;
    }

    let strength = amount * 1.6;
    let src = rgba.to_vec();

    // Normalized 3x3 Gaussian-ish blur kernel: [1 2 1; 2 4 2; 1 2 1] / 16
    for y in 1..(h - 1) {
        let row_m = (y - 1) * w * 4;
        let row_c = y * w * 4;
        let row_p = (y + 1) * w * 4;

        for x in 1..(w - 1) {
            let xl = (x - 1) * 4;
            let xc = x * 4;
            let xr = (x + 1) * 4;

            for ch in 0..3 {
                let blur = (src[row_m + xl + ch] as f32
                    + 2.0 * src[row_m + xc + ch] as f32
                    + src[row_m + xr + ch] as f32
                    + 2.0 * src[row_c + xl + ch] as f32
                    + 4.0 * src[row_c + xc + ch] as f32
                    + 2.0 * src[row_c + xr + ch] as f32
                    + src[row_p + xl + ch] as f32
                    + 2.0 * src[row_p + xc + ch] as f32
                    + src[row_p + xr + ch] as f32)
                    / 16.0;
                let orig = src[row_c + xc + ch] as f32;
                let sharp = orig + (orig - blur) * strength;
                rgba[row_c + xc + ch] = sharp.clamp(0.0, 255.0).round() as u8;
            }
        }
    }
}

/// Smooth radial edge darkening (vignette) matching our live GPU radial gradient preview.
pub fn apply_vignette_rgba(width: u32, height: u32, rgba: &mut [u8], amount: f32) {
    let w = width as f32;
    let h = height as f32;
    if w <= 1.0 || h <= 1.0 {
        return;
    }

    let cx = w * 0.5;
    let cy = h * 0.5;
    let max_r = (cx * cx + cy * cy).sqrt().max(1.0);
    let inner = 0.42;
    let strength = amount * 0.78;

    for y in 0..height {
        let dy = y as f32 - cy;
        let row = y as usize * width as usize * 4;
        for x in 0..width {
            let dx = x as f32 - cx;
            let dist = (dx * dx + dy * dy).sqrt() / max_r;
            if dist > inner {
                let t = ((dist - inner) / (1.0 - inner)).clamp(0.0, 1.0);
                let dark = (1.0 - t * t * strength).clamp(0.0, 1.0);
                let idx = row + x as usize * 4;
                rgba[idx] = (rgba[idx] as f32 * dark).round() as u8;
                rgba[idx + 1] = (rgba[idx + 1] as f32 * dark).round() as u8;
                rgba[idx + 2] = (rgba[idx + 2] as f32 * dark).round() as u8;
            }
        }
    }
}
