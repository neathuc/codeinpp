pub mod gutter;
pub mod search;
pub mod tab;

use std::cell::{Cell, RefCell};
use std::fs;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use gtk4::gdk;
use gtk4::prelude::*;
use sourceview5::prelude::ViewExt;

use crate::app::theme::ActiveTheme;
use crate::build::parser::BuildDiagnostic;
use crate::editor::search::SearchBar;
use crate::editor::tab::EditorTab;

type StatusCallback = Rc<dyn Fn()>;
type BreakpointCallback = Rc<dyn Fn(&Path, u32, bool)>;
type TabCallback = Rc<dyn Fn(&EditorTab)>;
type CtrlClickCallback = Rc<dyn Fn(&EditorTab, u32, u32)>;
type MouseMotionCallback = Rc<dyn Fn(&EditorTab, f64, f64, gdk::ModifierType)>;

/// Manages the tabbed GtkSourceView 5 editor area and inline Find & Replace bar.
#[derive(Clone)]
pub struct EditorArea {
    pub root: gtk4::Box,
    notebook: gtk4::Notebook,
    search_bar: SearchBar,
    tabs: Rc<RefCell<Vec<EditorTab>>>,
    next_id: Rc<Cell<u64>>,
    untitled_counter: Rc<Cell<u32>>,
    default_ext: Rc<RefCell<&'static str>>,
    current_theme: Rc<RefCell<ActiveTheme>>,
    on_change: Rc<RefCell<Option<StatusCallback>>>,
    on_breakpoint_toggled: Rc<RefCell<Option<BreakpointCallback>>>,
    on_buffer_edited: Rc<RefCell<Option<TabCallback>>>,
    on_tab_closed: Rc<RefCell<Option<TabCallback>>>,
    on_ctrl_click: Rc<RefCell<Option<CtrlClickCallback>>>,
    on_mouse_motion: Rc<RefCell<Option<MouseMotionCallback>>>,
    on_mouse_leave: Rc<RefCell<Option<TabCallback>>>,
}

impl EditorArea {
    pub fn new(initial_theme: ActiveTheme) -> Self {
        let root = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
        root.add_css_class("codein-editor-container");
        root.set_hexpand(true);
        root.set_vexpand(true);

        let notebook = gtk4::Notebook::new();
        notebook.add_css_class("codein-editor-tabs");
        notebook.set_scrollable(true);
        notebook.set_show_border(false);
        notebook.set_hexpand(true);
        notebook.set_vexpand(true);

        let tabs: Rc<RefCell<Vec<EditorTab>>> = Rc::new(RefCell::new(Vec::new()));
        let tabs_for_search = tabs.clone();
        let nb_for_search = notebook.clone();

        let search_bar = SearchBar::new(Rc::new(move || {
            let page_num = nb_for_search.current_page()?;
            let widget = nb_for_search.nth_page(Some(page_num))?;
            let list = tabs_for_search.borrow();
            let tab = list
                .iter()
                .find(|t| t.root.upcast_ref::<gtk4::Widget>() == &widget)?;
            Some((tab.view.clone(), tab.buffer.clone()))
        }));

        root.append(&search_bar.root);
        root.append(&notebook);

        let area = Self {
            root,
            notebook,
            search_bar,
            tabs,
            next_id: Rc::new(Cell::new(1)),
            untitled_counter: Rc::new(Cell::new(1)),
            default_ext: Rc::new(RefCell::new("cpp")),
            current_theme: Rc::new(RefCell::new(initial_theme)),
            on_change: Rc::new(RefCell::new(None)),
            on_breakpoint_toggled: Rc::new(RefCell::new(None)),
            on_buffer_edited: Rc::new(RefCell::new(None)),
            on_tab_closed: Rc::new(RefCell::new(None)),
            on_ctrl_click: Rc::new(RefCell::new(None)),
            on_mouse_motion: Rc::new(RefCell::new(None)),
            on_mouse_leave: Rc::new(RefCell::new(None)),
        };

        // Compact "+" action button on the right edge of the tab strip.
        let tab_actions = gtk4::Box::new(gtk4::Orientation::Horizontal, 2);
        tab_actions.add_css_class("codein-tab-action-bar");
        tab_actions.set_valign(gtk4::Align::Center);

        let add_tab_btn = gtk4::Button::from_icon_name("list-add-symbolic");
        add_tab_btn.add_css_class("codein-icon-btn");
        add_tab_btn.set_tooltip_text(Some("New Tab (Ctrl+N)"));
        tab_actions.append(&add_tab_btn);
        area.notebook
            .set_action_widget(&tab_actions, gtk4::PackType::End);

        {
            let area_clone = area.clone();
            add_tab_btn.connect_clicked(move |_| {
                area_clone.new_untitled_tab();
            });
        }

        // Notify listeners when the user switches tabs.
        {
            let area_clone = area.clone();
            area.notebook.connect_switch_page(move |_, _, _| {
                let area_idle = area_clone.clone();
                gtk4::glib::idle_add_local_once(move || {
                    area_idle.search_bar.on_active_tab_changed();
                    area_idle.notify_change();
                });
            });
        }

        area
    }

