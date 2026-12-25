// Copyright (c) 2024-2026 Sophie Herold
// Copyright (c) 2025 Abhinandan Thakur
// Copyright (c) 2026 Maximiliano Sandoval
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

use std::cell::{Cell, OnceCell, RefCell};
use std::sync::Arc;

use adw::prelude::*;
use adw::subclass::prelude::*;
use glycin::Operations;

use super::LpImage;
use super::edit::LpEditCrop;
use crate::deps::*;
use crate::util::ErrorType;
use crate::util::gettext::*;
use crate::util::root::ParentWindow;

mod imp {
    use super::*;

    #[derive(Debug, Default, gtk::CompositeTemplate, glib::Properties)]
    #[properties(wrapper_type = super::LpEditWindow)]
    #[template(file = "edit_window.ui")]
    pub struct LpEditWindow {
        #[template_child]
        toolbar_view: TemplateChild<adw::ToolbarView>,
        #[template_child]
        cancel: TemplateChild<gtk::Button>,
        #[template_child]
        copy_image: TemplateChild<gtk::Button>,
        #[template_child]
        pub(crate) save: TemplateChild<gtk::MenuButton>,
        #[template_child]
        saving_revealer: TemplateChild<gtk::Revealer>,
        #[template_child]
        saving_status: TemplateChild<gtk::Label>,
        #[template_child]
        saving_info: TemplateChild<gtk::Revealer>,
        #[template_child]
        shortcut_controller: TemplateChild<gtk::ShortcutController>,

        #[property(get, construct_only)]
        original_image: OnceCell<LpImage>,
        #[property(get, construct_only)]
        pub edit_crop: OnceCell<LpEditCrop>,
        #[property(get, construct_only)]
        pub has_unsaved_changes: Cell<bool>,

        /// Whether the original file can be trashed
        pub(super) can_trash: Cell<bool>,

        pub(super) operations: RefCell<Option<Arc<Operations>>>,
        save_cancellable: RefCell<Option<gio::Cancellable>>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for LpEditWindow {
        const NAME: &'static str = "LpEditWindow";
        type Type = super::LpEditWindow;
        type ParentType = adw::Bin;

        fn class_init(klass: &mut Self::Class) {
            Self::bind_template(klass);

            klass.install_action("edit.save-copy", None, |obj, _, _| {
                glib::spawn_future_local(glib::clone!(
                    #[weak]
                    obj,
                    async move { obj.imp().save_copy().await }
                ));
            });

            klass.install_action("edit.save-overwrite", None, |obj, _, _| {
                glib::spawn_future_local(glib::clone!(
                    #[weak]
                    obj,
                    async move {
                        let _ = obj.imp().save_overwrite().await;
                    }
                ));
            });

            klass.install_action("edit.cancel", None, move |obj, _, _| {
                obj.imp().cancel();
            });

            klass.install_action("edit.copy-image", None, |obj, _, _| {
                glib::spawn_future_local(glib::clone!(
                    #[weak]
                    obj,
                    async move { obj.imp().copy_edited_image().await }
                ));
            });

            klass.install_action("edit.export", None, |obj, _, _| {
                obj.imp().open_export_dialog();
            });
        }

        fn instance_init(obj: &glib::subclass::InitializingObject<Self>) {
            obj.init_template();
        }
    }

