use std::cell::RefCell;
use std::rc::Rc;

use gtk4::prelude::*;

use crate::build::config::{
    BuildConfig, BuildPreset, CStandard, CompilerChoice, CppStandard, SourceLanguage,
};
use crate::build::toolchain::ToolchainInventory;
use crate::terminal::detect_external_terminal;

/// Callbacks for persisting build configuration changes and launching guided dependency install.
pub struct BuildDialogCallbacks {
    pub on_save: Rc<dyn Fn(BuildConfig)>,
    pub on_install_command: Rc<dyn Fn(String)>,
    pub on_rescan: Rc<dyn Fn() -> ToolchainInventory>,
}

/// Opens the modern Build, Compiler & Toolchain Settings modal dialog.
/// Pass `locked_language = Some(lang)` in Project mode to show only that language's standard,
/// or `None` in Playground mode where the user can switch between C and C++.
pub fn show_build_settings_dialog(
    parent: &gtk4::ApplicationWindow,
    current_config: BuildConfig,
    inventory: ToolchainInventory,
    locked_language: Option<SourceLanguage>,
    callbacks: BuildDialogCallbacks,
) {
    let dialog = gtk4::Window::builder()
        .title("Build & Toolchain Settings")
        .transient_for(parent)
        .modal(true)
        .default_width(600)
        .default_height(520)
        .resizable(true)
        .build();
    dialog.add_css_class("codein-window");
    dialog.add_css_class("codein-dialog");

    let root = gtk4::Box::new(gtk4::Orientation::Vertical, 12);
    root.set_margin_start(18);
    root.set_margin_end(18);
    root.set_margin_top(16);
    root.set_margin_bottom(16);

    let header = gtk4::Label::new(Some("Build, Compiler & Toolchain"));
    header.add_css_class("codein-dialog-title");
    header.set_xalign(0.0);
    root.append(&header);

    let notebook = gtk4::Notebook::new();
    notebook.add_css_class("codein-bottom-panel");
    notebook.set_vexpand(true);

    // --- Tab 1: Build & Run Configuration ---
    let build_grid = gtk4::Grid::new();
    build_grid.set_row_spacing(10);
    build_grid.set_column_spacing(14);
    build_grid.set_margin_start(12);
    build_grid.set_margin_end(12);
    build_grid.set_margin_top(14);
    build_grid.set_margin_bottom(12);

    let compiler_names: Vec<&str> = CompilerChoice::ALL
        .iter()
        .map(|c| c.display_name())
        .collect();
    let compiler_dd = gtk4::DropDown::from_strings(&compiler_names);
    compiler_dd.set_selected(current_config.compiler.index());
    compiler_dd.set_hexpand(true);

    let c_std_names: Vec<&str> = CStandard::ALL.iter().map(|s| s.label()).collect();
    let c_std_dd = gtk4::DropDown::from_strings(&c_std_names);
    c_std_dd.set_selected(current_config.c_standard.index());
    c_std_dd.set_hexpand(true);

    let cpp_std_names: Vec<&str> = CppStandard::ALL.iter().map(|s| s.label()).collect();
    let cpp_std_dd = gtk4::DropDown::from_strings(&cpp_std_names);
    cpp_std_dd.set_selected(current_config.cpp_standard.index());
    cpp_std_dd.set_hexpand(true);

    let preset_names: Vec<&str> = BuildPreset::ALL.iter().map(|p| p.display_name()).collect();
    let preset_dd = gtk4::DropDown::from_strings(&preset_names);
    preset_dd.set_selected(current_config.preset.index());
    preset_dd.set_hexpand(true);

    let extra_flags_entry = gtk4::Entry::builder()
        .text(&current_config.extra_flags)
        .placeholder_text("e.g. -lm -pthread -fsanitize=address")
        .hexpand(true)
        .build();

    let run_args_entry = gtk4::Entry::builder()
        .text(&current_config.run_args)
        .placeholder_text("e.g. --verbose input.txt")
        .hexpand(true)
        .build();

    let ext_term_check = gtk4::CheckButton::with_label(
        "Run programs in an external terminal window (off uses the embedded Terminal)",
    );
    ext_term_check.set_active(current_config.use_external_terminal);

    let detected_placeholder = match detect_external_terminal() {
        Some(term) => format!("Auto-detect ({term}) — or custom e.g. kitty -e"),
        None => "Custom command e.g. alacritty -e or gnome-terminal --".to_string(),
    };
    let ext_term_entry = gtk4::Entry::builder()
        .text(&current_config.external_terminal_cmd)
        .placeholder_text(&detected_placeholder)
        .hexpand(true)
        .build();
    ext_term_entry.set_sensitive(current_config.use_external_terminal);
    {
        let entry = ext_term_entry.clone();
        ext_term_check.connect_toggled(move |btn| {
            entry.set_sensitive(btn.is_active());
        });
    }

    let hints_check = gtk4::CheckButton::with_label(
        "Show beginner-friendly English error hints in Errors & Warnings panels",
    );
    hints_check.set_active(current_config.show_beginner_hints);

    let mut row_idx = 0;
    attach_row(&build_grid, row_idx, "Compiler", &compiler_dd);
    row_idx += 1;
    if locked_language != Some(SourceLanguage::Cpp) {
        attach_row(&build_grid, row_idx, "C Standard", &c_std_dd);
        row_idx += 1;
    }
    if locked_language != Some(SourceLanguage::C) {
        attach_row(&build_grid, row_idx, "C++ Standard", &cpp_std_dd);
        row_idx += 1;
    }
    attach_row(&build_grid, row_idx, "Flags Preset", &preset_dd);
    row_idx += 1;
    attach_row(&build_grid, row_idx, "Extra Flags", &extra_flags_entry);
    row_idx += 1;
    attach_row(&build_grid, row_idx, "Run Arguments", &run_args_entry);
    row_idx += 1;
    build_grid.attach(&ext_term_check, 0, row_idx, 2, 1);
    row_idx += 1;
    attach_row(&build_grid, row_idx, "External Terminal", &ext_term_entry);
    row_idx += 1;
    build_grid.attach(&hints_check, 0, row_idx, 2, 1);

    let build_scroller = gtk4::ScrolledWindow::builder()
        .vexpand(true)
        .child(&build_grid)
        .build();
    notebook.append_page(&build_scroller, Some(&gtk4::Label::new(Some("Build & Run"))));

    // --- Tab 2: Detected Tools & Guided Dependency Installer ---
    let tools_page = gtk4::Box::new(gtk4::Orientation::Vertical, 10);
    tools_page.set_margin_start(12);
    tools_page.set_margin_end(12);
    tools_page.set_margin_top(12);
    tools_page.set_margin_bottom(12);

    let tools_list = gtk4::ListBox::new();
    tools_list.add_css_class("codein-file-list");
    tools_list.set_selection_mode(gtk4::SelectionMode::None);

    let tools_scroll = gtk4::ScrolledWindow::builder()
        .vexpand(true)
        .child(&tools_list)
        .build();

    let install_box = gtk4::Box::new(gtk4::Orientation::Vertical, 6);
    install_box.add_css_class("codein-empty-card");

    let install_title = gtk4::Label::new(Some(""));
    install_title.add_css_class("codein-empty-title");
    install_title.set_xalign(0.0);

    let install_cmd_label = gtk4::Label::new(Some(""));
    install_cmd_label.add_css_class("codein-muted");
    install_cmd_label.set_xalign(0.0);
    install_cmd_label.set_wrap(true);
    install_cmd_label.set_selectable(true);

    let install_actions = gtk4::Box::new(gtk4::Orientation::Horizontal, 8);
    let rescan_btn = gtk4::Button::with_label("Re-scan Tools");
    let install_btn = gtk4::Button::with_label("Install Missing Tools in Terminal");
    install_btn.add_css_class("codein-primary-btn");

    install_actions.append(&rescan_btn);
    install_actions.append(&install_btn);

    install_box.append(&install_title);
    install_box.append(&install_cmd_label);
    install_box.append(&install_actions);

    tools_page.append(&tools_scroll);
    tools_page.append(&install_box);

    notebook.append_page(
        &tools_page,
        Some(&gtk4::Label::new(Some("Toolchain & Dependencies"))),
    );

    let current_install_cmd: Rc<RefCell<Option<String>>> = Rc::new(RefCell::new(None));

    let populate_tools = {
        let tools_list = tools_list.clone();
        let install_title = install_title.clone();
        let install_cmd_label = install_cmd_label.clone();
        let install_btn = install_btn.clone();
        let current_install_cmd = current_install_cmd.clone();

        Rc::new(move |inv: &ToolchainInventory| {
            while let Some(child) = tools_list.first_child() {
                tools_list.remove(&child);
            }

            for (label, available, detail) in inv.summary_lines() {
                let row = gtk4::Box::new(gtk4::Orientation::Horizontal, 10);
                let icon_name = if available {
                    "object-select-symbolic"
                } else {
                    "dialog-warning-symbolic"
                };
                let icon = gtk4::Image::from_icon_name(icon_name);
                icon.set_pixel_size(14);
                icon.add_css_class(if available { "diag-ok" } else { "diag-warning" });

                let text_col = gtk4::Box::new(gtk4::Orientation::Vertical, 2);
                text_col.set_hexpand(true);
                let name_lbl = gtk4::Label::new(Some(&label));
                name_lbl.set_xalign(0.0);
                let detail_lbl = gtk4::Label::new(Some(&detail));
                detail_lbl.add_css_class("codein-muted");
                detail_lbl.set_xalign(0.0);
                detail_lbl.set_wrap(true);
                text_col.append(&name_lbl);
                text_col.append(&detail_lbl);

                row.append(&icon);
                row.append(&text_col);
                tools_list.append(&row);
            }

            let missing = inv.missing_tools();
            if missing.is_empty() {
                install_title.set_text("All C/C++ tools are installed");
                install_cmd_label
                    .set_text("GCC, Clang, GDB, clang-format, and clangd are all available.");
                install_btn.set_visible(false);
                *current_install_cmd.borrow_mut() = None;
            } else if let Some(cmd) = inv.recommended_install_command() {
                let pm_name = inv
                    .package_manager
                    .map(|p| p.display_name())
                    .unwrap_or("Linux");
                install_title.set_text(&format!(
                    "{} optional/required tool(s) missing — detected {pm_name}",
                    missing.len()
                ));
                install_cmd_label.set_text(&format!("Command: {cmd}"));
                install_btn.set_visible(true);
                *current_install_cmd.borrow_mut() = Some(cmd);
            } else {
                install_title.set_text(&format!("Missing tools: {}", missing.join(", ")));
                install_cmd_label.set_text(
                    "Install the missing packages using your distribution's package manager.",
                );
                install_btn.set_visible(false);
                *current_install_cmd.borrow_mut() = None;
            }
        })
    };

    populate_tools(&inventory);

    {
        let on_rescan = callbacks.on_rescan.clone();
        let populate = populate_tools.clone();
        rescan_btn.connect_clicked(move |_| {
            let refreshed = on_rescan();
            populate(&refreshed);
        });
    }

    {
        let current_install_cmd = current_install_cmd.clone();
        let on_install = callbacks.on_install_command.clone();
        let dialog_clone = dialog.clone();
        install_btn.connect_clicked(move |_| {
            if let Some(cmd) = current_install_cmd.borrow().clone() {
                on_install(cmd);
                dialog_clone.close();
            }
        });
    }

    root.append(&notebook);

    // --- Dialog Footer (Cancel / Save) ---
    let footer = gtk4::Box::new(gtk4::Orientation::Horizontal, 8);
    footer.set_halign(gtk4::Align::End);

    let cancel_btn = gtk4::Button::with_label("Cancel");
    let save_btn = gtk4::Button::with_label("Save Settings");
    save_btn.add_css_class("codein-primary-btn");

    footer.append(&cancel_btn);
    footer.append(&save_btn);
    root.append(&footer);

    {
        let dialog_clone = dialog.clone();
        cancel_btn.connect_clicked(move |_| dialog_clone.close());
    }

    {
        let dialog_clone = dialog.clone();
        let on_save = callbacks.on_save.clone();
        save_btn.connect_clicked(move |_| {
            let updated = BuildConfig {
                compiler: CompilerChoice::from_index(compiler_dd.selected()),
                c_standard: CStandard::from_index(c_std_dd.selected()),
                cpp_standard: CppStandard::from_index(cpp_std_dd.selected()),
                preset: BuildPreset::from_index(preset_dd.selected()),
                extra_flags: extra_flags_entry.text().to_string(),
                run_args: run_args_entry.text().to_string(),
                show_beginner_hints: hints_check.is_active(),
                use_external_terminal: ext_term_check.is_active(),
                external_terminal_cmd: ext_term_entry.text().trim().to_string(),
            };
            on_save(updated);
            dialog_clone.close();
        });
    }

    dialog.set_child(Some(&root));
    dialog.present();
}

fn attach_row(grid: &gtk4::Grid, row: i32, label: &str, widget: &impl IsA<gtk4::Widget>) {
    let lbl = gtk4::Label::new(Some(label));
    lbl.set_xalign(0.0);
    lbl.set_width_chars(14);
    grid.attach(&lbl, 0, row, 1, 1);
    grid.attach(widget, 1, row, 1, 1);
}
