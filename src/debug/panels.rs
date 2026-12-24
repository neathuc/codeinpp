use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use gtk4::gdk;
use gtk4::pango;
use gtk4::prelude::*;

use crate::app::icons::BREAKPOINT_ICON_NAME;
use crate::debug::mi_parser::{StackFrame, VariableItem};

/// Callbacks connecting the VS Code-style Debug sidebar, floating toolbar and console to GDB/MI.
pub struct DebugUiCallbacks {
    pub on_continue: Rc<dyn Fn()>,
    pub on_step_over: Rc<dyn Fn()>,
    pub on_step_into: Rc<dyn Fn()>,
    pub on_step_out: Rc<dyn Fn()>,
    pub on_restart: Rc<dyn Fn()>,
    pub on_stop: Rc<dyn Fn()>,
    pub on_select_frame: Rc<dyn Fn(&StackFrame)>,
    pub on_watches_changed: Rc<dyn Fn(Vec<String>)>,
    pub on_console_command: Rc<dyn Fn(String)>,
    pub on_jump_breakpoint: Rc<dyn Fn(PathBuf, u32)>,
    pub on_remove_breakpoint: Rc<dyn Fn(PathBuf, u32)>,
}

/// Classifies a GDB variable value string into a vivid VS Code syntax CSS class.
pub fn value_css_class(raw: &str) -> &'static str {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return "codein-val-other";
    }
    if trimmed.starts_with('"') || trimmed.starts_with('\'') || trimmed.contains(" \"") {
        return "codein-val-string";
    }
    if matches!(trimmed, "true" | "false" | "NULL" | "nullptr") {
        return "codein-val-bool";
    }
    if trimmed.starts_with("0x")
        || trimmed.starts_with("0X")
        || trimmed
            .trim_start_matches('-')
            .chars()
            .next()
            .map(|c| c.is_ascii_digit())
            .unwrap_or(false)
    {
        return "codein-val-number";
    }
    "codein-val-other"
}

/// Extracts only the short filename (e.g. `main.c`) from a GDB frame so the Call Stack stays compact.
fn short_frame_filename(frame: &StackFrame) -> String {
    if let Some(full) = &frame.fullname
        && let Some(name) = full.file_name().and_then(|n| n.to_str())
    {
        return name.to_string();
    }
    if let Some(file) = &frame.file {
        return Path::new(file)
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or(file.as_str())
            .to_string();
    }
    "??".to_string()
}

/// Complete VS Code-style Debug UI:
/// - `sidebar_root`: full-height `RUN AND DEBUG` sidebar where each expanded section fills vertical space
/// - `floating_toolbar`: compact floating step controls over the top-right of the editor while debugging
/// - `console_root`: dedicated `Debug Console` page for the bottom panel
#[derive(Clone)]
pub struct DebugUi {
    pub sidebar_root: gtk4::Box,
    pub floating_toolbar: gtk4::Box,
    pub console_root: gtk4::Box,
    stack_status_label: gtk4::Label,
    continue_btn: gtk4::Button,
    step_over_btn: gtk4::Button,
    step_into_btn: gtk4::Button,
    step_out_btn: gtk4::Button,
    restart_btn: gtk4::Button,
    stop_btn: gtk4::Button,
    locals_list: gtk4::ListBox,
    watch_list: gtk4::ListBox,
    stack_list: gtk4::ListBox,
    breakpoints_list: gtk4::ListBox,
    console_buffer: gtk4::TextBuffer,
    console_view: gtk4::TextView,
    frames: Rc<RefCell<Vec<StackFrame>>>,
    watches: Rc<RefCell<Vec<String>>>,
    watch_values: Rc<RefCell<HashMap<String, Result<String, String>>>>,
    breakpoints: Rc<RefCell<Vec<(PathBuf, u32)>>>,
    on_watches_changed: Rc<dyn Fn(Vec<String>)>,
    on_jump_breakpoint: Rc<dyn Fn(PathBuf, u32)>,
    on_remove_breakpoint: Rc<dyn Fn(PathBuf, u32)>,
}