    #[glib::derived_properties]
    impl ObjectImpl for LpEditWindow {
        fn constructed(&self) {
            self.parent_constructed();

            let obj = self.obj();

            glib::spawn_future_local(glib::clone!(
                #[weak]
                obj,
                async move {
                    let can_trash = obj.original_image().can_trash().await;
                    obj.imp().can_trash.replace(can_trash);
                    obj.action_set_enabled("edit.save-overwrite", can_trash);
                }
            ));

            self.shortcut_controller.add_shortcut(gtk::Shortcut::new(
                Some(gtk::KeyvalTrigger::new(
                    gdk::Key::S,
                    gdk::ModifierType::CONTROL_MASK,
                )),
                Some(gtk::NamedAction::new("edit.save-overwrite")),
            ));

            self.shortcut_controller.add_shortcut(gtk::Shortcut::new(
                Some(gtk::KeyvalTrigger::new(
                    gdk::Key::S,
                    gdk::ModifierType::CONTROL_MASK.union(gdk::ModifierType::SHIFT_MASK),
                )),
                Some(gtk::NamedAction::new("edit.save-copy")),
            ));

            self.shortcut_controller.add_shortcut(gtk::Shortcut::new(
                Some(gtk::KeyvalTrigger::new(
                    gdk::Key::Escape,
                    gdk::ModifierType::NO_MODIFIER_MASK,
                )),
                Some(gtk::NamedAction::new("edit.cancel")),
            ));

            self.shortcut_controller.add_shortcut(gtk::Shortcut::new(
                Some(gtk::KeyvalTrigger::new(
                    gdk::Key::C,
                    gdk::ModifierType::CONTROL_MASK.union(gdk::ModifierType::SHIFT_MASK),
                )),
                Some(gtk::NamedAction::new("edit.copy-image")),
            ));
        }
    }

    impl WidgetImpl for LpEditWindow {
        fn root(&self) {
            self.parent_root();

            let obj = self.obj();

            obj.edit_crop()
                .selection()
                .connect_cropped_notify(glib::clone!(
                    #[weak]
                    obj,
                    move |_| obj.imp().update_save_state(false)
                ));

            self.update_save_state(false);
        }
    }
    impl BinImpl for LpEditWindow {}

    impl LpEditWindow {
        /// Close editing view
        fn cancel(&self) {
            let obj = self.obj().to_owned();

            if let Some(cancellable) = obj.imp().save_cancellable.replace(None) {
                cancellable.cancel();
            }

            glib::spawn_future_local(async move {
                if obj.ensure_saved().await == glib::Propagation::Proceed {
                    obj.window_inspect(|w| w.show_image());
                }
            });
        }

        async fn copy_edited_image(&self) {
            let obj = self.obj();
            let Some(current_file) = obj.original_image().file() else {
                return;
            };
            obj.edit_crop().apply_crop();
            let ops = obj.operations();
            let straighten = obj.edit_crop().straighten_deg();
            let color = obj.edit_crop().color_adjustments();
            let markup = obj.edit_crop().markup_overlay().state();
            let cancellable = gio::Cancellable::new();

            self.copy_image.set_sensitive(false);
            let res = crate::editing::export::render_edited_texture(
                &current_file,
                ops.as_deref(),
                straighten,
                &color,
                &markup,
                &cancellable,
            )
            .await;
            self.copy_image.set_sensitive(true);

            match res {
                Ok(tex) => {
                    self.copy_image.clipboard().set_texture(&tex);
                    self.copy_image.set_icon_name("check-plain-symbolic");
                    let btn = self.copy_image.clone();
                    glib::timeout_add_local_once(
                        std::time::Duration::from_millis(1200),
                        move || btn.set_icon_name("edit-copy-symbolic"),
                    );
                }
                Err(err) => {
                    obj.window_show_error(
                        &gettext("Failed to copy image."),
                        &format!("{err:#}"),
                        ErrorType::General,
                    );
                }
            }
        }

        fn open_export_dialog(&self) {
            let obj = self.obj();
            self.save.popdown();
            let (w, h) = obj.edit_crop().image().image_size();
            crate::widgets::edit::export_dialog::show_export_dialog(
                &*obj,
                w.max(1) as u32,
                h.max(1) as u32,
                glib::clone!(
                    #[weak]
                    obj,
                    move |opts, ext| {
                        glib::spawn_future_local(async move {
                            obj.imp().save_with_export_options(opts, ext).await;
                        });
                    }
                ),
            );
        }

