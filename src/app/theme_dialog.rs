use std::cell::{Cell, RefCell};
use std::fs;
use std::rc::Rc;

use gtk4::gio;
use gtk4::pango;
use gtk4::prelude::*;

use crate::app::theme::{
    ActiveTheme, CustomTheme, ThemeId, delete_custom_theme, list_custom_themes, normalize_hex,
    parse_rgba, rgba_to_hex, save_custom_theme,
};

pub struct ThemeDialogCallbacks {
    pub on_apply_custom: Rc<dyn Fn(CustomTheme)>,
    pub on_deleted_active: Rc<dyn Fn()>,
}

/// Interactive Custom Theme Manager & Editor dialog allowing users to create, edit,
/// import/export, delete, and apply custom UI + C/C++ syntax themes.
pub fn show_custom_theme_dialog(
    parent: &gtk4::ApplicationWindow,
    current_theme: ActiveTheme,
    callbacks: ThemeDialogCallbacks,
) {
    let dialog = gtk4::Window::builder()
        .title("Custom Themes")
        .transient_for(parent)
        .modal(true)
        .resizable(true)
        .default_width(820)
        .default_height(640)
        .build();
    dialog.add_css_class("codein-window");
    dialog.add_css_class("codein-dialog");

    let outer = gtk4::Box::new(gtk4::Orientation::Vertical, 12);
    outer.set_margin_start(18);
    outer.set_margin_end(18);
    outer.set_margin_top(16);
    outer.set_margin_bottom(16);

    let title = gtk4::Label::new(Some("Custom Theme Editor"));
    title.add_css_class("codein-dialog-title");
    title.set_xalign(0.0);
    outer.append(&title);

    let split = gtk4::Box::new(gtk4::Orientation::Horizontal, 14);
    split.set_vexpand(true);

    // === Left Pane: Saved Custom Themes List ===
    let left_col = gtk4::Box::new(gtk4::Orientation::Vertical, 8);
    left_col.set_size_request(210, -1);

    let saved_hdr = gtk4::Label::new(Some("SAVED CUSTOM THEMES"));
    saved_hdr.add_css_class("codein-sidebar-section");
    saved_hdr.set_xalign(0.0);
    left_col.append(&saved_hdr);

    let themes_list = gtk4::ListBox::new();
    themes_list.add_css_class("codein-file-list");
    themes_list.set_selection_mode(gtk4::SelectionMode::Single);

    let list_scroll = gtk4::ScrolledWindow::builder()
        .vexpand(true)
        .hscrollbar_policy(gtk4::PolicyType::Never)
        .child(&themes_list)
        .build();
    left_col.append(&list_scroll);

    let left_actions = gtk4::Box::new(gtk4::Orientation::Vertical, 6);
    let new_btn = gtk4::Button::with_label("New Theme");
    let import_btn = gtk4::Button::with_label("Import JSON...");
    let export_btn = gtk4::Button::with_label("Export JSON...");
    let delete_btn = gtk4::Button::with_label("Delete Selected");
    delete_btn.add_css_class("codein-danger-btn");

    left_actions.append(&new_btn);
    left_actions.append(&import_btn);
    left_actions.append(&export_btn);
    left_actions.append(&delete_btn);
    left_col.append(&left_actions);

    // === Right Pane: Color Fields Editor ===
    let right_box = gtk4::Box::new(gtk4::Orientation::Vertical, 10);
    right_box.set_hexpand(true);
    right_box.set_margin_end(6);

    let initial_draft = current_theme.to_editable_custom();
    let saved_themes: Rc<RefCell<Vec<CustomTheme>>> = Rc::new(RefCell::new(list_custom_themes()));

    // Name + Clone from Built-in row
    let meta_grid = gtk4::Grid::new();
    meta_grid.set_row_spacing(8);
    meta_grid.set_column_spacing(10);

    let name_entry = gtk4::Entry::builder()
        .text(&initial_draft.name)
        .placeholder_text("Theme name (e.g. Synthwave Dark)")
        .hexpand(true)
        .build();

    let builtin_names: Vec<&str> = ThemeId::ALL.iter().map(|t| t.display_name()).collect();
    let base_dd = gtk4::DropDown::from_strings(&builtin_names);
    base_dd.set_hexpand(true);
    let load_base_btn = gtk4::Button::with_label("Load Base Palette");

    let base_row = gtk4::Box::new(gtk4::Orientation::Horizontal, 6);
    base_row.append(&base_dd);
    base_row.append(&load_base_btn);

    attach_meta_row(&meta_grid, 0, "Theme Name", &name_entry);
    attach_meta_row(&meta_grid, 1, "Start From", &base_row);
    right_box.append(&meta_grid);

    // Build reusable color picker rows (ColorDialogButton + synced hex Entry).
    let ui_hdr = gtk4::Label::new(Some("INTERFACE COLORS"));
    ui_hdr.add_css_class("codein-sidebar-section");
    ui_hdr.set_xalign(0.0);
    right_box.append(&ui_hdr);

    let ui_grid = gtk4::Grid::new();
    ui_grid.set_row_spacing(7);
    ui_grid.set_column_spacing(10);

    let f_bg_editor = ColorField::new("Editor Background", &initial_draft.bg_editor);
    let f_bg_surface = ColorField::new("Sidebar / Panels", &initial_draft.bg_surface);
    let f_bg_chrome = ColorField::new("Titlebar / Tabs", &initial_draft.bg_chrome);
    let f_border = ColorField::new("Borders", &initial_draft.border);
    let f_fg_primary = ColorField::new("Primary Text", &initial_draft.fg_primary);
    let f_fg_muted = ColorField::new("Muted Text", &initial_draft.fg_muted);
    let f_accent = ColorField::new("Accent Color", &initial_draft.accent);
    let f_status_bg = ColorField::new("Status Bar", &initial_draft.status_bg);

    f_bg_editor.attach(&ui_grid, 0, 0);
    f_bg_surface.attach(&ui_grid, 0, 1);
    f_bg_chrome.attach(&ui_grid, 1, 0);
    f_border.attach(&ui_grid, 1, 1);
    f_fg_primary.attach(&ui_grid, 2, 0);
    f_fg_muted.attach(&ui_grid, 2, 1);
    f_accent.attach(&ui_grid, 3, 0);
    f_status_bg.attach(&ui_grid, 3, 1);
    right_box.append(&ui_grid);

    let syn_hdr = gtk4::Label::new(Some("CODE SYNTAX COLORS"));
    syn_hdr.add_css_class("codein-sidebar-section");
    syn_hdr.set_xalign(0.0);
    right_box.append(&syn_hdr);

    let syn_grid = gtk4::Grid::new();
    syn_grid.set_row_spacing(7);
    syn_grid.set_column_spacing(10);

    let f_syn_kw = ColorField::new("Keywords", &initial_draft.syntax_keyword);
    let f_syn_type = ColorField::new("Types", &initial_draft.syntax_type);
    let f_syn_str = ColorField::new("Strings", &initial_draft.syntax_string);
    let f_syn_num = ColorField::new("Numbers", &initial_draft.syntax_number);
    let f_syn_cmt = ColorField::new("Comments", &initial_draft.syntax_comment);
    let f_syn_pp = ColorField::new("Preprocessor", &initial_draft.syntax_preprocessor);
    let f_syn_fn = ColorField::new("Functions", &initial_draft.syntax_function);

    f_syn_kw.attach(&syn_grid, 0, 0);
    f_syn_type.attach(&syn_grid, 0, 1);
    f_syn_str.attach(&syn_grid, 1, 0);
    f_syn_num.attach(&syn_grid, 1, 1);
    f_syn_cmt.attach(&syn_grid, 2, 0);
    f_syn_pp.attach(&syn_grid, 2, 1);
    f_syn_fn.attach(&syn_grid, 3, 0);
    right_box.append(&syn_grid);

    let right_scroll = gtk4::ScrolledWindow::builder()
        .hexpand(true)
        .vexpand(true)
        .hscrollbar_policy(gtk4::PolicyType::Never)
        .child(&right_box)
        .build();

    let sep = gtk4::Separator::new(gtk4::Orientation::Vertical);
    split.append(&left_col);
    split.append(&sep);
    split.append(&right_scroll);
    outer.append(&split);

    let status_lbl = gtk4::Label::new(Some(""));
    status_lbl.add_css_class("codein-muted");
    status_lbl.set_xalign(0.0);
    outer.append(&status_lbl);

    // Footer buttons.
    let footer = gtk4::Box::new(gtk4::Orientation::Horizontal, 8);
    footer.set_halign(gtk4::Align::End);
    let close_btn = gtk4::Button::with_label("Close");
    let save_apply_btn = gtk4::Button::with_label("Save & Apply Theme");
    save_apply_btn.add_css_class("codein-primary-btn");
    footer.append(&close_btn);
    footer.append(&save_apply_btn);
    outer.append(&footer);

    // Helper: read current editor widgets into a `CustomTheme`.
    let collect_draft: Rc<dyn Fn() -> CustomTheme> = {
        let name_entry = name_entry.clone();
        let f_bg_editor = f_bg_editor.clone();
        let f_bg_surface = f_bg_surface.clone();
        let f_bg_chrome = f_bg_chrome.clone();
        let f_border = f_border.clone();
        let f_fg_primary = f_fg_primary.clone();
        let f_fg_muted = f_fg_muted.clone();
        let f_accent = f_accent.clone();
        let f_status_bg = f_status_bg.clone();
        let f_syn_kw = f_syn_kw.clone();
        let f_syn_type = f_syn_type.clone();
        let f_syn_str = f_syn_str.clone();
        let f_syn_num = f_syn_num.clone();
        let f_syn_cmt = f_syn_cmt.clone();
        let f_syn_pp = f_syn_pp.clone();
        let f_syn_fn = f_syn_fn.clone();
        Rc::new(move || {
            let clean_name = name_entry.text().trim().to_string();
            CustomTheme {
                name: if clean_name.is_empty() {
                    "My Custom Theme".to_string()
                } else {
                    clean_name
                },
                bg_editor: f_bg_editor.hex("#1E1F22"),
                bg_surface: f_bg_surface.hex("#232529"),
                bg_chrome: f_bg_chrome.hex("#2B2D30"),
                border: f_border.hex("#393B40"),
                fg_primary: f_fg_primary.hex("#DFE1E5"),
                fg_muted: f_fg_muted.hex("#8C919B"),
                accent: f_accent.hex("#3574F0"),
                status_bg: f_status_bg.hex("#2B2D30"),
                syntax_keyword: f_syn_kw.hex("#CF8E6D"),
                syntax_type: f_syn_type.hex("#56A8F5"),
                syntax_string: f_syn_str.hex("#6AAB73"),
                syntax_number: f_syn_num.hex("#2AACB8"),
                syntax_comment: f_syn_cmt.hex("#7A7E85"),
                syntax_preprocessor: f_syn_pp.hex("#B3AE60"),
                syntax_function: f_syn_fn.hex("#56A8F5"),
            }
        })
    };

    // Helper: populate all fields from a `CustomTheme`.
    let load_draft: Rc<dyn Fn(&CustomTheme)> = {
        let name_entry = name_entry.clone();
        let f_bg_editor = f_bg_editor.clone();
        let f_bg_surface = f_bg_surface.clone();
        let f_bg_chrome = f_bg_chrome.clone();
        let f_border = f_border.clone();
        let f_fg_primary = f_fg_primary.clone();
        let f_fg_muted = f_fg_muted.clone();
        let f_accent = f_accent.clone();
        let f_status_bg = f_status_bg.clone();
        let f_syn_kw = f_syn_kw.clone();
        let f_syn_type = f_syn_type.clone();
        let f_syn_str = f_syn_str.clone();
        let f_syn_num = f_syn_num.clone();
        let f_syn_cmt = f_syn_cmt.clone();
        let f_syn_pp = f_syn_pp.clone();
        let f_syn_fn = f_syn_fn.clone();
        Rc::new(move |t: &CustomTheme| {
            name_entry.set_text(&t.name);
            f_bg_editor.set_hex(&t.bg_editor);
            f_bg_surface.set_hex(&t.bg_surface);
            f_bg_chrome.set_hex(&t.bg_chrome);
            f_border.set_hex(&t.border);
            f_fg_primary.set_hex(&t.fg_primary);
            f_fg_muted.set_hex(&t.fg_muted);
            f_accent.set_hex(&t.accent);
            f_status_bg.set_hex(&t.status_bg);
            f_syn_kw.set_hex(&t.syntax_keyword);
            f_syn_type.set_hex(&t.syntax_type);
            f_syn_str.set_hex(&t.syntax_string);
            f_syn_num.set_hex(&t.syntax_number);
            f_syn_cmt.set_hex(&t.syntax_comment);
            f_syn_pp.set_hex(&t.syntax_preprocessor);
            f_syn_fn.set_hex(&t.syntax_function);
        })
    };

    // Helper: refresh left list of saved custom themes.
    let rebuild_list: Rc<dyn Fn()> = {
        let list = themes_list.clone();
        let saved_ref = saved_themes.clone();
        Rc::new(move || {
            let fresh = list_custom_themes();
            *saved_ref.borrow_mut() = fresh.clone();
            while let Some(child) = list.first_child() {
                list.remove(&child);
            }
            if fresh.is_empty() {
                let lbl = gtk4::Label::new(Some("No custom themes yet"));
                lbl.add_css_class("codein-muted");
                lbl.set_xalign(0.0);
                let row = gtk4::ListBoxRow::new();
                row.set_activatable(false);
                row.set_selectable(false);
                row.set_child(Some(&lbl));
                list.append(&row);
                return;
            }
            for item in &fresh {
                let lbl = gtk4::Label::new(Some(&item.name));
                lbl.set_xalign(0.0);
                lbl.set_ellipsize(pango::EllipsizeMode::End);
                list.append(&lbl);
            }
        })
    };
    rebuild_list();

    // Selecting a saved custom theme loads it into the editor and applies it live.
    {
        let saved_ref = saved_themes.clone();
        let load_fn = load_draft.clone();
        let on_apply = callbacks.on_apply_custom.clone();
        let status = status_lbl.clone();
        themes_list.connect_row_selected(move |_, row| {
            let selected = row.and_then(|r| {
                let idx = r.index();
                if idx >= 0 {
                    saved_ref.borrow().get(idx as usize).cloned()
                } else {
                    None
                }
            });
            if let Some(theme) = selected {
                load_fn(&theme);
                on_apply(theme.clone());
                status.set_text(&format!("Applied custom theme '{}'", theme.name));
            }
        });
    }

    // Load Base Palette button.
    {
        let dd = base_dd.clone();
        let name_e = name_entry.clone();
        let load_fn = load_draft.clone();
        let status = status_lbl.clone();
        load_base_btn.connect_clicked(move |_| {
            let base = ThemeId::from_index(dd.selected());
            let cur_name = name_e.text().trim().to_string();
            let target_name = if cur_name.is_empty() {
                format!("{} Custom", base.display_name())
            } else {
                cur_name
            };
            let draft = CustomTheme::from_builtin(base, &target_name);
            load_fn(&draft);
            status.set_text(&format!("Loaded '{}' base palette", base.display_name()));
        });
    }

    // New Theme button.
    {
        let dd = base_dd.clone();
        let load_fn = load_draft.clone();
        let list = themes_list.clone();
        let status = status_lbl.clone();
        new_btn.connect_clicked(move |_| {
            list.unselect_all();
            let base = ThemeId::from_index(dd.selected());
            let draft = CustomTheme::from_builtin(base, "My Custom Theme");
            load_fn(&draft);
            status.set_text("Created new theme draft — customize colors and click Save & Apply");
        });
    }

    // Save & Apply button.
    {
        let collect = collect_draft.clone();
        let rebuild = rebuild_list.clone();
        let on_apply = callbacks.on_apply_custom.clone();
        let status = status_lbl.clone();
        save_apply_btn.connect_clicked(move |_| {
            let theme = collect();
            match save_custom_theme(&theme) {
                Ok(path) => {
                    rebuild();
                    on_apply(theme.clone());
                    status.set_text(&format!(
                        "Saved & applied '{}' ({})",
                        theme.name,
                        path.display()
                    ));
                }
                Err(err) => status.set_text(&err),
            }
        });
    }

    // Delete Selected button.
    {
        let list = themes_list.clone();
        let saved_ref = saved_themes.clone();
        let rebuild = rebuild_list.clone();
        let on_deleted = callbacks.on_deleted_active.clone();
        let status = status_lbl.clone();
        delete_btn.connect_clicked(move |_| {
            let target = list.selected_row().and_then(|r| {
                let idx = r.index();
                if idx >= 0 {
                    saved_ref.borrow().get(idx as usize).cloned()
                } else {
                    None
                }
            });
            let Some(theme) = target else {
                status.set_text("Select a saved custom theme to delete");
                return;
            };
            match delete_custom_theme(&theme.name) {
                Ok(()) => {
                    rebuild();
                    on_deleted();
                    status.set_text(&format!("Deleted custom theme '{}'", theme.name));
                }
                Err(err) => status.set_text(&err),
            }
        });
    }

    // Import JSON button.
    {
        let dlg = dialog.clone();
        let load_fn = load_draft.clone();
        let rebuild = rebuild_list.clone();
        let on_apply = callbacks.on_apply_custom.clone();
        let status = status_lbl.clone();
        import_btn.connect_clicked(move |_| {
            let picker = gtk4::FileDialog::builder()
                .title("Import Custom Theme JSON")
                .build();
            let load_inner = load_fn.clone();
            let rebuild_inner = rebuild.clone();
            let apply_inner = on_apply.clone();
            let status_inner = status.clone();
            picker.open(Some(&dlg), gio::Cancellable::NONE, move |res| {
                let Ok(file) = res else {
                    return;
                };
                let Some(path) = file.path() else {
                    return;
                };
                match fs::read_to_string(&path)
                    .map_err(|e| format!("Read failed: {e}"))
                    .and_then(|txt| {
                        serde_json::from_str::<CustomTheme>(&txt)
                            .map_err(|e| format!("Invalid theme JSON: {e}"))
                    }) {
                    Ok(theme) => {
                        let _ = save_custom_theme(&theme);
                        load_inner(&theme);
                        rebuild_inner();
                        apply_inner(theme.clone());
                        status_inner.set_text(&format!("Imported & applied '{}'", theme.name));
                    }
                    Err(err) => status_inner.set_text(&err),
                }
            });
        });
    }

    // Export JSON button.
    {
        let dlg = dialog.clone();
        let collect = collect_draft.clone();
        let status = status_lbl.clone();
        export_btn.connect_clicked(move |_| {
            let theme = collect();
            let picker = gtk4::FileDialog::builder()
                .title("Export Custom Theme JSON")
                .initial_name(format!("{}.json", theme.slug()))
                .build();
            let status_inner = status.clone();
            picker.save(Some(&dlg), gio::Cancellable::NONE, move |res| {
                let Ok(file) = res else {
                    return;
                };
                let Some(path) = file.path() else {
                    return;
                };
                match serde_json::to_string_pretty(&theme)
                    .map_err(|e| format!("Serialize failed: {e}"))
                    .and_then(|json| fs::write(&path, json).map_err(|e| format!("Write failed: {e}")))
                {
                    Ok(()) => status_inner.set_text(&format!("Exported to {}", path.display())),
                    Err(err) => status_inner.set_text(&err),
                }
            });
        });
    }

    {
        let dlg = dialog.clone();
        close_btn.connect_clicked(move |_| dlg.close());
    }

    dialog.set_child(Some(&outer));
    dialog.present();
}

