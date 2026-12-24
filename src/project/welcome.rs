use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use gtk4::gio;
use gtk4::pango;
use gtk4::prelude::*;

use crate::build::config::BuildPreset;
use crate::project::model::{ProjectConfig, ProjectTemplate};

/// Callbacks wired from the Welcome Screen to the main application window.
pub struct WelcomeCallbacks {
    pub on_new_project: Rc<dyn Fn()>,
    pub on_open_project_dialog: Rc<dyn Fn()>,
    pub on_open_recent: Rc<dyn Fn(PathBuf)>,
    pub on_open_playground: Rc<dyn Fn()>,
    pub on_open_format_settings: Rc<dyn Fn()>,
    pub on_open_build_settings: Rc<dyn Fn()>,
    pub on_toggle_show_on_startup: Rc<dyn Fn(bool)>,
}

/// Clean, modern Welcome Screen rendered inside the main window stack.
#[derive(Clone)]
pub struct WelcomeScreen {
    pub root: gtk4::ScrolledWindow,
    recent_list: gtk4::ListBox,
    recent_paths: Rc<RefCell<Vec<PathBuf>>>,
}

impl WelcomeScreen {
    pub fn new(show_on_startup: bool, callbacks: WelcomeCallbacks) -> Self {
        let outer = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
        outer.add_css_class("codein-welcome-bg");
        outer.set_hexpand(true);
        outer.set_vexpand(true);
        outer.set_halign(gtk4::Align::Fill);
        outer.set_valign(gtk4::Align::Fill);

        let content = gtk4::Box::new(gtk4::Orientation::Vertical, 20);
        content.set_halign(gtk4::Align::Center);
        content.set_valign(gtk4::Align::Center);
        content.set_vexpand(true);
        content.set_size_request(680, -1);
        content.set_margin_start(32);
        content.set_margin_end(32);
        content.set_margin_top(28);
        content.set_margin_bottom(28);

        // Brand Header with official Codein++ icon.
        let hero = gtk4::Box::new(gtk4::Orientation::Horizontal, 16);
        hero.set_valign(gtk4::Align::Center);

        let logo = gtk4::Image::from_icon_name(crate::app::icons::APP_ICON_NAME);
        logo.set_pixel_size(58);
        logo.set_valign(gtk4::Align::Center);

        let hero_text = gtk4::Box::new(gtk4::Orientation::Vertical, 4);
        hero_text.set_valign(gtk4::Align::Center);

        let title = gtk4::Label::new(Some("Codein++"));
        title.add_css_class("codein-welcome-title");
        title.set_xalign(0.0);

        let subtitle = gtk4::Label::new(Some(
            "Fast, zero-config C & C++ IDE for Linux — start with a quick Playground or create a structured project.",
        ));
        subtitle.add_css_class("codein-muted");
        subtitle.set_xalign(0.0);
        subtitle.set_wrap(true);

        hero_text.append(&title);
        hero_text.append(&subtitle);
        hero.append(&logo);
        hero.append(&hero_text);

        // Primary Action Cards Row.
        let cards_row = gtk4::Box::new(gtk4::Orientation::Horizontal, 12);
        cards_row.set_homogeneous(true);

        let new_proj_card = make_welcome_card(
            "folder-new-symbolic",
            "New Project",
            "Create a C or C++ project with Allman templates",
        );
        let open_proj_card = make_welcome_card(
            "folder-open-symbolic",
            "Open Folder",
            "Open a codeinpp.json or any C/C++ folder",
        );
        let playground_card = make_welcome_card(
            "utilities-terminal-symbolic",
            "Quick Playground",
            "Test C or C++ snippets without creating a project",
        );

        cards_row.append(&new_proj_card);
        cards_row.append(&open_proj_card);
        cards_row.append(&playground_card);

        // Recent Projects Section.
        let recent_section = gtk4::Box::new(gtk4::Orientation::Vertical, 8);
        let recent_header = gtk4::Label::new(Some("RECENT PROJECTS"));
        recent_header.add_css_class("codein-sidebar-section");
        recent_header.set_xalign(0.0);

        let recent_list = gtk4::ListBox::new();
        recent_list.add_css_class("codein-welcome-recents");
        recent_list.set_selection_mode(gtk4::SelectionMode::None);
        recent_list.set_activate_on_single_click(true);

        recent_section.append(&recent_header);
        recent_section.append(&recent_list);

        // Footer controls.
        let footer = gtk4::Box::new(gtk4::Orientation::Horizontal, 10);
        let startup_check = gtk4::CheckButton::with_label("Show Welcome Screen on startup");
        startup_check.set_active(show_on_startup);
        startup_check.set_hexpand(true);

        let build_cfg_btn = gtk4::Button::with_label("Toolchain & Build");
        build_cfg_btn.add_css_class("codein-subtle-btn");
        let fmt_cfg_btn = gtk4::Button::with_label("Formatting Style");
        fmt_cfg_btn.add_css_class("codein-subtle-btn");

        footer.append(&startup_check);
        footer.append(&build_cfg_btn);
        footer.append(&fmt_cfg_btn);

        content.append(&hero);
        content.append(&cards_row);
        content.append(&recent_section);
        content.append(&footer);

        outer.append(&content);

        let root = gtk4::ScrolledWindow::builder()
            .hexpand(true)
            .vexpand(true)
            .child(&outer)
            .build();

        let recent_paths: Rc<RefCell<Vec<PathBuf>>> = Rc::new(RefCell::new(Vec::new()));

        {
            let cb = callbacks.on_new_project.clone();
            new_proj_card.connect_clicked(move |_| cb());
        }
        {
            let cb = callbacks.on_open_project_dialog.clone();
            open_proj_card.connect_clicked(move |_| cb());
        }
        {
            let cb = callbacks.on_open_playground.clone();
            playground_card.connect_clicked(move |_| cb());
        }
        {
            let cb = callbacks.on_open_build_settings.clone();
            build_cfg_btn.connect_clicked(move |_| cb());
        }
        {
            let cb = callbacks.on_open_format_settings.clone();
            fmt_cfg_btn.connect_clicked(move |_| cb());
        }
        {
            let cb = callbacks.on_toggle_show_on_startup.clone();
            startup_check.connect_toggled(move |chk| cb(chk.is_active()));
        }
        {
            let paths = recent_paths.clone();
            let cb = callbacks.on_open_recent.clone();
            recent_list.connect_row_activated(move |_, row| {
                let idx = row.index();
                // Drop the RefCell borrow before invoking `cb`, which updates `recent_paths`.
                let selected_path = if idx >= 0 {
                    paths.borrow().get(idx as usize).cloned()
                } else {
                    None
                };
                if let Some(path) = selected_path {
                    cb(path);
                }
            });
        }

        Self {
            root,
            recent_list,
            recent_paths,
        }
    }

