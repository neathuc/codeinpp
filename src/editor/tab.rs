use std::cell::{Cell, RefCell};
use std::fs;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use gtk4::gdk;
use gtk4::pango;
use gtk4::prelude::*;
use sourceview5::prelude::*;

use crate::app::icons::file_icon_name_for_filename;
use crate::app::theme::{ActiveTheme, parse_rgba};
use crate::build::parser::{BuildDiagnostic, DiagnosticSeverity};
use crate::editor::gutter;

const DIAG_ERROR_TAG: &str = "codein-diag-error";
const DIAG_WARNING_TAG: &str = "codein-diag-warning";
const CTRL_LINK_TAG: &str = "codein-ctrl-link";

/// Represents a single open document tab backed by GtkSourceView 5.
#[derive(Clone)]
pub struct EditorTab {
    pub id: u64,
    pub root: gtk4::ScrolledWindow,
    pub view: sourceview5::View,
    pub buffer: sourceview5::Buffer,
    pub title_label: gtk4::Label,
    pub icon: gtk4::Image,
    file_path: Rc<RefCell<Option<PathBuf>>>,
    default_title: String,
    modified: Rc<RefCell<bool>>,
    ctrl_link_active: Rc<Cell<bool>>,
}

impl EditorTab {
    pub fn new(
        id: u64,
        default_title: String,
        file_path: Option<PathBuf>,
        initial_content: &str,
        theme: &ActiveTheme,
    ) -> Self {
        let buffer = sourceview5::Buffer::new(None);
        buffer.set_highlight_syntax(true);
        buffer.set_highlight_matching_brackets(true);
        buffer.set_implicit_trailing_newline(true);

        // Register wavy error and warning underline tags for inline build diagnostics.
        let error_tag = gtk4::TextTag::builder()
            .name(DIAG_ERROR_TAG)
            .underline(pango::Underline::Error)
            .underline_rgba(&parse_rgba("#FF4D5E"))
            .background_rgba(&parse_rgba("rgba(255, 77, 94, 0.22)"))
            .build();
        let warning_tag = gtk4::TextTag::builder()
            .name(DIAG_WARNING_TAG)
            .underline(pango::Underline::Error)
            .underline_rgba(&parse_rgba("#F2B824"))
            .background_rgba(&parse_rgba("rgba(242, 184, 36, 0.16)"))
            .build();
        let ctrl_link_tag = gtk4::TextTag::builder()
            .name(CTRL_LINK_TAG)
            .underline(pango::Underline::Single)
            .foreground_rgba(&parse_rgba("#58A6FF"))
            .build();
        buffer.tag_table().add(&error_tag);
        buffer.tag_table().add(&warning_tag);
        buffer.tag_table().add(&ctrl_link_tag);

        // Set initial text without creating an undo step for opening the file.
        buffer.begin_irreversible_action();
        buffer.set_text(initial_content);
        buffer.end_irreversible_action();
        buffer.place_cursor(&buffer.start_iter());

        let view = sourceview5::View::with_buffer(&buffer);
        view.add_css_class("codein-editor-view");
        view.set_show_line_numbers(true);
        view.set_highlight_current_line(true);
        view.set_auto_indent(true);
        view.set_indent_on_tab(true);
        view.set_tab_width(4);
        view.set_insert_spaces_instead_of_tabs(true);
        view.set_smart_backspace(true);
        view.set_monospace(true);
        view.set_top_margin(8);
        view.set_bottom_margin(24);
        view.set_left_margin(6);
        view.set_right_margin(12);
        view.set_hexpand(true);
        view.set_vexpand(true);
        gutter::configure_editor_gutter(&view);

        let root = gtk4::ScrolledWindow::builder()
            .hexpand(true)
            .vexpand(true)
            .child(&view)
            .build();

        let title_label = gtk4::Label::new(None);
        let icon = gtk4::Image::new();
        icon.set_pixel_size(15);
        let tab = Self {
            id,
            root,
            view,
            buffer,
            title_label,
            icon,
            file_path: Rc::new(RefCell::new(file_path)),
            default_title,
            modified: Rc::new(RefCell::new(false)),
            ctrl_link_active: Rc::new(Cell::new(false)),
        };

        tab.detect_language();
        tab.apply_theme(theme);
        tab.refresh_title_label();

        // Track buffer changes to mark the tab as modified.
        let tab_for_changed = tab.clone();
        tab.buffer.connect_changed(move |_| {
            if !*tab_for_changed.modified.borrow() {
                *tab_for_changed.modified.borrow_mut() = true;
                tab_for_changed.refresh_title_label();
            }
        });

        tab
    }

