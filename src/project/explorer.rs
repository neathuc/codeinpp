use std::cell::RefCell;
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::rc::Rc;

use gtk4::gdk;
use gtk4::gio;
use gtk4::pango;
use gtk4::prelude::*;

use crate::app::icons::file_icon_name_for_path;
use crate::project::model::{ProjectLanguage, should_ignore_dir_name};

#[derive(Debug, Clone)]
struct TreeEntry {
    path: PathBuf,
    is_dir: bool,
    depth: usize,
    name: String,
}

type FileOpenCallback = Rc<dyn Fn(&Path)>;
type StatusCallback = Rc<dyn Fn(String)>;

/// Interactive hierarchical file tree for an open Codein++ project with right-click context menu.
#[derive(Clone)]
pub struct ProjectExplorer {
    pub root: gtk4::Box,
    header_title: gtk4::Label,
    list_box: gtk4::ListBox,
    project_root: Rc<RefCell<Option<PathBuf>>>,
    project_lang: Rc<RefCell<ProjectLanguage>>,
    expanded_dirs: Rc<RefCell<HashSet<PathBuf>>>,
    entries: Rc<RefCell<Vec<TreeEntry>>>,
    selected_entry: Rc<RefCell<Option<TreeEntry>>>,
    on_open_file: Rc<RefCell<Option<FileOpenCallback>>>,
    on_status: Rc<RefCell<Option<StatusCallback>>>,
}

