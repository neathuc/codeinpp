use std::cell::RefCell;
use std::rc::Rc;

use gtk4::gdk;
use gtk4::glib;
use gtk4::pango;
use gtk4::prelude::*;

use crate::editor::tab::EditorTab;
use crate::lsp::protocol::{LspCompletionItem, LspHoverInfo};

/// Manages the sleek dark Autocomplete and syntax-colored Hover popovers anchored to the active editor.
#[derive(Clone)]
pub struct LspPopovers {
    completion_popover: gtk4::Popover,
    completion_list: gtk4::ListBox,
    completion_items: Rc<RefCell<Vec<LspCompletionItem>>>,
    completion_tab: Rc<RefCell<Option<EditorTab>>>,
    hover_popover: gtk4::Popover,
    hover_label: gtk4::Label,
    hover_view: Rc<RefCell<Option<sourceview5::View>>>,
    completion_view: Rc<RefCell<Option<sourceview5::View>>>,
}

impl Default for LspPopovers {
    fn default() -> Self {
        Self::new()
    }
}

impl LspPopovers {
    pub fn new() -> Self {
        // === Autocomplete Popover ===
        let completion_list = gtk4::ListBox::new();
        completion_list.add_css_class("codein-lsp-list");
        completion_list.set_selection_mode(gtk4::SelectionMode::Single);
        completion_list.set_activate_on_single_click(true);

        let comp_scroll = gtk4::ScrolledWindow::builder()
            .min_content_width(320)
            .max_content_width(520)
            .min_content_height(40)
            .max_content_height(260)
            .propagate_natural_height(true)
            .propagate_natural_width(true)
            .hscrollbar_policy(gtk4::PolicyType::Never)
            .child(&completion_list)
            .build();

        let completion_popover = gtk4::Popover::new();
        completion_popover.add_css_class("codein-lsp-popover");
        completion_popover.set_has_arrow(false);
        completion_popover.set_autohide(false);
        completion_popover.set_can_focus(false);
        completion_popover.set_position(gtk4::PositionType::Bottom);
        completion_popover.set_child(Some(&comp_scroll));

        // === Syntax-Colored Hover / Quick Info Popover ===
        let hover_label = gtk4::Label::new(None);
        hover_label.add_css_class("codein-lsp-hover-text");
        hover_label.set_use_markup(true);
        hover_label.set_xalign(0.0);
        hover_label.set_wrap(true);
        hover_label.set_wrap_mode(pango::WrapMode::WordChar);
        hover_label.set_max_width_chars(72);
        hover_label.set_selectable(true);

        let hover_scroll = gtk4::ScrolledWindow::builder()
            .max_content_width(580)
            .max_content_height(280)
            .propagate_natural_width(true)
            .propagate_natural_height(true)
            .hscrollbar_policy(gtk4::PolicyType::Automatic)
            .child(&hover_label)
            .build();

        let hover_popover = gtk4::Popover::new();
        hover_popover.add_css_class("codein-lsp-popover");
        hover_popover.set_has_arrow(true);
        hover_popover.set_autohide(false);
        hover_popover.set_can_focus(false);
        hover_popover.set_position(gtk4::PositionType::Top);
        hover_popover.set_child(Some(&hover_scroll));

        let popovers = Self {
            completion_popover,
            completion_list: completion_list.clone(),
            completion_items: Rc::new(RefCell::new(Vec::new())),
            completion_tab: Rc::new(RefCell::new(None)),
            hover_popover,
            hover_label,
            hover_view: Rc::new(RefCell::new(None)),
            completion_view: Rc::new(RefCell::new(None)),
        };

        // Clicking an autocomplete row accepts it immediately.
        {
            let p = popovers.clone();
            completion_list.connect_row_activated(move |_, row| {
                let idx = row.index();
                if idx >= 0 {
                    p.accept_index(idx as usize);
                }
            });
        }

        popovers
    }

