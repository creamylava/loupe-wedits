// Copyright (c) 2026 Loupe WEdits contributors
//
// SPDX-License-Identifier: GPL-3.0-or-later

//! Clean Adwaita Resize & Export Options dialog:
//! Width × Height with Lock Aspect Ratio, % scale presets, format dropdown,
//! quality slider, and live estimated file size.

use std::cell::Cell;
use std::rc::Rc;

use adw::prelude::*;

use crate::deps::*;
use crate::editing::export::ExportOptions;

const FORMAT_CHOICES: &[(&str, &str, &str, bool)] = &[
    ("PNG (Lossless)", "image/png", "png", false),
    ("JPEG", "image/jpeg", "jpg", true),
    ("WebP", "image/webp", "webp", true),
    ("TIFF", "image/tiff", "tiff", false),
    ("BMP", "image/bmp", "bmp", false),
];

fn estimate_size_bytes(width: u32, height: u32, mime: &str, quality: u8) -> u64 {
    let pixels = width as f64 * height as f64;
    let bpp = match mime {
        "image/bmp" => 3.0,
        "image/tiff" => 3.0,
        "image/png" => 1.15,
        "image/jpeg" => 0.08 + (quality as f64 / 100.0).powi(2) * 0.55,
        "image/webp" => 0.05 + (quality as f64 / 100.0).powi(2) * 0.36,
        _ => 1.0,
    };
    (pixels * bpp).max(1024.0) as u64
}

fn format_bytes(bytes: u64) -> String {
    if bytes >= 1024 * 1024 {
        format!("~{:.2} MB", bytes as f64 / (1024.0 * 1024.0))
    } else {
        format!("~{:.0} KB", (bytes as f64 / 1024.0).max(1.0))
    }
}