impl DebugUi {
    pub fn new(callbacks: DebugUiCallbacks) -> Self {
        // === 1. Compact Floating VS Code Debug Controls Bar (centered at top of editor) ===
        let floating_toolbar = gtk4::Box::new(gtk4::Orientation::Horizontal, 2);
        floating_toolbar.add_css_class("codein-debug-float");
        floating_toolbar.set_halign(gtk4::Align::Center);
        floating_toolbar.set_valign(gtk4::Align::Start);
        floating_toolbar.set_margin_top(3);
        floating_toolbar.set_visible(false);

        let continue_btn = make_float_btn(
            "media-playback-start-symbolic",
            "Continue (F5)",
            "dbg-continue",
        );
        let step_over_btn = make_float_btn("go-next-symbolic", "Step Over (F10)", "dbg-step");
        let step_into_btn = make_float_btn("go-down-symbolic", "Step Into (F11)", "dbg-step");
        let step_out_btn = make_float_btn("go-up-symbolic", "Step Out (Shift+F11)", "dbg-step");
        let restart_btn =
            make_float_btn("view-refresh-symbolic", "Restart Debugging", "dbg-restart");
        let stop_btn =
            make_float_btn("media-playback-stop-symbolic", "Stop (Shift+F5)", "dbg-stop");

        floating_toolbar.append(&continue_btn);
        floating_toolbar.append(&step_over_btn);
        floating_toolbar.append(&step_into_btn);
        floating_toolbar.append(&step_out_btn);
        floating_toolbar.append(&restart_btn);
        floating_toolbar.append(&stop_btn);

        // === 2. Full-Height VS Code `RUN AND DEBUG` Sidebar ===
        let sidebar_root = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
        sidebar_root.set_vexpand(true);

        let top_title = gtk4::Label::new(Some("RUN AND DEBUG"));
        top_title.add_css_class("codein-sidebar-header");
        top_title.set_xalign(0.0);
        top_title.set_ellipsize(pango::EllipsizeMode::End);
        top_title.set_width_chars(1);
        sidebar_root.append(&top_title);

        // --- Section A: VARIABLES -> Locals ---
        let locals_list = gtk4::ListBox::new();
        locals_list.add_css_class("codein-vscode-list");
        locals_list.set_selection_mode(gtk4::SelectionMode::None);

        let locals_open = Rc::new(Cell::new(true));
        let locals_chevron = gtk4::Image::from_icon_name("pan-down-symbolic");
        locals_chevron.set_pixel_size(14);
        let locals_lbl = gtk4::Label::new(Some("Locals"));
        locals_lbl.add_css_class("codein-vscode-sublabel");
        locals_lbl.set_xalign(0.0);

        let locals_hdr_box = gtk4::Box::new(gtk4::Orientation::Horizontal, 6);
        locals_hdr_box.append(&locals_chevron);
        locals_hdr_box.append(&locals_lbl);

        let locals_hdr_btn = gtk4::Button::new();
        locals_hdr_btn.add_css_class("codein-vscode-subheader");
        locals_hdr_btn.set_child(Some(&locals_hdr_box));
        {
            let open = locals_open.clone();
            let chev = locals_chevron.clone();
            let list = locals_list.clone();
            locals_hdr_btn.connect_clicked(move |_| {
                let next = !open.get();
                open.set(next);
                list.set_visible(next);
                chev.set_icon_name(Some(if next {
                    "pan-down-symbolic"
                } else {
                    "pan-end-symbolic"
                }));
            });
        }

        let vars_inner = gtk4::Box::new(gtk4::Orientation::Vertical, 2);
        vars_inner.set_margin_top(2);
        vars_inner.set_margin_bottom(4);
        vars_inner.append(&locals_hdr_btn);
        vars_inner.append(&locals_list);

        let vars_scroll = gtk4::ScrolledWindow::builder()
            .vexpand(true)
            .hscrollbar_policy(gtk4::PolicyType::Automatic)
            .child(&vars_inner)
            .build();

        let (vars_section, _) = make_full_height_section("VARIABLES", None, None, &vars_scroll, true);

        // --- Section B: WATCH (clean VS Code header with inline `+` action) ---
        let watch_content = gtk4::Box::new(gtk4::Orientation::Vertical, 2);
        watch_content.set_vexpand(true);

        let watch_input_row = gtk4::Box::new(gtk4::Orientation::Horizontal, 4);
        watch_input_row.set_margin_start(12);
        watch_input_row.set_margin_end(10);
        watch_input_row.set_margin_top(4);
        watch_input_row.set_margin_bottom(4);
        watch_input_row.set_visible(false);

        let watch_entry = gtk4::Entry::builder()
            .placeholder_text("Expression to watch...")
            .width_chars(1)
            .hexpand(true)
            .build();
        watch_entry.add_css_class("codein-debug-entry");

        let watch_confirm_btn = gtk4::Button::from_icon_name("object-select-symbolic");
        watch_confirm_btn.add_css_class("codein-icon-btn");
        watch_confirm_btn.add_css_class("codein-mini-btn");
        watch_confirm_btn.set_tooltip_text(Some("Add Expression"));

        watch_input_row.append(&watch_entry);
        watch_input_row.append(&watch_confirm_btn);

        let watch_list = gtk4::ListBox::new();
        watch_list.add_css_class("codein-vscode-list");
        watch_list.set_selection_mode(gtk4::SelectionMode::None);

        let watch_scroll = gtk4::ScrolledWindow::builder()
            .vexpand(true)
            .hscrollbar_policy(gtk4::PolicyType::Automatic)
            .child(&watch_list)
            .build();

        watch_content.append(&watch_input_row);
        watch_content.append(&watch_scroll);

        let watch_header_add_btn = gtk4::Button::from_icon_name("list-add-symbolic");
        watch_header_add_btn.add_css_class("codein-icon-btn");
        watch_header_add_btn.add_css_class("codein-mini-btn");
        watch_header_add_btn.set_tooltip_text(Some("Add Watch Expression"));

        let (watch_section, expand_watch_section) = make_full_height_section(
            "WATCH",
            None,
            Some(&watch_header_add_btn),
            &watch_content,
            true,
        );

        // Clicking `+` in the WATCH header opens the section (if closed) and focuses the inline entry.
        {
            let row = watch_input_row.clone();
            let entry = watch_entry.clone();
            let expand_fn = expand_watch_section.clone();
            watch_header_add_btn.connect_clicked(move |_| {
                expand_fn();
                row.set_visible(true);
                entry.grab_focus();
            });
        }

        // Pressing Escape inside the watch entry hides it cleanly.
        {
            let row = watch_input_row.clone();
            let key = gtk4::EventControllerKey::new();
            key.connect_key_pressed(move |_, keyval, _, _| {
                if keyval == gdk::Key::Escape {
                    row.set_visible(false);
                    return gtk4::glib::Propagation::Stop;
                }
                gtk4::glib::Propagation::Proceed
            });
            watch_entry.add_controller(key);
        }

        // --- Section C: CALL STACK ---
        let stack_status_label = gtk4::Label::new(Some("Idle"));
        stack_status_label.add_css_class("codein-stack-status");
        stack_status_label.set_ellipsize(pango::EllipsizeMode::End);
        stack_status_label.set_width_chars(1);
        stack_status_label.set_max_width_chars(22);

        let stack_list = gtk4::ListBox::new();
        stack_list.add_css_class("codein-vscode-list");
        stack_list.set_selection_mode(gtk4::SelectionMode::Single);
        stack_list.set_activate_on_single_click(true);

        let stack_scroll = gtk4::ScrolledWindow::builder()
            .vexpand(true)
            .hscrollbar_policy(gtk4::PolicyType::Automatic)
            .child(&stack_list)
            .build();

        let (stack_section, _) = make_full_height_section(
            "CALL STACK",
            Some(&stack_status_label),
            None,
            &stack_scroll,
            true,
        );

        // --- Section D: BREAKPOINTS ---
        let breakpoints_list = gtk4::ListBox::new();
        breakpoints_list.add_css_class("codein-vscode-list");
        breakpoints_list.set_selection_mode(gtk4::SelectionMode::None);
        breakpoints_list.set_activate_on_single_click(true);

        let bp_scroll = gtk4::ScrolledWindow::builder()
            .vexpand(true)
            .hscrollbar_policy(gtk4::PolicyType::Automatic)
            .child(&breakpoints_list)
            .build();

        let (bp_section, _) =
            make_full_height_section("BREAKPOINTS", None, None, &bp_scroll, true);

        // All 4 sections expand to distribute cleanly across 100% of sidebar height.
        sidebar_root.append(&vars_section);
        sidebar_root.append(&watch_section);
        sidebar_root.append(&stack_section);
        sidebar_root.append(&bp_section);

        // === 3. Bottom Tab: Dedicated `Debug Console` ===
        let console_root = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
        console_root.add_css_class("codein-bottom-surface");
        console_root.set_hexpand(true);
        console_root.set_vexpand(true);

        let console_buffer = gtk4::TextBuffer::new(None);
        let console_view = gtk4::TextView::with_buffer(&console_buffer);
        console_view.add_css_class("codein-output-view");
        console_view.set_editable(false);
        console_view.set_cursor_visible(false);
        console_view.set_wrap_mode(gtk4::WrapMode::WordChar);
        console_view.set_left_margin(12);
        console_view.set_right_margin(12);
        console_view.set_top_margin(8);
        console_view.set_bottom_margin(8);

        let console_scroll = gtk4::ScrolledWindow::builder()
            .vexpand(true)
            .child(&console_view)
            .build();

        let console_bar = gtk4::Box::new(gtk4::Orientation::Horizontal, 8);
        console_bar.add_css_class("codein-debug-console-bar");

        let gdb_prompt = gtk4::Label::new(Some(">"));
        gdb_prompt.add_css_class("codein-var-name");
        let console_entry = gtk4::Entry::builder()
            .placeholder_text("Evaluate expression or run GDB command (e.g. p teste, bt)...")
            .width_chars(1)
            .hexpand(true)
            .build();
        console_entry.add_css_class("codein-debug-entry");
        console_bar.append(&gdb_prompt);
        console_bar.append(&console_entry);

        console_root.append(&console_scroll);
        console_root.append(&console_bar);

        let ui = Self {
            sidebar_root,
            floating_toolbar,
            console_root,
            stack_status_label,
            continue_btn: continue_btn.clone(),
            step_over_btn: step_over_btn.clone(),
            step_into_btn: step_into_btn.clone(),
            step_out_btn: step_out_btn.clone(),
            restart_btn: restart_btn.clone(),
            stop_btn: stop_btn.clone(),
            locals_list,
            watch_list,
            stack_list: stack_list.clone(),
            breakpoints_list: breakpoints_list.clone(),
            console_buffer,
            console_view,
            frames: Rc::new(RefCell::new(Vec::new())),
            watches: Rc::new(RefCell::new(Vec::new())),
            watch_values: Rc::new(RefCell::new(HashMap::new())),
            breakpoints: Rc::new(RefCell::new(Vec::new())),
            on_watches_changed: callbacks.on_watches_changed.clone(),
            on_jump_breakpoint: callbacks.on_jump_breakpoint.clone(),
            on_remove_breakpoint: callbacks.on_remove_breakpoint.clone(),
        };

        ui.set_session_state(false, false);
        ui.clear_runtime_data();
        ui.set_breakpoints(&[]);

        // Wire floating control buttons.
        {
            let f = callbacks.on_continue.clone();
            continue_btn.connect_clicked(move |_| f());
        }
        {
            let f = callbacks.on_step_over.clone();
            step_over_btn.connect_clicked(move |_| f());
        }
        {
            let f = callbacks.on_step_into.clone();
            step_into_btn.connect_clicked(move |_| f());
        }
        {
            let f = callbacks.on_step_out.clone();
            step_out_btn.connect_clicked(move |_| f());
        }
        {
            let f = callbacks.on_restart.clone();
            restart_btn.connect_clicked(move |_| f());
        }
        {
            let f = callbacks.on_stop.clone();
            stop_btn.connect_clicked(move |_| f());
        }

        // Wire Watch input confirm + Enter.
        let add_watch_fn: Rc<dyn Fn()> = {
            let ui_clone = ui.clone();
            let entry_clone = watch_entry.clone();
            let row_clone = watch_input_row.clone();
            Rc::new(move || {
                let expr = entry_clone.text().trim().to_string();
                if expr.is_empty() {
                    row_clone.set_visible(false);
                    return;
                }
                entry_clone.set_text("");
                row_clone.set_visible(false);
                ui_clone.add_watch(expr);
            })
        };
        {
            let f = add_watch_fn.clone();
            watch_confirm_btn.connect_clicked(move |_| f());
        }
        {
            let f = add_watch_fn.clone();
            watch_entry.connect_activate(move |_| f());
        }

        // Wire Call Stack click.
        {
            let frames_ref = ui.frames.clone();
            let cb = callbacks.on_select_frame.clone();
            stack_list.connect_row_activated(move |_, row| {
                let idx = row.index();
                let frame = if idx >= 0 {
                    frames_ref.borrow().get(idx as usize).cloned()
                } else {
                    None
                };
                if let Some(f) = frame {
                    cb(&f);
                }
            });
        }

        // Wire Breakpoints click -> jump to file:line.
        {
            let bps_ref = ui.breakpoints.clone();
            let jump_cb = ui.on_jump_breakpoint.clone();
            breakpoints_list.connect_row_activated(move |_, row| {
                let idx = row.index();
                let bp = if idx >= 0 {
                    bps_ref.borrow().get(idx as usize).cloned()
                } else {
                    None
                };
                if let Some((path, line)) = bp {
                    jump_cb(path, line);
                }
            });
        }

        // Wire GDB Console entry.
        {
            let cb = callbacks.on_console_command.clone();
            let ui_clone = ui.clone();
            console_entry.connect_activate(move |entry| {
                let cmd = entry.text().trim().to_string();
                if cmd.is_empty() {
                    return;
                }
                entry.set_text("");
                ui_clone.append_console(&format!("(gdb) {cmd}\n"));
                cb(cmd);
            });
        }

        ui
    }

