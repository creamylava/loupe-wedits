// Copyright (c) 2026 Loupe WEdits contributors
//
// SPDX-License-Identifier: GPL-3.0-or-later

//! Sidebar panel builders for the **Markup** tab (both expanded panel and
//! slim icon-only vertical rail) and the **Color** tab (with Filter Presets).

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use adw::prelude::*;

use crate::deps::*;
use crate::editing::color::{ColorAdjustments, FilterPreset};
use crate::editing::markup::{MarkupTool, PRESET_COLORS, StrokeColor};
use crate::widgets::edit::LpEditMarkupOverlay;

const TOOL_SPECS: &[(MarkupTool, &str, &str, &str)] = &[
    (
        MarkupTool::Select,
        "Select",
        "markup-select-symbolic",
        "Select, Move, Resize & Edit (Del removes)",
    ),
    (MarkupTool::Pen, "Pen", "markup-pen-symbolic", "Pen (solid ink)"),
    (
        MarkupTool::Pencil,
        "Pencil",
        "markup-pencil-symbolic",
        "Pencil (soft matte stroke)",
    ),
    (
        MarkupTool::Highlighter,
        "Highlight",
        "markup-highlighter-symbolic",
        "Highlighter (translucent marker)",
    ),
    (
        MarkupTool::Eraser,
        "Eraser",
        "markup-eraser-symbolic",
        "Eraser (drag over strokes to erase)",
    ),
    (
        MarkupTool::Redact,
        "Pixelate",
        "markup-redact-symbolic",
        "Redact / Pixelate sensitive regions",
    ),
    (
        MarkupTool::ColorPicker,
        "Picker",
        "color-select-symbolic",
        "Color Picker (click image to lock color)",
    ),
    (
        MarkupTool::Text,
        "Text",
        "insert-text-symbolic",
        "Text Annotation (double-click to edit)",
    ),
    (
        MarkupTool::StepStamp,
        "Stamp",
        "markup-stamp-symbolic",
        "Numbered Step Stamp (① ② ③)",
    ),
];

const SHAPE_SPECS: &[(MarkupTool, &str, &str, &str)] = &[
    (MarkupTool::Line, "Line", "markup-line-symbolic", "Straight Line"),
    (MarkupTool::Arrow, "Arrow", "markup-arrow-symbolic", "Arrow"),
    (
        MarkupTool::Rectangle,
        "Rect",
        "markup-rect-symbolic",
        "Rectangle",
    ),
    (
        MarkupTool::Ellipse,
        "Ellipse",
        "markup-ellipse-symbolic",
        "Ellipse / Circle",
    ),
];

pub struct MarkupWidgets {
    pub expanded_page: gtk::Box,
    pub compact_rail: gtk::Box,
    pub reset_fn: Rc<dyn Fn()>,
}