/// Shows the Export Options dialog and calls `on_export(options, suggested_ext)` on confirm.
pub fn show_export_dialog(
    parent: &impl IsA<gtk::Widget>,
    orig_width: u32,
    orig_height: u32,
    on_export: impl Fn(ExportOptions, &'static str) + 'static,
) {
    let orig_w = orig_width.max(1);
    let orig_h = orig_height.max(1);
    let aspect = orig_w as f64 / orig_h as f64;

    let dialog = adw::Dialog::builder()
        .title("Export Image")
        .content_width(380)
        .build();

    let toolbar = adw::ToolbarView::new();
    let header = adw::HeaderBar::new();
    header.set_show_start_title_buttons(false);
    header.set_show_end_title_buttons(false);

    let cancel_btn = gtk::Button::with_label("Cancel");
    cancel_btn.connect_clicked(glib::clone!(
        #[weak]
        dialog,
        move |_| {
            dialog.close();
        }
    ));
    header.pack_start(&cancel_btn);

    let export_btn = gtk::Button::with_label("Export…");
    export_btn.add_css_class("suggested-action");
    header.pack_end(&export_btn);
    toolbar.add_top_bar(&header);

    let prefs = adw::PreferencesPage::new();

    // Dimensions group
    let dim_group = adw::PreferencesGroup::new();
    dim_group.set_title("Dimensions");

    let updating = Rc::new(Cell::new(false));
    let lock_ratio = Rc::new(Cell::new(true));

    let w_adj = gtk::Adjustment::new(orig_w as f64, 16.0, 16384.0, 1.0, 50.0, 0.0);
    let h_adj = gtk::Adjustment::new(orig_h as f64, 16.0, 16384.0, 1.0, 50.0, 0.0);
    let w_row = adw::SpinRow::new(Some(&w_adj), 1.0, 0);
    w_row.set_title("Width (px)");
    let h_row = adw::SpinRow::new(Some(&h_adj), 1.0, 0);
    h_row.set_title("Height (px)");

    let lock_row = adw::SwitchRow::builder()
        .title("Lock Aspect Ratio")
        .active(true)
        .build();
    lock_row.connect_active_notify({
        let lock_ratio = lock_ratio.clone();
        move |r| lock_ratio.set(r.is_active())
    });

    dim_group.add(&w_row);
    dim_group.add(&h_row);
    dim_group.add(&lock_row);

    // Quick percentage scale chips
    let pct_box = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    pct_box.set_homogeneous(true);
    pct_box.set_margin_top(10);
    for pct in [25u32, 50, 75, 100, 150, 200] {
        let btn = gtk::Button::with_label(&format!("{pct}%"));
        btn.add_css_class("preset-chip");
        let w_adj_c = w_adj.clone();
        let h_adj_c = h_adj.clone();
        let updating_c = updating.clone();
        btn.connect_clicked(move |_| {
            updating_c.set(true);
            let nw = ((orig_w as f64 * pct as f64) / 100.0).round().max(16.0);
            let nh = ((orig_h as f64 * pct as f64) / 100.0).round().max(16.0);
            w_adj_c.set_value(nw);
            h_adj_c.set_value(nh);
            updating_c.set(false);
        });
        pct_box.append(&btn);
    }
    dim_group.add(&pct_box);
    prefs.add(&dim_group);

    // Format & Quality group
    let fmt_group = adw::PreferencesGroup::new();
    fmt_group.set_title("Format &amp; Quality");

    let labels: Vec<&str> = FORMAT_CHOICES.iter().map(|c| c.0).collect();
    let model = gtk::StringList::new(&labels);
    let fmt_row = adw::ComboRow::builder()
        .title("Format")
        .model(&model)
        .selected(1) // Default JPEG
        .build();
    fmt_group.add(&fmt_row);

    let q_adj = gtk::Adjustment::new(92.0, 10.0, 100.0, 1.0, 10.0, 0.0);
    let q_scale = gtk::Scale::new(gtk::Orientation::Horizontal, Some(&q_adj));
    q_scale.set_draw_value(false);
    q_scale.set_hexpand(true);
    let q_val_lbl = gtk::Label::new(Some("92%"));
    q_val_lbl.add_css_class("color-value-label");
    q_val_lbl.add_css_class("dimmed");
    let q_row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    q_row.set_margin_top(10);
    let q_title = gtk::Label::new(Some("Quality"));
    q_row.append(&q_title);
    q_row.append(&q_scale);
    q_row.append(&q_val_lbl);
    fmt_group.add(&q_row);

    let est_row = adw::ActionRow::builder()
        .title("Estimated File Size")
        .build();
    let est_lbl = gtk::Label::new(None);
    est_lbl.add_css_class("numeric");
    est_lbl.add_css_class("dimmed");
    est_row.add_suffix(&est_lbl);
    fmt_group.add(&est_row);

    prefs.add(&fmt_group);
    toolbar.set_content(Some(&prefs));
    dialog.set_child(Some(&toolbar));

    let refresh_estimate = Rc::new({
        let w_adj = w_adj.clone();
        let h_adj = h_adj.clone();
        let fmt_row = fmt_row.clone();
        let q_adj = q_adj.clone();
        let q_row = q_row.clone();
        let q_val_lbl = q_val_lbl.clone();
        let est_lbl = est_lbl.clone();
        move || {
            let idx = (fmt_row.selected() as usize).min(FORMAT_CHOICES.len() - 1);
            let (_, mime, _, is_lossy) = FORMAT_CHOICES[idx];
            q_row.set_sensitive(is_lossy);
            let q = q_adj.value().round() as u8;
            q_val_lbl.set_label(&format!("{q}%"));
            let est = estimate_size_bytes(
                w_adj.value().round() as u32,
                h_adj.value().round() as u32,
                mime,
                q,
            );
            est_lbl.set_label(&format_bytes(est));
        }
    });

    w_adj.connect_value_changed({
        let h_adj = h_adj.clone();
        let updating = updating.clone();
        let lock_ratio = lock_ratio.clone();
        let refresh = refresh_estimate.clone();
        move |w| {
            if !updating.get() && lock_ratio.get() {
                updating.set(true);
                h_adj.set_value((w.value() / aspect).round().max(16.0));
                updating.set(false);
            }
            refresh();
        }
    });
    h_adj.connect_value_changed({
        let w_adj = w_adj.clone();
        let updating = updating.clone();
        let lock_ratio = lock_ratio.clone();
        let refresh = refresh_estimate.clone();
        move |h| {
            if !updating.get() && lock_ratio.get() {
                updating.set(true);
                w_adj.set_value((h.value() * aspect).round().max(16.0));
                updating.set(false);
            }
            refresh();
        }
    });
    fmt_row.connect_selected_notify({
        let refresh = refresh_estimate.clone();
        move |_| refresh()
    });
    q_adj.connect_value_changed({
        let refresh = refresh_estimate.clone();
        move |_| refresh()
    });

    refresh_estimate();

    export_btn.connect_clicked(glib::clone!(
        #[weak]
        dialog,
        #[weak]
        w_adj,
        #[weak]
        h_adj,
        #[weak]
        fmt_row,
        #[weak]
        q_adj,
        move |_| {
            let idx = (fmt_row.selected() as usize).min(FORMAT_CHOICES.len() - 1);
            let (_, mime, ext, _) = FORMAT_CHOICES[idx];
            let opts = ExportOptions {
                width: Some(w_adj.value().round().max(16.0) as u32),
                height: Some(h_adj.value().round().max(16.0) as u32),
                mime_type: Some(mime.to_string()),
                quality: q_adj.value().round().clamp(10.0, 100.0) as u8,
            };
            dialog.close();
            on_export(opts, ext);
        }
    ));

    dialog.present(Some(parent));
}