    pub fn set_recent_projects(&self, recents: &[String]) {
        while let Some(child) = self.recent_list.first_child() {
            self.recent_list.remove(&child);
        }

        let mut valid_paths = Vec::new();
        for raw in recents {
            let p = PathBuf::from(raw);
            if p.is_dir() {
                valid_paths.push(p);
            }
        }

        if valid_paths.is_empty() {
            let empty_lbl = gtk4::Label::new(Some(
                "No recent projects yet. Create a new project or jump straight into Quick Playground.",
            ));
            empty_lbl.add_css_class("codein-muted");
            empty_lbl.set_xalign(0.0);
            empty_lbl.set_margin_start(12);
            empty_lbl.set_margin_end(12);
            empty_lbl.set_margin_top(10);
            empty_lbl.set_margin_bottom(10);
            let row = gtk4::ListBoxRow::new();
            row.set_activatable(false);
            row.set_child(Some(&empty_lbl));
            self.recent_list.append(&row);
        } else {
            for path in &valid_paths {
                let row_box = gtk4::Box::new(gtk4::Orientation::Horizontal, 10);
                row_box.set_margin_start(6);
                row_box.set_margin_end(6);
                row_box.set_margin_top(4);
                row_box.set_margin_bottom(4);

                let icon = gtk4::Image::from_icon_name("folder-projects-symbolic");
                icon.set_pixel_size(16);

                let text_col = gtk4::Box::new(gtk4::Orientation::Vertical, 2);
                text_col.set_hexpand(true);

                let name = path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("project");
                let name_lbl = gtk4::Label::new(Some(name));
                name_lbl.set_xalign(0.0);
                name_lbl.add_css_class("codein-empty-title");

                let path_lbl = gtk4::Label::new(Some(&path.display().to_string()));
                path_lbl.add_css_class("codein-muted");
                path_lbl.set_xalign(0.0);
                path_lbl.set_ellipsize(pango::EllipsizeMode::Middle);

                text_col.append(&name_lbl);
                text_col.append(&path_lbl);

                row_box.append(&icon);
                row_box.append(&text_col);
                self.recent_list.append(&row_box);
            }
        }

        *self.recent_paths.borrow_mut() = valid_paths;
    }
}

fn make_welcome_card(icon_name: &str, title: &str, subtitle: &str) -> gtk4::Button {
    let bx = gtk4::Box::new(gtk4::Orientation::Vertical, 8);
    bx.set_margin_start(10);
    bx.set_margin_end(10);
    bx.set_margin_top(10);
    bx.set_margin_bottom(10);

    let icon = gtk4::Image::from_icon_name(icon_name);
    icon.set_pixel_size(24);
    icon.set_halign(gtk4::Align::Start);

    let title_lbl = gtk4::Label::new(Some(title));
    title_lbl.add_css_class("codein-empty-title");
    title_lbl.set_xalign(0.0);

    let sub_lbl = gtk4::Label::new(Some(subtitle));
    sub_lbl.add_css_class("codein-muted");
    sub_lbl.set_xalign(0.0);
    sub_lbl.set_wrap(true);

    bx.append(&icon);
    bx.append(&title_lbl);
    bx.append(&sub_lbl);

    let btn = gtk4::Button::new();
    btn.add_css_class("codein-welcome-card");
    btn.set_child(Some(&bx));
    btn
}