    pub fn set_on_change<F: Fn() + 'static>(&self, callback: F) {
        *self.on_change.borrow_mut() = Some(Rc::new(callback));
    }

    pub fn set_on_breakpoint_toggled<F: Fn(&Path, u32, bool) + 'static>(&self, callback: F) {
        *self.on_breakpoint_toggled.borrow_mut() = Some(Rc::new(callback));
    }

    pub fn set_on_buffer_edited<F: Fn(&EditorTab) + 'static>(&self, callback: F) {
        *self.on_buffer_edited.borrow_mut() = Some(Rc::new(callback));
    }

    pub fn set_on_tab_closed<F: Fn(&EditorTab) + 'static>(&self, callback: F) {
        *self.on_tab_closed.borrow_mut() = Some(Rc::new(callback));
    }

    pub fn set_on_ctrl_click<F: Fn(&EditorTab, u32, u32) + 'static>(&self, callback: F) {
        *self.on_ctrl_click.borrow_mut() = Some(Rc::new(callback));
    }

    pub fn set_on_mouse_motion<F: Fn(&EditorTab, f64, f64, gdk::ModifierType) + 'static>(
        &self,
        callback: F,
    ) {
        *self.on_mouse_motion.borrow_mut() = Some(Rc::new(callback));
    }

    pub fn set_on_mouse_leave<F: Fn(&EditorTab) + 'static>(&self, callback: F) {
        *self.on_mouse_leave.borrow_mut() = Some(Rc::new(callback));
    }

    pub fn clear_all_ctrl_links(&self) {
        for tab in self.tabs.borrow().iter() {
            tab.clear_ctrl_link();
        }
    }

    pub fn open_tabs_cloned(&self) -> Vec<EditorTab> {
        self.tabs.borrow().clone()
    }

    fn emit_mouse_motion(&self, tab: &EditorTab, x: f64, y: f64, state: gdk::ModifierType) {
        let cb = self.on_mouse_motion.borrow().clone();
        if let Some(cb) = cb {
            cb(tab, x, y, state);
        }
    }

    fn emit_mouse_leave(&self, tab: &EditorTab) {
        let cb = self.on_mouse_leave.borrow().clone();
        if let Some(cb) = cb {
            cb(tab);
        }
    }

    fn emit_breakpoint_toggled(&self, path: &Path, line: u32, enabled: bool) {
        let cb = self.on_breakpoint_toggled.borrow().clone();
        if let Some(cb) = cb {
            cb(path, line, enabled);
        }
    }

    fn emit_buffer_edited(&self, tab: &EditorTab) {
        let cb = self.on_buffer_edited.borrow().clone();
        if let Some(cb) = cb {
            cb(tab);
        }
    }

    fn emit_tab_closed(&self, tab: &EditorTab) {
        let cb = self.on_tab_closed.borrow().clone();
        if let Some(cb) = cb {
            cb(tab);
        }
    }

    fn emit_ctrl_click(&self, tab: &EditorTab, line_1: u32, col_1: u32) {
        let cb = self.on_ctrl_click.borrow().clone();
        if let Some(cb) = cb {
            cb(tab, line_1, col_1);
        }
    }

    fn notify_change(&self) {
        let cb = self.on_change.borrow().clone();
        if let Some(cb) = cb {
            cb();
        }
    }

    /// Sets the default extension (`"c"` or `"cpp"`) for newly created untitled tabs.
    pub fn set_default_extension(&self, ext: &'static str) {
        *self.default_ext.borrow_mut() = ext;
    }

    /// Creates a new untitled tab using the active project's default extension and focuses it.
    pub fn new_untitled_tab(&self) -> EditorTab {
        let ext = *self.default_ext.borrow();
        self.new_untitled_tab_with_ext(ext)
    }

    pub fn new_untitled_tab_with_ext(&self, ext: &str) -> EditorTab {
        let num = self.untitled_counter.get();
        self.untitled_counter.set(num + 1);
        let title = format!("untitled_{num}.{ext}");
        self.add_tab(title, None, "")
    }

    /// Creates a tab with explicit title and starter content.
    pub fn new_starter_tab(&self, title: &str, content: &str) -> EditorTab {
        self.add_tab(title.to_string(), None, content)
    }

    /// Opens a file from disk (or focuses its existing tab if already open).
    pub fn open_file(&self, path: &Path) -> Result<EditorTab, String> {
        let canonical = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());

        if let Some(existing) = self
            .tabs
            .borrow()
            .iter()
            .find(|t| t.file_path().as_ref() == Some(&canonical))
            .cloned()
        {
            self.focus_tab_by_id(existing.id);
            return Ok(existing);
        }

        let content = fs::read_to_string(&canonical)
            .map_err(|err| format!("Failed to open '{}': {err}", canonical.display()))?;
        let title = canonical
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("file.cpp")
            .to_string();

        Ok(self.add_tab(title, Some(canonical), &content))
    }

    fn add_tab(
        &self,
        default_title: String,
        file_path: Option<PathBuf>,
        content: &str,
    ) -> EditorTab {
        let id = self.next_id.get();
        self.next_id.set(id + 1);

        let theme = self.current_theme.borrow().clone();
        let tab = EditorTab::new(id, default_title, file_path, content, &theme);

        // Modern tab header: file-type icon + title + symbolic close icon.
        let header = gtk4::Box::new(gtk4::Orientation::Horizontal, 6);
        header.set_valign(gtk4::Align::Center);

        header.append(&tab.icon);
        header.append(&tab.title_label);

        let close_btn = gtk4::Button::from_icon_name("window-close-symbolic");
        close_btn.add_css_class("codein-tab-close");
        close_btn.set_tooltip_text(Some("Close Tab (Ctrl+W)"));
        header.append(&close_btn);

        {
            let area_clone = self.clone();
            close_btn.connect_clicked(move |_| {
                area_clone.close_tab_by_id(id);
            });
        }

        {
            let area_clone = self.clone();
            tab.buffer.connect_cursor_position_notify(move |_| {
                area_clone.notify_change();
            });
        }
        {
            let area_clone = self.clone();
            let tab_clone = tab.clone();
            tab.buffer.connect_changed(move |_| {
                area_clone.notify_change();
                area_clone.emit_buffer_edited(&tab_clone);
            });
        }

        // Ctrl+Click inside the editor triggers LSP Go to Definition at the clicked symbol.
        {
            let area_clone = self.clone();
            let tab_clone = tab.clone();
            let click = gtk4::GestureClick::new();
            click.set_button(1);
            click.connect_released(move |gesture, n_press, x, y| {
                if n_press != 1 {
                    return;
                }
                let state = gesture.current_event_state();
                if !state.contains(gdk::ModifierType::CONTROL_MASK) {
                    return;
                }
                let (bx, by) = tab_clone.view.window_to_buffer_coords(
                    gtk4::TextWindowType::Widget,
                    x as i32,
                    y as i32,
                );
                if let Some(iter) = tab_clone.view.iter_at_location(bx, by) {
                    let line_1 = (iter.line() + 1).max(1) as u32;
                    let col_1 = (iter.line_offset() + 1).max(1) as u32;
                    area_clone.emit_ctrl_click(&tab_clone, line_1, col_1);
                }
            });
            tab.view.add_controller(click);
        }

        // Mouse motion & leave tracking for automatic LSP Hover and Ctrl+Hover symbol link highlight.
        {
            let area_clone = self.clone();
            let tab_clone = tab.clone();
            let motion = gtk4::EventControllerMotion::new();
            motion.connect_motion(move |ctrl, x, y| {
                let state = ctrl.current_event_state();
                area_clone.emit_mouse_motion(&tab_clone, x, y, state);
            });
            let area_leave = self.clone();
            let tab_leave = tab.clone();
            motion.connect_leave(move |_| {
                area_leave.emit_mouse_leave(&tab_leave);
            });
            tab.view.add_controller(motion);
        }

        // Clicking in the left gutter toggles a visual breakpoint on that line.
        {
            let area_clone = self.clone();
            let tab_clone = tab.clone();
            tab.view
                .connect_line_mark_activated(move |_, iter, button, _, _| {
                    if button != 1 {
                        return;
                    }
                    let line_1 = (iter.line() + 1).max(1) as u32;
                    let enabled = tab_clone.toggle_breakpoint_at_line(line_1);
                    if let Some(path) = tab_clone.file_path() {
                        area_clone.emit_breakpoint_toggled(&path, line_1, enabled);
                    }
                });
        }

        let page_index = self.notebook.append_page(&tab.root, Some(&header));
        self.notebook.set_tab_reorderable(&tab.root, true);

        self.tabs.borrow_mut().push(tab.clone());
        self.notebook.set_current_page(Some(page_index));
        tab.focus();
        self.notify_change();
        tab
    }

    pub fn active_tab(&self) -> Option<EditorTab> {
        let page_num = self.notebook.current_page()?;
        let widget = self.notebook.nth_page(Some(page_num))?;
        self.tabs
            .borrow()
            .iter()
            .find(|t| t.root.upcast_ref::<gtk4::Widget>() == &widget)
            .cloned()
    }

    pub fn focus_tab_by_id(&self, id: u64) {
        let target = self.tabs.borrow().iter().find(|t| t.id == id).cloned();
        if let Some(tab) = target
            && let Some(page_num) = self.notebook.page_num(&tab.root)
        {
            self.notebook.set_current_page(Some(page_num));
            tab.focus();
            self.notify_change();
        }
    }

    pub fn close_active_tab(&self) {
        if let Some(tab) = self.active_tab() {
            self.close_tab_by_id(tab.id);
        }
    }

    pub fn close_tab_by_id(&self, id: u64) {
        let removed = {
            let mut list = self.tabs.borrow_mut();
            list.iter()
                .position(|t| t.id == id)
                .map(|pos| list.remove(pos))
        };

        if let Some(tab) = removed {
            self.emit_tab_closed(&tab);
            if let Some(page_num) = self.notebook.page_num(&tab.root) {
                self.notebook.remove_page(Some(page_num));
            }
        }

        if self.tabs.borrow().is_empty() {
            self.new_untitled_tab();
        } else {
            self.notify_change();
        }
    }

    pub fn apply_theme(&self, theme: &ActiveTheme) {
        *self.current_theme.borrow_mut() = theme.clone();
        for tab in self.tabs.borrow().iter() {
            tab.apply_theme(theme);
        }
    }

    /// Clears inline diagnostic underlines from all open editor tabs.
    pub fn clear_all_diagnostics(&self) {
        for tab in self.tabs.borrow().iter() {
            tab.clear_diagnostics();
        }
    }

    /// Applies wavy error/warning underlines across all open tabs matching the diagnostics.
    pub fn apply_diagnostics(&self, diagnostics: &[BuildDiagnostic], base_dir: Option<&Path>) {
        for tab in self.tabs.borrow().iter() {
            tab.apply_diagnostics(diagnostics, base_dir);
        }
    }

    pub fn show_find(&self, with_replace: bool) {
        self.search_bar.show(with_replace);
    }

    /// Shows or hides the tab strip (hidden in single-file Playground mode, shown in Project mode).
    pub fn set_show_tabs(&self, show: bool) {
        self.notebook.set_show_tabs(show);
    }

    /// Closes all currently open tabs and opens a single file cleanly (used when switching workspaces).
    pub fn replace_all_with_file(&self, path: &Path) -> Result<EditorTab, String> {
        let canonical = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
        let content = fs::read_to_string(&canonical)
            .map_err(|err| format!("Failed to open '{}': {err}", canonical.display()))?;
        let title = canonical
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("main.cpp")
            .to_string();

        // Notify listeners before clearing all pages (lets LSP send didClose and detach popovers).
        let old_tabs: Vec<EditorTab> = std::mem::take(&mut *self.tabs.borrow_mut());
        for old in &old_tabs {
            self.emit_tab_closed(old);
        }
        while self.notebook.n_pages() > 0 {
            self.notebook.remove_page(Some(0));
        }

        Ok(self.add_tab(title, Some(canonical), &content))
    }

    /// Opens a file from disk (or focuses its existing tab if already open) and jumps to `(line, col)`.
    pub fn open_at_location(&self, path: &Path, line: u32, col: Option<u32>) -> Result<(), String> {
        let tab = self.open_file(path)?;
        tab.goto_line_col(line, col);
        Ok(())
    }

    /// Opens a file from disk, or reloads its buffer if already open.
    pub fn open_or_reload_file(&self, path: &Path) -> Result<EditorTab, String> {
        let canonical = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
        if let Some(existing) = self
            .tabs
            .borrow()
            .iter()
            .find(|t| t.file_path().as_ref() == Some(&canonical))
            .cloned()
        {
            existing.reload_from_disk()?;
            self.focus_tab_by_id(existing.id);
            return Ok(existing);
        }
        self.open_file(&canonical)
    }

    /// Saves all open tabs that have a file path and unsaved edits.
    pub fn save_all_backed_tabs(&self) -> Result<(), String> {
        let snapshot = self.tabs.borrow().clone();
        for tab in snapshot {
            if tab.is_modified() && tab.file_path().is_some() {
                tab.save()?;
            }
        }
        Ok(())
    }

    /// Returns all currently open tabs that have unsaved edits.
    pub fn unsaved_tabs(&self) -> Vec<EditorTab> {
        self.tabs
            .borrow()
            .iter()
            .filter(|tab| tab.is_modified())
            .cloned()
            .collect()
    }

    /// Checks whether any open buffer residing inside `dir` has unsaved text edits.
    pub fn has_modified_buffer_in_dir(&self, dir: &Path) -> bool {
        let canon_dir = fs::canonicalize(dir).unwrap_or_else(|_| dir.to_path_buf());
        self.tabs.borrow().iter().any(|tab| {
            tab.is_modified()
                && tab
                    .file_path()
                    .map(|p| p.starts_with(&canon_dir) || p.starts_with(dir))
                    .unwrap_or(false)
        })
    }

    /// Collects all `(file_path, line)` breakpoints set across all open editor tabs.
    pub fn all_breakpoints(&self) -> Vec<(PathBuf, u32)> {
        let mut out = Vec::new();
        for tab in self.tabs.borrow().iter() {
            if let Some(path) = tab.file_path() {
                for line in tab.breakpoints() {
                    out.push((path.clone(), line));
                }
            }
        }
        out
    }

    /// Toggles a breakpoint at the active tab's cursor line (`F9`) and returns `(line, enabled)`.
    pub fn toggle_breakpoint_at_active_cursor(&self) -> Option<(PathBuf, u32, bool)> {
        let tab = self.active_tab()?;
        let (line, enabled) = tab.toggle_breakpoint_at_cursor();
        let path = tab.file_path()?;
        self.emit_breakpoint_toggled(&path, line, enabled);
        Some((path, line, enabled))
    }

    /// Removes a breakpoint at `(path, line)` if that file is currently open.
    pub fn remove_breakpoint(&self, path: &Path, line: u32) {
        let canon_target = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
        let matching_tab = self
            .tabs
            .borrow()
            .iter()
            .find(|t| {
                t.file_path()
                    .map(|p| fs::canonicalize(&p).unwrap_or(p) == canon_target)
                    .unwrap_or(false)
            })
            .cloned();
        if let Some(tab) = matching_tab
            && tab.breakpoints().contains(&line)
        {
            tab.toggle_breakpoint_at_line(line);
        }
    }

    /// Highlights the active debug line in the target file, opening the file if needed.
    pub fn highlight_debug_location(&self, path: &Path, line: u32) -> Result<(), String> {
        self.clear_debug_highlight();
        let tab = self.open_file(path)?;
        tab.set_debug_line(Some(line));
        Ok(())
    }

    /// Clears the active debug line highlight from all open tabs.
    pub fn clear_debug_highlight(&self) {
        for tab in self.tabs.borrow().iter() {
            tab.set_debug_line(None);
        }
    }

    /// Returns `(id, display_title, is_active)` for all open tabs.
    pub fn open_tabs_summary(&self) -> Vec<(u64, String, bool)> {
        let active_id = self.active_tab().map(|t| t.id);
        self.tabs
            .borrow()
            .iter()
            .map(|t| (t.id, t.display_title(), Some(t.id) == active_id))
            .collect()
    }
}