    /// Detects C/C++ or other syntax highlighting language from the file path or default title.
    pub fn detect_language(&self) {
        let manager = sourceview5::LanguageManager::default();
        let filename = self
            .file_path
            .borrow()
            .as_ref()
            .and_then(|p| p.file_name())
            .and_then(|n| n.to_str())
            .map(|s| s.to_string())
            .unwrap_or_else(|| self.default_title.clone());

        let language = manager.guess_language(Some(filename.as_str()), None);
        self.buffer.set_language(language.as_ref());
    }

    /// Applies the best matching GtkSourceView 5 style scheme for the selected theme.
    pub fn apply_theme(&self, theme: &ActiveTheme) {
        let manager = sourceview5::StyleSchemeManager::default();
        for candidate in theme.sourceview_scheme_candidates() {
            if let Some(scheme) = manager.scheme(&candidate) {
                self.buffer.set_style_scheme(Some(&scheme));
                return;
            }
        }
    }

    pub fn file_path(&self) -> Option<PathBuf> {
        self.file_path.borrow().clone()
    }

    pub fn is_modified(&self) -> bool {
        *self.modified.borrow()
    }

    pub fn base_title(&self) -> String {
        self.file_path
            .borrow()
            .as_ref()
            .and_then(|p| p.file_name())
            .and_then(|n| n.to_str())
            .map(|s| s.to_string())
            .unwrap_or_else(|| self.default_title.clone())
    }

    pub fn display_title(&self) -> String {
        if self.is_modified() {
            format!("• {}", self.base_title())
        } else {
            self.base_title()
        }
    }

    pub fn refresh_title_label(&self) {
        self.title_label.set_text(&self.display_title());
        let icon_name = file_icon_name_for_filename(&self.base_title(), false, false);
        self.icon.set_icon_name(Some(icon_name));
        if let Some(path) = self.file_path() {
            self.title_label
                .set_tooltip_text(Some(&path.display().to_string()));
        } else {
            self.title_label.set_tooltip_text(Some("Unsaved buffer"));
        }
    }

    pub fn text(&self) -> String {
        let start = self.buffer.start_iter();
        let end = self.buffer.end_iter();
        self.buffer.text(&start, &end, false).to_string()
    }

    pub fn cursor_position(&self) -> (i32, i32) {
        let mark = self.buffer.get_insert();
        let iter = self.buffer.iter_at_mark(&mark);
        (iter.line() + 1, iter.line_offset() + 1)
    }

    pub fn language_name(&self) -> String {
        self.buffer
            .language()
            .map(|lang| lang.name().to_string())
            .unwrap_or_else(|| "Plain Text".to_string())
    }

    /// Saves the buffer to its associated file path. Returns `Ok(true)` if saved,
    /// `Ok(false)` if the tab has no file path yet (caller should open Save As dialog).
    pub fn save(&self) -> Result<bool, String> {
        let Some(path) = self.file_path() else {
            return Ok(false);
        };
        self.save_to(&path)?;
        Ok(true)
    }

    /// Writes the buffer contents to `path` and updates the tab's path and syntax highlighting.
    pub fn save_to(&self, path: &Path) -> Result<(), String> {
        let contents = self.text();
        fs::write(path, contents)
            .map_err(|err| format!("Failed to save '{}': {err}", path.display()))?;
        let path_changed = self.file_path.borrow().as_deref() != Some(path);
        *self.file_path.borrow_mut() = Some(path.to_path_buf());
        *self.modified.borrow_mut() = false;
        if path_changed {
            self.detect_language();
        }
        self.refresh_title_label();
        Ok(())
    }

    pub fn focus(&self) {
        self.view.grab_focus();
    }

    /// Moves the cursor to a 1-indexed `(line, column)` location and scrolls it into view.
    pub fn goto_line_col(&self, line: u32, col: Option<u32>) {
        let line_count = self.buffer.line_count().max(1);
        let zero_line = line.saturating_sub(1).min((line_count - 1) as u32) as i32;

        let Some(mut iter) = self.buffer.iter_at_line(zero_line) else {
            return;
        };

        if let Some(c) = col {
            let max_offset = iter.chars_in_line().saturating_sub(1).max(0);
            let target_offset = (c.saturating_sub(1) as i32).min(max_offset);
            iter.set_line_offset(target_offset);
        }

        self.buffer.place_cursor(&iter);
        self.view.scroll_to_iter(&mut iter, 0.0, true, 0.0, 0.35);
        self.view.grab_focus();
    }