/// Builds both the expanded Markup sidebar page and the slim icon-only vertical rail.
/// In compact mode, ONLY Markup icons, active color dot, history icons, and the
/// bottom expand arrow are shown — zero extra width, no Adjust/Color tab buttons.
pub fn build_markup_widgets(
    overlay: &LpEditMarkupOverlay,
    on_collapse_toggle: impl Fn(bool) + 'static,
) -> MarkupWidgets {
    let on_collapse_toggle = Rc::new(on_collapse_toggle);

    let updating_tool = Rc::new(Cell::new(false));
    let updating_color = Rc::new(Cell::new(false));
    let updating_sliders = Rc::new(Cell::new(false));

    let expanded_tool_buttons: Rc<RefCell<Vec<(MarkupTool, gtk::ToggleButton)>>> =
        Rc::new(RefCell::new(Vec::new()));
    let compact_tool_buttons: Rc<RefCell<Vec<(MarkupTool, gtk::ToggleButton)>>> =
        Rc::new(RefCell::new(Vec::new()));
    let swatch_buttons: Rc<RefCell<Vec<(StrokeColor, gtk::Button)>>> =
        Rc::new(RefCell::new(Vec::new()));

    // ---- Sliders (size & opacity) ----
    let size_adj = gtk::Adjustment::new(MarkupTool::Pen.default_size(), 1.0, 80.0, 1.0, 5.0, 0.0);
    let size_scale = gtk::Scale::new(gtk::Orientation::Horizontal, Some(&size_adj));
    size_scale.set_draw_value(false);
    size_scale.set_hexpand(true);
    let size_val_label = gtk::Label::new(Some("5 px"));
    size_val_label.add_css_class("color-value-label");
    size_val_label.add_css_class("dimmed");
    size_val_label.set_xalign(1.0);

    let opacity_adj = gtk::Adjustment::new(100.0, 10.0, 100.0, 1.0, 10.0, 0.0);
    let opacity_scale = gtk::Scale::new(gtk::Orientation::Horizontal, Some(&opacity_adj));
    opacity_scale.set_draw_value(false);
    opacity_scale.set_hexpand(true);
    let opacity_val_label = gtk::Label::new(Some("100%"));
    opacity_val_label.add_css_class("color-value-label");
    opacity_val_label.add_css_class("dimmed");
    opacity_val_label.set_xalign(1.0);

    // ---- Picked Color Readout ----
    let picker_chip = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    picker_chip.add_css_class("picker-preview-chip");
    let picker_chip_provider = gtk::CssProvider::new();
    attach_css(&picker_chip, &picker_chip_provider);

    let picker_hex_label = gtk::Label::new(Some("#E83040"));
    picker_hex_label.add_css_class("picker-hex-badge");
    picker_hex_label.set_xalign(0.0);
    picker_hex_label.set_hexpand(true);

    let picker_sub_label = gtk::Label::new(Some("RGB(232, 48, 64) · HSL(355°, 80%, 55%)"));
    picker_sub_label.add_css_class("caption");
    picker_sub_label.add_css_class("dimmed");
    picker_sub_label.set_xalign(0.0);

    let picker_hint_label = gtk::Label::new(Some("Click image to lock picker · click again to move"));
    picker_hint_label.add_css_class("caption");
    picker_hint_label.add_css_class("dimmed");
    picker_hint_label.set_xalign(0.0);
    picker_hint_label.set_wrap(true);

    let copy_hex_btn = gtk::Button::from_icon_name("edit-copy-symbolic");
    copy_hex_btn.set_tooltip_text(Some("Copy HEX color"));
    copy_hex_btn.add_css_class("flat");
    copy_hex_btn.connect_clicked(glib::clone!(
        #[weak]
        picker_hex_label,
        #[weak]
        copy_hex_btn,
        move |_| {
            let text = picker_hex_label.text();
            copy_hex_btn.clipboard().set_text(&text);
            copy_hex_btn.set_icon_name("check-plain-symbolic");
            glib::timeout_add_local_once(
                std::time::Duration::from_millis(900),
                glib::clone!(
                    #[weak]
                    copy_hex_btn,
                    move || {
                        copy_hex_btn.set_icon_name("edit-copy-symbolic");
                    }
                ),
            );
        }
    ));

    // ---- Custom color dialog button ----
    let color_dialog = gtk::ColorDialog::builder().with_alpha(false).build();
    let custom_color_btn = gtk::ColorDialogButton::new(Some(color_dialog));
    custom_color_btn.set_tooltip_text(Some("Custom color"));
    custom_color_btn.set_rgba(&overlay.color().to_rgba());

    // Compact rail color dot
    let compact_color_dot = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    compact_color_dot.add_css_class("markup-color-dot");
    let compact_dot_provider = gtk::CssProvider::new();
    attach_css(&compact_color_dot, &compact_dot_provider);

    let update_color_ui = Rc::new({
        let swatch_buttons = swatch_buttons.clone();
        let updating_color = updating_color.clone();
        let custom_color_btn = custom_color_btn.clone();
        let picker_chip_provider = picker_chip_provider.clone();
        let compact_dot_provider = compact_dot_provider.clone();
        let picker_hex_label = picker_hex_label.clone();
        let picker_sub_label = picker_sub_label.clone();
        move |color: StrokeColor, sync_overlay: Option<&LpEditMarkupOverlay>| {
            if updating_color.get() {
                return;
            }
            updating_color.set(true);

            let hex = color.to_hex();
            let (r, g, b) = color.to_rgb_tuple();
            let (h, s, l) = color.to_hsl_tuple();

            picker_chip_provider.load_from_string(&format!(
                ".picker-preview-chip {{ background-color: rgb({r}, {g}, {b}); }}"
            ));
            compact_dot_provider.load_from_string(&format!(
                ".markup-color-dot {{ background-color: rgb({r}, {g}, {b}); }}"
            ));
            picker_hex_label.set_label(&hex);
            picker_sub_label.set_label(&format!("RGB({r}, {g}, {b}) · HSL({h}°, {s}%, {l}%)"));
            custom_color_btn.set_rgba(&color.to_rgba());

            for (sc, btn) in swatch_buttons.borrow().iter() {
                let is_match = (sc.r - color.r).abs() < 0.02
                    && (sc.g - color.g).abs() < 0.02
                    && (sc.b - color.b).abs() < 0.02;
                if is_match {
                    btn.add_css_class("active-swatch");
                } else {
                    btn.remove_css_class("active-swatch");
                }
            }

            if let Some(ov) = sync_overlay {
                ov.set_color(color);
            }

            updating_color.set(false);
        }
    });

    // Helper: select a tool and keep expanded + compact toolbars + sliders synced
    let select_tool = Rc::new({
        let overlay = overlay.clone();
        let updating_tool = updating_tool.clone();
        let updating_sliders = updating_sliders.clone();
        let expanded_tool_buttons = expanded_tool_buttons.clone();
        let compact_tool_buttons = compact_tool_buttons.clone();
        let size_adj = size_adj.clone();
        let opacity_adj = opacity_adj.clone();
        let size_val_label = size_val_label.clone();
        let opacity_val_label = opacity_val_label.clone();
        move |tool: MarkupTool| {
            if updating_tool.get() {
                return;
            }
            updating_tool.set(true);

            overlay.set_tool(tool);

            for (t, btn) in expanded_tool_buttons.borrow().iter() {
                btn.set_active(*t == tool);
            }
            for (t, btn) in compact_tool_buttons.borrow().iter() {
                btn.set_active(*t == tool);
            }

            if tool != MarkupTool::ColorPicker && tool != MarkupTool::Select {
                updating_sliders.set(true);
                let sz = tool.default_size();
                let op = tool.default_opacity();
                size_adj.set_value(sz);
                opacity_adj.set_value((op * 100.0).round());
                size_val_label.set_label(&format!("{} px", sz.round() as i32));
                opacity_val_label.set_label(&format!("{}%", (op * 100.0).round() as i32));
                overlay.set_brush_size(sz);
                overlay.set_opacity(op);
                updating_sliders.set(false);
            }

            updating_tool.set(false);
        }
    });

    // Wire sliders -> overlay (also updates selected annotation live!)
    size_adj.connect_value_changed(glib::clone!(
        #[weak]
        overlay,
        #[weak]
        size_val_label,
        #[strong]
        updating_sliders,
        move |adj| {
            let v = adj.value();
            size_val_label.set_label(&format!("{} px", v.round() as i32));
            if !updating_sliders.get() {
                overlay.set_brush_size(v);
            }
        }
    ));

    opacity_adj.connect_value_changed(glib::clone!(
        #[weak]
        overlay,
        #[weak]
        opacity_val_label,
        #[strong]
        updating_sliders,
        move |adj| {
            let v = adj.value();
            opacity_val_label.set_label(&format!("{}%", v.round() as i32));
            if !updating_sliders.get() {
                overlay.set_opacity(v / 100.0);
            }
        }
    ));

    // Wire custom color button -> update UI + overlay
    custom_color_btn.connect_rgba_notify(glib::clone!(
        #[weak]
        overlay,
        #[strong]
        update_color_ui,
        move |btn| {
            let c = StrokeColor::from_rgba(&btn.rgba());
            update_color_ui(c, Some(&overlay));
        }
    ));

    // Wire overlay Color Picker signals
    overlay.connect_color_picked({
        let update_color_ui = update_color_ui.clone();
        move |_ov, rgba| {
            let c = StrokeColor::from_rgba(&rgba);
            update_color_ui(c, None);
        }
    });
    overlay.connect_color_hovered({
        let picker_chip_provider = picker_chip_provider.clone();
        let picker_hex_label = picker_hex_label.clone();
        let picker_sub_label = picker_sub_label.clone();
        move |_ov, rgba| {
            let c = StrokeColor::from_rgba(&rgba);
            let (r, g, b) = c.to_rgb_tuple();
            let (h, s, l) = c.to_hsl_tuple();
            picker_chip_provider.load_from_string(&format!(
                ".picker-preview-chip {{ background-color: rgb({r}, {g}, {b}); }}"
            ));
            picker_hex_label.set_label(&c.to_hex());
            picker_sub_label.set_label(&format!("RGB({r}, {g}, {b}) · HSL({h}°, {s}%, {l}%)"));
        }
    });

    // =========================================================================
    // Expanded Markup Sidebar Page
    // =========================================================================
    let expanded_page = gtk::Box::new(gtk::Orientation::Vertical, 0);
    expanded_page.set_vexpand(true);

    let prefs = adw::PreferencesPage::new();
    prefs.set_vexpand(true);

    // Group 1: Tools
    let tools_group = adw::PreferencesGroup::new();
    tools_group.set_title("Tools");
    let tools_grid = gtk::Grid::new();
    tools_grid.set_column_homogeneous(true);
    tools_grid.set_column_spacing(6);
    tools_grid.set_row_spacing(6);

    for (idx, &(tool, label, icon, tooltip)) in TOOL_SPECS.iter().enumerate() {
        let btn = gtk::ToggleButton::new();
        btn.set_tooltip_text(Some(tooltip));
        let content = adw::ButtonContent::builder()
            .icon_name(icon)
            .label(label)
            .halign(gtk::Align::Start)
            .build();
        btn.set_child(Some(&content));
        if tool == MarkupTool::Pen {
            btn.set_active(true);
        }
        let select_tool = select_tool.clone();
        let updating_tool = updating_tool.clone();
        btn.connect_toggled(move |b| {
            if updating_tool.get() {
                return;
            }
            if b.is_active() {
                select_tool(tool);
            } else {
                updating_tool.set(true);
                b.set_active(true);
                updating_tool.set(false);
            }
        });
        tools_grid.attach(&btn, (idx % 2) as i32, (idx / 2) as i32, 1, 1);
        expanded_tool_buttons.borrow_mut().push((tool, btn));
    }
    tools_group.add(&tools_grid);

    // Stamp counter reset row
    let stamp_row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    stamp_row.set_margin_top(6);
    let stamp_lbl = gtk::Label::new(Some("Reset step stamp counter"));
    stamp_lbl.add_css_class("caption");
    stamp_lbl.add_css_class("dimmed");
    stamp_lbl.set_xalign(0.0);
    stamp_lbl.set_hexpand(true);
    let reset_stamp_btn = gtk::Button::with_label("Reset #");
    reset_stamp_btn.add_css_class("flat");
    reset_stamp_btn.connect_clicked(glib::clone!(
        #[weak]
        overlay,
        move |_| overlay.reset_stamp_counter()
    ));
    stamp_row.append(&stamp_lbl);
    stamp_row.append(&reset_stamp_btn);
    tools_group.add(&stamp_row);
    prefs.add(&tools_group);

    // Group 2: Shapes + Fill Shapes switch
    let shapes_group = adw::PreferencesGroup::new();
    shapes_group.set_title("Shapes");
    let shapes_grid = gtk::Grid::new();
    shapes_grid.set_column_homogeneous(true);
    shapes_grid.set_column_spacing(6);
    shapes_grid.set_row_spacing(6);

    for (idx, &(tool, label, icon, tooltip)) in SHAPE_SPECS.iter().enumerate() {
        let btn = gtk::ToggleButton::new();
        btn.set_tooltip_text(Some(tooltip));
        let content = adw::ButtonContent::builder()
            .icon_name(icon)
            .label(label)
            .halign(gtk::Align::Start)
            .build();
        btn.set_child(Some(&content));
        let select_tool = select_tool.clone();
        let updating_tool = updating_tool.clone();
        btn.connect_toggled(move |b| {
            if updating_tool.get() {
                return;
            }
            if b.is_active() {
                select_tool(tool);
            } else {
                updating_tool.set(true);
                b.set_active(true);
                updating_tool.set(false);
            }
        });
        shapes_grid.attach(&btn, (idx % 2) as i32, (idx / 2) as i32, 1, 1);
        expanded_tool_buttons.borrow_mut().push((tool, btn));
    }
    shapes_group.add(&shapes_grid);

    let fill_row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    fill_row.set_margin_top(8);
    let fill_lbl = gtk::Label::new(Some("Fill Shapes"));
    fill_lbl.set_xalign(0.0);
    fill_lbl.set_hexpand(true);
    let fill_switch = gtk::Switch::new();
    fill_switch.set_tooltip_text(Some("Fill Rectangle & Ellipse interiors"));
    fill_switch.connect_state_set(glib::clone!(
        #[weak]
        overlay,
        #[upgrade_or]
        glib::Propagation::Proceed,
        move |_, active| {
            overlay.set_fill_shapes(active);
            glib::Propagation::Proceed
        }
    ));
    fill_row.append(&fill_lbl);
    fill_row.append(&fill_switch);
    shapes_group.add(&fill_row);
    prefs.add(&shapes_group);

    // Group 3: Color Swatches + Pinned Color Picker Readout
    let color_group = adw::PreferencesGroup::new();
    color_group.set_title("Color");

    let swatch_flow = gtk::FlowBox::new();
    swatch_flow.set_selection_mode(gtk::SelectionMode::None);
    swatch_flow.set_homogeneous(true);
    swatch_flow.set_max_children_per_line(5);
    swatch_flow.set_min_children_per_line(5);
    swatch_flow.set_column_spacing(6);
    swatch_flow.set_row_spacing(6);

    for &swatch_color in PRESET_COLORS {
        let btn = gtk::Button::new();
        btn.add_css_class("markup-swatch");
        btn.set_halign(gtk::Align::Center);
        btn.set_valign(gtk::Align::Center);
        btn.set_tooltip_text(Some(&swatch_color.to_hex()));
        let (r, g, b) = swatch_color.to_rgb_tuple();
        let provider = gtk::CssProvider::new();
        provider.load_from_string(&format!(
            ".markup-swatch {{ background: rgb({r}, {g}, {b}); }}"
        ));
        attach_css(&btn, &provider);

        btn.connect_clicked(glib::clone!(
            #[weak]
            overlay,
            #[strong]
            update_color_ui,
            move |_| {
                update_color_ui(swatch_color, Some(&overlay));
            }
        ));
        swatch_flow.insert(&btn, -1);
        swatch_buttons.borrow_mut().push((swatch_color, btn));
    }
    swatch_flow.insert(&custom_color_btn, -1);
    color_group.add(&swatch_flow);

    let picker_card = gtk::Box::new(gtk::Orientation::Vertical, 3);
    picker_card.add_css_class("card");
    picker_card.set_margin_top(10);
    let picker_top = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    picker_top.set_margin_top(8);
    picker_top.set_margin_start(10);
    picker_top.set_margin_end(6);
    picker_top.append(&picker_chip);
    picker_top.append(&picker_hex_label);
    picker_top.append(&copy_hex_btn);
    picker_sub_label.set_margin_start(10);
    picker_sub_label.set_margin_end(10);
    picker_hint_label.set_margin_start(10);
    picker_hint_label.set_margin_end(10);
    picker_hint_label.set_margin_bottom(8);
    picker_card.append(&picker_top);
    picker_card.append(&picker_sub_label);
    picker_card.append(&picker_hint_label);
    color_group.add(&picker_card);
    prefs.add(&color_group);

    // Group 4: Stroke / Text / Redact Size & Opacity
    let stroke_group = adw::PreferencesGroup::new();
    stroke_group.set_title("Size &amp; Opacity");
    let stroke_box = gtk::Box::new(gtk::Orientation::Vertical, 8);
    stroke_box.append(&make_labeled_slider_row("Size", &size_scale, &size_val_label));
    stroke_box.append(&make_labeled_slider_row(
        "Opacity",
        &opacity_scale,
        &opacity_val_label,
    ));
    stroke_group.add(&stroke_box);
    prefs.add(&stroke_group);

    // Group 5: History & Delete Selected
    let history_group = adw::PreferencesGroup::new();
    let history_box = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    history_box.set_homogeneous(true);

    let undo_btn = gtk::Button::from_icon_name("edit-undo-symbolic");
    undo_btn.set_tooltip_text(Some("Undo (Ctrl+Z)"));
    undo_btn.set_sensitive(false);
    undo_btn.connect_clicked(glib::clone!(
        #[weak]
        overlay,
        move |_| overlay.undo()
    ));

    let redo_btn = gtk::Button::from_icon_name("edit-redo-symbolic");
    redo_btn.set_tooltip_text(Some("Redo (Ctrl+Shift+Z)"));
    redo_btn.set_sensitive(false);
    redo_btn.connect_clicked(glib::clone!(
        #[weak]
        overlay,
        move |_| overlay.redo()
    ));

    let del_btn = gtk::Button::from_icon_name("user-trash-symbolic");
    del_btn.set_tooltip_text(Some("Delete Selected (Del)"));
    del_btn.set_sensitive(false);
    del_btn.connect_clicked(glib::clone!(
        #[weak]
        overlay,
        move |_| overlay.delete_selected()
    ));

    let clear_btn = gtk::Button::from_icon_name("edit-clear-symbolic");
    clear_btn.set_tooltip_text(Some("Clear All Markup"));
    clear_btn.set_sensitive(false);
    clear_btn.add_css_class("destructive-action");
    clear_btn.connect_clicked(glib::clone!(
        #[weak]
        overlay,
        move |_| overlay.clear()
    ));

    history_box.append(&undo_btn);
    history_box.append(&redo_btn);
    history_box.append(&del_btn);
    history_box.append(&clear_btn);
    history_group.add(&history_box);
    prefs.add(&history_group);

    expanded_page.append(&prefs);

    // Bottom footer with collapse arrow icon
    let footer = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    footer.add_css_class("markup-sidebar-footer");
    let footer_lbl = gtk::Label::new(Some("Compact toolbar"));
    footer_lbl.add_css_class("caption");
    footer_lbl.add_css_class("dimmed");
    footer_lbl.set_xalign(0.0);
    footer_lbl.set_hexpand(true);

    let collapse_btn = gtk::Button::from_icon_name("go-next-symbolic");
    collapse_btn.set_tooltip_text(Some("Collapse to icon-only rail"));
    collapse_btn.add_css_class("flat");
    collapse_btn.connect_clicked({
        let on_collapse_toggle = on_collapse_toggle.clone();
        move |_| on_collapse_toggle(true)
    });
    footer.append(&footer_lbl);
    footer.append(&collapse_btn);
    expanded_page.append(&footer);

    // =========================================================================
    // Compact Vertical Markup Rail (STRICTLY icon width, NO Adjust/Color tabs)
    // =========================================================================
    let compact_rail = gtk::Box::new(gtk::Orientation::Vertical, 3);
    compact_rail.add_css_class("markup-compact-rail");
    compact_rail.set_vexpand(true);
    compact_rail.set_hexpand(false);
    compact_rail.set_halign(gtk::Align::End);

    let rail_scroller = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .vscrollbar_policy(gtk::PolicyType::Automatic)
        .propagate_natural_width(true)
        .vexpand(true)
        .hexpand(false)
        .build();
    let rail_tools_box = gtk::Box::new(gtk::Orientation::Vertical, 2);
    rail_tools_box.set_hexpand(false);

    for &(tool, _label, icon, tooltip) in TOOL_SPECS.iter().chain(SHAPE_SPECS.iter()) {
        let btn = gtk::ToggleButton::new();
        btn.set_icon_name(icon);
        btn.set_tooltip_text(Some(tooltip));
        btn.add_css_class("flat");
        if tool == MarkupTool::Pen {
            btn.set_active(true);
        }
        let select_tool = select_tool.clone();
        let updating_tool = updating_tool.clone();
        btn.connect_toggled(move |b| {
            if updating_tool.get() {
                return;
            }
            if b.is_active() {
                select_tool(tool);
            } else {
                updating_tool.set(true);
                b.set_active(true);
                updating_tool.set(false);
            }
        });
        rail_tools_box.append(&btn);
        compact_tool_buttons.borrow_mut().push((tool, btn));
    }

    rail_tools_box.append(&gtk::Separator::new(gtk::Orientation::Horizontal));

    // Compact color dot menu button with quick swatch popover
    let color_pop = gtk::Popover::new();
    let pop_flow = gtk::FlowBox::new();
    pop_flow.set_selection_mode(gtk::SelectionMode::None);
    pop_flow.set_max_children_per_line(4);
    pop_flow.set_min_children_per_line(4);
    pop_flow.set_column_spacing(6);
    pop_flow.set_row_spacing(6);
    pop_flow.set_margin_top(8);
    pop_flow.set_margin_bottom(8);
    pop_flow.set_margin_start(8);
    pop_flow.set_margin_end(8);
    for &sc in PRESET_COLORS {
        let sw = gtk::Button::new();
        sw.add_css_class("markup-swatch");
        let (r, g, b) = sc.to_rgb_tuple();
        let p = gtk::CssProvider::new();
        p.load_from_string(&format!(
            ".markup-swatch {{ background: rgb({r}, {g}, {b}); }}"
        ));
        attach_css(&sw, &p);
        sw.connect_clicked(glib::clone!(
            #[weak]
            overlay,
            #[weak]
            color_pop,
            #[strong]
            update_color_ui,
            move |_| {
                update_color_ui(sc, Some(&overlay));
                color_pop.popdown();
            }
        ));
        pop_flow.insert(&sw, -1);
    }
    color_pop.set_child(Some(&pop_flow));

    let compact_color_btn = gtk::MenuButton::new();
    compact_color_btn.add_css_class("flat");
    compact_color_btn.set_tooltip_text(Some("Markup Color"));
    compact_color_btn.set_direction(gtk::ArrowType::Left);
    compact_color_btn.set_popover(Some(&color_pop));
    let dot_center = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    dot_center.set_halign(gtk::Align::Center);
    dot_center.set_valign(gtk::Align::Center);
    dot_center.append(&compact_color_dot);
    compact_color_btn.set_child(Some(&dot_center));
    rail_tools_box.append(&compact_color_btn);

    let c_undo_btn = gtk::Button::from_icon_name("edit-undo-symbolic");
    c_undo_btn.add_css_class("flat");
    c_undo_btn.set_tooltip_text(Some("Undo (Ctrl+Z)"));
    c_undo_btn.set_sensitive(false);
    c_undo_btn.connect_clicked(glib::clone!(
        #[weak]
        overlay,
        move |_| overlay.undo()
    ));

    let c_redo_btn = gtk::Button::from_icon_name("edit-redo-symbolic");
    c_redo_btn.add_css_class("flat");
    c_redo_btn.set_tooltip_text(Some("Redo (Ctrl+Shift+Z)"));
    c_redo_btn.set_sensitive(false);
    c_redo_btn.connect_clicked(glib::clone!(
        #[weak]
        overlay,
        move |_| overlay.redo()
    ));

    let c_clear_btn = gtk::Button::from_icon_name("edit-clear-symbolic");
    c_clear_btn.add_css_class("flat");
    c_clear_btn.set_tooltip_text(Some("Clear All Markup"));
    c_clear_btn.set_sensitive(false);
    c_clear_btn.connect_clicked(glib::clone!(
        #[weak]
        overlay,
        move |_| overlay.clear()
    ));

    rail_tools_box.append(&c_undo_btn);
    rail_tools_box.append(&c_redo_btn);
    rail_tools_box.append(&c_clear_btn);

    rail_scroller.set_child(Some(&rail_tools_box));
    compact_rail.append(&rail_scroller);

    // Bottom expand arrow button (returns to full sidebar with all 3 tabs!)
    compact_rail.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
    let expand_btn = gtk::Button::from_icon_name("go-previous-symbolic");
    expand_btn.set_tooltip_text(Some("Expand full sidebar"));
    expand_btn.add_css_class("flat");
    expand_btn.connect_clicked({
        let on_collapse_toggle = on_collapse_toggle.clone();
        move |_| on_collapse_toggle(false)
    });
    compact_rail.append(&expand_btn);

    // Sync sensitivity on state-changed / selection-changed
    overlay.connect_state_changed(glib::clone!(
        #[weak]
        undo_btn,
        #[weak]
        redo_btn,
        #[weak]
        clear_btn,
        #[weak]
        c_undo_btn,
        #[weak]
        c_redo_btn,
        #[weak]
        c_clear_btn,
        move |ov| {
            let can_undo = ov.can_undo();
            let can_redo = ov.can_redo();
            let has_items = !ov.is_empty();
            undo_btn.set_sensitive(can_undo);
            redo_btn.set_sensitive(can_redo);
            clear_btn.set_sensitive(has_items);
            c_undo_btn.set_sensitive(can_undo);
            c_redo_btn.set_sensitive(can_redo);
            c_clear_btn.set_sensitive(has_items);
        }
    ));

    overlay.connect_selection_changed(glib::clone!(
        #[weak]
        del_btn,
        move |_ov, has_sel| {
            del_btn.set_sensitive(has_sel);
        }
    ));

    update_color_ui(overlay.color(), None);

    let reset_fn = Rc::new({
        let overlay = overlay.clone();
        move || {
            overlay.reset_all();
        }
    });

    MarkupWidgets {
        expanded_page,
        compact_rail,
        reset_fn,
    }
}