    /// Shows the autocomplete popover anchored right below the cursor of `tab`.
    pub fn show_completions(&self, tab: &EditorTab, items: Vec<LspCompletionItem>) {
        if items.is_empty() {
            self.hide_completions();
            return;
        }

        self.hide_hover();
        attach_popover_to_view(&self.completion_popover, &self.completion_view, &tab.view);

        while let Some(child) = self.completion_list.first_child() {
            self.completion_list.remove(&child);
        }

        for item in &items {
            let row = gtk4::Box::new(gtk4::Orientation::Horizontal, 8);
            row.set_margin_start(4);
            row.set_margin_end(6);

            let badge = gtk4::Label::new(Some(item.kind.badge()));
            badge.add_css_class("lsp-kind-badge");
            badge.add_css_class(item.kind.css_class());
            badge.set_width_chars(3);
            badge.set_xalign(0.5);

            let label = gtk4::Label::new(Some(&item.label));
            label.add_css_class("codein-lsp-label");
            label.set_xalign(0.0);
            label.set_ellipsize(pango::EllipsizeMode::End);

            row.append(&badge);
            row.append(&label);

            if let Some(detail) = &item.detail {
                let detail_lbl = gtk4::Label::new(Some(detail));
                detail_lbl.add_css_class("codein-lsp-detail");
                detail_lbl.set_xalign(1.0);
                detail_lbl.set_hexpand(true);
                detail_lbl.set_ellipsize(pango::EllipsizeMode::End);
                detail_lbl.set_width_chars(1);
                row.append(&detail_lbl);
            }

            self.completion_list.append(&row);
        }

        *self.completion_items.borrow_mut() = items;
        *self.completion_tab.borrow_mut() = Some(tab.clone());

        if let Some(first_row) = self.completion_list.row_at_index(0) {
            self.completion_list.select_row(Some(&first_row));
        }

        let rect = cursor_widget_rect(tab);
        self.completion_popover.set_pointing_to(Some(&rect));
        self.completion_popover.popup();
    }

    /// Shows syntax-highlighted hover type signature & docs anchored at `anchor_pos`
    /// (for Alt+Hover) or at the typing cursor when `anchor_pos` is `None` (`Ctrl+Shift+H`).
    pub fn show_hover_at(
        &self,
        tab: &EditorTab,
        info: &LspHoverInfo,
        anchor_pos: Option<(u32, u32)>,
    ) {
        self.hide_completions();
        attach_popover_to_view(&self.hover_popover, &self.hover_view, &tab.view);
        let markup = format_hover_pango_markup(&info.contents);
        self.hover_label.set_markup(&markup);
        let rect = anchor_pos
            .and_then(|(line, col)| tab.iter_widget_rect(line, col))
            .unwrap_or_else(|| cursor_widget_rect(tab));
        self.hover_popover.set_pointing_to(Some(&rect));
        self.hover_popover.popup();
    }

    pub fn is_completion_visible(&self) -> bool {
        self.completion_popover.is_visible()
    }

    pub fn is_hover_visible(&self) -> bool {
        self.hover_popover.is_visible()
    }

    pub fn hide_completions(&self) {
        if self.completion_popover.is_visible() {
            self.completion_popover.popdown();
        }
        self.completion_items.borrow_mut().clear();
        *self.completion_tab.borrow_mut() = None;
    }

    pub fn hide_hover(&self) {
        if self.hover_popover.is_visible() {
            self.hover_popover.popdown();
        }
    }

    pub fn hide_all(&self) {
        self.hide_completions();
        self.hide_hover();
    }

    /// Safely detaches popovers before a tab view is destroyed so GTK4 never logs orphan warnings.
    pub fn detach_from_view(&self, view: &sourceview5::View) {
        if self.completion_view.borrow().as_ref() == Some(view) {
            self.hide_completions();
            if self.completion_popover.parent().is_some() {
                self.completion_popover.unparent();
            }
            *self.completion_view.borrow_mut() = None;
        }
        if self.hover_view.borrow().as_ref() == Some(view) {
            self.hide_hover();
            if self.hover_popover.parent().is_some() {
                self.hover_popover.unparent();
            }
            *self.hover_view.borrow_mut() = None;
        }
    }