    pub fn set_session_state(&self, active: bool, paused: bool) {
        self.floating_toolbar.set_visible(active);
        self.continue_btn.set_sensitive(active && paused);
        self.step_over_btn.set_sensitive(active && paused);
        self.step_into_btn.set_sensitive(active && paused);
        self.step_out_btn.set_sensitive(active && paused);
        self.restart_btn.set_sensitive(active);
        self.stop_btn.set_sensitive(active);
    }

    pub fn set_status(&self, text: &str) {
        self.stack_status_label.set_text(text);
    }

    pub fn clear_runtime_data(&self) {
        self.set_locals(&[]);
        self.set_frames(&[]);
        self.watch_values.borrow_mut().clear();
        self.rebuild_watch_list();
    }

    pub fn clear_console(&self) {
        self.console_buffer.set_text("");
    }

    pub fn append_console(&self, text: &str) {
        let mut end = self.console_buffer.end_iter();
        self.console_buffer.insert(&mut end, text);
        let mut scroll_end = self.console_buffer.end_iter();
        self.console_view
            .scroll_to_iter(&mut scroll_end, 0.0, false, 0.0, 1.0);
    }

    pub fn current_watches(&self) -> Vec<String> {
        self.watches.borrow().clone()
    }

    pub fn add_watch(&self, expr: String) {
        let updated = {
            let mut list = self.watches.borrow_mut();
            if !list.contains(&expr) {
                list.push(expr);
            }
            list.clone()
        };
        self.rebuild_watch_list();
        (self.on_watches_changed)(updated);
    }