        async fn save_with_export_options(
            &self,
            options: crate::editing::export::ExportOptions,
            ext: &str,
        ) {
            let obj = self.obj();
            let Some(current_file) = obj.original_image().file() else {
                return;
            };
            let file_dialog = gtk::FileDialog::new();
            if let Some(path) = current_file.path() {
                if let Some(stem) = path.file_stem() {
                    let mut p = path.clone();
                    let mut name = stem.to_os_string();
                    name.push(" (Exported).");
                    name.push(ext);
                    p.set_file_name(name);
                    file_dialog.set_initial_file(Some(&gio::File::for_path(&p)));
                }
            }
            let Ok(new_file) = file_dialog.save_future(obj.try_window().as_ref()).await else {
                return;
            };
            let cancellable = gio::Cancellable::new();
            if let Some(old) = self.save_cancellable.replace(Some(cancellable.clone())) {
                old.cancel();
            }
            obj.edit_crop().apply_crop();
            self.set_saving_status(Some(gettext("Exporting Image")));
            let fallback_mime = obj.original_image().metadata().mime_type();
            let ops = obj.operations();
            let straighten = obj.edit_crop().straighten_deg();
            let color = obj.edit_crop().color_adjustments();
            let markup = obj.edit_crop().markup_overlay().state();

            let res = crate::editing::export::render_edited_bytes(
                &current_file,
                &new_file,
                ops.as_deref(),
                straighten,
                &color,
                &markup,
                &options,
                fallback_mime.as_deref(),
                &cancellable,
            )
            .await;

            match res {
                Ok(data) => {
                    self.set_saving_status(Some(gettext("Saving Image")));
                    let save_res = gio::CancellableFuture::new(
                        new_file.replace_contents_future(
                            data,
                            None,
                            true,
                            gio::FileCreateFlags::NONE,
                        ),
                        cancellable,
                    )
                    .await;
                    if let Ok(Ok(_)) = save_res {
                        self.has_unsaved_changes.replace(false);
                        obj.window_inspect(|w| w.show_specific_image(new_file));
                        return;
                    }
                    if let Ok(Err(err)) = save_res {
                        obj.window_show_error(
                            &gettext("Failed to Save Image"),
                            &format!("{err:?}"),
                            ErrorType::General,
                        );
                    }
                }
                Err(err) => {
                    obj.window_show_error(
                        &gettext("Failed to Export Image"),
                        &format!("{err:#}"),
                        ErrorType::General,
                    );
                }
            }
            self.set_saving_status(None);
        }

        async fn save_copy(&self) {
            let obj = self.obj();
            self.save.popdown();

            if let Some(current_file) = obj.original_image().file() {
                let cancellable = gio::Cancellable::new();
                if let Some(old_cancellable) =
                    self.save_cancellable.replace(Some(cancellable.clone()))
                {
                    old_cancellable.cancel();
                }

                let file_dialog = gtk::FileDialog::new();

                let suggested_file = if let Some(path) = current_file.path() {
                    if let Some(basename) = path.file_stem() {
                        let mut suggested_file = None;
                        for i in 1..20 {
                            let mut new_path = path.clone();
                            let mut new_filename = basename.to_os_string();

                            // Translators: Filename suffix, {} is replaced by a number
                            new_filename.push(ngettext(" (Edited)", " (Edited {})", i));

                            if let Some(ext) = path.extension() {
                                new_filename.push(".");
                                new_filename.push(ext);
                            }

                            new_path.set_file_name(new_filename);

                            let file = gio::File::for_path(&new_path);
                            let file_exists = file
                                .query_info_future(
                                    gio::FILE_ATTRIBUTE_STANDARD_NAME,
                                    gio::FileQueryInfoFlags::NONE,
                                    glib::Priority::DEFAULT,
                                )
                                .await
                                .is_ok();

                            if !file_exists {
                                suggested_file = Some(file);
                                break;
                            }
                        }

                        suggested_file.unwrap_or_else(|| current_file.clone())
                    } else {
                        current_file.clone()
                    }
                } else {
                    current_file.clone()
                };

                file_dialog.set_initial_file(Some(&suggested_file));

                match file_dialog.save_future(obj.try_window().as_ref()).await {
                    Err(err) => {
                        tracing::error!("{}", err);
                    }
                    Ok(new_file) => {
                        if self
                            .save(current_file, new_file.clone(), cancellable.clone())
                            .await
                        {
                            self.has_unsaved_changes.replace(false);
                            obj.window_inspect(|w| w.show_specific_image(new_file));
                        }
                    }
                }
            }
        }

