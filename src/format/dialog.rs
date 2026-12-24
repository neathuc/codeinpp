use std::cell::RefCell;
use std::rc::Rc;

use gtk4::prelude::*;

use crate::build::toolchain::{PackageManager, find_in_path};
use crate::format::config::{
    BaseStyle, FormatConfig, PointerAlignment, ReferenceAlignment, ShortIfStyle,
};

/// Callbacks invoked by the Formatting Settings dialog.
pub struct FormatDialogCallbacks {
    pub on_save: Rc<dyn Fn(FormatConfig)>,
    pub on_install_command: Rc<dyn Fn(String)>,
}

/// Opens the graphical & YAML Formatting Settings modal dialog for `clang-format`.
pub fn show_format_settings_dialog(
    parent: &gtk4::ApplicationWindow,
    initial_config: FormatConfig,
    callbacks: FormatDialogCallbacks,
) {
    let dialog = gtk4::Window::builder()
        .title("Formatting Settings (clang-format)")
        .transient_for(parent)
        .modal(true)
        .default_width(640)
        .default_height(600)
        .resizable(true)
        .build();
    dialog.add_css_class("codein-window");
    dialog.add_css_class("codein-dialog");

    let root = gtk4::Box::new(gtk4::Orientation::Vertical, 12);
    root.set_margin_start(18);
    root.set_margin_end(18);
    root.set_margin_top(16);
    root.set_margin_bottom(16);

    let title = gtk4::Label::new(Some("Code Formatting (clang-format)"));
    title.add_css_class("codein-dialog-title");
    title.set_xalign(0.0);
    root.append(&title);

    // Non-blocking notice banner if `clang-format` is not installed yet.
    if find_in_path("clang-format").is_none() {
        let banner = gtk4::Box::new(gtk4::Orientation::Horizontal, 10);
        banner.add_css_class("codein-empty-card");

        let icon = gtk4::Image::from_icon_name("dialog-warning-symbolic");
        icon.set_pixel_size(18);
        icon.add_css_class("diag-warning");

        let install_cmd = PackageManager::detect()
            .and_then(|pm| pm.install_command_for_tools(&["clang-format"]));
        let msg_text = match &install_cmd {
            Some(cmd) => format!(
                "clang-format is not installed yet. You can still configure your style now or install it with:\n{cmd}"
            ),
            None => "clang-format was not found in PATH. Install clang-format using your Linux package manager to enable formatting.".to_string(),
        };
        let banner_lbl = gtk4::Label::new(Some(&msg_text));
        banner_lbl.set_xalign(0.0);
        banner_lbl.set_wrap(true);
        banner_lbl.set_hexpand(true);

        banner.append(&icon);
        banner.append(&banner_lbl);

        if let Some(cmd) = install_cmd {
            let install_btn = gtk4::Button::with_label("Install in Terminal");
            install_btn.add_css_class("codein-primary-btn");
            install_btn.set_valign(gtk4::Align::Center);
            let on_install = callbacks.on_install_command.clone();
            let dlg_clone = dialog.clone();
            install_btn.connect_clicked(move |_| {
                on_install(cmd.clone());
                dlg_clone.close();
            });
            banner.append(&install_btn);
        }

        root.append(&banner);
    }

    let notebook = gtk4::Notebook::new();
    notebook.add_css_class("codein-bottom-panel");
    notebook.set_vexpand(true);

    // --- Tab 1: Graphical Rules ---
    let rules_grid = gtk4::Grid::new();
    rules_grid.set_row_spacing(10);
    rules_grid.set_column_spacing(14);
    rules_grid.set_margin_start(12);
    rules_grid.set_margin_end(12);
    rules_grid.set_margin_top(14);
    rules_grid.set_margin_bottom(12);

    let base_names: Vec<&str> = BaseStyle::ALL.iter().map(|s| s.yaml_value()).collect();
    let base_dd = gtk4::DropDown::from_strings(&base_names);
    base_dd.set_selected(initial_config.based_on_style.index());
    base_dd.set_hexpand(true);

    let indent_spin = gtk4::SpinButton::with_range(2.0, 16.0, 1.0);
    indent_spin.set_value(initial_config.indent_width.unwrap_or(4) as f64);

    let max_empty_spin = gtk4::SpinButton::with_range(0.0, 10.0, 1.0);
    max_empty_spin.set_value(initial_config.max_empty_lines_to_keep as f64);

    let ptr_names: Vec<&str> = PointerAlignment::ALL
        .iter()
        .map(|s| s.yaml_value())
        .collect();
    let ptr_dd = gtk4::DropDown::from_strings(&ptr_names);
    ptr_dd.set_selected(initial_config.pointer_alignment.index());
    ptr_dd.set_hexpand(true);

    let ref_names: Vec<&str> = ReferenceAlignment::ALL
        .iter()
        .map(|s| s.yaml_value())
        .collect();
    let ref_dd = gtk4::DropDown::from_strings(&ref_names);
    ref_dd.set_selected(initial_config.reference_alignment.index());
    ref_dd.set_hexpand(true);

    let short_if_names: Vec<&str> = ShortIfStyle::ALL.iter().map(|s| s.yaml_value()).collect();
    let short_if_dd = gtk4::DropDown::from_strings(&short_if_names);
    short_if_dd.set_selected(
        initial_config
            .allow_short_if_statements_on_a_single_line
            .index(),
    );
    short_if_dd.set_hexpand(true);

    let indent_case_labels_chk = gtk4::CheckButton::with_label("IndentCaseLabels");
    indent_case_labels_chk.set_active(initial_config.indent_case_labels);

    let indent_case_blocks_chk = gtk4::CheckButton::with_label("IndentCaseBlocks");
    indent_case_blocks_chk.set_active(initial_config.indent_case_blocks);

    let format_on_save_chk =
        gtk4::CheckButton::with_label("Format on Save (Ctrl+S formats C/C++ files automatically)");
    format_on_save_chk.set_active(initial_config.format_on_save);

    let prefer_local_chk = gtk4::CheckButton::with_label(
        "Prefer local .clang-format in project directory over IDE global style",
    );
    prefer_local_chk.set_active(initial_config.prefer_project_clang_format);

    attach_row(&rules_grid, 0, "BasedOnStyle", &base_dd);
    attach_row(&rules_grid, 1, "IndentWidth", &indent_spin);
    attach_row(&rules_grid, 2, "MaxEmptyLinesToKeep", &max_empty_spin);
    attach_row(&rules_grid, 3, "PointerAlignment", &ptr_dd);
    attach_row(&rules_grid, 4, "ReferenceAlignment", &ref_dd);
    attach_row(&rules_grid, 5, "Short If Statements", &short_if_dd);
    rules_grid.attach(&indent_case_labels_chk, 0, 6, 2, 1);
    rules_grid.attach(&indent_case_blocks_chk, 0, 7, 2, 1);
    rules_grid.attach(
        &gtk4::Separator::new(gtk4::Orientation::Horizontal),
        0,
        8,
        2,
        1,
    );
    rules_grid.attach(&format_on_save_chk, 0, 9, 2, 1);
    rules_grid.attach(&prefer_local_chk, 0, 10, 2, 1);

    let rules_scroller = gtk4::ScrolledWindow::builder()
        .vexpand(true)
        .child(&rules_grid)
        .build();
    notebook.append_page(&rules_scroller, Some(&gtk4::Label::new(Some("Style Rules"))));

    // --- Tab 2: Live YAML Preview & Advanced Editor ---
    let yaml_page = gtk4::Box::new(gtk4::Orientation::Vertical, 8);
    yaml_page.set_margin_start(12);
    yaml_page.set_margin_end(12);
    yaml_page.set_margin_top(12);
    yaml_page.set_margin_bottom(12);

    let custom_yaml_chk = gtk4::CheckButton::with_label(
        "Enable Advanced Custom YAML Override (edits below replace graphical rules)",
    );
    custom_yaml_chk.set_active(initial_config.use_custom_yaml);

    let yaml_buffer = gtk4::TextBuffer::new(None);
    yaml_buffer.set_text(&initial_config.effective_yaml());

    let yaml_view = gtk4::TextView::with_buffer(&yaml_buffer);
    yaml_view.add_css_class("codein-output-view");
    yaml_view.set_monospace(true);
    yaml_view.set_editable(initial_config.use_custom_yaml);
    yaml_view.set_left_margin(10);
    yaml_view.set_right_margin(10);
    yaml_view.set_top_margin(8);
    yaml_view.set_bottom_margin(8);
    yaml_view.set_hexpand(true);
    yaml_view.set_vexpand(true);

    let yaml_scroll = gtk4::ScrolledWindow::builder()
        .vexpand(true)
        .child(&yaml_view)
        .build();

    let yaml_note = gtk4::Label::new(Some(
        "Shortcuts: Ctrl+K, Ctrl+D (Visual Studio style) or Ctrl+Shift+I.",
    ));
    yaml_note.add_css_class("codein-muted");
    yaml_note.set_xalign(0.0);

    yaml_page.append(&custom_yaml_chk);
    yaml_page.append(&yaml_scroll);
    yaml_page.append(&yaml_note);

    notebook.append_page(
        &yaml_page,
        Some(&gtk4::Label::new(Some("YAML Preview / Advanced"))),
    );

    // Helper closure to build a `FormatConfig` from all widgets.
    let read_config_from_widgets: Rc<dyn Fn() -> FormatConfig> = {
        let base_dd = base_dd.clone();
        let indent_spin = indent_spin.clone();
        let max_empty_spin = max_empty_spin.clone();
        let ptr_dd = ptr_dd.clone();
        let ref_dd = ref_dd.clone();
        let short_if_dd = short_if_dd.clone();
        let indent_case_labels_chk = indent_case_labels_chk.clone();
        let indent_case_blocks_chk = indent_case_blocks_chk.clone();
        let format_on_save_chk = format_on_save_chk.clone();
        let prefer_local_chk = prefer_local_chk.clone();
        let custom_yaml_chk = custom_yaml_chk.clone();
        let yaml_buffer = yaml_buffer.clone();

        Rc::new(move || {
            let base = BaseStyle::from_index(base_dd.selected());
            let indent_val = indent_spin.value_as_int().clamp(2, 16) as u32;
            // Omit IndentWidth when it matches Microsoft's built-in default (4) so the default YAML stays exact.
            let indent_width = if base == BaseStyle::Microsoft && indent_val == 4 {
                None
            } else {
                Some(indent_val)
            };

            let start = yaml_buffer.start_iter();
            let end = yaml_buffer.end_iter();
            let yaml_text = yaml_buffer.text(&start, &end, false).to_string();

            FormatConfig {
                based_on_style: base,
                indent_width,
                max_empty_lines_to_keep: max_empty_spin.value_as_int().clamp(0, 10) as u32,
                pointer_alignment: PointerAlignment::from_index(ptr_dd.selected()),
                reference_alignment: ReferenceAlignment::from_index(ref_dd.selected()),
                allow_short_if_statements_on_a_single_line: ShortIfStyle::from_index(
                    short_if_dd.selected(),
                ),
                indent_case_labels: indent_case_labels_chk.is_active(),
                indent_case_blocks: indent_case_blocks_chk.is_active(),
                use_custom_yaml: custom_yaml_chk.is_active(),
                custom_yaml: if custom_yaml_chk.is_active() {
                    yaml_text
                } else {
                    String::new()
                },
                format_on_save: format_on_save_chk.is_active(),
                prefer_project_clang_format: prefer_local_chk.is_active(),
            }
        })
    };

    // Keep the YAML preview synchronized with graphical controls when custom override is off.
    let syncing_widgets = Rc::new(RefCell::new(false));
    let sync_preview: Rc<dyn Fn()> = {
        let read_cfg = read_config_from_widgets.clone();
        let custom_chk = custom_yaml_chk.clone();
        let yaml_buf = yaml_buffer.clone();
        let syncing = syncing_widgets.clone();
        Rc::new(move || {
            if *syncing.borrow() || custom_chk.is_active() {
                return;
            }
            let cfg = read_cfg();
            yaml_buf.set_text(&cfg.generate_yaml_from_fields());
        })
    };

    {
        let f = sync_preview.clone();
        base_dd.connect_selected_notify(move |_| f());
    }
    {
        let f = sync_preview.clone();
        indent_spin.connect_value_changed(move |_| f());
    }
    {
        let f = sync_preview.clone();
        max_empty_spin.connect_value_changed(move |_| f());
    }
    {
        let f = sync_preview.clone();
        ptr_dd.connect_selected_notify(move |_| f());
    }
    {
        let f = sync_preview.clone();
        ref_dd.connect_selected_notify(move |_| f());
    }
    {
        let f = sync_preview.clone();
        short_if_dd.connect_selected_notify(move |_| f());
    }
    {
        let f = sync_preview.clone();
        indent_case_labels_chk.connect_toggled(move |_| f());
    }
    {
        let f = sync_preview.clone();
        indent_case_blocks_chk.connect_toggled(move |_| f());
    }

    {
        let yaml_view_clone = yaml_view.clone();
        let sync_fn = sync_preview.clone();
        custom_yaml_chk.connect_toggled(move |chk| {
            yaml_view_clone.set_editable(chk.is_active());
            if !chk.is_active() {
                sync_fn();
            }
        });
    }

    root.append(&notebook);

    // --- Dialog Footer: Reset to Codein++ Default | Cancel | Save ---
    let footer = gtk4::Box::new(gtk4::Orientation::Horizontal, 8);

    let reset_btn = gtk4::Button::with_label("Reset to Codein++ Default");
    let footer_spacer = gtk4::Box::new(gtk4::Orientation::Horizontal, 0);
    footer_spacer.set_hexpand(true);
    let cancel_btn = gtk4::Button::with_label("Cancel");
    let save_btn = gtk4::Button::with_label("Save Formatting Settings");
    save_btn.add_css_class("codein-primary-btn");

    footer.append(&reset_btn);
    footer.append(&footer_spacer);
    footer.append(&cancel_btn);
    footer.append(&save_btn);
    root.append(&footer);

    {
        let base_dd = base_dd.clone();
        let indent_spin = indent_spin.clone();
        let max_empty_spin = max_empty_spin.clone();
        let ptr_dd = ptr_dd.clone();
        let ref_dd = ref_dd.clone();
        let short_if_dd = short_if_dd.clone();
        let indent_case_labels_chk = indent_case_labels_chk.clone();
        let indent_case_blocks_chk = indent_case_blocks_chk.clone();
        let format_on_save_chk = format_on_save_chk.clone();
        let prefer_local_chk = prefer_local_chk.clone();
        let custom_yaml_chk = custom_yaml_chk.clone();
        let yaml_view = yaml_view.clone();
        let yaml_buffer = yaml_buffer.clone();
        let syncing = syncing_widgets.clone();

        reset_btn.connect_clicked(move |_| {
            let def = FormatConfig::codeinpp_default();
            *syncing.borrow_mut() = true;
            base_dd.set_selected(def.based_on_style.index());
            indent_spin.set_value(def.indent_width.unwrap_or(4) as f64);
            max_empty_spin.set_value(def.max_empty_lines_to_keep as f64);
            ptr_dd.set_selected(def.pointer_alignment.index());
            ref_dd.set_selected(def.reference_alignment.index());
            short_if_dd.set_selected(def.allow_short_if_statements_on_a_single_line.index());
            indent_case_labels_chk.set_active(def.indent_case_labels);
            indent_case_blocks_chk.set_active(def.indent_case_blocks);
            format_on_save_chk.set_active(def.format_on_save);
            prefer_local_chk.set_active(def.prefer_project_clang_format);
            custom_yaml_chk.set_active(false);
            yaml_view.set_editable(false);
            yaml_buffer.set_text(&def.effective_yaml());
            *syncing.borrow_mut() = false;
        });
    }

    {
        let dlg = dialog.clone();
        cancel_btn.connect_clicked(move |_| dlg.close());
    }

    {
        let dlg = dialog.clone();
        let read_cfg = read_config_from_widgets.clone();
        let on_save = callbacks.on_save.clone();
        save_btn.connect_clicked(move |_| {
            on_save(read_cfg());
            dlg.close();
        });
    }

    dialog.set_child(Some(&root));
    dialog.present();
}

fn attach_row(grid: &gtk4::Grid, row: i32, label: &str, widget: &impl IsA<gtk4::Widget>) {
    let lbl = gtk4::Label::new(Some(label));
    lbl.set_xalign(0.0);
    lbl.set_width_chars(22);
    grid.attach(&lbl, 0, row, 1, 1);
    grid.attach(widget, 1, row, 1, 1);
}