    pub fn remove_watch(&self, expr: &str) {
        let updated = {
            let mut list = self.watches.borrow_mut();
            list.retain(|e| e != expr);
            list.clone()
        };
        self.watch_values.borrow_mut().remove(expr);
        self.rebuild_watch_list();
        (self.on_watches_changed)(updated);
    }

    pub fn update_watch_value(&self, expr: String, value: Result<String, String>) {
        self.watch_values.borrow_mut().insert(expr, value);
        self.rebuild_watch_list();
    }

    pub fn set_locals(&self, vars: &[VariableItem]) {
        while let Some(child) = self.locals_list.first_child() {
            self.locals_list.remove(&child);
        }

        if vars.is_empty() {
            append_muted_row(&self.locals_list, "No local variables");
            return;
        }

        for var in vars {
            let row = gtk4::Box::new(gtk4::Orientation::Horizontal, 6);
            row.set_margin_start(22);
            row.set_margin_end(8);

            let name_lbl = gtk4::Label::new(Some(&var.name));
            name_lbl.add_css_class("codein-var-name");
            name_lbl.set_xalign(0.0);

            let eq_lbl = gtk4::Label::new(Some("="));
            eq_lbl.add_css_class("codein-var-eq");

            let val_lbl = gtk4::Label::new(Some(&var.value));
            val_lbl.add_css_class("codein-var-value");
            val_lbl.add_css_class(value_css_class(&var.value));
            val_lbl.set_xalign(0.0);
            val_lbl.set_hexpand(true);
            val_lbl.set_selectable(true);
            val_lbl.set_ellipsize(pango::EllipsizeMode::End);
            val_lbl.set_width_chars(1);
            val_lbl.set_tooltip_text(Some(&var.value));

            row.append(&name_lbl);
            row.append(&eq_lbl);
            row.append(&val_lbl);
            self.locals_list.append(&row);
        }
    }

