use std::cell::{Cell, RefCell};
use std::rc::Rc;

use gtk4::pango;
use gtk4::prelude::*;

use crate::build::parser::{BuildDiagnostic, DiagnosticSeverity};

type DiagnosticClickCallback = Rc<dyn Fn(&BuildDiagnostic)>;
type HintsToggleCallback = Rc<dyn Fn(bool)>;

/// Determines whether a diagnostic list tab displays compiler errors or warnings.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiagnosticFilter {
    Errors,
    Warnings,
}

/// Filters compiler diagnostics into either the Errors tab or the Warnings tab,
/// keeping GCC/Clang `note:` lines attached to their parent error or warning.
pub fn filter_diagnostics(
    diagnostics: &[BuildDiagnostic],
    filter: DiagnosticFilter,
) -> Vec<BuildDiagnostic> {
    let mut out = Vec::new();
    let mut last_primary = DiagnosticFilter::Errors;

    for diag in diagnostics {
        match diag.severity {
            DiagnosticSeverity::Error => {
                last_primary = DiagnosticFilter::Errors;
                if filter == DiagnosticFilter::Errors {
                    out.push(diag.clone());
                }
            }
            DiagnosticSeverity::Warning => {
                last_primary = DiagnosticFilter::Warnings;
                if filter == DiagnosticFilter::Warnings {
                    out.push(diag.clone());
                }
            }
            DiagnosticSeverity::Note => {
                if last_primary == filter {
                    out.push(diag.clone());
                }
            }
        }
    }

    out
}

/// Monospace read-only panel displaying live compiler commands and output.
#[derive(Clone)]
pub struct BuildOutputPanel {
    pub root: gtk4::Box,
    view: gtk4::TextView,
    buffer: gtk4::TextBuffer,
}

impl Default for BuildOutputPanel {
    fn default() -> Self {
        Self::new()
    }
}

impl BuildOutputPanel {
    pub fn new() -> Self {
        let root = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
        root.add_css_class("codein-bottom-surface");
        root.set_hexpand(true);
        root.set_vexpand(true);

        let buffer = gtk4::TextBuffer::new(None);
        buffer.create_tag(Some("cmd"), &[("foreground", &"#6B9BFA")]);
        buffer.create_tag(Some("success"), &[("foreground", &"#57965C")]);
        buffer.create_tag(Some("error"), &[("foreground", &"#F75464")]);
        buffer.create_tag(Some("warning"), &[("foreground", &"#E5A50A")]);
        buffer.create_tag(Some("muted"), &[("foreground", &"#8C919B")]);

        let view = gtk4::TextView::with_buffer(&buffer);
        view.add_css_class("codein-output-view");
        view.set_editable(false);
        view.set_cursor_visible(false);
        view.set_monospace(true);
        view.set_wrap_mode(gtk4::WrapMode::WordChar);
        view.set_left_margin(10);
        view.set_right_margin(10);
        view.set_top_margin(8);
        view.set_bottom_margin(12);
        view.set_hexpand(true);
        view.set_vexpand(true);

        let scroller = gtk4::ScrolledWindow::builder()
            .hexpand(true)
            .vexpand(true)
            .child(&view)
            .build();
        root.append(&scroller);

        let panel = Self { root, view, buffer };
        panel.append_tagged(
            "Ready to build. Click Build (Ctrl+Shift+B) or Run (F5).\n",
            Some("muted"),
        );
        panel
    }

    pub fn clear(&self) {
        self.buffer.set_text("");
    }

    pub fn append_line(&self, line: &str) {
        let tag = if line.starts_with("$ ") {
            Some("cmd")
        } else if line.contains(": error:") || line.contains(": fatal error:") {
            Some("error")
        } else if line.contains(": warning:") {
            Some("warning")
        } else if line.contains("|") && (line.contains('^') || line.contains('~')) {
            Some("error")
        } else {
            None
        };
        let mut with_newline = String::with_capacity(line.len() + 1);
        with_newline.push_str(line);
        with_newline.push('\n');
        self.append_tagged(&with_newline, tag);
    }

    pub fn append_tagged(&self, text: &str, tag_name: Option<&str>) {
        let mut end = self.buffer.end_iter();
        let start_offset = end.offset();
        self.buffer.insert(&mut end, text);
        if let Some(tag) = tag_name {
            let start = self.buffer.iter_at_offset(start_offset);
            let new_end = self.buffer.end_iter();
            self.buffer.apply_tag_by_name(tag, &start, &new_end);
        }
        let mut scroll_end = self.buffer.end_iter();
        self.view
            .scroll_to_iter(&mut scroll_end, 0.0, false, 0.0, 1.0);
    }
}

/// Structured, clickable table of compiler errors OR warnings with optional beginner hints.
#[derive(Clone)]
pub struct ProblemsPanel {
    pub root: gtk4::Box,
    filter: DiagnosticFilter,
    stack: gtk4::Stack,
    list_box: gtk4::ListBox,
    summary_label: gtk4::Label,
    hints_toggle: gtk4::CheckButton,
    syncing_hints: Rc<Cell<bool>>,
    diagnostics: Rc<RefCell<Vec<BuildDiagnostic>>>,
    show_hints: Rc<RefCell<bool>>,
    on_select: Rc<RefCell<Option<DiagnosticClickCallback>>>,
    on_hints_toggled: Rc<RefCell<Option<HintsToggleCallback>>>,
}

