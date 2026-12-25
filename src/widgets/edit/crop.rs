// Copyright (c) 2024-2026 Sophie Herold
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

//! Shows an resizable cropping selection

use std::cell::{Cell, OnceCell, RefCell};
use std::rc::Rc;
use std::sync::Arc;

use adw::prelude::*;
use adw::subclass::prelude::*;
use adw::{glib, gtk};
use glycin::{Operation, Operations};

use crate::deps::*;
use crate::editing::color::ColorAdjustments;
use crate::editing::preview::EditingError;
use crate::util::ErrorType;
use crate::util::gettext::*;
use crate::util::root::ParentWindow;
use crate::widgets::LpImage;
use crate::widgets::edit::sidebar_panels::{build_color_widgets, build_markup_widgets};
use crate::widgets::edit::{LpEditCropSelection, LpEditMarkupOverlay};

/// Aspect ratio modes that can be selected
#[derive(Debug, Clone, Copy, Default, glib::Enum, glib::Variant)]
#[enum_type(name = "LpAspectRatio")]
pub enum LpAspectRatio {
    #[default]
    Free,
    Original,
    /// 1.0
    Square,
    /// 1.25
    R5to4,
    /// 1.33
    R4to3,
    /// 1.5
    R3to2,
    /// 1.77
    R16to9,
}

#[derive(Debug, Clone, Copy, Default, glib::Enum, glib::Variant)]
#[enum_type(name = "LpOrientation")]
pub enum LpOrientation {
    #[default]
    Landscape,
    Portrait,
}

mod imp {
    use super::*;

    #[derive(Default, gtk::CompositeTemplate, glib::Properties)]
    #[properties(wrapper_type = super::LpEditCrop)]
    #[template(file = "crop.ui")]
    pub struct LpEditCrop {
        #[template_child]
        pub(super) image: TemplateChild<LpImage>,
        #[template_child]
        pub(super) markup_overlay: TemplateChild<LpEditMarkupOverlay>,
        #[template_child]
        pub(super) selection: TemplateChild<LpEditCropSelection>,
        #[template_child]
        aspect_ratio_buttons: TemplateChild<gtk::Widget>,
        #[template_child]
        sidebar_shell_stack: TemplateChild<gtk::Stack>,
        #[template_child]
        sidebar_tabs: TemplateChild<gtk::Stack>,
        #[template_child]
        tab_adjust_btn: TemplateChild<gtk::ToggleButton>,
        #[template_child]
        tab_markup_btn: TemplateChild<gtk::ToggleButton>,
        #[template_child]
        tab_color_btn: TemplateChild<gtk::ToggleButton>,
        #[template_child]
        straighten_host: TemplateChild<gtk::Box>,
        #[template_child]
        markup_tab_host: TemplateChild<gtk::Box>,
        #[template_child]
        color_tab_host: TemplateChild<gtk::Box>,
        #[template_child]
        markup_compact_host: TemplateChild<gtk::Box>,

        switching_tab: Cell<bool>,
        straighten_adj: RefCell<Option<gtk::Adjustment>>,
        get_color_adjustments: RefCell<Option<Rc<dyn Fn() -> ColorAdjustments>>>,
        reset_color_fn: RefCell<Option<Rc<dyn Fn()>>>,
        reset_markup_fn: RefCell<Option<Rc<dyn Fn()>>>,

        #[property(get, construct_only)]
        original_image: OnceCell<LpImage>,

        #[property(get, set)]
        child: OnceCell<gtk::Widget>,
    }