    pub fn set_frames(&self, frames: &[StackFrame]) {
        while let Some(child) = self.stack_list.first_child() {
            self.stack_list.remove(&child);
        }
        *self.frames.borrow_mut() = frames.to_vec();

        if frames.is_empty() {
            append_muted_row(&self.stack_list, "Not paused");
            return;
        }

        for frame in frames {
            let row = gtk4::Box::new(gtk4::Orientation::Horizontal, 8);
            row.set_margin_start(12);
            row.set_margin_end(8);

            let func = gtk4::Label::new(Some(&format!("{}()", frame.func)));
            func.add_css_class("codein-stack-func");
            func.set_xalign(0.0);
            func.set_hexpand(true);
            func.set_ellipsize(pango::EllipsizeMode::End);
            func.set_width_chars(1);

            let short_file = short_frame_filename(frame);
            let file_lbl = gtk4::Label::new(Some(&short_file));
            file_lbl.add_css_class("codein-muted");
            file_lbl.set_ellipsize(pango::EllipsizeMode::End);
            if let Some(full) = &frame.fullname {
                file_lbl.set_tooltip_text(Some(&full.display().to_string()));
            }

            row.append(&func);
            row.append(&file_lbl);

            if let Some(line) = frame.line {
                let badge = gtk4::Label::new(Some(&format!("{line}")));
                badge.add_css_class("codein-line-badge");
                badge.set_valign(gtk4::Align::Center);
                row.append(&badge);
            }

            self.stack_list.append(&row);
        }
    }