impl ProblemsPanel {
    pub fn new(filter: DiagnosticFilter, initial_show_hints: bool) -> Self {
        let root = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
        root.add_css_class("codein-bottom-surface");
        root.set_hexpand(true);
        root.set_vexpand(true);

        let (initial_summary, empty_icon_name, empty_title_text, empty_sub_text) = match filter {
            DiagnosticFilter::Errors => (
                "0 errors",
                "dialog-error-symbolic",
                "No errors detected",
                "Compiler and linker errors with clickable jump links will appear here.",
            ),
            DiagnosticFilter::Warnings => (
                "0 warnings",
                "dialog-warning-symbolic",
                "No warnings detected",
                "Compiler warnings and code-quality tips will appear here.",
            ),
        };

        // Compact header inside panel showing count and hints toggle.
        let bar = gtk4::Box::new(gtk4::Orientation::Horizontal, 10);
        bar.add_css_class("codein-problems-bar");

        let summary_label = gtk4::Label::new(Some(initial_summary));
        summary_label.add_css_class("codein-muted");
        summary_label.set_xalign(0.0);
        summary_label.set_hexpand(true);

        let hints_toggle = gtk4::CheckButton::with_label("Show beginner hints");
        hints_toggle.set_active(initial_show_hints);

        bar.append(&summary_label);
        bar.append(&hints_toggle);

        // Empty state page.
        let empty_box = gtk4::Box::new(gtk4::Orientation::Vertical, 6);
        empty_box.add_css_class("codein-empty-state");
        empty_box.set_halign(gtk4::Align::Center);
        empty_box.set_valign(gtk4::Align::Center);
        empty_box.set_hexpand(true);
        empty_box.set_vexpand(true);

        let empty_icon = gtk4::Image::from_icon_name(empty_icon_name);
        empty_icon.set_pixel_size(22);
        empty_icon.set_opacity(0.45);
        let empty_title = gtk4::Label::new(Some(empty_title_text));
        empty_title.add_css_class("codein-empty-title");
        let empty_sub = gtk4::Label::new(Some(empty_sub_text));
        empty_sub.add_css_class("codein-muted");
        empty_box.append(&empty_icon);
        empty_box.append(&empty_title);
        empty_box.append(&empty_sub);

        // Diagnostics list page.
        let list_box = gtk4::ListBox::new();
        list_box.add_css_class("codein-problems-list");
        list_box.set_selection_mode(gtk4::SelectionMode::Single);
        list_box.set_activate_on_single_click(true);

        let scroller = gtk4::ScrolledWindow::builder()
            .hexpand(true)
            .vexpand(true)
            .child(&list_box)
            .build();

        let stack = gtk4::Stack::new();
        stack.set_hexpand(true);
        stack.set_vexpand(true);
        stack.add_named(&empty_box, Some("empty"));
        stack.add_named(&scroller, Some("list"));
        stack.set_visible_child_name("empty");

        root.append(&bar);
        root.append(&stack);

        let panel = Self {
            root,
            filter,
            stack,
            list_box,
            summary_label,
            hints_toggle,
            syncing_hints: Rc::new(Cell::new(false)),
            diagnostics: Rc::new(RefCell::new(Vec::new())),
            show_hints: Rc::new(RefCell::new(initial_show_hints)),
            on_select: Rc::new(RefCell::new(None)),
            on_hints_toggled: Rc::new(RefCell::new(None)),
        };

        // Re-render rows when toggling beginner hints and notify peer panel.
        {
            let panel_clone = panel.clone();
            panel.hints_toggle.connect_toggled(move |btn| {
                let active = btn.is_active();
                *panel_clone.show_hints.borrow_mut() = active;
                panel_clone.rebuild_rows();
                if !panel_clone.syncing_hints.get() {
                    let cb = panel_clone.on_hints_toggled.borrow().clone();
                    if let Some(cb) = cb {
                        cb(active);
                    }
                }
            });
        }

        // Clicking or activating a diagnostic jumps directly to the source line.
        {
            let panel_clone = panel.clone();
            panel.list_box.connect_row_activated(move |_, row| {
                let idx = row.index();
                let diag = if idx >= 0 {
                    panel_clone.diagnostics.borrow().get(idx as usize).cloned()
                } else {
                    None
                };
                let cb = panel_clone.on_select.borrow().clone();
                if let (Some(diag), Some(cb)) = (diag, cb) {
                    cb(&diag);
                }
            });
        }

        panel
    }