    impl std::fmt::Debug for LpEditCrop {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.debug_struct("LpEditCrop").finish_non_exhaustive()
        }
    }

    #[glib::object_subclass]
    impl ObjectSubclass for LpEditCrop {
        const NAME: &'static str = "LpEditCrop";
        type Type = super::LpEditCrop;
        type ParentType = adw::Bin;

        fn class_init(klass: &mut Self::Class) {
            LpEditMarkupOverlay::ensure_type();
            Self::bind_template(klass);

            klass.install_action("edit-crop.mirror-horizontally", None, |obj, _, _| {
                obj.imp().apply_mirror_horizontally();
            });
            klass.install_action("edit-crop.mirror-vertically", None, |obj, _, _| {
                obj.imp().apply_mirror_vertically()
            });
            klass.install_action("edit-crop.rotate-cw", None, |obj, _, _| {
                obj.imp().apply_rotate_cw()
            });
            klass.install_action("edit-crop.rotate-ccw", None, |obj, _, _| {
                obj.imp().apply_rotate_ccw()
            });
            klass.install_action("edit-crop.reset", None, |obj, _, _| {
                obj.handle_error(obj.imp().apply_reset())
            });
            klass.install_action("edit-crop.apply-crop", None, |obj, _, _| {
                obj.imp().apply_crop()
            });
            klass.install_action("edit-crop.markup-undo", None, |obj, _, _| {
                obj.imp().markup_overlay.undo();
            });
            klass.install_action("edit-crop.markup-redo", None, |obj, _, _| {
                obj.imp().markup_overlay.redo();
            });

            klass.add_shortcut(
                &gtk::Shortcut::builder()
                    .action(&gtk::NamedAction::new("edit-crop.markup-undo"))
                    .trigger(&gtk::KeyvalTrigger::new(
                        gdk::Key::z,
                        gdk::ModifierType::CONTROL_MASK,
                    ))
                    .build(),
            );
            klass.add_shortcut(
                &gtk::Shortcut::builder()
                    .action(&gtk::NamedAction::new("edit-crop.markup-redo"))
                    .trigger(&gtk::KeyvalTrigger::new(
                        gdk::Key::z,
                        gdk::ModifierType::CONTROL_MASK.union(gdk::ModifierType::SHIFT_MASK),
                    ))
                    .build(),
            );

            klass.add_shortcut(
                &gtk::Shortcut::builder()
                    .action(&gtk::NamedAction::new("edit-crop.mirror-horizontally"))
                    .trigger(&gtk::KeyvalTrigger::new(
                        gdk::Key::H,
                        gdk::ModifierType::NO_MODIFIER_MASK,
                    ))
                    .build(),
            );

            klass.add_shortcut(
                &gtk::Shortcut::builder()
                    .action(&gtk::NamedAction::new("edit-crop.mirror-vertically"))
                    .trigger(&gtk::KeyvalTrigger::new(
                        gdk::Key::V,
                        gdk::ModifierType::NO_MODIFIER_MASK,
                    ))
                    .build(),
            );

            klass.add_shortcut(
                &gtk::Shortcut::builder()
                    .action(&gtk::NamedAction::new("edit-crop.rotate-cw"))
                    .trigger(&gtk::KeyvalTrigger::new(
                        gdk::Key::R,
                        gdk::ModifierType::CONTROL_MASK,
                    ))
                    .build(),
            );

            klass.add_shortcut(
                &gtk::Shortcut::builder()
                    .action(&gtk::NamedAction::new("edit-crop.rotate-ccw"))
                    .trigger(&gtk::KeyvalTrigger::new(
                        gdk::Key::R,
                        gdk::ModifierType::CONTROL_MASK.union(gdk::ModifierType::SHIFT_MASK),
                    ))
                    .build(),
            );

            klass.add_shortcut(
                &gtk::Shortcut::builder()
                    .action(&gtk::NamedAction::new("edit-crop.apply-crop"))
                    .trigger(&gtk::KeyvalTrigger::new(
                        gdk::Key::Return,
                        gdk::ModifierType::CONTROL_MASK,
                    ))
                    .build(),
            );
        }

        fn instance_init(obj: &glib::subclass::InitializingObject<Self>) {
            obj.init_template();
        }
    }

    #[glib::derived_properties]
    impl ObjectImpl for LpEditCrop {
        fn constructed(&self) {
            self.parent_constructed();

            let obj = &*self.obj();

            obj.child().set_parent(obj);

            self.image.duplicate_from(&obj.original_image());

            let actions = gio::SimpleActionGroup::new();
            actions.add_action(&gio::PropertyAction::new(
                "aspect-ratio",
                &*self.selection,
                "aspect_ratio",
            ));
            actions.add_action(&gio::PropertyAction::new(
                "orientation",
                &*self.selection,
                "orientation",
            ));

            obj.insert_action_group("edit-crop", Some(&actions));

            obj.action_set_enabled("edit-crop.reset", false);

            self.selection.connect_cropped_notify(glib::clone!(
                #[weak]
                obj,
                move |_| {
                    obj.action_set_enabled("edit-crop.reset", obj.imp().is_reset_enabled());
                }
            ));

            self.selection.connect_orientation_notify(glib::clone!(
                #[weak]
                obj,
                move |_| {
                    obj.imp().asepect_ratio_orientation_changed();
                }
            ));

            // Wire Markup overlay & Color / Markup sidebar panels
            self.markup_overlay.set_image(&self.image);

            let markup_widgets = build_markup_widgets(
                &self.markup_overlay,
                glib::clone!(
                    #[weak]
                    obj,
                    move |collapsed| {
                        obj.imp().set_markup_compact(collapsed);
                    }
                ),
            );
            self.markup_tab_host.append(&markup_widgets.expanded_page);
            self.markup_compact_host.append(&markup_widgets.compact_rail);
            self.reset_markup_fn
                .replace(Some(markup_widgets.reset_fn));

            // Wire Straighten (-45° ..= +45°) slider + Rule-of-Thirds grid toggle in Adjust tab
            let straighten_adj = gtk::Adjustment::new(0.0, -45.0, 45.0, 0.5, 5.0, 0.0);
            let straighten_scale = gtk::Scale::new(gtk::Orientation::Horizontal, Some(&straighten_adj));
            straighten_scale.set_draw_value(false);
            straighten_scale.set_hexpand(true);
            straighten_scale.add_mark(0.0, gtk::PositionType::Bottom, None);

            let straighten_lbl = gtk::Label::new(Some("0.0°"));
            straighten_lbl.add_css_class("color-value-label");
            straighten_lbl.add_css_class("dimmed");
            straighten_lbl.set_xalign(1.0);
            let reset_s_click = gtk::GestureClick::new();
            reset_s_click.set_button(1);
            reset_s_click.connect_pressed(glib::clone!(
                #[weak]
                straighten_adj,
                move |_, n_press, _, _| {
                    if n_press == 2 {
                        straighten_adj.set_value(0.0);
                    }
                }
            ));
            straighten_lbl.add_controller(reset_s_click);

            let s_top = gtk::Box::new(gtk::Orientation::Horizontal, 6);
            let s_title = gtk::Label::new(Some("Angle"));
            s_title.set_xalign(0.0);
            s_title.set_hexpand(true);
            s_top.append(&s_title);
            s_top.append(&straighten_lbl);

            let grid_row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
            let grid_lbl = gtk::Label::new(Some("Rule of Thirds Grid"));
            grid_lbl.set_xalign(0.0);
            grid_lbl.set_hexpand(true);
            let grid_switch = gtk::Switch::new();
            grid_switch.connect_state_set(glib::clone!(
                #[weak]
                obj,
                #[upgrade_or]
                glib::Propagation::Proceed,
                move |_, active| {
                    obj.imp().markup_overlay.set_show_grid(active);
                    glib::Propagation::Proceed
                }
            ));
            grid_row.append(&grid_lbl);
            grid_row.append(&grid_switch);

            straighten_adj.connect_value_changed(glib::clone!(
                #[weak]
                obj,
                #[weak]
                straighten_lbl,
                #[weak]
                grid_switch,
                move |adj| {
                    let deg = adj.value();
                    straighten_lbl.set_label(&format!("{deg:+.1}°"));
                    obj.imp().image.set_straighten_deg(deg);
                    obj.imp().markup_overlay.invalidate_redact_cache();
                    if deg.abs() >= 0.05 {
                        obj.imp().markup_overlay.set_show_grid(true);
                    } else if !grid_switch.is_active() {
                        obj.imp().markup_overlay.set_show_grid(false);
                    }
                    if obj.root().is_some() {
                        obj.edit_window().refresh_save_state();
                    }
                }
            ));

            self.straighten_host.append(&s_top);
            self.straighten_host.append(&straighten_scale);
            self.straighten_host.append(&grid_row);
            self.straighten_adj.replace(Some(straighten_adj));

            let color_widgets = build_color_widgets(
                glib::clone!(
                    #[weak]
                    obj,
                    move |adjustments| {
                        obj.imp().image.set_color_adjustments(adjustments);
                        obj.imp().markup_overlay.invalidate_redact_cache();
                        if obj.root().is_some() {
                            obj.edit_window().refresh_save_state();
                        }
                    }
                ),
                glib::clone!(
                    #[weak]
                    obj,
                    move |compare| {
                        obj.imp().image.set_compare_original(compare);
                        obj.imp().markup_overlay.set_compare_original(compare);
                    }
                ),
            );
            self.color_tab_host.append(&color_widgets.page);
            self.get_color_adjustments
                .replace(Some(color_widgets.get_adjustments));
            self.reset_color_fn.replace(Some(color_widgets.reset_fn));

            self.markup_overlay.connect_state_changed(glib::clone!(
                #[weak]
                obj,
                move |_| {
                    if obj.root().is_some() {
                        obj.edit_window().refresh_save_state();
                    }
                }
            ));

            // Wire top 3-tab switcher (Adjust | Markup | Color)
            for (btn, tab_name) in [
                (&*self.tab_adjust_btn, "adjust"),
                (&*self.tab_markup_btn, "markup"),
                (&*self.tab_color_btn, "color"),
            ] {
                btn.connect_toggled(glib::clone!(
                    #[weak]
                    obj,
                    move |b| {
                        let imp = obj.imp();
                        if imp.switching_tab.get() {
                            return;
                        }
                        if b.is_active() {
                            imp.switch_sidebar_tab(tab_name);
                        } else {
                            imp.switching_tab.set(true);
                            b.set_active(true);
                            imp.switching_tab.set(false);
                        }
                    }
                ));
            }
        }

        fn dispose(&self) {
            self.obj().child().unparent();
        }
    }

    impl WidgetImpl for LpEditCrop {
        fn root(&self) {
            self.parent_root();
            let obj = self.obj();

            // Select correct orientation based on aspect ratio
            obj.handle_error(self.apply_reset());
        }
    }
    impl BinImpl for LpEditCrop {}

    impl LpEditCrop {
        fn reset_selection(&self) {
            self.selection.reset();
        }

        pub(super) fn apply_crop(&self) {
            if let Some(crop) = self.selection.crop_area_image_coord() {
                self.add_operation(Operation::Clip(crop));

                self.reset_selection();
            }
        }

        fn apply_mirror_horizontally(&self) {
            self.apply_crop();
            self.add_operation(Operation::MirrorHorizontally);

            self.reset_selection();
        }

        fn apply_mirror_vertically(&self) {
            self.apply_crop();
            self.add_operation(Operation::MirrorVertically);

            self.reset_selection();
        }

        fn apply_rotate_cw(&self) {
            self.apply_crop();
            self.add_operation(Operation::Rotate(gufo::common::orientation::Rotation::_270));

            self.reset_selection();
        }

        fn apply_rotate_ccw(&self) {
            self.apply_crop();
            self.add_operation(Operation::Rotate(gufo::common::orientation::Rotation::_90));

            self.reset_selection();
        }

        /// Undo all operations that can be done in this window
        fn apply_reset(&self) -> Result<(), EditingError> {
            let obj = self.obj();

            self.image
                .set_operations(Some(Arc::new(Operations::new(Vec::new()))))?;
            self.image.set_straighten_deg(0.0);
            if let Some(adj) = self.straighten_adj.borrow().as_ref() {
                adj.set_value(0.0);
            }

            obj.edit_window().set_operations(None);
            self.reset_selection();

            let res = self.obj().activate_action(
                "edit-crop.aspect-ratio",
                Some(&LpAspectRatio::default().to_variant()),
            );
            if let Err(err) = res {
                tracing::error!("Failed to call action edit-crop.aspect-ratio: {err}");
            }

            let (w, h) = self.image.image_size();
            let orientation = if h > w {
                LpOrientation::Portrait
            } else {
                LpOrientation::Landscape
            };
            let res = self
                .obj()
                .activate_action("edit-crop.orientation", Some(&orientation.to_variant()));
            if let Err(err) = res {
                tracing::error!("Failed to call action edit-crop.orientation: {err}");
            }

            self.obj().action_set_enabled("edit-crop.reset", false);

            Ok(())
        }

        fn add_operation(&self, operation: Operation) {
            let obj = self.obj();

            let edit_window = obj.edit_window();
            let previous_operiatons = edit_window.operations();
            edit_window.add_operation(operation);
            let res = self.image.set_operations(edit_window.operations());

            if res.is_err() {
                obj.handle_error(res);
                // Reset to set of hopefully working operations
                edit_window.set_operations(previous_operiatons);
            } else {
                obj.action_set_enabled("edit-crop.reset", true);
            }
        }

        fn is_reset_enabled(&self) -> bool {
            self.obj().edit_window().operations().is_some()
                || self.selection.cropped()
                || self.image.straighten_deg().abs() >= 0.05
        }

        fn asepect_ratio_orientation_changed(&self) {
            match self.selection.orientation() {
                LpOrientation::Landscape => {
                    self.aspect_ratio_buttons
                        .remove_css_class("button-icons-portrait");
                }
                LpOrientation::Portrait => {
                    self.aspect_ratio_buttons
                        .add_css_class("button-icons-portrait");
                }
            }
        }

        pub(super) fn switch_sidebar_tab(&self, tab: &str) {
            self.switching_tab.set(true);
            self.tab_adjust_btn.set_active(tab == "adjust");
            self.tab_markup_btn.set_active(tab == "markup");
            self.tab_color_btn.set_active(tab == "color");
            self.switching_tab.set(false);

            self.sidebar_tabs.set_visible_child_name(tab);

            // Restore full sidebar width when leaving compact Markup rail
            if tab != "markup" {
                self.set_markup_compact(false);
            }

            // Toggle canvas interactivity per active tab
            let on_adjust = tab == "adjust";
            let on_markup = tab == "markup";
            self.selection.set_visible(on_adjust);
            self.selection.set_can_target(on_adjust);
            self.markup_overlay.set_interactive(on_markup);
        }

        pub(super) fn set_markup_compact(&self, compact: bool) {
            if compact {
                self.sidebar_shell_stack.set_visible_child_name("compact");
            } else {
                self.sidebar_shell_stack.set_visible_child_name("expanded");
            }
        }

        pub(super) fn color_adjustments(&self) -> ColorAdjustments {
            self.get_color_adjustments
                .borrow()
                .as_ref()
                .map(|f| f())
                .unwrap_or_default()
        }
    }
}

