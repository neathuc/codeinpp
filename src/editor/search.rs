use std::cell::RefCell;
use std::rc::Rc;

use gtk4::gdk;
use gtk4::prelude::*;
use sourceview5::prelude::*;

type ActiveBufferProvider = Rc<dyn Fn() -> Option<(sourceview5::View, sourceview5::Buffer)>>;

/// Inline Find & Replace bar attached above the editor tabs.
#[derive(Clone)]
pub struct SearchBar {
    pub root: gtk4::Box,
    find_entry: gtk4::Entry,
    replace_row: gtk4::Box,
    replace_entry: gtk4::Entry,
    status_label: gtk4::Label,
    search_settings: sourceview5::SearchSettings,
    current_context: Rc<RefCell<Option<sourceview5::SearchContext>>>,
    get_active: ActiveBufferProvider,
}

impl SearchBar {
    pub fn new(get_active: ActiveBufferProvider) -> Self {
        let root = gtk4::Box::new(gtk4::Orientation::Vertical, 6);
        root.add_css_class("codein-search-bar");
        root.set_visible(false);

        let search_settings = sourceview5::SearchSettings::new();
        search_settings.set_wrap_around(true);
        search_settings.set_case_sensitive(false);

        // Top row: Find entry + Prev/Next icon buttons + Match Case + Match count + Close.
        let find_row = gtk4::Box::new(gtk4::Orientation::Horizontal, 6);

        let find_entry = gtk4::Entry::builder()
            .placeholder_text("Find in file...")
            .width_chars(26)
            .build();

        let prev_btn = gtk4::Button::from_icon_name("go-up-symbolic");
        prev_btn.set_tooltip_text(Some("Previous Match"));
        let next_btn = gtk4::Button::from_icon_name("go-down-symbolic");
        next_btn.set_tooltip_text(Some("Next Match"));

        let case_toggle = gtk4::ToggleButton::with_label("Aa");
        case_toggle.set_tooltip_text(Some("Match Case"));

        let status_label = gtk4::Label::new(Some(""));
        status_label.add_css_class("codein-muted");
        status_label.set_hexpand(true);
        status_label.set_xalign(0.0);

        let close_btn = gtk4::Button::from_icon_name("window-close-symbolic");
        close_btn.add_css_class("codein-tab-close");
        close_btn.set_tooltip_text(Some("Close (Esc)"));

        find_row.append(&find_entry);
        find_row.append(&prev_btn);
        find_row.append(&next_btn);
        find_row.append(&case_toggle);
        find_row.append(&status_label);
        find_row.append(&close_btn);

        // Second row: Replace entry + Replace / Replace All.
        let replace_row = gtk4::Box::new(gtk4::Orientation::Horizontal, 6);
        replace_row.set_visible(false);

        let replace_entry = gtk4::Entry::builder()
            .placeholder_text("Replace with...")
            .width_chars(26)
            .build();
        let replace_btn = gtk4::Button::with_label("Replace");
        let replace_all_btn = gtk4::Button::with_label("Replace All");

        replace_row.append(&replace_entry);
        replace_row.append(&replace_btn);
        replace_row.append(&replace_all_btn);

        root.append(&find_row);
        root.append(&replace_row);

        let bar = Self {
            root,
            find_entry,
            replace_row,
            replace_entry,
            status_label,
            search_settings,
            current_context: Rc::new(RefCell::new(None)),
            get_active,
        };

        {
            let bar_clone = bar.clone();
            bar.find_entry.connect_changed(move |entry| {
                let query = entry.text();
                if query.is_empty() {
                    bar_clone.search_settings.set_search_text(None);
                    bar_clone.status_label.set_text("");
                } else {
                    bar_clone.search_settings.set_search_text(Some(&query));
                    bar_clone.ensure_context();
                    bar_clone.find_next(false);
                }
            });
        }

        {
            let bar_clone = bar.clone();
            bar.find_entry.connect_activate(move |_| {
                bar_clone.find_next(true);
            });
        }

        {
            let bar_clone = bar.clone();
            next_btn.connect_clicked(move |_| {
                bar_clone.find_next(true);
            });
        }

        {
            let bar_clone = bar.clone();
            prev_btn.connect_clicked(move |_| {
                bar_clone.find_prev();
            });
        }

        {
            let bar_clone = bar.clone();
            case_toggle.connect_toggled(move |btn| {
                bar_clone
                    .search_settings
                    .set_case_sensitive(btn.is_active());
                bar_clone.ensure_context();
                bar_clone.update_match_status();
            });
        }

        {
            let bar_clone = bar.clone();
            replace_btn.connect_clicked(move |_| {
                bar_clone.replace_current();
            });
        }

        {
            let bar_clone = bar.clone();
            replace_all_btn.connect_clicked(move |_| {
                bar_clone.replace_all();
            });
        }

        {
            let bar_clone = bar.clone();
            close_btn.connect_clicked(move |_| {
                bar_clone.hide();
            });
        }

        let key_ctrl = gtk4::EventControllerKey::new();
        {
            let bar_clone = bar.clone();
            key_ctrl.connect_key_pressed(move |_, key, _, _| {
                if key == gdk::Key::Escape {
                    bar_clone.hide();
                    return gtk4::glib::Propagation::Stop;
                }
                gtk4::glib::Propagation::Proceed
            });
        }
        bar.root.add_controller(key_ctrl);

        bar
    }