impl ProjectExplorer {
    pub fn new(parent_window: &gtk4::ApplicationWindow) -> Self {
        let root = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
        root.set_vexpand(true);

        // Bold white project name right below EXPLORER; action buttons live on their own compact row.
        let header_title = gtk4::Label::new(Some("Project"));
        header_title.add_css_class("codein-project-name");
        header_title.set_xalign(0.0);
        header_title.set_ellipsize(pango::EllipsizeMode::End);
        header_title.set_width_chars(1);

        let toolbar_row = gtk4::Box::new(gtk4::Orientation::Horizontal, 2);
        toolbar_row.set_margin_start(6);
        toolbar_row.set_margin_end(6);
        toolbar_row.set_margin_bottom(4);

        let new_file_btn = gtk4::Button::from_icon_name("document-new-symbolic");
        new_file_btn.add_css_class("codein-icon-btn");
        new_file_btn.add_css_class("codein-mini-btn");
        new_file_btn.set_tooltip_text(Some("New File"));

        let new_dir_btn = gtk4::Button::from_icon_name("folder-new-symbolic");
        new_dir_btn.add_css_class("codein-icon-btn");
        new_dir_btn.add_css_class("codein-mini-btn");
        new_dir_btn.set_tooltip_text(Some("New Folder"));

        let rename_btn = gtk4::Button::from_icon_name("document-edit-symbolic");
        rename_btn.add_css_class("codein-icon-btn");
        rename_btn.add_css_class("codein-mini-btn");
        rename_btn.set_tooltip_text(Some("Rename Selected"));

        let delete_btn = gtk4::Button::from_icon_name("edit-delete-symbolic");
        delete_btn.add_css_class("codein-icon-btn");
        delete_btn.add_css_class("codein-mini-btn");
        delete_btn.set_tooltip_text(Some("Delete Selected"));

        let refresh_btn = gtk4::Button::from_icon_name("view-refresh-symbolic");
        refresh_btn.add_css_class("codein-icon-btn");
        refresh_btn.add_css_class("codein-mini-btn");
        refresh_btn.set_tooltip_text(Some("Refresh Tree"));

        toolbar_row.append(&new_file_btn);
        toolbar_row.append(&new_dir_btn);
        toolbar_row.append(&rename_btn);
        toolbar_row.append(&delete_btn);
        toolbar_row.append(&refresh_btn);

        let list_box = gtk4::ListBox::new();
        list_box.add_css_class("codein-file-list");
        list_box.set_selection_mode(gtk4::SelectionMode::Single);
        list_box.set_activate_on_single_click(true);

        let scroller = gtk4::ScrolledWindow::builder()
            .vexpand(true)
            .hscrollbar_policy(gtk4::PolicyType::Never)
            .child(&list_box)
            .build();

        root.append(&header_title);
        root.append(&toolbar_row);
        root.append(&scroller);

        let explorer = Self {
            root: root.clone(),
            header_title,
            list_box: list_box.clone(),
            project_root: Rc::new(RefCell::new(None)),
            project_lang: Rc::new(RefCell::new(ProjectLanguage::Cpp)),
            expanded_dirs: Rc::new(RefCell::new(HashSet::new())),
            entries: Rc::new(RefCell::new(Vec::new())),
            selected_entry: Rc::new(RefCell::new(None)),
            on_open_file: Rc::new(RefCell::new(None)),
            on_status: Rc::new(RefCell::new(None)),
        };

        // Shared action closures used by BOTH the toolbar icons and the right-click context menu.
        let trigger_open_selected: Rc<dyn Fn()> = {
            let ex = explorer.clone();
            Rc::new(move || {
                let Some(entry) = ex.selected_entry.borrow().clone() else {
                    return;
                };
                if entry.is_dir {
                    {
                        let mut expanded = ex.expanded_dirs.borrow_mut();
                        if !expanded.remove(&entry.path) {
                            expanded.insert(entry.path.clone());
                        }
                    }
                    ex.refresh();
                } else {
                    let cb = ex.on_open_file.borrow().clone();
                    if let Some(cb) = cb {
                        cb(&entry.path);
                    }
                }
            })
        };

        let trigger_new_file: Rc<dyn Fn()> = {
            let ex = explorer.clone();
            let win = parent_window.clone();
            Rc::new(move || {
                let Some(base_dir) = ex.target_parent_dir() else {
                    return;
                };
                let ex_inner = ex.clone();
                let lang = *ex.project_lang.borrow();
                let default_file = match lang {
                    ProjectLanguage::C => "new_file.c",
                    ProjectLanguage::Cpp => "new_file.cpp",
                };
                let ext_hint = match lang {
                    ProjectLanguage::C => ".c / .h",
                    ProjectLanguage::Cpp => ".cpp / .hpp",
                };
                show_text_prompt_dialog(
                    &win,
                    "New File",
                    &format!(
                        "Create {} file ({ext_hint}) inside {}:",
                        lang.display_name(),
                        base_dir.display()
                    ),
                    default_file,
                    "Create File",
                    Rc::new(move |name| {
                        let trimmed = name.trim();
                        if trimmed.is_empty() || trimmed.contains('/') || trimmed.contains('\\') {
                            ex_inner.emit_status("Invalid file name".to_string());
                            return;
                        }
                        let new_path = base_dir.join(trimmed);
                        if new_path.exists() {
                            ex_inner.emit_status(format!("'{}' already exists", trimmed));
                            return;
                        }
                        match fs::write(&new_path, "") {
                            Ok(()) => {
                                ex_inner.expanded_dirs.borrow_mut().insert(base_dir.clone());
                                ex_inner.refresh();
                                let cb = ex_inner.on_open_file.borrow().clone();
                                if let Some(cb) = cb {
                                    cb(&new_path);
                                }
                                ex_inner.emit_status(format!("Created {}", new_path.display()));
                            }
                            Err(err) => {
                                ex_inner.emit_status(format!("Failed to create file: {err}"));
                            }
                        }
                    }),
                );
            })
        };

        let trigger_new_folder: Rc<dyn Fn()> = {
            let ex = explorer.clone();
            let win = parent_window.clone();
            Rc::new(move || {
                let Some(base_dir) = ex.target_parent_dir() else {
                    return;
                };
                let ex_inner = ex.clone();
                show_text_prompt_dialog(
                    &win,
                    "New Folder",
                    &format!("Create folder inside {}:", base_dir.display()),
                    "utils",
                    "Create Folder",
                    Rc::new(move |name| {
                        let trimmed = name.trim();
                        if trimmed.is_empty() || trimmed.contains('/') || trimmed.contains('\\') {
                            ex_inner.emit_status("Invalid folder name".to_string());
                            return;
                        }
                        let new_path = base_dir.join(trimmed);
                        match fs::create_dir_all(&new_path) {
                            Ok(()) => {
                                ex_inner.expanded_dirs.borrow_mut().insert(base_dir.clone());
                                ex_inner.expanded_dirs.borrow_mut().insert(new_path.clone());
                                ex_inner.refresh();
                                ex_inner
                                    .emit_status(format!("Created folder {}", new_path.display()));
                            }
                            Err(err) => {
                                ex_inner.emit_status(format!("Failed to create folder: {err}"));
                            }
                        }
                    }),
                );
            })
        };

        let trigger_rename: Rc<dyn Fn()> = {
            let ex = explorer.clone();
            let win = parent_window.clone();
            Rc::new(move || {
                let Some(entry) = ex.selected_entry.borrow().clone() else {
                    ex.emit_status("Select a file or folder to rename".to_string());
                    return;
                };
                let Some(parent) = entry.path.parent().map(Path::to_path_buf) else {
                    return;
                };
                let old_path = entry.path.clone();
                let ex_inner = ex.clone();
                show_text_prompt_dialog(
                    &win,
                    "Rename",
                    &format!("Rename '{}' to:", entry.name),
                    &entry.name,
                    "Rename",
                    Rc::new(move |new_name| {
                        let trimmed = new_name.trim();
                        if trimmed.is_empty() || trimmed.contains('/') || trimmed.contains('\\') {
                            ex_inner.emit_status("Invalid target name".to_string());
                            return;
                        }
                        let new_path = parent.join(trimmed);
                        if new_path == old_path {
                            return;
                        }
                        if new_path.exists() {
                            ex_inner.emit_status(format!("'{}' already exists", trimmed));
                            return;
                        }
                        match fs::rename(&old_path, &new_path) {
                            Ok(()) => {
                                ex_inner.refresh();
                                ex_inner.emit_status(format!("Renamed to {trimmed}"));
                            }
                            Err(err) => ex_inner.emit_status(format!("Rename failed: {err}")),
                        }
                    }),
                );
            })
        };

        let trigger_delete: Rc<dyn Fn()> = {
            let ex = explorer.clone();
            let win = parent_window.clone();
            Rc::new(move || {
                let Some(entry) = ex.selected_entry.borrow().clone() else {
                    ex.emit_status("Select a file or folder to delete".to_string());
                    return;
                };
                let ex_inner = ex.clone();
                let entry_name = entry.name.clone();
                show_confirm_delete_dialog(
                    &win,
                    &entry_name,
                    entry.is_dir,
                    Rc::new(move || {
                        let res = if entry.is_dir {
                            fs::remove_dir_all(&entry.path)
                        } else {
                            fs::remove_file(&entry.path)
                        };
                        match res {
                            Ok(()) => {
                                *ex_inner.selected_entry.borrow_mut() = None;
                                ex_inner.refresh();
                                ex_inner.emit_status(format!("Deleted {}", entry.name));
                            }
                            Err(err) => ex_inner.emit_status(format!("Delete failed: {err}")),
                        }
                    }),
                );
            })
        };

        let trigger_copy_path: Rc<dyn Fn()> = {
            let ex = explorer.clone();
            Rc::new(move || {
                let target = ex
                    .selected_entry
                    .borrow()
                    .as_ref()
                    .map(|e| e.path.clone())
                    .or_else(|| ex.project_root.borrow().clone());
                if let Some(path) = target
                    && let Some(display) = gdk::Display::default()
                {
                    let text = path.display().to_string();
                    display.clipboard().set_text(&text);
                    ex.emit_status(format!("Copied path: {text}"));
                }
            })
        };

        let trigger_open_folder: Rc<dyn Fn()> = {
            let ex = explorer.clone();
            Rc::new(move || {
                let Some(dir) = ex.target_parent_dir() else {
                    return;
                };
                match Command::new("xdg-open").arg(&dir).spawn() {
                    Ok(_) => ex.emit_status(format!("Opened folder {}", dir.display())),
                    Err(err) => ex.emit_status(format!("Failed to open file manager: {err}")),
                }
            })
        };

        // --- Right-click Context Menu for files, folders & empty area ---
        let ctx_menu = gio::Menu::new();

        let primary_sec = gio::Menu::new();
        primary_sec.append(Some("Open"), Some("explorer.open"));
        primary_sec.append(Some("New File..."), Some("explorer.new-file"));
        primary_sec.append(Some("New Folder..."), Some("explorer.new-folder"));
        ctx_menu.append_section(None, &primary_sec);

        let edit_sec = gio::Menu::new();
        edit_sec.append(Some("Rename..."), Some("explorer.rename"));
        edit_sec.append(Some("Delete..."), Some("explorer.delete"));
        ctx_menu.append_section(None, &edit_sec);

        let util_sec = gio::Menu::new();
        util_sec.append(Some("Copy Path"), Some("explorer.copy-path"));
        util_sec.append(Some("Open Containing Folder"), Some("explorer.open-folder"));
        util_sec.append(Some("Refresh Tree"), Some("explorer.refresh"));
        ctx_menu.append_section(None, &util_sec);

        let action_group = gio::SimpleActionGroup::new();

        let act_open = gio::SimpleAction::new("open", None);
        {
            let f = trigger_open_selected.clone();
            act_open.connect_activate(move |_, _| f());
        }
        action_group.add_action(&act_open);

        let act_new_file = gio::SimpleAction::new("new-file", None);
        {
            let f = trigger_new_file.clone();
            act_new_file.connect_activate(move |_, _| f());
        }
        action_group.add_action(&act_new_file);

        let act_new_dir = gio::SimpleAction::new("new-folder", None);
        {
            let f = trigger_new_folder.clone();
            act_new_dir.connect_activate(move |_, _| f());
        }
        action_group.add_action(&act_new_dir);

        let act_rename = gio::SimpleAction::new("rename", None);
        {
            let f = trigger_rename.clone();
            act_rename.connect_activate(move |_, _| f());
        }
        action_group.add_action(&act_rename);

        let act_delete = gio::SimpleAction::new("delete", None);
        {
            let f = trigger_delete.clone();
            act_delete.connect_activate(move |_, _| f());
        }
        action_group.add_action(&act_delete);

        let act_copy_path = gio::SimpleAction::new("copy-path", None);
        {
            let f = trigger_copy_path.clone();
            act_copy_path.connect_activate(move |_, _| f());
        }
        action_group.add_action(&act_copy_path);

        let act_open_folder = gio::SimpleAction::new("open-folder", None);
        {
            let f = trigger_open_folder.clone();
            act_open_folder.connect_activate(move |_, _| f());
        }
        action_group.add_action(&act_open_folder);

        let act_refresh = gio::SimpleAction::new("refresh", None);
        {
            let ex = explorer.clone();
            act_refresh.connect_activate(move |_, _| ex.refresh());
        }
        action_group.add_action(&act_refresh);

        root.insert_action_group("explorer", Some(&action_group));

        let ctx_popover = gtk4::PopoverMenu::from_model(Some(&ctx_menu));
        ctx_popover.set_parent(&root);
        ctx_popover.set_has_arrow(false);
        ctx_popover.set_halign(gtk4::Align::Start);

        {
            let ex = explorer.clone();
            let lb = list_box.clone();
            let root_ref = root.clone();
            let pop = ctx_popover.clone();
            let act_open = act_open.clone();
            let act_rename = act_rename.clone();
            let act_delete = act_delete.clone();
            let right_click = gtk4::GestureClick::new();
            right_click.set_button(3);
            right_click.set_propagation_phase(gtk4::PropagationPhase::Capture);
            right_click.connect_pressed(move |gesture, _, x, y| {
                gesture.set_state(gtk4::EventSequenceState::Claimed);
                let has_item = if let Some(row) = lb.row_at_y(y as i32) {
                    lb.select_row(Some(&row));
                    let idx = row.index();
                    let entry = if idx >= 0 {
                        ex.entries.borrow().get(idx as usize).cloned()
                    } else {
                        None
                    };
                    let found = entry.is_some();
                    *ex.selected_entry.borrow_mut() = entry;
                    found
                } else {
                    lb.unselect_all();
                    *ex.selected_entry.borrow_mut() = None;
                    false
                };

                act_open.set_enabled(has_item);
                act_rename.set_enabled(has_item);
                act_delete.set_enabled(has_item);

                let pt = lb
                    .compute_point(&root_ref, &gtk4::graphene::Point::new(x as f32, y as f32))
                    .unwrap_or_else(|| gtk4::graphene::Point::new(x as f32, y as f32));
                pop.set_pointing_to(Some(&gdk::Rectangle::new(pt.x() as i32, pt.y() as i32, 1, 1)));
                pop.popup();
            });
            list_box.add_controller(right_click);
        }

        // Track selected entry.
        {
            let ex = explorer.clone();
            explorer.list_box.connect_row_selected(move |_, row| {
                let selected = row.and_then(|r| {
                    let idx = r.index();
                    if idx >= 0 {
                        ex.entries.borrow().get(idx as usize).cloned()
                    } else {
                        None
                    }
                });
                *ex.selected_entry.borrow_mut() = selected;
            });
        }

        // Single-click opens file or expands/collapses folder.
        {
            let ex = explorer.clone();
            let open_fn = trigger_open_selected.clone();
            explorer.list_box.connect_row_activated(move |_, row| {
                let idx = row.index();
                if idx >= 0 {
                    let entry = ex.entries.borrow().get(idx as usize).cloned();
                    *ex.selected_entry.borrow_mut() = entry;
                    open_fn();
                }
            });
        }

        // Wire top compact toolbar buttons.
        {
            let ex = explorer.clone();
            refresh_btn.connect_clicked(move |_| ex.refresh());
        }
        {
            let f = trigger_new_file.clone();
            new_file_btn.connect_clicked(move |_| f());
        }
        {
            let f = trigger_new_folder.clone();
            new_dir_btn.connect_clicked(move |_| f());
        }
        {
            let f = trigger_rename.clone();
            rename_btn.connect_clicked(move |_| f());
        }
        {
            let f = trigger_delete.clone();
            delete_btn.connect_clicked(move |_| f());
        }

        explorer
    }