        pub(super) async fn save_overwrite(&self) -> Result<(), ()> {
            let obj = self.obj();
            self.save.popdown();

            if let Some(original_file) = obj.original_image().file()
                && let Some(current_path) = original_file.path()
                && let Some(mut file_stem) = current_path.file_stem().map(|x| x.to_os_string())
            {
                let mut tmp_path = current_path.clone();
                file_stem.push(".tmp");
                if let Some(ext) = current_path.extension() {
                    file_stem.push(".");
                    file_stem.push(ext);
                }
                tmp_path.set_file_name(file_stem);

                let tmp_file = gio::File::for_path(&tmp_path);

                let cancellable = gio::Cancellable::new();
                if let Some(old_cancellable) =
                    self.save_cancellable.replace(Some(cancellable.clone()))
                {
                    old_cancellable.cancel();
                }

                tracing::debug!("Saving changes …");
                let written = self
                    .save(original_file.clone(), tmp_file.clone(), cancellable.clone())
                    .await;
                tracing::debug!("Image written: {written}");

                if written {
                    tracing::debug!("Moving image to trash '{}'", original_file.uri());
                    self.set_saving_status(Some(gettext("Moving Original to Trash")));
                    let trash_result = gio::CancellableFuture::new(
                        original_file.trash_future(glib::Priority::DEFAULT),
                        cancellable.clone(),
                    )
                    .await;

                    if trash_result.is_err() {
                        // Canceled
                        tracing::debug!("Trashing image canceled");
                        self.set_saving_status(None);
                        return Err(());
                    } else if let Ok(Err(err)) = trash_result {
                        obj.window_show_error(
                                    &gettext("Failed to save image."),
                                    &format!("Failed to move image {current_path:?} to trash and therefore couldn't save image: {err}"),
                                    ErrorType::General,
                                );
                        self.set_saving_status(None);
                        return Err(());
                    }

                    tracing::debug!("Moving '{}' to '{}'", tmp_file.uri(), original_file.uri());
                    self.set_saving_status(Some(gettext("Finalizing Save Operation")));
                    let move_result = gio::CancellableFuture::new(
                        tmp_file
                            .move_future(
                                &original_file,
                                gio::FileCopyFlags::NONE,
                                glib::Priority::DEFAULT,
                            )
                            .0,
                        cancellable.clone(),
                    )
                    .await;

                    if move_result.is_err() {
                        // Canceled
                        tracing::debug!("Moving image canceled");
                        self.set_saving_status(None);
                        return Err(());
                    } else if let Ok(Err(err)) = move_result {
                        obj.window_show_error(
                                        &gettext("Failed to save image."),
                                        &format!(
                                            "Failed to move image image to {current_path:?}: {err} move {:?} to {:?}", tmp_file.path().unwrap(), original_file.path().unwrap()
                                        ),
                                        ErrorType::General,
                                    );
                        self.set_saving_status(None);
                        return Err(());
                    }

                    self.has_unsaved_changes.replace(false);
                    obj.window_inspect(|w| w.show_specific_image(original_file));
                }
            }

            Ok(())
        }