// =============================================================================
// Color Adjustments Sidebar Page (with Filter Presets & Save Custom Preset)
// =============================================================================

pub struct ColorWidgets {
    pub page: adw::PreferencesPage,
    pub get_adjustments: Rc<dyn Fn() -> ColorAdjustments>,
    pub reset_fn: Rc<dyn Fn()>,
}

pub fn build_color_widgets(
    on_change: impl Fn(ColorAdjustments) + 'static,
    on_compare: impl Fn(bool) + 'static,
) -> ColorWidgets {
    let on_change = Rc::new(on_change);
    let state = Rc::new(RefCell::new(ColorAdjustments::default()));
    let updating = Rc::new(Cell::new(false));
    let sync_fns: Rc<RefCell<Vec<Box<dyn Fn(&ColorAdjustments)>>>> =
        Rc::new(RefCell::new(Vec::new()));

    let page = adw::PreferencesPage::new();
    page.set_vexpand(true);

    // Top row: Auto Enhance + Compare Original
    let top_group = adw::PreferencesGroup::new();
    let top_row = gtk::Box::new(gtk::Orientation::Horizontal, 6);

    let auto_btn = gtk::Button::new();
    auto_btn.set_hexpand(true);
    auto_btn.add_css_class("suggested-action");
    let auto_content = adw::ButtonContent::builder()
        .icon_name("applications-graphics-symbolic")
        .label("Auto Enhance")
        .build();
    auto_btn.set_child(Some(&auto_content));
    auto_btn.set_tooltip_text(Some("Apply balanced light, contrast, color, and sharpness"));

    let compare_btn = gtk::ToggleButton::new();
    compare_btn.set_icon_name("view-reveal-symbolic");
    compare_btn.set_tooltip_text(Some("Compare with Original"));
    compare_btn.connect_toggled(move |b| on_compare(b.is_active()));

    top_row.append(&auto_btn);
    top_row.append(&compare_btn);
    top_group.add(&top_row);
    page.add(&top_group);

    let reset_btn = gtk::Button::with_label("_Reset Color");
    reset_btn.set_use_underline(true);
    reset_btn.set_halign(gtk::Align::End);
    reset_btn.add_css_class("flat");
    reset_btn.set_sensitive(false);

    let notify_change = Rc::new({
        let state = state.clone();
        let on_change = on_change.clone();
        let reset_btn = reset_btn.clone();
        move || {
            let cur = state.borrow().clone();
            reset_btn.set_sensitive(!cur.is_default());
            on_change(cur);
        }
    });

    // Helper: apply a full ColorAdjustments struct into all controls
    let gray_btn = gtk::ToggleButton::with_label("Grayscale");
    let sepia_btn = gtk::ToggleButton::with_label("Sepia");

    let apply_state_to_ui = Rc::new({
        let state = state.clone();
        let updating = updating.clone();
        let sync_fns = sync_fns.clone();
        let gray_btn = gray_btn.clone();
        let sepia_btn = sepia_btn.clone();
        let notify_change = notify_change.clone();
        move |new_state: ColorAdjustments| {
            updating.set(true);
            state.replace(new_state.clone());
            for f in sync_fns.borrow().iter() {
                f(&new_state);
            }
            gray_btn.set_active(new_state.grayscale);
            sepia_btn.set_active(new_state.sepia);
            updating.set(false);
            notify_change();
        }
    });

    // Filter Presets group (built-ins + saved custom presets)
    let presets_group = adw::PreferencesGroup::new();
    presets_group.set_title("Filter Presets");

    let presets_flow = gtk::FlowBox::new();
    presets_flow.set_selection_mode(gtk::SelectionMode::None);
    presets_flow.set_column_spacing(6);
    presets_flow.set_row_spacing(6);
    presets_flow.set_max_children_per_line(3);

    let populate_presets: Rc<RefCell<Option<Rc<dyn Fn()>>>> = Rc::new(RefCell::new(None));
    let populate_impl = Rc::new({
        let presets_flow = presets_flow.clone();
        let apply_state_to_ui = apply_state_to_ui.clone();
        let populate_presets = populate_presets.clone();
        move || {
            while let Some(child) = presets_flow.first_child() {
                presets_flow.remove(&child);
            }
            let mut all = FilterPreset::builtins();
            all.extend(FilterPreset::load_custom());
            for preset in all {
                let adj_clone = preset.adjustments.clone();
                if preset.is_custom {
                    let wrap = gtk::Box::new(gtk::Orientation::Horizontal, 0);
                    wrap.add_css_class("linked");
                    let btn = gtk::Button::with_label(&preset.name);
                    btn.add_css_class("preset-chip");
                    let apply = apply_state_to_ui.clone();
                    btn.connect_clicked(move |_| apply(adj_clone.clone()));

                    let del = gtk::Button::from_icon_name("window-close-symbolic");
                    del.set_tooltip_text(Some("Delete custom preset"));
                    del.add_css_class("preset-chip");
                    let name = preset.name.clone();
                    let pop_ref = populate_presets.clone();
                    del.connect_clicked(move |_| {
                        let _ = FilterPreset::delete_custom(&name);
                        if let Some(f) = pop_ref.borrow().as_ref() {
                            f();
                        }
                    });
                    wrap.append(&btn);
                    wrap.append(&del);
                    presets_flow.insert(&wrap, -1);
                } else {
                    let btn = gtk::Button::with_label(&preset.name);
                    btn.add_css_class("preset-chip");
                    let apply = apply_state_to_ui.clone();
                    btn.connect_clicked(move |_| apply(adj_clone.clone()));
                    presets_flow.insert(&btn, -1);
                }
            }
        }
    });
    populate_presets.replace(Some(populate_impl.clone()));
    populate_impl();
    presets_group.add(&presets_flow);

    // Save custom preset row
    let save_preset_row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    save_preset_row.set_margin_top(8);
    let preset_entry = gtk::Entry::new();
    preset_entry.set_placeholder_text(Some("Save current as preset…"));
    preset_entry.set_hexpand(true);
    let save_preset_btn = gtk::Button::with_label("Save");
    let do_save_preset = {
        let preset_entry = preset_entry.clone();
        let state = state.clone();
        let populate_impl = populate_impl.clone();
        move || {
            let name = preset_entry.text().to_string();
            if !name.trim().is_empty() {
                let _ = FilterPreset::save_custom(&name, &state.borrow());
                preset_entry.set_text("");
                populate_impl();
            }
        }
    };
    let dsp1 = do_save_preset.clone();
    save_preset_btn.connect_clicked(move |_| dsp1());
    preset_entry.connect_activate(move |_| do_save_preset());
    save_preset_row.append(&preset_entry);
    save_preset_row.append(&save_preset_btn);
    presets_group.add(&save_preset_row);
    page.add(&presets_group);

    let add_slider = |group: &adw::PreferencesGroup,
                      label: &str,
                      min: f64,
                      max: f64,
                      getter: fn(&ColorAdjustments) -> f32,
                      setter: fn(&mut ColorAdjustments, f32),
                      unit_fmt: fn(f64) -> String| {
        let adj = gtk::Adjustment::new(0.0, min, max, 1.0, 10.0, 0.0);
        let scale = gtk::Scale::new(gtk::Orientation::Horizontal, Some(&adj));
        scale.set_draw_value(false);
        scale.set_hexpand(true);
        if min < 0.0 {
            scale.add_mark(0.0, gtk::PositionType::Bottom, None);
        }

        let val_lbl = gtk::Label::new(Some(&unit_fmt(0.0)));
        val_lbl.add_css_class("color-value-label");
        val_lbl.add_css_class("dimmed");
        val_lbl.set_xalign(1.0);

        let row = make_labeled_slider_row(label, &scale, &val_lbl);

        let reset_row_click = gtk::GestureClick::new();
        reset_row_click.set_button(1);
        reset_row_click.connect_pressed(glib::clone!(
            #[weak]
            adj,
            move |_, n_press, _, _| {
                if n_press == 2 {
                    adj.set_value(0.0);
                }
            }
        ));
        val_lbl.add_controller(reset_row_click);

        let state_c = state.clone();
        let updating_c = updating.clone();
        let notify_c = notify_change.clone();
        let val_lbl_c = val_lbl.clone();
        adj.connect_value_changed(move |a| {
            let v = a.value();
            val_lbl_c.set_label(&unit_fmt(v));
            if updating_c.get() {
                return;
            }
            setter(&mut state_c.borrow_mut(), (v / 100.0) as f32);
            notify_c();
        });

        let adj_sync = adj.clone();
        let val_sync = val_lbl.clone();
        sync_fns.borrow_mut().push(Box::new(move |cur| {
            let v = (getter(cur) * 100.0) as f64;
            adj_sync.set_value(v);
            val_sync.set_label(&unit_fmt(v));
        }));

        group.add(&row);
    };

    fn fmt_signed(v: f64) -> String {
        let i = v.round() as i32;
        if i > 0 {
            format!("+{i}")
        } else {
            format!("{i}")
        }
    }
    fn fmt_unsigned(v: f64) -> String {
        format!("{}%", v.round() as i32)
    }
    fn fmt_hue(v: f64) -> String {
        let deg = (v * 1.8).round() as i32;
        if deg > 0 {
            format!("+{deg}°")
        } else {
            format!("{deg}°")
        }
    }

    let light_group = adw::PreferencesGroup::new();
    light_group.set_title("Light");
    add_slider(
        &light_group,
        "Exposure",
        -100.0,
        100.0,
        |c| c.exposure,
        |c, v| c.exposure = v,
        fmt_signed,
    );
    add_slider(
        &light_group,
        "Brightness",
        -100.0,
        100.0,
        |c| c.brightness,
        |c, v| c.brightness = v,
        fmt_signed,
    );
    add_slider(
        &light_group,
        "Contrast",
        -100.0,
        100.0,
        |c| c.contrast,
        |c, v| c.contrast = v,
        fmt_signed,
    );
    add_slider(
        &light_group,
        "Highlights",
        -100.0,
        100.0,
        |c| c.highlights,
        |c, v| c.highlights = v,
        fmt_signed,
    );
    add_slider(
        &light_group,
        "Shadows",
        -100.0,
        100.0,
        |c| c.shadows,
        |c, v| c.shadows = v,
        fmt_signed,
    );
    page.add(&light_group);

    let color_group = adw::PreferencesGroup::new();
    color_group.set_title("Color");
    add_slider(
        &color_group,
        "Saturation",
        -100.0,
        100.0,
        |c| c.saturation,
        |c, v| c.saturation = v,
        fmt_signed,
    );
    add_slider(
        &color_group,
        "Warmth",
        -100.0,
        100.0,
        |c| c.warmth,
        |c, v| c.warmth = v,
        fmt_signed,
    );
    add_slider(
        &color_group,
        "Tint",
        -100.0,
        100.0,
        |c| c.tint,
        |c, v| c.tint = v,
        fmt_signed,
    );
    add_slider(
        &color_group,
        "Hue",
        -100.0,
        100.0,
        |c| c.hue,
        |c, v| c.hue = v,
        fmt_hue,
    );
    page.add(&color_group);

    let detail_group = adw::PreferencesGroup::new();
    detail_group.set_title("Detail &amp; Effects");
    add_slider(
        &detail_group,
        "Sharpness",
        0.0,
        100.0,
        |c| c.sharpness,
        |c, v| c.sharpness = v,
        fmt_unsigned,
    );
    add_slider(
        &detail_group,
        "Vignette",
        0.0,
        100.0,
        |c| c.vignette,
        |c, v| c.vignette = v,
        fmt_unsigned,
    );

    let fx_row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    fx_row.set_homogeneous(true);
    fx_row.set_margin_top(10);

    gray_btn.connect_toggled({
        let state = state.clone();
        let updating = updating.clone();
        let notify_change = notify_change.clone();
        move |b| {
            if updating.get() {
                return;
            }
            state.borrow_mut().grayscale = b.is_active();
            notify_change();
        }
    });
    sepia_btn.connect_toggled({
        let state = state.clone();
        let updating = updating.clone();
        let notify_change = notify_change.clone();
        move |b| {
            if updating.get() {
                return;
            }
            state.borrow_mut().sepia = b.is_active();
            notify_change();
        }
    });

    fx_row.append(&gray_btn);
    fx_row.append(&sepia_btn);
    detail_group.add(&fx_row);
    page.add(&detail_group);

    let reset_group = adw::PreferencesGroup::new();
    reset_group.add(&reset_btn);
    page.add(&reset_group);

    auto_btn.connect_clicked({
        let apply_state_to_ui = apply_state_to_ui.clone();
        move |_| apply_state_to_ui(ColorAdjustments::auto_enhance())
    });

    let reset_fn = Rc::new({
        let apply_state_to_ui = apply_state_to_ui.clone();
        move || apply_state_to_ui(ColorAdjustments::default())
    });

    reset_btn.connect_clicked({
        let reset_fn = reset_fn.clone();
        move |_| reset_fn()
    });

    let get_adjustments = Rc::new({
        let state = state.clone();
        move || state.borrow().clone()
    });

    ColorWidgets {
        page,
        get_adjustments,
        reset_fn,
    }
}

#[allow(deprecated)]
fn attach_css(widget: &impl IsA<gtk::Widget>, provider: &gtk::CssProvider) {
    widget
        .style_context()
        .add_provider(provider, gtk::STYLE_PROVIDER_PRIORITY_APPLICATION);
}

fn make_labeled_slider_row(
    title: &str,
    scale: &gtk::Scale,
    value_label: &gtk::Label,
) -> gtk::Box {
    let container = gtk::Box::new(gtk::Orientation::Vertical, 2);
    container.set_margin_bottom(6);

    let header = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    let lbl = gtk::Label::new(Some(title));
    lbl.set_xalign(0.0);
    lbl.set_hexpand(true);
    header.append(&lbl);
    header.append(value_label);

    container.append(&header);
    container.append(scale);
    container
}