    /// Clears all inline error/warning underline highlights from this buffer.
    pub fn clear_diagnostics(&self) {
        let start = self.buffer.start_iter();
        let end = self.buffer.end_iter();
        self.buffer.remove_tag_by_name(DIAG_ERROR_TAG, &start, &end);
        self.buffer
            .remove_tag_by_name(DIAG_WARNING_TAG, &start, &end);
    }

    /// Applies wavy red/amber underlines directly in the editor for diagnostics matching this file.
    pub fn apply_diagnostics(&self, diagnostics: &[BuildDiagnostic], base_dir: Option<&Path>) {
        self.clear_diagnostics();

        // Keep diagnostic tags at the highest priority so GtkSourceView syntax tags never override them.
        let table = self.buffer.tag_table();
        let max_priority = (table.size() - 1).max(0);
        if let Some(warn_tag) = table.lookup(DIAG_WARNING_TAG) {
            warn_tag.set_priority(max_priority);
        }
        if let Some(err_tag) = table.lookup(DIAG_ERROR_TAG) {
            err_tag.set_priority(max_priority);
        }

        let Some(tab_path) = self.file_path() else {
            return;
        };
        let canon_tab = fs::canonicalize(&tab_path).unwrap_or_else(|_| tab_path.clone());
        let line_count = self.buffer.line_count().max(1);

        for diag in diagnostics {
            let tag_name = match diag.severity {
                DiagnosticSeverity::Error => DIAG_ERROR_TAG,
                DiagnosticSeverity::Warning => DIAG_WARNING_TAG,
                DiagnosticSeverity::Note => continue,
            };

            let Some(diag_file) = &diag.file else {
                continue;
            };
            let resolved_diag = if diag_file.is_absolute() {
                diag_file.clone()
            } else if let Some(base) = base_dir {
                base.join(diag_file)
            } else {
                diag_file.clone()
            };
            let canon_diag = fs::canonicalize(&resolved_diag).unwrap_or(resolved_diag);
            if canon_diag != canon_tab {
                continue;
            }

            let Some(line_1) = diag.line else {
                continue;
            };
            let zero_line = line_1.saturating_sub(1).min((line_count - 1) as u32) as i32;
            let Some(line_start) = self.buffer.iter_at_line(zero_line) else {
                continue;
            };

            let mut line_end = line_start;
            if !line_end.ends_line() {
                line_end.forward_to_line_end();
            }

            // Compute a clear, visible underline range (token from column, or trimmed line if at EOL).
            let line_len = line_end.line_offset();
            if line_len <= 0 {
                continue;
            }

            let mut start_iter = line_start;
            if let Some(col_1) = diag.column {
                let col_0 = (col_1.saturating_sub(1) as i32).min(line_len);
                if col_0 < line_len {
                    start_iter.set_line_offset(col_0);
                } else {
                    // Column points at end-of-line (e.g. missing `;`): highlight non-whitespace code on this line.
                    while start_iter < line_end
                        && start_iter.char().is_whitespace()
                        && start_iter.forward_char()
                    {}
                }
            } else {
                while start_iter < line_end
                    && start_iter.char().is_whitespace()
                    && start_iter.forward_char()
                {}
            }

            // Extend to the end of the current identifier/token or up to line end so the squiggle is unmistakable.
            let mut end_iter = start_iter;
            if diag.column.is_some() && start_iter < line_end {
                let first_ch = start_iter.char();
                if first_ch.is_alphanumeric() || first_ch == '_' {
                    while end_iter < line_end
                        && (end_iter.char().is_alphanumeric() || end_iter.char() == '_')
                        && end_iter.forward_char()
                    {}
                } else {
                    end_iter = line_end;
                }
            } else {
                end_iter = line_end;
            }

            if end_iter <= start_iter {
                end_iter = line_end;
                start_iter = line_start;
            }

            self.buffer
                .apply_tag_by_name(tag_name, &start_iter, &end_iter);
        }
    }