    pub fn set_on_open_file<F: Fn(&Path) + 'static>(&self, cb: F) {
        *self.on_open_file.borrow_mut() = Some(Rc::new(cb));
    }

    pub fn set_on_status<F: Fn(String) + 'static>(&self, cb: F) {
        *self.on_status.borrow_mut() = Some(Rc::new(cb));
    }

    fn emit_status(&self, msg: String) {
        let cb = self.on_status.borrow().clone();
        if let Some(cb) = cb {
            cb(msg);
        }
    }

    fn target_parent_dir(&self) -> Option<PathBuf> {
        if let Some(sel) = self.selected_entry.borrow().as_ref() {
            if sel.is_dir {
                return Some(sel.path.clone());
            }
            if let Some(parent) = sel.path.parent() {
                return Some(parent.to_path_buf());
            }
        }
        self.project_root.borrow().clone()
    }

    /// Sets the active project root directory and language, auto-expanding `src` and `include`.
    pub fn set_project_root(
        &self,
        root_dir: Option<PathBuf>,
        project_name: Option<&str>,
        language: ProjectLanguage,
    ) {
        *self.project_root.borrow_mut() = root_dir.clone();
        *self.project_lang.borrow_mut() = language;
        *self.selected_entry.borrow_mut() = None;
        self.expanded_dirs.borrow_mut().clear();

        if let Some(dir) = &root_dir {
            let _ = fs::create_dir_all(dir.join("bin"));
            for sub in ["src", "include", "bin"] {
                let candidate = dir.join(sub);
                if candidate.is_dir() {
                    self.expanded_dirs.borrow_mut().insert(candidate);
                }
            }
            let title = project_name.unwrap_or("Project");
            self.header_title.set_text(title);
        } else {
            self.header_title.set_text("Project");
        }
        self.refresh();
    }

    /// Re-scans the project directory and updates the hierarchical file list.
    pub fn refresh(&self) {
        while let Some(row) = self.list_box.row_at_index(0) {
            self.list_box.remove(&row);
        }
        self.entries.borrow_mut().clear();

        let Some(root_dir) = self.project_root.borrow().clone() else {
            return;
        };

        let mut flat_entries = Vec::new();
        let expanded = self.expanded_dirs.borrow().clone();
        collect_tree_entries(&root_dir, 0, &expanded, &mut flat_entries);

        for entry in &flat_entries {
            let row_box = gtk4::Box::new(gtk4::Orientation::Horizontal, 6);
            row_box.set_margin_start((entry.depth * 14) as i32);

            if entry.is_dir {
                let is_open = expanded.contains(&entry.path);
                let chevron = gtk4::Image::from_icon_name(if is_open {
                    "pan-down-symbolic"
                } else {
                    "pan-end-symbolic"
                });
                chevron.set_pixel_size(12);
                chevron.add_css_class("codein-muted");
                row_box.append(&chevron);

                let folder_icon =
                    gtk4::Image::from_icon_name(file_icon_name_for_path(&entry.path, true, is_open));
                folder_icon.set_pixel_size(16);
                row_box.append(&folder_icon);
            } else {
                let spacer = gtk4::Box::new(gtk4::Orientation::Horizontal, 0);
                spacer.set_size_request(12, 1);
                row_box.append(&spacer);

                let file_icon =
                    gtk4::Image::from_icon_name(file_icon_name_for_path(&entry.path, false, false));
                file_icon.set_pixel_size(16);
                row_box.append(&file_icon);
            }

            let label = gtk4::Label::new(Some(&entry.name));
            label.set_xalign(0.0);
            label.set_ellipsize(pango::EllipsizeMode::End);
            row_box.append(&label);

            self.list_box.append(&row_box);
        }

        *self.entries.borrow_mut() = flat_entries;
    }
}