#[derive(Clone)]
struct ColorField {
    label: gtk4::Label,
    row_box: gtk4::Box,
    picker: gtk4::ColorDialogButton,
    entry: gtk4::Entry,
    syncing: Rc<Cell<bool>>,
}

impl ColorField {
    fn new(title: &str, initial_hex: &str) -> Self {
        let label = gtk4::Label::new(Some(title));
        label.set_xalign(0.0);
        label.set_width_chars(14);

        let color_dialog = gtk4::ColorDialog::builder().with_alpha(false).build();
        let picker = gtk4::ColorDialogButton::new(Some(color_dialog));
        picker.set_rgba(&parse_rgba(initial_hex));

        let entry = gtk4::Entry::builder()
            .text(initial_hex)
            .width_chars(8)
            .max_length(9)
            .build();

        let row_box = gtk4::Box::new(gtk4::Orientation::Horizontal, 6);
        row_box.append(&picker);
        row_box.append(&entry);

        let syncing = Rc::new(Cell::new(false));
        {
            let e = entry.clone();
            let s = syncing.clone();
            picker.connect_rgba_notify(move |btn| {
                if s.get() {
                    return;
                }
                s.set(true);
                e.set_text(&rgba_to_hex(&btn.rgba()));
                s.set(false);
            });
        }
        {
            let p = picker.clone();
            let s = syncing.clone();
            entry.connect_changed(move |ent| {
                if s.get() {
                    return;
                }
                let txt = ent.text();
                if crate::app::theme::parse_hex_rgb(txt.as_str()).is_some() {
                    s.set(true);
                    p.set_rgba(&parse_rgba(txt.as_str()));
                    s.set(false);
                }
            });
        }

        Self {
            label,
            row_box,
            picker,
            entry,
            syncing,
        }
    }

    fn attach(&self, grid: &gtk4::Grid, row: i32, col_group: i32) {
        let base_col = col_group * 2;
        grid.attach(&self.label, base_col, row, 1, 1);
        grid.attach(&self.row_box, base_col + 1, row, 1, 1);
    }

    fn set_hex(&self, hex: &str) {
        self.syncing.set(true);
        self.entry.set_text(hex);
        self.picker.set_rgba(&parse_rgba(hex));
        self.syncing.set(false);
    }

    fn hex(&self, fallback: &str) -> String {
        normalize_hex(self.entry.text().as_str(), fallback)
    }
}

fn attach_meta_row(grid: &gtk4::Grid, row: i32, label: &str, widget: &impl IsA<gtk4::Widget>) {
    let lbl = gtk4::Label::new(Some(label));
    lbl.set_xalign(0.0);
    lbl.set_width_chars(12);
    grid.attach(&lbl, 0, row, 1, 1);
    grid.attach(widget, 1, row, 1, 1);
}