    pub fn show(&self, with_replace: bool) {
        self.root.set_visible(true);
        self.replace_row.set_visible(with_replace);
        self.ensure_context();

        if let Some((_, buffer)) = (self.get_active)()
            && let Some((start, end)) = buffer.selection_bounds()
        {
            let selected = buffer.text(&start, &end, false);
            if !selected.is_empty() && !selected.contains('\n') {
                self.find_entry.set_text(&selected);
            }
        }

        self.find_entry.grab_focus();
        self.find_entry.select_region(0, -1);
    }

    pub fn hide(&self) {
        self.root.set_visible(false);
        self.search_settings.set_search_text(None);
        self.current_context.borrow_mut().take();
        if let Some((view, _)) = (self.get_active)() {
            view.grab_focus();
        }
    }

    pub fn on_active_tab_changed(&self) {
        if self.root.is_visible() {
            self.current_context.borrow_mut().take();
            self.ensure_context();
            self.update_match_status();
        }
    }

    fn ensure_context(
        &self,
    ) -> Option<(
        sourceview5::View,
        sourceview5::Buffer,
        sourceview5::SearchContext,
    )> {
        let (view, buffer) = (self.get_active)()?;
        let mut guard = self.current_context.borrow_mut();
        let needs_new = match guard.as_ref() {
            Some(ctx) => ctx.buffer() != buffer,
            None => true,
        };
        if needs_new {
            let ctx = sourceview5::SearchContext::new(&buffer, Some(&self.search_settings));
            ctx.set_highlight(true);
            *guard = Some(ctx);
        }
        let ctx = guard.as_ref()?.clone();
        Some((view, buffer, ctx))
    }

    fn find_next(&self, advance_from_selection: bool) {
        let Some((view, buffer, ctx)) = self.ensure_context() else {
            return;
        };
        let start_at = if advance_from_selection {
            buffer
                .selection_bounds()
                .map(|(_, end)| end)
                .unwrap_or_else(|| buffer.iter_at_mark(&buffer.get_insert()))
        } else {
            buffer
                .selection_bounds()
                .map(|(start, _)| start)
                .unwrap_or_else(|| buffer.iter_at_mark(&buffer.get_insert()))
        };

        if let Some((mut m_start, m_end, _wrapped)) = ctx.forward(&start_at) {
            buffer.select_range(&m_start, &m_end);
            view.scroll_to_iter(&mut m_start, 0.2, false, 0.0, 0.0);
        }
        self.update_match_status();
    }

    fn find_prev(&self) {
        let Some((view, buffer, ctx)) = self.ensure_context() else {
            return;
        };
        let start_at = buffer
            .selection_bounds()
            .map(|(start, _)| start)
            .unwrap_or_else(|| buffer.iter_at_mark(&buffer.get_insert()));

        if let Some((mut m_start, m_end, _wrapped)) = ctx.backward(&start_at) {
            buffer.select_range(&m_start, &m_end);
            view.scroll_to_iter(&mut m_start, 0.2, false, 0.0, 0.0);
        }
        self.update_match_status();
    }

    fn replace_current(&self) {
        let Some((_, buffer, ctx)) = self.ensure_context() else {
            return;
        };
        let replacement = self.replace_entry.text();
        if let Some((mut start, mut end)) = buffer.selection_bounds()
            && ctx.replace(&mut start, &mut end, &replacement).is_ok()
        {
            self.find_next(true);
            return;
        }
        self.find_next(false);
    }

    fn replace_all(&self) {
        let Some((_, _, ctx)) = self.ensure_context() else {
            return;
        };
        let replacement = self.replace_entry.text();
        match ctx.replace_all(&replacement) {
            Ok(count) => self
                .status_label
                .set_text(&format!("Replaced {count} occurrence(s)")),
            Err(err) => self.status_label.set_text(&format!("Replace error: {err}")),
        }
    }

    fn update_match_status(&self) {
        let query = self.find_entry.text();
        if query.is_empty() {
            self.status_label.set_text("");
            return;
        }
        let Some((_, _, ctx)) = self.ensure_context() else {
            return;
        };
        let count = ctx.occurrences_count();
        if count < 0 {
            self.status_label.set_text("Searching...");
        } else if count == 0 {
            self.status_label.set_text("No matches");
        } else {
            self.status_label.set_text(&format!("{count} match(es)"));
        }
    }
}