    /// Replaces buffer contents with `formatted` inside a single undoable user action,
    /// preserving the cursor line/column position. Returns `true` if the buffer changed.
    pub fn apply_formatted_text(&self, formatted: &str) -> bool {
        if self.text() == formatted {
            return false;
        }

        let (orig_line, orig_col) = self.cursor_position();

        self.buffer.begin_user_action();
        let mut start = self.buffer.start_iter();
        let mut end = self.buffer.end_iter();
        self.buffer.delete(&mut start, &mut end);
        let mut insert_at = self.buffer.start_iter();
        self.buffer.insert(&mut insert_at, formatted);
        self.buffer.end_user_action();

        // Restore cursor to the same (line, column), clamped to the new buffer bounds.
        let line_count = self.buffer.line_count().max(1);
        let target_line = orig_line.saturating_sub(1).clamp(0, line_count - 1);
        if let Some(mut iter) = self.buffer.iter_at_line(target_line) {
            let max_col = iter.chars_in_line().saturating_sub(1).max(0);
            let target_col = orig_col.saturating_sub(1).clamp(0, max_col);
            iter.set_line_offset(target_col);
            self.buffer.place_cursor(&iter);
            self.view.scroll_to_iter(&mut iter, 0.15, false, 0.0, 0.0);
        }

        true
    }

    /// Replaces the partial identifier directly before the cursor with `insert_text`
    /// as a single undoable user action.
    pub fn insert_completion(&self, insert_text: &str) {
        let mark = self.buffer.get_insert();
        let mut end = self.buffer.iter_at_mark(&mark);
        let mut start = end;
        while start.line_offset() > 0 {
            let mut prev = start;
            if !prev.backward_char() {
                break;
            }
            let ch = prev.char();
            if ch.is_ascii_alphanumeric() || ch == '_' {
                start = prev;
            } else {
                break;
            }
        }

        self.buffer.begin_user_action();
        self.buffer.delete(&mut start, &mut end);
        self.buffer.insert(&mut start, insert_text);
        self.buffer.end_user_action();
    }

    /// Returns the last 2 characters immediately preceding the cursor on the current line
    /// (used to detect LSP auto-completion triggers like `.`, `->`, and `::`).
    pub fn chars_before_cursor(&self) -> String {
        let mark = self.buffer.get_insert();
        let end = self.buffer.iter_at_mark(&mark);
        let mut start = end;
        for _ in 0..2 {
            if start.line_offset() == 0 || !start.backward_char() {
                break;
            }
        }
        self.buffer.text(&start, &end, false).to_string()
    }

    /// Returns the identifier prefix immediately before the cursor (e.g. `"pri"`, `"std"`),
    /// or empty string if the cursor does not follow an identifier.
    pub fn identifier_prefix_before_cursor(&self) -> String {
        let mark = self.buffer.get_insert();
        let end = self.buffer.iter_at_mark(&mark);
        let mut start = end;
        while start.line_offset() > 0 {
            let mut prev = start;
            if !prev.backward_char() {
                break;
            }
            let ch = prev.char();
            if ch.is_ascii_alphanumeric() || ch == '_' {
                start = prev;
            } else {
                break;
            }
        }
        let prefix = self.buffer.text(&start, &end, false).to_string();
        if prefix
            .chars()
            .next()
            .map(|c| c.is_ascii_alphabetic() || c == '_')
            .unwrap_or(false)
        {
            prefix
        } else {
            String::new()
        }
    }

    /// Finds the identifier bounds surrounding a widget `(x, y)` pointer position, returning
    /// `(start_iter, end_iter, line_1, start_col_1)` when the pointer rests over a C/C++ symbol.
    pub fn symbol_at_widget_coords(
        &self,
        x: f64,
        y: f64,
    ) -> Option<(gtk4::TextIter, gtk4::TextIter, u32, u32)> {
        let (bx, by) = self.view.window_to_buffer_coords(
            gtk4::TextWindowType::Widget,
            x as i32,
            y as i32,
        );
        let iter = self.view.iter_at_location(bx, by)?;
        if iter.ends_line() {
            return None;
        }
        let ch = iter.char();
        if !(ch.is_ascii_alphanumeric() || ch == '_') {
            return None;
        }

        let mut start = iter;
        while start.line_offset() > 0 {
            let mut prev = start;
            if !prev.backward_char() {
                break;
            }
            let c = prev.char();
            if c.is_ascii_alphanumeric() || c == '_' {
                start = prev;
            } else {
                break;
            }
        }

        let mut end = iter;
        while !end.ends_line() {
            let c = end.char();
            if c.is_ascii_alphanumeric() || c == '_' {
                if !end.forward_char() {
                    break;
                }
            } else {
                break;
            }
        }

        let word = self.buffer.text(&start, &end, false);
        if !word
            .chars()
            .next()
            .map(|c| c.is_ascii_alphabetic() || c == '_')
            .unwrap_or(false)
        {
            return None;
        }

        let line_1 = (start.line() + 1).max(1) as u32;
        let col_1 = (start.line_offset() + 1).max(1) as u32;
        Some((start, end, line_1, col_1))
    }