    pub fn set_breakpoints(&self, bps: &[(PathBuf, u32)]) {
        while let Some(child) = self.breakpoints_list.first_child() {
            self.breakpoints_list.remove(&child);
        }
        *self.breakpoints.borrow_mut() = bps.to_vec();

        if bps.is_empty() {
            append_muted_row(
                &self.breakpoints_list,
                "Click editor gutter or press F9",
            );
            return;
        }

        for (path, line) in bps {
            let row = gtk4::Box::new(gtk4::Orientation::Horizontal, 8);
            row.set_margin_start(12);
            row.set_margin_end(8);

            let dot = gtk4::Image::from_icon_name(BREAKPOINT_ICON_NAME);
            dot.set_pixel_size(12);

            let fname = path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("file");
            let file_lbl = gtk4::Label::new(Some(fname));
            file_lbl.add_css_class("codein-bp-file");
            file_lbl.set_xalign(0.0);
            file_lbl.set_hexpand(true);
            file_lbl.set_ellipsize(pango::EllipsizeMode::End);
            file_lbl.set_width_chars(1);
            file_lbl.set_tooltip_text(Some(&path.display().to_string()));

            let line_badge = gtk4::Label::new(Some(&format!("{line}")));
            line_badge.add_css_class("codein-line-badge");
            line_badge.set_valign(gtk4::Align::Center);

            let remove_btn = gtk4::Button::from_icon_name("window-close-symbolic");
            remove_btn.add_css_class("codein-tab-close");
            remove_btn.set_tooltip_text(Some("Remove Breakpoint"));
            {
                let rm = self.on_remove_breakpoint.clone();
                let p = path.clone();
                let l = *line;
                remove_btn.connect_clicked(move |_| rm(p.clone(), l));
            }

            row.append(&dot);
            row.append(&file_lbl);
            row.append(&line_badge);
            row.append(&remove_btn);
            self.breakpoints_list.append(&row);
        }
    }

