use gtk4::prelude::*;
use sourceview5::prelude::*;

use crate::app::icons::{BREAKPOINT_ICON_NAME, DEBUG_ARROW_ICON_NAME};
use crate::app::theme::parse_rgba;

pub const BREAKPOINT_CATEGORY: &str = "codein-breakpoint";
pub const DEBUG_LINE_CATEGORY: &str = "codein-debug-line";

/// Configures GtkSourceView 5 gutter mark attributes for clickable breakpoints and active debug line.
pub fn configure_editor_gutter(view: &sourceview5::View) {
    let bp_attrs = sourceview5::MarkAttributes::new();
    bp_attrs.set_icon_name(BREAKPOINT_ICON_NAME);
    bp_attrs.set_background(&parse_rgba("rgba(229, 72, 77, 0.14)"));
    view.set_mark_attributes(BREAKPOINT_CATEGORY, &bp_attrs, 10);

    let line_attrs = sourceview5::MarkAttributes::new();
    line_attrs.set_icon_name(DEBUG_ARROW_ICON_NAME);
    line_attrs.set_background(&parse_rgba("rgba(242, 184, 36, 0.24)"));
    view.set_mark_attributes(DEBUG_LINE_CATEGORY, &line_attrs, 20);

    view.set_show_line_marks(true);
}

/// Toggles a breakpoint mark at a 1-indexed `line`. Returns `true` if added, `false` if removed.
pub fn toggle_breakpoint_on_buffer(buffer: &sourceview5::Buffer, line_1: u32) -> bool {
    let line_count = buffer.line_count().max(1);
    let zero_line = line_1.saturating_sub(1).min((line_count - 1) as u32) as i32;
    let Some(iter) = buffer.iter_at_line(zero_line) else {
        return false;
    };

    let existing = buffer.source_marks_at_line(zero_line, Some(BREAKPOINT_CATEGORY));
    if !existing.is_empty() {
        let mut line_end = iter;
        if !line_end.ends_line() {
            line_end.forward_to_line_end();
        }
        buffer.remove_source_marks(&iter, &line_end, Some(BREAKPOINT_CATEGORY));
        false
    } else {
        buffer.create_source_mark(None, BREAKPOINT_CATEGORY, &iter);
        true
    }
}

/// Collects all 1-indexed line numbers currently marked with breakpoints in `buffer`.
pub fn collect_buffer_breakpoints(buffer: &sourceview5::Buffer) -> Vec<u32> {
    let mut lines = Vec::new();
    let total = buffer.line_count();
    for zero_line in 0..total {
        if !buffer
            .source_marks_at_line(zero_line, Some(BREAKPOINT_CATEGORY))
            .is_empty()
        {
            lines.push((zero_line + 1) as u32);
        }
    }
    lines
}

/// Clears any active debug-line pointer mark from `buffer`.
pub fn clear_debug_line_mark(buffer: &sourceview5::Buffer) {
    let start = buffer.start_iter();
    let end = buffer.end_iter();
    buffer.remove_source_marks(&start, &end, Some(DEBUG_LINE_CATEGORY));
}

/// Places the golden execution arrow and line highlight on 1-indexed `line_1`.
pub fn set_debug_line_mark(buffer: &sourceview5::Buffer, line_1: u32) {
    clear_debug_line_mark(buffer);
    let line_count = buffer.line_count().max(1);
    let zero_line = line_1.saturating_sub(1).min((line_count - 1) as u32) as i32;
    if let Some(iter) = buffer.iter_at_line(zero_line) {
        buffer.create_source_mark(None, DEBUG_LINE_CATEGORY, &iter);
    }
}