    /// Handles keyboard navigation (`Up`, `Down`, `Enter`, `Tab`, `Esc`) while a popover is open.
    /// Returns `true` if the key press was consumed.
    pub fn handle_key(&self, key: gdk::Key) -> bool {
        if self.is_completion_visible() {
            match key {
                gdk::Key::Down => {
                    self.move_selection(1);
                    return true;
                }
                gdk::Key::Up => {
                    self.move_selection(-1);
                    return true;
                }
                gdk::Key::Return | gdk::Key::KP_Enter | gdk::Key::Tab => {
                    let idx = self
                        .completion_list
                        .selected_row()
                        .map(|r| r.index().max(0) as usize)
                        .unwrap_or(0);
                    self.accept_index(idx);
                    return true;
                }
                gdk::Key::Escape => {
                    self.hide_completions();
                    return true;
                }
                _ => {}
            }
        }

        if self.is_hover_visible() && key == gdk::Key::Escape {
            self.hide_hover();
            return true;
        }

        false
    }

    fn move_selection(&self, delta: i32) {
        let len = self.completion_items.borrow().len() as i32;
        if len <= 0 {
            return;
        }
        let current = self
            .completion_list
            .selected_row()
            .map(|r| r.index())
            .unwrap_or(0);
        let next = (current + delta).rem_euclid(len);
        if let Some(row) = self.completion_list.row_at_index(next) {
            self.completion_list.select_row(Some(&row));
            row.grab_focus();
            if let Some(tab) = self.completion_tab.borrow().clone() {
                tab.focus();
            }
        }
    }

    fn accept_index(&self, idx: usize) {
        let insert_text = self
            .completion_items
            .borrow()
            .get(idx)
            .map(|item| item.insert_text.clone());
        let tab = self.completion_tab.borrow().clone();
        self.hide_completions();

        if let (Some(tab), Some(text)) = (tab, insert_text) {
            tab.insert_completion(&text);
            tab.focus();
        }
    }
}

/// Converts `clangd` Markdown/plaintext hover output into vivid, syntax-highlighted Pango markup.
pub fn format_hover_pango_markup(raw: &str) -> String {
    let mut out_lines: Vec<String> = Vec::new();
    let mut in_code_block = false;
    let mut is_first_non_empty = true;

    for raw_line in raw.lines() {
        let trimmed = raw_line.trim();
        if trimmed.starts_with("```") {
            in_code_block = !in_code_block;
            continue;
        }
        if !in_code_block && (trimmed == "---" || trimmed == "***" || trimmed == "___") {
            out_lines.push("<span foreground=\"#4B5563\">──────────────────────</span>".to_string());
            continue;
        }
        if trimmed.is_empty() {
            if !out_lines.is_empty()
                && !out_lines.last().map(|l| l.is_empty()).unwrap_or(false)
            {
                out_lines.push(String::new());
            }
            continue;
        }

        if in_code_block {
            out_lines.push(highlight_cpp_line(raw_line));
            is_first_non_empty = false;
            continue;
        }

        // Clean heading prefix (`### `) that clangd sometimes emits in markdown mode.
        let clean_header = trimmed.trim_start_matches('#').trim();

        if is_first_non_empty {
            is_first_non_empty = false;
            if let Some(colored) = format_symbol_header_line(clean_header) {
                out_lines.push(colored);
                continue;
            }
        }

        // Metadata lines emitted by clangd (`Type: int`, `Value = 2`, `→ int`, `Parameters:`, `- ...`)
        if let Some(colored) = format_metadata_line(trimmed) {
            out_lines.push(colored);
            continue;
        }

        // Standalone code declaration lines outside markdown fences (e.g. `// In main`, `int teste = 2`).
        if trimmed.starts_with("//") || trimmed.starts_with("/*") || looks_like_cpp_decl(trimmed) {
            out_lines.push(highlight_cpp_line(raw_line));
            continue;
        }

        // General documentation prose with inline `code` spans highlighted.
        out_lines.push(format_inline_code_prose(trimmed));
    }

    while out_lines.last().map(|l| l.is_empty()).unwrap_or(false) {
        out_lines.pop();
    }

    out_lines.join("\n")
}