fn collect_tree_entries(
    dir: &Path,
    depth: usize,
    expanded: &HashSet<PathBuf>,
    out: &mut Vec<TreeEntry>,
) {
    let Ok(read_dir) = fs::read_dir(dir) else {
        return;
    };

    let mut dirs = Vec::new();
    let mut files = Vec::new();

    for item in read_dir.flatten() {
        let path = item.path();
        let name = item.file_name().to_string_lossy().to_string();
        if path.is_dir() {
            if !should_ignore_dir_name(&name) {
                dirs.push((name, path));
            }
        } else if !name.ends_with(".out") {
            files.push((name, path));
        }
    }

    dirs.sort_by_key(|a| a.0.to_lowercase());
    files.sort_by_key(|a| a.0.to_lowercase());

    for (name, path) in dirs {
        let is_open = expanded.contains(&path);
        out.push(TreeEntry {
            path: path.clone(),
            is_dir: true,
            depth,
            name,
        });
        if is_open && depth < 8 {
            collect_tree_entries(&path, depth + 1, expanded, out);
        }
    }

    for (name, path) in files {
        out.push(TreeEntry {
            path,
            is_dir: false,
            depth,
            name,
        });
    }
}

fn show_text_prompt_dialog(
    parent: &gtk4::ApplicationWindow,
    title: &str,
    prompt: &str,
    default_value: &str,
    confirm_label: &str,
    on_confirm: Rc<dyn Fn(String)>,
) {
    let dialog = gtk4::Window::builder()
        .title(title)
        .transient_for(parent)
        .modal(true)
        .resizable(false)
        .default_width(380)
        .build();
    dialog.add_css_class("codein-window");
    dialog.add_css_class("codein-dialog");

    let root = gtk4::Box::new(gtk4::Orientation::Vertical, 12);
    root.set_margin_start(18);
    root.set_margin_end(18);
    root.set_margin_top(16);
    root.set_margin_bottom(16);

    let prompt_lbl = gtk4::Label::new(Some(prompt));
    prompt_lbl.set_xalign(0.0);
    prompt_lbl.set_wrap(true);

    let entry = gtk4::Entry::builder().text(default_value).build();

    let actions = gtk4::Box::new(gtk4::Orientation::Horizontal, 8);
    actions.set_halign(gtk4::Align::End);
    let cancel_btn = gtk4::Button::with_label("Cancel");
    let ok_btn = gtk4::Button::with_label(confirm_label);
    ok_btn.add_css_class("codein-primary-btn");
    actions.append(&cancel_btn);
    actions.append(&ok_btn);

    root.append(&prompt_lbl);
    root.append(&entry);
    root.append(&actions);
    dialog.set_child(Some(&root));

    {
        let dlg = dialog.clone();
        cancel_btn.connect_clicked(move |_| dlg.close());
    }
    {
        let dlg = dialog.clone();
        let entry_clone = entry.clone();
        let cb = on_confirm.clone();
        ok_btn.connect_clicked(move |_| {
            cb(entry_clone.text().to_string());
            dlg.close();
        });
    }
    {
        let dlg = dialog.clone();
        let cb = on_confirm.clone();
        entry.connect_activate(move |e| {
            cb(e.text().to_string());
            dlg.close();
        });
    }

    dialog.present();
    entry.grab_focus();
    entry.select_region(0, -1);
}