    fn rebuild_watch_list(&self) {
        while let Some(child) = self.watch_list.first_child() {
            self.watch_list.remove(&child);
        }

        let watches = self.watches.borrow().clone();
        if watches.is_empty() {
            append_muted_row(&self.watch_list, "Click + to add watch expression");
            return;
        }

        let values = self.watch_values.borrow().clone();
        for expr in watches {
            let row = gtk4::Box::new(gtk4::Orientation::Horizontal, 6);
            row.set_margin_start(14);
            row.set_margin_end(8);

            let expr_lbl = gtk4::Label::new(Some(&expr));
            expr_lbl.add_css_class("codein-var-name");
            expr_lbl.set_xalign(0.0);

            let eq_lbl = gtk4::Label::new(Some("="));
            eq_lbl.add_css_class("codein-var-eq");

            let val_lbl = match values.get(&expr) {
                Some(Ok(val)) => {
                    let l = gtk4::Label::new(Some(val));
                    l.add_css_class("codein-var-value");
                    l.add_css_class(value_css_class(val));
                    l.set_tooltip_text(Some(val));
                    l
                }
                Some(Err(err)) => {
                    let l = gtk4::Label::new(Some(err));
                    l.add_css_class("diag-error");
                    l.set_tooltip_text(Some(err));
                    l
                }
                None => {
                    let l = gtk4::Label::new(Some("..."));
                    l.add_css_class("codein-muted");
                    l
                }
            };
            val_lbl.set_xalign(0.0);
            val_lbl.set_hexpand(true);
            val_lbl.set_ellipsize(pango::EllipsizeMode::End);
            val_lbl.set_width_chars(1);

            let del_btn = gtk4::Button::from_icon_name("window-close-symbolic");
            del_btn.add_css_class("codein-tab-close");
            del_btn.set_tooltip_text(Some("Remove Watch"));
            {
                let ui_clone = self.clone();
                let expr_owned = expr.clone();
                del_btn.connect_clicked(move |_| ui_clone.remove_watch(&expr_owned));
            }

            row.append(&expr_lbl);
            row.append(&eq_lbl);
            row.append(&val_lbl);
            row.append(&del_btn);
            self.watch_list.append(&row);
        }
    }
}

fn make_float_btn(icon_name: &str, tooltip: &str, css_class: &str) -> gtk4::Button {
    let btn = gtk4::Button::from_icon_name(icon_name);
    btn.add_css_class(css_class);
    btn.set_tooltip_text(Some(tooltip));
    btn
}

