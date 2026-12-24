use std::rc::Rc;

use gtk4::prelude::*;

use crate::build::toolchain::{PackageManager, find_in_path};
use crate::lsp::config::{CompletionStyle, HeaderInsertion, LspConfig};

pub struct LspDialogCallbacks {
    pub on_save: Rc<dyn Fn(LspConfig)>,
    pub on_restart: Rc<dyn Fn()>,
    pub on_install_command: Rc<dyn Fn(String)>,
}

/// Opens the LSP & `clangd` Settings dialog allowing users to toggle autocomplete,
/// automatic hover, Ctrl+Click link highlights, live diagnostics, and `clangd` flags.
pub fn show_lsp_settings_dialog(
    parent: &gtk4::ApplicationWindow,
    current: LspConfig,
    callbacks: LspDialogCallbacks,
) {
    let dialog = gtk4::Window::builder()
        .title("LSP & clangd Settings")
        .transient_for(parent)
        .modal(true)
        .resizable(true)
        .default_width(580)
        .default_height(610)
        .build();
    dialog.add_css_class("codein-window");
    dialog.add_css_class("codein-dialog");

    let outer = gtk4::Box::new(gtk4::Orientation::Vertical, 12);
    outer.set_margin_start(20);
    outer.set_margin_end(20);
    outer.set_margin_top(18);
    outer.set_margin_bottom(18);

    let title = gtk4::Label::new(Some("LSP & clangd Settings"));
    title.add_css_class("codein-dialog-title");
    title.set_xalign(0.0);
    outer.append(&title);

    // Detection banner for `clangd`.
    let banner = gtk4::Box::new(gtk4::Orientation::Horizontal, 10);
    banner.add_css_class("codein-empty-card");
    let detected = find_in_path(current.binary_name());
    let status_lbl = gtk4::Label::new(Some(&match &detected {
        Some(path) => format!("clangd detected: {}", path.display()),
        None => format!(
            "'{}' was not found on PATH — install clangd to enable live C/C++ intelligence.",
            current.binary_name()
        ),
    }));
    status_lbl.set_xalign(0.0);
    status_lbl.set_hexpand(true);
    status_lbl.set_wrap(true);
    status_lbl.add_css_class(if detected.is_some() {
        "diag-ok"
    } else {
        "diag-warning"
    });
    banner.append(&status_lbl);

    if detected.is_some() {
        let restart_btn = gtk4::Button::with_label("Restart clangd");
        restart_btn.add_css_class("codein-subtle-btn");
        let on_restart = callbacks.on_restart.clone();
        restart_btn.connect_clicked(move |_| on_restart());
        banner.append(&restart_btn);
    } else if let Some(cmd) =
        PackageManager::detect().and_then(|pm| pm.install_command_for_tools(&["clangd"]))
    {
        let install_btn = gtk4::Button::with_label("Install in Terminal");
        install_btn.add_css_class("codein-primary-btn");
        let on_install = callbacks.on_install_command.clone();
        let dlg = dialog.clone();
        install_btn.connect_clicked(move |_| {
            on_install(cmd.clone());
            dlg.close();
        });
        banner.append(&install_btn);
    }
    outer.append(&banner);

    // Scrollable settings body so everything remains accessible at high UI zoom levels.
    let body = gtk4::Box::new(gtk4::Orientation::Vertical, 12);
    body.set_margin_end(6);

    // === Section 1: Editor Intelligence Toggles ===
    let features_hdr = gtk4::Label::new(Some("EDITOR INTELLIGENCE"));
    features_hdr.add_css_class("codein-sidebar-section");
    features_hdr.set_xalign(0.0);
    body.append(&features_hdr);

    let enabled_chk = gtk4::CheckButton::with_label("Enable clangd Language Server (LSP)");
    enabled_chk.set_active(current.enabled);

    let autocomplete_chk =
        gtk4::CheckButton::with_label("Auto-suggest completions while typing (and on ., ->, ::)");
    autocomplete_chk.set_active(current.auto_complete_on_type);

    let hover_chk =
        gtk4::CheckButton::with_label("Show hover type & documentation when holding Alt + Hover");
    hover_chk.set_active(current.hover_on_mouse);

    let ctrl_link_chk = gtk4::CheckButton::with_label(
        "Highlight symbols as clickable links on Ctrl+Hover (Ctrl+Click Go to Definition)",
    );
    ctrl_link_chk.set_active(current.ctrl_click_link);

    let live_diag_chk =
        gtk4::CheckButton::with_label("Show live inline errors & warnings while typing");
    live_diag_chk.set_active(current.live_diagnostics);

    let diag_delay_spin = gtk4::SpinButton::with_range(100.0, 3000.0, 50.0);
    diag_delay_spin.set_value(current.diagnostics_delay_ms.clamp(100, 3000) as f64);

    let diag_delay_row = gtk4::Box::new(gtk4::Orientation::Horizontal, 10);
    let diag_delay_lbl = gtk4::Label::new(Some("Error Parsing Delay (ms)"));
    diag_delay_lbl.set_xalign(0.0);
    diag_delay_lbl.set_hexpand(true);
    diag_delay_row.append(&diag_delay_lbl);
    diag_delay_row.append(&diag_delay_spin);

    let hover_delay_spin = gtk4::SpinButton::with_range(0.0, 1500.0, 50.0);
    hover_delay_spin.set_value(current.hover_delay_ms.clamp(0, 1500) as f64);

    let delay_row = gtk4::Box::new(gtk4::Orientation::Horizontal, 10);
    let delay_lbl = gtk4::Label::new(Some("Alt+Hover Delay (ms)"));
    delay_lbl.set_xalign(0.0);
    delay_lbl.set_hexpand(true);
    delay_row.append(&delay_lbl);
    delay_row.append(&hover_delay_spin);

    body.append(&enabled_chk);
    body.append(&autocomplete_chk);
    body.append(&hover_chk);
    body.append(&ctrl_link_chk);
    body.append(&live_diag_chk);
    body.append(&diag_delay_row);
    body.append(&delay_row);

    let sep = gtk4::Separator::new(gtk4::Orientation::Horizontal);
    body.append(&sep);

    // === Section 2: clangd Server Configuration ===
    let server_hdr = gtk4::Label::new(Some("CLANGD SERVER CONFIGURATION"));
    server_hdr.add_css_class("codein-sidebar-section");
    server_hdr.set_xalign(0.0);
    body.append(&server_hdr);

    let grid = gtk4::Grid::new();
    grid.set_row_spacing(10);
    grid.set_column_spacing(12);

    let path_entry = gtk4::Entry::builder()
        .text(&current.clangd_path)
        .placeholder_text("clangd")
        .hexpand(true)
        .build();

    let header_labels: Vec<&str> = HeaderInsertion::ALL.iter().map(|h| h.label()).collect();
    let header_dd = gtk4::DropDown::from_strings(&header_labels);
    header_dd.set_selected(current.header_insertion.index());
    header_dd.set_hexpand(true);

    let style_labels: Vec<&str> = CompletionStyle::ALL.iter().map(|s| s.label()).collect();
    let style_dd = gtk4::DropDown::from_strings(&style_labels);
    style_dd.set_selected(current.completion_style.index());
    style_dd.set_hexpand(true);

    let extra_entry = gtk4::Entry::builder()
        .text(&current.extra_args)
        .placeholder_text("e.g. --limit-results=50 --query-driver=/usr/bin/g++")
        .hexpand(true)
        .build();

    let bg_index_chk =
        gtk4::CheckButton::with_label("Background project indexing (--background-index)");
    bg_index_chk.set_active(current.background_index);

    let tidy_chk = gtk4::CheckButton::with_label("Enable clang-tidy static checks (--clang-tidy)");
    tidy_chk.set_active(current.clang_tidy);

    attach_row(&grid, 0, "clangd Executable", &path_entry);
    attach_row(&grid, 1, "Header Insertion", &header_dd);
    attach_row(&grid, 2, "Completion Style", &style_dd);
    attach_row(&grid, 3, "Extra CLI Flags", &extra_entry);
    grid.attach(&bg_index_chk, 0, 4, 2, 1);
    grid.attach(&tidy_chk, 0, 5, 2, 1);
    body.append(&grid);

    let note = gtk4::Label::new(Some(
        "Tip: Project C/C++ standard, include folders and warning flags are passed automatically via clangd fallbackFlags (or overridden by a local compile_commands.json).",
    ));
    note.add_css_class("codein-muted");
    note.set_xalign(0.0);
    note.set_wrap(true);
    body.append(&note);

    let scroll = gtk4::ScrolledWindow::builder()
        .vexpand(true)
        .hscrollbar_policy(gtk4::PolicyType::Never)
        .child(&body)
        .build();
    outer.append(&scroll);

    // Disable child controls visually when LSP master toggle is unchecked.
    let sync_sensitivity: Rc<dyn Fn(bool)> = {
        let ac = autocomplete_chk.clone();
        let hv = hover_chk.clone();
        let cl = ctrl_link_chk.clone();
        let ld = live_diag_chk.clone();
        let dds = diag_delay_spin.clone();
        let sp = hover_delay_spin.clone();
        let pe = path_entry.clone();
        let hd = header_dd.clone();
        let sd = style_dd.clone();
        let ee = extra_entry.clone();
        let bg = bg_index_chk.clone();
        let td = tidy_chk.clone();
        Rc::new(move |on: bool| {
            ac.set_sensitive(on);
            hv.set_sensitive(on);
            cl.set_sensitive(on);
            ld.set_sensitive(on);
            dds.set_sensitive(on && ld.is_active());
            sp.set_sensitive(on && hv.is_active());
            pe.set_sensitive(on);
            hd.set_sensitive(on);
            sd.set_sensitive(on);
            ee.set_sensitive(on);
            bg.set_sensitive(on);
            td.set_sensitive(on);
        })
    };
    sync_sensitivity(current.enabled);
    {
        let f = sync_sensitivity.clone();
        enabled_chk.connect_toggled(move |btn| f(btn.is_active()));
    }
    {
        let en = enabled_chk.clone();
        let dds = diag_delay_spin.clone();
        live_diag_chk.connect_toggled(move |btn| {
            dds.set_sensitive(en.is_active() && btn.is_active());
        });
    }
    {
        let en = enabled_chk.clone();
        let sp = hover_delay_spin.clone();
        hover_chk.connect_toggled(move |btn| {
            sp.set_sensitive(en.is_active() && btn.is_active());
        });
    }

    // Footer buttons.
    let footer = gtk4::Box::new(gtk4::Orientation::Horizontal, 8);
    let reset_btn = gtk4::Button::with_label("Reset to Defaults");
    let spacer = gtk4::Box::new(gtk4::Orientation::Horizontal, 0);
    spacer.set_hexpand(true);
    let cancel_btn = gtk4::Button::with_label("Cancel");
    let save_btn = gtk4::Button::with_label("Save & Apply");
    save_btn.add_css_class("codein-primary-btn");

    footer.append(&reset_btn);
    footer.append(&spacer);
    footer.append(&cancel_btn);
    footer.append(&save_btn);
    outer.append(&footer);

    {
        let en = enabled_chk.clone();
        let ac = autocomplete_chk.clone();
        let hv = hover_chk.clone();
        let cl = ctrl_link_chk.clone();
        let ld = live_diag_chk.clone();
        let dds = diag_delay_spin.clone();
        let sp = hover_delay_spin.clone();
        let pe = path_entry.clone();
        let hd = header_dd.clone();
        let sd = style_dd.clone();
        let ee = extra_entry.clone();
        let bg = bg_index_chk.clone();
        let td = tidy_chk.clone();
        reset_btn.connect_clicked(move |_| {
            let d = LspConfig::default();
            en.set_active(d.enabled);
            ac.set_active(d.auto_complete_on_type);
            hv.set_active(d.hover_on_mouse);
            cl.set_active(d.ctrl_click_link);
            ld.set_active(d.live_diagnostics);
            dds.set_value(d.diagnostics_delay_ms as f64);
            sp.set_value(d.hover_delay_ms as f64);
            pe.set_text(&d.clangd_path);
            hd.set_selected(d.header_insertion.index());
            sd.set_selected(d.completion_style.index());
            ee.set_text(&d.extra_args);
            bg.set_active(d.background_index);
            td.set_active(d.clang_tidy);
        });
    }

    {
        let dlg = dialog.clone();
        cancel_btn.connect_clicked(move |_| dlg.close());
    }

    {
        let dlg = dialog.clone();
        let on_save = callbacks.on_save.clone();
        save_btn.connect_clicked(move |_| {
            let updated = LspConfig {
                enabled: enabled_chk.is_active(),
                auto_complete_on_type: autocomplete_chk.is_active(),
                hover_on_mouse: hover_chk.is_active(),
                ctrl_click_link: ctrl_link_chk.is_active(),
                live_diagnostics: live_diag_chk.is_active(),
                diagnostics_delay_ms: diag_delay_spin.value_as_int().clamp(100, 3000) as u32,
                hover_delay_ms: hover_delay_spin.value_as_int().clamp(0, 1500) as u32,
                clangd_path: {
                    let s = path_entry.text().trim().to_string();
                    if s.is_empty() {
                        "clangd".to_string()
                    } else {
                        s
                    }
                },
                background_index: bg_index_chk.is_active(),
                clang_tidy: tidy_chk.is_active(),
                header_insertion: HeaderInsertion::from_index(header_dd.selected()),
                completion_style: CompletionStyle::from_index(style_dd.selected()),
                extra_args: extra_entry.text().trim().to_string(),
            };
            on_save(updated);
            dlg.close();
        });
    }

    dialog.set_child(Some(&outer));
    dialog.present();
}

fn attach_row(grid: &gtk4::Grid, row: i32, label: &str, widget: &impl IsA<gtk4::Widget>) {
    let lbl = gtk4::Label::new(Some(label));
    lbl.set_xalign(0.0);
    lbl.set_width_chars(17);
    grid.attach(&lbl, 0, row, 1, 1);
    grid.attach(widget, 1, row, 1, 1);
}