fn format_symbol_header_line(line: &str) -> Option<String> {
    let prefixes: &[(&str, &str)] = &[
        ("local variable ", "#9CDCFE"),
        ("global variable ", "#9CDCFE"),
        ("static variable ", "#9CDCFE"),
        ("variable ", "#9CDCFE"),
        ("parameter ", "#9CDCFE"),
        ("field ", "#9CDCFE"),
        ("instance-method ", "#DCDCAA"),
        ("static-method ", "#DCDCAA"),
        ("method ", "#DCDCAA"),
        ("function ", "#DCDCAA"),
        ("constructor ", "#DCDCAA"),
        ("destructor ", "#DCDCAA"),
        ("type-alias ", "#4EC9B0"),
        ("typedef ", "#4EC9B0"),
        ("struct ", "#4EC9B0"),
        ("class ", "#4EC9B0"),
        ("union ", "#4EC9B0"),
        ("enum ", "#4EC9B0"),
        ("namespace ", "#4EC9B0"),
        ("macro ", "#CE9178"),
        ("enumerator ", "#B5CEA8"),
    ];

    for &(prefix, name_color) in prefixes {
        if let Some(rest) = line.strip_prefix(prefix) {
            let kind = prefix.trim();
            let clean_name = rest.trim().trim_matches('`');
            return Some(format!(
                "<span foreground=\"#C586C0\" weight=\"bold\">{}</span> <span foreground=\"{name_color}\" weight=\"bold\">{}</span>",
                esc(kind),
                esc(clean_name)
            ));
        }
    }
    None
}

fn format_metadata_line(trimmed: &str) -> Option<String> {
    for label in [
        "Type:",
        "Returns:",
        "Size:",
        "Align:",
        "Offset:",
        "Passed as:",
        "Declared in:",
    ] {
        if let Some(rest) = trimmed.strip_prefix(label) {
            let val = rest.trim().trim_matches('`');
            return Some(format!(
                "<span foreground=\"#8FA1B8\" weight=\"bold\">{}</span> {}",
                esc(label),
                highlight_cpp_line(val)
            ));
        }
    }

    if let Some(rest) = trimmed.strip_prefix("Value =") {
        let val = rest.trim().trim_matches('`');
        return Some(format!(
            "<span foreground=\"#8FA1B8\" weight=\"bold\">Value</span> <span foreground=\"#8FA1B8\">=</span> {}",
            highlight_cpp_line(val)
        ));
    }

    if let Some(rest) = trimmed.strip_prefix("→") {
        let val = rest.trim().trim_matches('`');
        return Some(format!(
            "<span foreground=\"#C586C0\" weight=\"bold\">→</span> {}",
            highlight_cpp_line(val)
        ));
    }

    if trimmed == "Parameters:" || trimmed == "Template Parameters:" {
        return Some(format!(
            "<span foreground=\"#8FA1B8\" weight=\"bold\">{}</span>",
            esc(trimmed)
        ));
    }

    if let Some(rest) = trimmed.strip_prefix("- ") {
        let clean = rest.trim().trim_matches('`');
        return Some(format!(
            "<span foreground=\"#6B7280\">•</span> {}",
            highlight_cpp_line(clean)
        ));
    }

    None
}

fn looks_like_cpp_decl(trimmed: &str) -> bool {
    let first_word = trimmed
        .split(|c: char| !c.is_ascii_alphanumeric() && c != '_')
        .next()
        .unwrap_or("");
    is_cpp_type_or_keyword(first_word)
}