    pub fn set_on_select<F: Fn(&BuildDiagnostic) + 'static>(&self, cb: F) {
        *self.on_select.borrow_mut() = Some(Rc::new(cb));
    }

    pub fn set_on_hints_toggled<F: Fn(bool) + 'static>(&self, cb: F) {
        *self.on_hints_toggled.borrow_mut() = Some(Rc::new(cb));
    }

    pub fn set_show_hints(&self, show: bool) {
        *self.show_hints.borrow_mut() = show;
        if self.hints_toggle.is_active() != show {
            self.syncing_hints.set(true);
            self.hints_toggle.set_active(show);
            self.syncing_hints.set(false);
        } else {
            self.rebuild_rows();
        }
    }

    pub fn show_hints(&self) -> bool {
        *self.show_hints.borrow()
    }

    pub fn set_diagnostics(&self, diagnostics: Vec<BuildDiagnostic>) {
        let filtered = filter_diagnostics(&diagnostics, self.filter);
        let primary_count = filtered
            .iter()
            .filter(|d| match self.filter {
                DiagnosticFilter::Errors => d.severity == DiagnosticSeverity::Error,
                DiagnosticFilter::Warnings => d.severity == DiagnosticSeverity::Warning,
            })
            .count();

        let summary = match self.filter {
            DiagnosticFilter::Errors => format!(
                "{primary_count} error{}",
                if primary_count == 1 { "" } else { "s" }
            ),
            DiagnosticFilter::Warnings => format!(
                "{primary_count} warning{}",
                if primary_count == 1 { "" } else { "s" }
            ),
        };
        self.summary_label.set_text(&summary);

        *self.diagnostics.borrow_mut() = filtered;
        self.rebuild_rows();
    }

    pub fn clear(&self) {
        self.set_diagnostics(Vec::new());
    }

    fn rebuild_rows(&self) {
        while let Some(child) = self.list_box.first_child() {
            self.list_box.remove(&child);
        }

        let diags = self.diagnostics.borrow();
        if diags.is_empty() {
            self.stack.set_visible_child_name("empty");
            return;
        }

        let show_hints = *self.show_hints.borrow();

        for diag in diags.iter() {
            let row_vbox = gtk4::Box::new(gtk4::Orientation::Vertical, 3);
            row_vbox.set_margin_start(4);
            row_vbox.set_margin_end(4);
            row_vbox.set_margin_top(2);
            row_vbox.set_margin_bottom(2);

            let top_row = gtk4::Box::new(gtk4::Orientation::Horizontal, 8);

            let icon = gtk4::Image::from_icon_name(diag.severity.icon_name());
            icon.set_pixel_size(14);
            match diag.severity {
                DiagnosticSeverity::Error => icon.add_css_class("diag-error"),
                DiagnosticSeverity::Warning => icon.add_css_class("diag-warning"),
                DiagnosticSeverity::Note => icon.add_css_class("diag-note"),
            }

            let msg_label = gtk4::Label::new(Some(&diag.message));
            msg_label.set_xalign(0.0);
            msg_label.set_hexpand(true);
            msg_label.set_wrap(true);
            msg_label.set_wrap_mode(pango::WrapMode::WordChar);

            let loc_label = gtk4::Label::new(Some(&diag.location_label()));
            loc_label.add_css_class("codein-diag-location");
            loc_label.set_valign(gtk4::Align::Start);

            top_row.append(&icon);
            top_row.append(&msg_label);
            top_row.append(&loc_label);
            row_vbox.append(&top_row);

            if show_hints
                && let Some(hint) = &diag.hint
            {
                let hint_label = gtk4::Label::new(Some(&format!("Tip: {hint}")));
                hint_label.add_css_class("codein-diag-hint");
                hint_label.set_xalign(0.0);
                hint_label.set_margin_start(22);
                hint_label.set_wrap(true);
                hint_label.set_wrap_mode(pango::WrapMode::WordChar);
                row_vbox.append(&hint_label);
            }

            self.list_box.append(&row_vbox);
        }

        self.stack.set_visible_child_name("list");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn diag(severity: DiagnosticSeverity, msg: &str) -> BuildDiagnostic {
        BuildDiagnostic {
            file: Some(PathBuf::from("main.c")),
            line: Some(10),
            column: Some(5),
            severity,
            message: msg.to_string(),
            hint: None,
        }
    }

    #[test]
    fn separates_errors_and_warnings_preserving_parent_notes() {
        let items = vec![
            diag(DiagnosticSeverity::Warning, "unused variable 'x'"),
            diag(DiagnosticSeverity::Note, "declared here"),
            diag(DiagnosticSeverity::Error, "expected ';'"),
            diag(DiagnosticSeverity::Note, "near token 'return'"),
        ];

        let errors = filter_diagnostics(&items, DiagnosticFilter::Errors);
        assert_eq!(errors.len(), 2);
        assert_eq!(errors[0].severity, DiagnosticSeverity::Error);
        assert_eq!(errors[1].message, "near token 'return'");

        let warnings = filter_diagnostics(&items, DiagnosticFilter::Warnings);
        assert_eq!(warnings.len(), 2);
        assert_eq!(warnings[0].severity, DiagnosticSeverity::Warning);
        assert_eq!(warnings[1].message, "declared here");
    }
}