    /// Highlights `[start..end]` as a clickable blue underlined symbol link and switches to a hand cursor.
    pub fn set_ctrl_link_range(&self, start: &gtk4::TextIter, end: &gtk4::TextIter) {
        let full_start = self.buffer.start_iter();
        let full_end = self.buffer.end_iter();
        self.buffer
            .remove_tag_by_name(CTRL_LINK_TAG, &full_start, &full_end);

        let table = self.buffer.tag_table();
        let max_priority = (table.size() - 1).max(0);
        if let Some(tag) = table.lookup(CTRL_LINK_TAG) {
            tag.set_priority(max_priority);
        }

        self.buffer.apply_tag_by_name(CTRL_LINK_TAG, start, end);
        self.ctrl_link_active.set(true);
        let pointer = gdk::Cursor::from_name("pointer", None);
        self.view.set_cursor(pointer.as_ref());
    }

    /// Clears any active Ctrl+Hover link highlight and restores the I-beam editor text cursor.
    pub fn clear_ctrl_link(&self) {
        if !self.ctrl_link_active.get() {
            return;
        }
        self.ctrl_link_active.set(false);
        let start = self.buffer.start_iter();
        let end = self.buffer.end_iter();
        self.buffer.remove_tag_by_name(CTRL_LINK_TAG, &start, &end);
        let text_cursor = gdk::Cursor::from_name("text", None);
        self.view.set_cursor(text_cursor.as_ref());
    }

    /// Computes the widget-coordinate rectangle for a 1-indexed `(line_1, col_1)` location
    /// so hover popovers anchor directly above the hovered word.
    pub fn iter_widget_rect(&self, line_1: u32, col_1: u32) -> Option<gdk::Rectangle> {
        let line_count = self.buffer.line_count().max(1);
        let zero_line = line_1.saturating_sub(1).min((line_count - 1) as u32) as i32;
        let mut iter = self.buffer.iter_at_line(zero_line)?;
        let max_offset = iter.chars_in_line().saturating_sub(1).max(0);
        iter.set_line_offset((col_1.saturating_sub(1) as i32).min(max_offset));

        let buf_rect = self.view.iter_location(&iter);
        let (wx, wy) = self.view.buffer_to_window_coords(
            gtk4::TextWindowType::Widget,
            buf_rect.x(),
            buf_rect.y(),
        );
        Some(gdk::Rectangle::new(
            wx,
            wy,
            buf_rect.width().max(6),
            buf_rect.height().max(18),
        ))
    }

    /// Toggles a breakpoint at a 1-indexed line in this tab's gutter.
    pub fn toggle_breakpoint_at_line(&self, line_1: u32) -> bool {
        gutter::toggle_breakpoint_on_buffer(&self.buffer, line_1)
    }

    /// Toggles a breakpoint on the line where the cursor currently rests.
    pub fn toggle_breakpoint_at_cursor(&self) -> (u32, bool) {
        let (line, _) = self.cursor_position();
        let line_u32 = line.max(1) as u32;
        let enabled = self.toggle_breakpoint_at_line(line_u32);
        (line_u32, enabled)
    }

    /// Returns all 1-indexed breakpoint lines set in this tab.
    pub fn breakpoints(&self) -> Vec<u32> {
        gutter::collect_buffer_breakpoints(&self.buffer)
    }

    /// Highlights the active debug execution line in the gutter and scrolls it into view.
    pub fn set_debug_line(&self, line_1: Option<u32>) {
        match line_1 {
            Some(line) => {
                gutter::set_debug_line_mark(&self.buffer, line);
                self.goto_line_col(line, Some(1));
            }
            None => gutter::clear_debug_line_mark(&self.buffer),
        }
    }

    /// Reloads buffer text from disk (used e.g. when resetting a Playground file).
    pub fn reload_from_disk(&self) -> Result<(), String> {
        let Some(path) = self.file_path() else {
            return Ok(());
        };
        let content = fs::read_to_string(&path)
            .map_err(|err| format!("Failed to read '{}': {err}", path.display()))?;
        self.buffer.begin_irreversible_action();
        self.buffer.set_text(&content);
        self.buffer.end_irreversible_action();
        self.buffer.place_cursor(&self.buffer.start_iter());
        *self.modified.borrow_mut() = false;
        self.refresh_title_label();
        Ok(())
    }
}