fn format_inline_code_prose(line: &str) -> String {
    let mut out = String::new();
    let mut rest = line;
    while let Some(open) = rest.find('`') {
        out.push_str(&esc(&rest[..open]));
        let after = &rest[open + 1..];
        if let Some(close) = after.find('`') {
            let code = &after[..close];
            out.push_str(&format!(
                "<span foreground=\"#9CDCFE\">{}</span>",
                esc(code)
            ));
            rest = &after[close + 1..];
        } else {
            out.push_str(&esc(after));
            rest = "";
            break;
        }
    }
    if !rest.is_empty() {
        out.push_str(&esc(rest));
    }
    out
}

/// Lightweight C/C++ syntax highlighter producing safe escaped Pango markup.
fn highlight_cpp_line(line: &str) -> String {
    let bytes = line.as_bytes();
    let mut out = String::with_capacity(line.len() * 2);
    let mut i = 0;

    while i < bytes.len() {
        // Line comment `// ...`
        if i + 1 < bytes.len() && bytes[i] == b'/' && bytes[i + 1] == b'/' {
            out.push_str(&format!(
                "<span foreground=\"#6A9955\" style=\"italic\">{}</span>",
                esc(&line[i..])
            ));
            break;
        }

        // Block comment `/* ... */`
        if i + 1 < bytes.len() && bytes[i] == b'/' && bytes[i + 1] == b'*' {
            let end = line[i + 2..]
                .find("*/")
                .map(|rel| i + 2 + rel + 2)
                .unwrap_or(line.len());
            out.push_str(&format!(
                "<span foreground=\"#6A9955\" style=\"italic\">{}</span>",
                esc(&line[i..end])
            ));
            i = end;
            continue;
        }

        // String or char literal
        if bytes[i] == b'"' || bytes[i] == b'\'' {
            let quote = bytes[i];
            let start = i;
            i += 1;
            while i < bytes.len() {
                if bytes[i] == b'\\' && i + 1 < bytes.len() {
                    i += 2;
                    continue;
                }
                if bytes[i] == quote {
                    i += 1;
                    break;
                }
                i += 1;
            }
            out.push_str(&format!(
                "<span foreground=\"#CE9178\">{}</span>",
                esc(&line[start..i])
            ));
            continue;
        }

        // Preprocessor directive (`#define`, `#include`, etc.)
        if bytes[i] == b'#' {
            let start = i;
            i += 1;
            while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                i += 1;
            }
            out.push_str(&format!(
                "<span foreground=\"#C586C0\" weight=\"bold\">{}</span>",
                esc(&line[start..i])
            ));
            continue;
        }

        // Numeric literal
        if bytes[i].is_ascii_digit() {
            let start = i;
            i += 1;
            while i < bytes.len()
                && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'.' || bytes[i] == b'\'')
            {
                i += 1;
            }
            out.push_str(&format!(
                "<span foreground=\"#B5CEA8\">{}</span>",
                esc(&line[start..i])
            ));
            continue;
        }

        // Identifier / keyword / type / function
        if bytes[i].is_ascii_alphabetic() || bytes[i] == b'_' {
            let start = i;
            i += 1;
            while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                i += 1;
            }
            let tok = &line[start..i];
            let next_non_ws = line[i..].trim_start().as_bytes().first().copied();

            if is_cpp_keyword(tok) {
                out.push_str(&format!(
                    "<span foreground=\"#569CD6\" weight=\"bold\">{}</span>",
                    esc(tok)
                ));
            } else if is_cpp_builtin_type(tok) {
                out.push_str(&format!(
                    "<span foreground=\"#4EC9B0\">{}</span>",
                    esc(tok)
                ));
            } else if next_non_ws == Some(b'(') {
                out.push_str(&format!(
                    "<span foreground=\"#DCDCAA\">{}</span>",
                    esc(tok)
                ));
            } else if tok == "std" || next_non_ws == Some(b':') {
                out.push_str(&format!(
                    "<span foreground=\"#4EC9B0\">{}</span>",
                    esc(tok)
                ));
            } else {
                out.push_str(&format!(
                    "<span foreground=\"#9CDCFE\">{}</span>",
                    esc(tok)
                ));
            }
            continue;
        }

        // Single punctuation / operator / UTF-8 char
        let ch = line[i..].chars().next().unwrap_or(' ');
        let mut buf = [0u8; 4];
        let s = ch.encode_utf8(&mut buf);
        out.push_str(&esc(s));
        i += ch.len_utf8();
    }

    out
}