        #[must_use]
        /// Saves image with operations applies
        ///
        /// Returns `true` if editing and saving was successful
        async fn save(
            &self,
            current_file: gio::File,
            new_file: gio::File,
            cancellable: gio::Cancellable,
        ) -> bool {
            let obj = self.obj();

            obj.edit_crop().apply_crop();

            let straighten = obj.edit_crop().straighten_deg();
            let color = obj.edit_crop().color_adjustments();
            let markup = obj.edit_crop().markup_overlay().state();
            let needs_raster_export =
                straighten.abs() >= 0.05 || !color.is_default() || !markup.is_empty();

            self.set_saving_status(Some(gettext("Editing Image")));

            if needs_raster_export {
                tracing::debug!("Exporting edited image with straighten/color/markup adjustments.");
                let fallback_mime = obj.original_image().metadata().mime_type();
                let ops_opt = obj.operations();
                let export_result = crate::editing::export::render_edited_bytes(
                    &current_file,
                    &new_file,
                    ops_opt.as_deref(),
                    straighten,
                    &color,
                    &markup,
                    &crate::editing::export::ExportOptions::default(),
                    fallback_mime.as_deref(),
                    &cancellable,
                )
                .await;

                match export_result {
                    Err(err) => {
                        tracing::warn!("Failed to export edited image: {err:#}");
                        obj.window_show_error(
                            &gettext("Failed to edit image."),
                            &format!("Failed to export edited image:\n\n{err:#}"),
                            ErrorType::Loader,
                        );
                    }
                    Ok(data) => {
                        tracing::debug!("Saving exported image to '{}'", new_file.uri());
                        self.set_saving_status(Some(gettext("Saving Image")));

                        let save_result = gio::CancellableFuture::new(
                            new_file.replace_contents_future(
                                data,
                                None,
                                true,
                                gio::FileCreateFlags::NONE,
                            ),
                            cancellable,
                        )
                        .await;

                        if save_result.is_err() {
                            tracing::debug!("Saving image canceled");
                        } else if let Ok(Err(err)) = save_result {
                            obj.window_show_error(
                                &gettext("Failed to Save Image"),
                                &format!("Failed to write file:\n\n{err:?}"),
                                ErrorType::General,
                            );
                        } else {
                            tracing::debug!("Image saved");
                            return true;
                        }
                    }
                }

                self.set_saving_status(None);
                return false;
            }

            let mut editor = glycin::Editor::new(current_file);
            editor.cancellable(cancellable.clone());

            if let Some(operations) = obj.operations() {
                tracing::debug!("Computing edited image.");
                let result = match editor.edit().await {
                    Ok(editable_image) => editable_image.apply_complete(&operations).await,
                    Err(err) => Err(err),
                };
                match result {
                    Err(err) if err.is_cancelled() => {
                        tracing::debug!("Computing edited image canceled");
                    }
                    Err(err) => {
                        tracing::warn!("Failed to edit image: {err}");
                        obj.window_show_error(
                            &gettext("Failed to edit image."),
                            &format!("Failed to edit image:\n\n{err}\n\n{operations:#?}"),
                            ErrorType::Loader,
                        )
                    }
                    Ok(edit) => {
                        tracing::debug!("Saving edited image to '{}'", new_file.uri());
                        self.set_saving_status(Some(gettext("Saving Image")));

                        // TODO: Clone might be avoidable
                        let data = edit.data().to_vec();
                        let save_result = gio::CancellableFuture::new(
                            new_file.replace_contents_future(
                                data,
                                None,
                                true,
                                gio::FileCreateFlags::NONE,
                            ),
                            cancellable,
                        )
                        .await;

                        if save_result.is_err() {
                            tracing::debug!("Saving image canceled");
                        } else if let Ok(Err(err)) = save_result {
                            obj.window_show_error(
                                &gettext("Failed to Save Image"),
                                &format!("Failed to write file:\n\n{err:?}"),
                                ErrorType::General,
                            );
                        } else {
                            tracing::debug!("Image saved");
                            return true;
                        }
                    }
                }
            }

            self.set_saving_status(None);
            false
        }

        fn set_saving_status(&self, message: Option<String>) {
            let is_saving = message.is_some();
            self.saving_status.set_label(&message.unwrap_or_default());
            self.saving_revealer.set_reveal_child(is_saving);
            self.update_save_state(is_saving);

            if is_saving {
                // Show text and spinner delayed
                glib::timeout_add_local_once(
                    std::time::Duration::from_millis(
                        self.saving_revealer.transition_duration().into(),
                    ),
                    glib::clone!(
                        #[weak(rename_to=imp)]
                        self,
                        move || {
                            imp.saving_info.set_reveal_child(true);
                        }
                    ),
                );
            } else {
                self.saving_info.set_reveal_child(false);
            }
        }