fn show_confirm_delete_dialog(
    parent: &gtk4::ApplicationWindow,
    name: &str,
    is_dir: bool,
    on_confirm: Rc<dyn Fn()>,
) {
    let dialog = gtk4::Window::builder()
        .title("Confirm Delete")
        .transient_for(parent)
        .modal(true)
        .resizable(false)
        .default_width(380)
        .build();
    dialog.add_css_class("codein-window");
    dialog.add_css_class("codein-dialog");

    let root = gtk4::Box::new(gtk4::Orientation::Vertical, 12);
    root.set_margin_start(18);
    root.set_margin_end(18);
    root.set_margin_top(16);
    root.set_margin_bottom(16);

    let kind = if is_dir {
        "folder and all its contents"
    } else {
        "file"
    };
    let msg = gtk4::Label::new(Some(&format!(
        "Permanently delete the {kind} '{name}'?"
    )));
    msg.set_xalign(0.0);
    msg.set_wrap(true);

    let actions = gtk4::Box::new(gtk4::Orientation::Horizontal, 8);
    actions.set_halign(gtk4::Align::End);
    let cancel_btn = gtk4::Button::with_label("Cancel");
    let delete_btn = gtk4::Button::with_label("Delete");
    delete_btn.add_css_class("codein-danger-btn");
    actions.append(&cancel_btn);
    actions.append(&delete_btn);

    root.append(&msg);
    root.append(&actions);
    dialog.set_child(Some(&root));

    {
        let dlg = dialog.clone();
        cancel_btn.connect_clicked(move |_| dlg.close());
    }
    {
        let dlg = dialog.clone();
        delete_btn.connect_clicked(move |_| {
            on_confirm();
            dlg.close();
        });
    }

    dialog.present();
}
