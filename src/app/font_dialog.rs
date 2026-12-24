use std::collections::BTreeSet;
use std::process::Command;
use std::rc::Rc;

use gtk4::prelude::*;

use crate::app::settings::{DEFAULT_FONT_FAMILY, DEFAULT_FONT_SIZE, MAX_FONT_SIZE, MIN_FONT_SIZE};

/// Detected monospace font preferences edited via the Editor Font & Zoom dialog.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FontAppearance {
    pub font_family: String,
    pub font_size: u32,
    pub enable_ligatures: bool,
}

/// Discovers installed monospace fonts on the Linux host via `fc-list`, with a curated fallback.
pub fn discover_monospace_fonts() -> Vec<String> {
    let mut set = BTreeSet::new();

    if let Ok(output) = Command::new("fc-list")
        .args([":spacing=100", "family"])
        .output()
        && output.status.success()
    {
        let text = String::from_utf8_lossy(&output.stdout);
        for line in text.lines() {
            for part in line.split(',') {
                let clean = part.trim();
                if !clean.is_empty() {
                    set.insert(clean.to_string());
                }
            }
        }
    }

    if set.is_empty() {
        for fallback in [
            "Cascadia Mono",
            "Source Code Pro",
            "Adwaita Mono",
            "Liberation Mono",
            "DejaVu Sans Mono",
            "Noto Sans Mono",
            "JetBrains Mono",
            "Fira Code",
            "Monospace",
        ] {
            set.insert(fallback.to_string());
        }
    } else {
        // Always offer "Cascadia Mono" as default option (falls back cleanly to ligature-free Cascadia Code).
        set.insert(DEFAULT_FONT_FAMILY.to_string());
    }

    set.into_iter().collect()
}