        pub(super) fn is_save_sensitive(&self) -> bool {
            let obj = self.obj();

            self.operations
                .borrow()
                .as_ref()
                .is_some_and(|x| !x.operations().is_empty())
                || obj.edit_crop().selection().cropped()
                || obj.edit_crop().straighten_deg().abs() >= 0.05
                || !obj.edit_crop().color_adjustments().is_default()
                || !obj.edit_crop().markup_overlay().is_empty()
        }

        pub fn update_save_state(&self, force_disabled: bool) {
            let obj = self.obj();

            if !force_disabled {
                self.has_unsaved_changes.replace(self.is_save_sensitive());
            }

            let enabled = self.is_save_sensitive() && !force_disabled;

            self.save.set_sensitive(!force_disabled);
            obj.action_set_enabled("edit.save-overwrite", enabled & self.can_trash.get());
            obj.action_set_enabled("edit.save-copy", enabled);
            obj.action_set_enabled("edit.export", !force_disabled);
        }
    }
}

glib::wrapper! {
    pub struct LpEditWindow(ObjectSubclass<imp::LpEditWindow>)
    @extends gtk::Widget, adw::Bin,
    @implements gtk::Buildable, gtk::Accessible, gtk::ConstraintTarget;
}

impl LpEditWindow {
    pub const REQUIRED_OPERATIONS: &[glycin::OperationId] = &[
        glycin::OperationId::Clip,
        glycin::OperationId::MirrorHorizontally,
        glycin::OperationId::Rotate,
    ];

    pub fn new(image: LpImage) -> Self {
        glib::Object::builder()
            .property("original_image", image.clone())
            .property("edit_crop", LpEditCrop::new(image))
            .build()
    }

    pub fn refresh_save_state(&self) {
        self.imp().update_save_state(false);
    }

    pub fn operations(&self) -> Option<Arc<glycin::Operations>> {
        self.imp().operations.borrow().clone()
    }

    pub fn set_operations(&self, operations: Option<Arc<glycin::Operations>>) {
        let imp = self.imp();
        imp.operations.replace(operations);
        imp.update_save_state(false);
    }

    pub fn add_operation(&self, operation: glycin::Operation) {
        let imp = self.imp();

        let mut operations = imp
            .operations
            .borrow()
            .as_ref()
            .map(|x| x.operations().to_vec())
            .unwrap_or_default();

        operations.push(operation);

        self.set_operations(Some(Arc::new(Operations::new(operations))));
    }

    /// Returns if the window should proceed with closing
    pub async fn ensure_saved(&self) -> glib::Propagation {
        if self.has_unsaved_changes() {
            let dialog = adw::AlertDialog::new(
                Some(&gettext("Save Changes?")),
                Some(&gettext(
                    "There are unsaved image editing changes. Closing without saving will permanently lose these modifications.",
                )),
            );

            dialog.add_response("cancel", &gettext("Cancel"));
            dialog.add_response("discard", &gettext("Discard"));
            dialog.add_response("save", &gettext("Save"));

            dialog.set_response_appearance("discard", adw::ResponseAppearance::Destructive);

            let res = dialog.choose_future(Some(self)).await;

            match res.as_str() {
                "cancel" => glib::Propagation::Stop,
                "close" => glib::Propagation::Stop,
                "discard" => {
                    self.imp().has_unsaved_changes.replace(false);
                    glib::Propagation::Proceed
                }
                "save" => {
                    if self.imp().save_overwrite().await.is_ok() {
                        glib::Propagation::Proceed
                    } else {
                        glib::Propagation::Stop
                    }
                }
                res => {
                    tracing::error!("Invalid dialog result: {res}");
                    glib::Propagation::Stop
                }
            }
        } else {
            glib::Propagation::Proceed
        }
    }
}