fn is_cpp_type_or_keyword(tok: &str) -> bool {
    is_cpp_keyword(tok) || is_cpp_builtin_type(tok) || tok == "std"
}

fn is_cpp_keyword(tok: &str) -> bool {
    matches!(
        tok,
        "const"
            | "constexpr"
            | "static"
            | "extern"
            | "inline"
            | "virtual"
            | "override"
            | "final"
            | "struct"
            | "class"
            | "enum"
            | "union"
            | "typedef"
            | "using"
            | "namespace"
            | "template"
            | "typename"
            | "auto"
            | "return"
            | "volatile"
            | "mutable"
            | "noexcept"
            | "explicit"
            | "public"
            | "private"
            | "protected"
            | "true"
            | "false"
            | "nullptr"
            | "NULL"
            | "restrict"
            | "__restrict"
            | "unsigned"
            | "signed"
            | "long"
            | "short"
    )
}

fn is_cpp_builtin_type(tok: &str) -> bool {
    matches!(
        tok,
        "void"
            | "bool"
            | "char"
            | "wchar_t"
            | "char8_t"
            | "char16_t"
            | "char32_t"
            | "int"
            | "float"
            | "double"
            | "size_t"
            | "ssize_t"
            | "ptrdiff_t"
            | "int8_t"
            | "int16_t"
            | "int32_t"
            | "int64_t"
            | "uint8_t"
            | "uint16_t"
            | "uint32_t"
            | "uint64_t"
            | "FILE"
            | "string"
            | "vector"
    )
}

fn esc(text: &str) -> String {
    glib::markup_escape_text(text).to_string()
}

fn attach_popover_to_view(
    popover: &gtk4::Popover,
    slot: &RefCell<Option<sourceview5::View>>,
    view: &sourceview5::View,
) {
    let needs_reparent = slot.borrow().as_ref() != Some(view);
    if needs_reparent {
        if popover.is_visible() {
            popover.popdown();
        }
        if popover.parent().is_some() {
            popover.unparent();
        }
        popover.set_parent(view);
        *slot.borrow_mut() = Some(view.clone());
    }
}

fn cursor_widget_rect(tab: &EditorTab) -> gdk::Rectangle {
    let mark = tab.buffer.get_insert();
    let iter = tab.buffer.iter_at_mark(&mark);
    let buf_rect = tab.view.iter_location(&iter);
    let (wx, wy) = tab.view.buffer_to_window_coords(
        gtk4::TextWindowType::Widget,
        buf_rect.x(),
        buf_rect.y(),
    );
    gdk::Rectangle::new(wx, wy, buf_rect.width().max(2), buf_rect.height().max(18))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_clangd_hover_with_vivid_pango_colors_and_safe_xml_escaping() {
        let raw = "### variable `teste`\n---\nType: `int`\nValue = `2`\n---\n```cpp\n// In main\nstd::vector<int>& ref = v;\nint teste = 2;\n```";
        let markup = format_hover_pango_markup(raw);
        assert!(markup.contains("#C586C0")); // kind purple
        assert!(markup.contains("#9CDCFE")); // variable cyan
        assert!(markup.contains("#4EC9B0")); // type teal
        assert!(markup.contains("#B5CEA8")); // number mint
        assert!(markup.contains("#6A9955")); // comment green
        assert!(markup.contains("&lt;")); // `<int>` safely escaped
        assert!(markup.contains("&amp;")); // `&` safely escaped
        assert!(!markup.contains("```"));
    }
}