glib::wrapper! {
    pub struct LpEditCrop(ObjectSubclass<imp::LpEditCrop>)
    @extends gtk::Widget, adw::Bin,
    @implements gtk::Buildable, gtk::Accessible, gtk::ConstraintTarget;
}

impl LpEditCrop {
    pub fn new(original_image: LpImage) -> Self {
        let obj: Self = glib::Object::builder()
            .property("original_image", original_image)
            .build();

        obj
    }

    pub fn selection(&self) -> LpEditCropSelection {
        self.imp().selection.clone()
    }

    fn handle_error(&self, res: Result<(), EditingError>) {
        if let Err(err) = res {
            self.window_show_error(
                &gettext("Failed to Edit Image"),
                &format!("Failed to edit image: {err}"),
                ErrorType::General,
            );
        }
    }

    pub fn apply_crop(&self) {
        self.imp().apply_crop();
    }

    pub fn image(&self) -> LpImage {
        self.imp().image.clone()
    }

    pub fn markup_overlay(&self) -> LpEditMarkupOverlay {
        self.imp().markup_overlay.clone()
    }

    pub fn color_adjustments(&self) -> ColorAdjustments {
        self.imp().color_adjustments()
    }

    pub fn straighten_deg(&self) -> f64 {
        self.imp().image.straighten_deg()
    }
}