/// Builds a crisp VS Code-style collapsible sidebar section without `GtkExpander` spacing quirks.
/// Expanded sections share 100% of sidebar vertical height evenly; collapsed sections shrink
/// cleanly to just their header bar.
fn make_full_height_section(
    title: &str,
    right_badge: Option<&gtk4::Label>,
    action_btn: Option<&gtk4::Button>,
    content: &impl IsA<gtk4::Widget>,
    expanded_by_default: bool,
) -> (gtk4::Box, Rc<dyn Fn()>) {
    let wrapper = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
    wrapper.add_css_class("codein-vscode-section");
    wrapper.set_vexpand(expanded_by_default);

    let header_bar = gtk4::Box::new(gtk4::Orientation::Horizontal, 4);
    header_bar.add_css_class("codein-vscode-section-bar");

    let chevron = gtk4::Image::from_icon_name(if expanded_by_default {
        "pan-down-symbolic"
    } else {
        "pan-end-symbolic"
    });
    chevron.set_pixel_size(14);

    let title_lbl = gtk4::Label::new(Some(title));
    title_lbl.add_css_class("codein-vscode-section-title");
    title_lbl.set_xalign(0.0);
    title_lbl.set_hexpand(true);
    title_lbl.set_ellipsize(pango::EllipsizeMode::End);
    title_lbl.set_width_chars(1);

    let toggle_inner = gtk4::Box::new(gtk4::Orientation::Horizontal, 6);
    toggle_inner.set_hexpand(true);
    toggle_inner.append(&chevron);
    toggle_inner.append(&title_lbl);

    let toggle_btn = gtk4::Button::new();
    toggle_btn.add_css_class("codein-vscode-section-toggle");
    toggle_btn.set_hexpand(true);
    toggle_btn.set_child(Some(&toggle_inner));

    header_bar.append(&toggle_btn);
    if let Some(badge) = right_badge {
        header_bar.append(badge);
    }
    if let Some(btn) = action_btn {
        header_bar.append(btn);
    }

    let content_widget: gtk4::Widget = content.clone().upcast();
    content_widget.set_visible(expanded_by_default);

    let is_open = Rc::new(Cell::new(expanded_by_default));
    let set_open: Rc<dyn Fn(bool)> = {
        let open_flag = is_open.clone();
        let wrapper_clone = wrapper.clone();
        let content_clone = content_widget.clone();
        let chev_clone = chevron.clone();
        Rc::new(move |open: bool| {
            open_flag.set(open);
            wrapper_clone.set_vexpand(open);
            content_clone.set_visible(open);
            chev_clone.set_icon_name(Some(if open {
                "pan-down-symbolic"
            } else {
                "pan-end-symbolic"
            }));
        })
    };

    {
        let open_flag = is_open.clone();
        let set_open_fn = set_open.clone();
        toggle_btn.connect_clicked(move |_| {
            set_open_fn(!open_flag.get());
        });
    }

    let ensure_open: Rc<dyn Fn()> = {
        let set_open_fn = set_open.clone();
        Rc::new(move || set_open_fn(true))
    };

    wrapper.append(&header_bar);
    wrapper.append(&content_widget);
    (wrapper, ensure_open)
}

fn append_muted_row(list: &gtk4::ListBox, message: &str) {
    let lbl = gtk4::Label::new(Some(message));
    lbl.add_css_class("codein-muted");
    lbl.set_xalign(0.0);
    lbl.set_margin_start(14);
    lbl.set_margin_end(8);
    lbl.set_wrap(true);
    lbl.set_wrap_mode(pango::WrapMode::WordChar);
    let row = gtk4::ListBoxRow::new();
    row.set_activatable(false);
    row.set_child(Some(&lbl));
    list.append(&row);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_gdb_values_into_vivid_vscode_classes() {
        assert_eq!(value_css_class("0"), "codein-val-number");
        assert_eq!(value_css_class("-42"), "codein-val-number");
        assert_eq!(value_css_class("0x0"), "codein-val-number");
        assert_eq!(value_css_class("0x7fffffffdc40"), "codein-val-number");
        assert_eq!(value_css_class("\"Codein++\""), "codein-val-string");
        assert_eq!(value_css_class("true"), "codein-val-bool");
        assert_eq!(value_css_class("nullptr"), "codein-val-bool");
        assert_eq!(value_css_class("{x = 1, y = 2}"), "codein-val-other");
    }

    #[test]
    fn short_frame_filename_strips_directory_prefix() {
        let frame = StackFrame {
            level: 0,
            func: "main".to_string(),
            file: Some("/home/user/cproj/main.c".to_string()),
            fullname: Some(PathBuf::from("/home/user/cproj/main.c")),
            line: Some(5),
            addr: "0x401122".to_string(),
        };
        assert_eq!(short_frame_filename(&frame), "main.c");
    }
}