/// Modal dialog for creating a new C or C++ project from built-in Allman templates.
pub fn show_new_project_dialog(
    parent: &gtk4::ApplicationWindow,
    default_parent_dir: &Path,
    on_created: Rc<dyn Fn(PathBuf, ProjectConfig)>,
) {
    let dialog = gtk4::Window::builder()
        .title("New C/C++ Project")
        .transient_for(parent)
        .modal(true)
        .resizable(false)
        .default_width(520)
        .build();
    dialog.add_css_class("codein-window");
    dialog.add_css_class("codein-dialog");

    let root = gtk4::Box::new(gtk4::Orientation::Vertical, 12);
    root.set_margin_start(20);
    root.set_margin_end(20);
    root.set_margin_top(18);
    root.set_margin_bottom(18);

    let heading = gtk4::Label::new(Some("Create New Project"));
    heading.add_css_class("codein-dialog-title");
    heading.set_xalign(0.0);
    root.append(&heading);

    let grid = gtk4::Grid::new();
    grid.set_row_spacing(10);
    grid.set_column_spacing(12);

    let name_entry = gtk4::Entry::builder()
        .text("newproject")
        .hexpand(true)
        .build();

    let location_box = gtk4::Box::new(gtk4::Orientation::Horizontal, 6);
    let location_entry = gtk4::Entry::builder()
        .text(default_parent_dir.to_string_lossy().as_ref())
        .hexpand(true)
        .build();
    let browse_btn = gtk4::Button::with_label("Browse...");
    location_box.append(&location_entry);
    location_box.append(&browse_btn);

    let template_names: Vec<&str> = ProjectTemplate::ALL
        .iter()
        .map(|t| t.display_name())
        .collect();
    let template_dd = gtk4::DropDown::from_strings(&template_names);
    template_dd.set_selected(0);
    template_dd.set_hexpand(true);

    let preset_names: Vec<&str> = BuildPreset::ALL.iter().map(|p| p.display_name()).collect();
    let preset_dd = gtk4::DropDown::from_strings(&preset_names);
    preset_dd.set_selected(0);
    preset_dd.set_hexpand(true);

    let error_lbl = gtk4::Label::new(Some(""));
    error_lbl.add_css_class("diag-error");
    error_lbl.set_xalign(0.0);
    error_lbl.set_wrap(true);
    error_lbl.set_visible(false);

    attach_row(&grid, 0, "Project Name", &name_entry);
    attach_row(&grid, 1, "Location", &location_box);
    attach_row(&grid, 2, "Template", &template_dd);
    attach_row(&grid, 3, "Build Preset", &preset_dd);

    root.append(&grid);
    root.append(&error_lbl);

    let footer = gtk4::Box::new(gtk4::Orientation::Horizontal, 8);
    footer.set_halign(gtk4::Align::End);
    let cancel_btn = gtk4::Button::with_label("Cancel");
    let create_btn = gtk4::Button::with_label("Create Project");
    create_btn.add_css_class("codein-primary-btn");
    footer.append(&cancel_btn);
    footer.append(&create_btn);
    root.append(&footer);

    {
        let dlg = dialog.clone();
        let loc_entry = location_entry.clone();
        browse_btn.connect_clicked(move |_| {
            let picker = gtk4::FileDialog::builder()
                .title("Select Parent Folder")
                .build();
            let loc = loc_entry.clone();
            picker.select_folder(Some(&dlg), gio::Cancellable::NONE, move |res| {
                if let Ok(folder) = res
                    && let Some(path) = folder.path()
                {
                    loc.set_text(&path.display().to_string());
                }
            });
        });
    }

    {
        let dlg = dialog.clone();
        cancel_btn.connect_clicked(move |_| dlg.close());
    }

    {
        let dlg = dialog.clone();
        let name_entry = name_entry.clone();
        let location_entry = location_entry.clone();
        let template_dd = template_dd.clone();
        let preset_dd = preset_dd.clone();
        let error_lbl = error_lbl.clone();

        create_btn.connect_clicked(move |_| {
            let parent_dir = PathBuf::from(location_entry.text().as_str());
            let name = name_entry.text().to_string();
            let template = ProjectTemplate::from_index(template_dd.selected());
            let preset = BuildPreset::from_index(preset_dd.selected());

            match ProjectConfig::create_new(&parent_dir, &name, template, preset) {
                Ok((proj_dir, cfg)) => {
                    on_created(proj_dir, cfg);
                    dlg.close();
                }
                Err(err) => {
                    error_lbl.set_text(&err);
                    error_lbl.set_visible(true);
                }
            }
        });
    }

    dialog.set_child(Some(&root));
    dialog.present();
    name_entry.grab_focus();
    name_entry.select_region(0, -1);
}

fn attach_row(grid: &gtk4::Grid, row: i32, label: &str, widget: &impl IsA<gtk4::Widget>) {
    let lbl = gtk4::Label::new(Some(label));
    lbl.set_xalign(0.0);
    lbl.set_width_chars(13);
    grid.attach(&lbl, 0, row, 1, 1);
    grid.attach(widget, 1, row, 1, 1);
}