/// Opens the Editor Font & Zoom Settings dialog with live preview.
pub fn show_font_settings_dialog(
    parent: &gtk4::ApplicationWindow,
    current: FontAppearance,
    on_apply: Rc<dyn Fn(FontAppearance)>,
) {
    let dialog = gtk4::Window::builder()
        .title("Editor Font & Zoom")
        .transient_for(parent)
        .modal(true)
        .resizable(false)
        .default_width(500)
        .build();
    dialog.add_css_class("codein-window");
    dialog.add_css_class("codein-dialog");

    let root = gtk4::Box::new(gtk4::Orientation::Vertical, 12);
    root.set_margin_start(20);
    root.set_margin_end(20);
    root.set_margin_top(18);
    root.set_margin_bottom(18);

    let title = gtk4::Label::new(Some("Editor Font & Zoom"));
    title.add_css_class("codein-dialog-title");
    title.set_xalign(0.0);
    root.append(&title);

    let mut fonts = discover_monospace_fonts();
    if !fonts.iter().any(|f| f == &current.font_family) && !current.font_family.trim().is_empty() {
        fonts.insert(0, current.font_family.clone());
    }
    let font_refs: Vec<&str> = fonts.iter().map(String::as_str).collect();
    let initial_idx = fonts
        .iter()
        .position(|f| f == &current.font_family)
        .unwrap_or(0) as u32;

    let grid = gtk4::Grid::new();
    grid.set_row_spacing(10);
    grid.set_column_spacing(12);

    let font_dd = gtk4::DropDown::from_strings(&font_refs);
    font_dd.set_selected(initial_idx);
    font_dd.set_hexpand(true);

    let size_row = gtk4::Box::new(gtk4::Orientation::Horizontal, 6);
    let size_spin =
        gtk4::SpinButton::with_range(MIN_FONT_SIZE as f64, MAX_FONT_SIZE as f64, 1.0);
    size_spin.set_value(current.font_size.clamp(MIN_FONT_SIZE, MAX_FONT_SIZE) as f64);

    let zoom_out_btn = gtk4::Button::with_label("−");
    zoom_out_btn.set_tooltip_text(Some("Zoom Out (Ctrl+-)"));
    let zoom_in_btn = gtk4::Button::with_label("+");
    zoom_in_btn.set_tooltip_text(Some("Zoom In (Ctrl+=)"));
    let reset_size_btn = gtk4::Button::with_label("Reset (16px)");
    reset_size_btn.set_tooltip_text(Some("Reset Zoom (Ctrl+0)"));

    size_row.append(&size_spin);
    size_row.append(&zoom_out_btn);
    size_row.append(&zoom_in_btn);
    size_row.append(&reset_size_btn);

    let ligatures_chk = gtk4::CheckButton::with_label(
        "Enable programming ligatures (off keeps ->, !=, <= as exact ASCII characters)",
    );
    ligatures_chk.set_active(current.enable_ligatures);

    attach_row(&grid, 0, "Font Family", &font_dd);
    attach_row(&grid, 1, "Font Size (px)", &size_row);
    grid.attach(&ligatures_chk, 0, 2, 2, 1);
    root.append(&grid);

    // Live preview box showing exact ASCII operators like `->`, `!=`, `<=`.
    let preview_buf = gtk4::TextBuffer::new(None);
    preview_buf.set_text(
        "int main()\n{\n    auto *ptr = &value;\n    if (ptr != nullptr && ptr->count <= 10)\n        return 0;\n}",
    );
    let preview_view = gtk4::TextView::with_buffer(&preview_buf);
    preview_view.add_css_class("codein-editor-view");
    preview_view.set_editable(false);
    preview_view.set_cursor_visible(false);
    preview_view.set_left_margin(10);
    preview_view.set_right_margin(10);
    preview_view.set_top_margin(8);
    preview_view.set_bottom_margin(8);

    let preview_frame = gtk4::ScrolledWindow::builder()
        .min_content_height(115)
        .child(&preview_view)
        .build();
    root.append(&preview_frame);

    let shortcut_hint = gtk4::Label::new(Some(
        "VS Code Zoom shortcuts (scales both code and UI menus): Ctrl+= or Ctrl++ (Zoom In), Ctrl+- (Zoom Out), Ctrl+0 (Reset).",
    ));
    shortcut_hint.add_css_class("codein-muted");
    shortcut_hint.set_xalign(0.0);
    shortcut_hint.set_wrap(true);
    root.append(&shortcut_hint);

    // Live-apply changes immediately so the user sees the real IDE & preview update.
    let fonts_rc = Rc::new(fonts);
    let apply_now: Rc<dyn Fn()> = {
        let font_dd = font_dd.clone();
        let size_spin = size_spin.clone();
        let ligatures_chk = ligatures_chk.clone();
        let fonts_rc = fonts_rc.clone();
        let on_apply = on_apply.clone();
        Rc::new(move || {
            let family = fonts_rc
                .get(font_dd.selected() as usize)
                .cloned()
                .unwrap_or_else(|| DEFAULT_FONT_FAMILY.to_string());
            let size = size_spin
                .value_as_int()
                .clamp(MIN_FONT_SIZE as i32, MAX_FONT_SIZE as i32) as u32;
            on_apply(FontAppearance {
                font_family: family,
                font_size: size,
                enable_ligatures: ligatures_chk.is_active(),
            });
        })
    };

    {
        let f = apply_now.clone();
        font_dd.connect_selected_notify(move |_| f());
    }
    {
        let f = apply_now.clone();
        size_spin.connect_value_changed(move |_| f());
    }
    {
        let f = apply_now.clone();
        ligatures_chk.connect_toggled(move |_| f());
    }
    {
        let spin = size_spin.clone();
        zoom_out_btn.connect_clicked(move |_| {
            spin.set_value((spin.value() - 1.0).max(MIN_FONT_SIZE as f64));
        });
    }
    {
        let spin = size_spin.clone();
        zoom_in_btn.connect_clicked(move |_| {
            spin.set_value((spin.value() + 1.0).min(MAX_FONT_SIZE as f64));
        });
    }
    {
        let spin = size_spin.clone();
        reset_size_btn.connect_clicked(move |_| {
            spin.set_value(DEFAULT_FONT_SIZE as f64);
        });
    }

    let footer = gtk4::Box::new(gtk4::Orientation::Horizontal, 8);
    footer.set_halign(gtk4::Align::End);
    let done_btn = gtk4::Button::with_label("Done");
    done_btn.add_css_class("codein-primary-btn");
    footer.append(&done_btn);
    root.append(&footer);

    {
        let dlg = dialog.clone();
        done_btn.connect_clicked(move |_| dlg.close());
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
