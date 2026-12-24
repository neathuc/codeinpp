use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::{Duration, Instant};

use gtk4::gdk;
use gtk4::gio;
use gtk4::glib;
use gtk4::pango;
use gtk4::prelude::*;

use crate::app::actions::{ChordAction, ChordState, ChordTransition};
use crate::app::font_dialog::{FontAppearance, show_font_settings_dialog};
use crate::app::icons::DEBUG_ICON_NAME;
use crate::app::settings::AppSettings;
use crate::app::theme::{CustomTheme, ThemeId, list_custom_themes, load_custom_theme_by_name};
use crate::app::theme_dialog::{ThemeDialogCallbacks, show_custom_theme_dialog};
use crate::build::config::{BuildConfig, SourceLanguage, split_shell_words};
use crate::build::dialog::{BuildDialogCallbacks, show_build_settings_dialog};
use crate::build::panels::{BuildOutputPanel, DiagnosticFilter, ProblemsPanel};
use crate::build::parser::{BuildDiagnostic, DiagnosticSeverity, count_errors_and_warnings};
use crate::build::runner::{BuildCancelHandle, BuildEvent, start_async_build};
use crate::build::toolchain::{PackageManager, ToolchainInventory, find_in_path};
use crate::debug::mi_client::{DebugEvent, GdbMiClient};
use crate::debug::mi_parser::StackFrame;
use crate::debug::panels::{DebugUi, DebugUiCallbacks};
use crate::editor::EditorArea;
use crate::format::config::{FormatConfig, is_c_cpp_filename};
use crate::format::dialog::{FormatDialogCallbacks, show_format_settings_dialog};
use crate::format::runner::{FormatOutcome, format_code_async};
use crate::lsp::client::{LspClient, LspEvent};
use crate::lsp::config::LspConfig;
use crate::lsp::dialog::{LspDialogCallbacks, show_lsp_settings_dialog};
use crate::lsp::protocol::{build_clangd_fallback_flags, language_id_for_path};
use crate::lsp::ui::LspPopovers;
use crate::playground::session::{PlaygroundLang, PlaygroundSession};
use crate::project::cmake::export_cmakelists;
use crate::project::explorer::ProjectExplorer;
use crate::project::model::{ProjectConfig, ProjectLanguage};
use crate::project::welcome::{WelcomeCallbacks, WelcomeScreen, show_new_project_dialog};
use crate::terminal::{EmbeddedTerminal, launch_in_external_terminal};

#[derive(Clone)]
enum WorkspaceMode {
    Playground,
    Project { root: PathBuf, config: ProjectConfig },
}

/// Builds and displays the main CLion New UI-inspired Codein++ window.
pub fn build_main_window(app: &gtk4::Application) {
    let settings = Rc::new(RefCell::new(AppSettings::load()));
    let initial_settings = settings.borrow().clone();

    let inventory = Rc::new(RefCell::new(ToolchainInventory::detect()));
    let playground: Rc<RefCell<Option<PlaygroundSession>>> = Rc::new(RefCell::new(
        PlaygroundSession::new_default(initial_settings.playground_lang).ok(),
    ));
    let workspace_mode: Rc<RefCell<WorkspaceMode>> =
        Rc::new(RefCell::new(WorkspaceMode::Playground));
    let active_build_cancel: Rc<RefCell<Option<BuildCancelHandle>>> = Rc::new(RefCell::new(None));
    let active_debugger: Rc<RefCell<Option<GdbMiClient>>> = Rc::new(RefCell::new(None));
    let debugger_paused = Rc::new(Cell::new(false));
    let active_lsp: Rc<RefCell<Option<LspClient>>> = Rc::new(RefCell::new(None));
    let lsp_popovers = LspPopovers::new();
    let lsp_diagnostics: Rc<RefCell<HashMap<PathBuf, Vec<BuildDiagnostic>>>> =
        Rc::new(RefCell::new(HashMap::new()));
    let lsp_generation = Rc::new(Cell::new(0u64));
    let lsp_edit_serial = Rc::new(Cell::new(0u64));
    let lsp_comp_serial = Rc::new(Cell::new(0u64));
    let lsp_hover_serial = Rc::new(Cell::new(0u64));
    let pending_completion_id = Rc::new(Cell::new(0u64));
    let pending_hover_id = Rc::new(Cell::new(0u64));
    let pending_hover_anchor: Rc<RefCell<Option<(u32, u32)>>> = Rc::new(RefCell::new(None));
    let pending_hover_interactive = Rc::new(Cell::new(false));
    let pending_definition_id = Rc::new(Cell::new(0u64));
    let hovered_symbol: Rc<RefCell<Option<(u64, u32, u32)>>> = Rc::new(RefCell::new(None));
    let last_pointer_pos: Rc<RefCell<Option<(u64, f64, f64)>>> = Rc::new(RefCell::new(None));
    let last_build_dir: Rc<RefCell<Option<PathBuf>>> = Rc::new(RefCell::new(None));
    let last_diagnostics: Rc<RefCell<Vec<BuildDiagnostic>>> = Rc::new(RefCell::new(Vec::new()));
    let format_in_flight = Rc::new(Cell::new(false));
    let allow_close = Rc::new(Cell::new(false));

    let initial_active_theme = initial_settings.resolve_active_theme();
    let css_provider = gtk4::CssProvider::new();
    css_provider.load_from_string(&initial_active_theme.css_with_appearance(
        &initial_settings.editor_font_family,
        initial_settings.font_size,
        initial_settings.enable_font_ligatures,
    ));
    if let Some(display) = gdk::Display::default() {
        gtk4::style_context_add_provider_for_display(
            &display,
            &css_provider,
            gtk4::STYLE_PROVIDER_PRIORITY_APPLICATION,
        );
    }

    let window = gtk4::ApplicationWindow::builder()
        .application(app)
        .title("Codein++")
        .icon_name(crate::app::icons::APP_ICON_NAME)
        .default_width(initial_settings.window_width.clamp(760, 1600))
        .default_height(initial_settings.window_height.clamp(500, 1080))
        .build();
    window.add_css_class("codein-window");

    // --- Core workspace components ---
    let editor = EditorArea::new(initial_active_theme.clone());
    editor.set_show_tabs(false); // Starts in clean single-file Playground mode.
    let initial_term_dir = playground
        .borrow()
        .as_ref()
        .map(|pg| pg.root_dir().to_path_buf())
        .or_else(|| std::env::current_dir().ok());
    let terminal = EmbeddedTerminal::new(&initial_active_theme, initial_term_dir.as_deref());
    terminal.apply_font(
        &initial_settings.editor_font_family,
        initial_settings.font_size,
    );
    let build_output = BuildOutputPanel::new();
    let errors_panel =
        ProblemsPanel::new(DiagnosticFilter::Errors, initial_settings.build.show_beginner_hints);
    let warnings_panel = ProblemsPanel::new(
        DiagnosticFilter::Warnings,
        initial_settings.build.show_beginner_hints,
    );
    let project_explorer = ProjectExplorer::new(&window);

    // --- Custom Compact Titlebar ---
    let titlebar_box = gtk4::Box::new(gtk4::Orientation::Horizontal, 6);
    titlebar_box.add_css_class("codein-titlebar");
    titlebar_box.set_hexpand(true);

    let app_menu = gio::Menu::new();

    let project_section = gio::Menu::new();
    project_section.append(Some("Welcome Screen"), Some("win.show-welcome"));
    project_section.append(Some("New Project..."), Some("win.new-project"));
    project_section.append(Some("Open Project Folder..."), Some("win.open-project"));
    project_section.append(Some("Export CMakeLists.txt"), Some("win.export-cmake"));
    project_section.append(Some("Switch to Playground"), Some("win.switch-playground"));
    app_menu.append_section(Some("Project"), &project_section);

    let file_section = gio::Menu::new();
    file_section.append(Some("New Tab  (Ctrl+N)"), Some("win.new-tab"));
    file_section.append(Some("Open File...  (Ctrl+O)"), Some("win.open-file"));
    file_section.append(Some("Save  (Ctrl+S)"), Some("win.save-file"));
    file_section.append(Some("Save As...  (Ctrl+Shift+S)"), Some("win.save-as"));
    file_section.append(Some("Close Tab  (Ctrl+W)"), Some("win.close-tab"));
    app_menu.append_section(Some("File"), &file_section);

    let playground_section = gio::Menu::new();
    playground_section.append(
        Some("Promote Playground to Project..."),
        Some("win.promote-playground"),
    );
    playground_section.append(
        Some("Reset Playground Template"),
        Some("win.reset-playground"),
    );
    app_menu.append_section(Some("Playground"), &playground_section);

    let build_section = gio::Menu::new();
    build_section.append(Some("Build  (Ctrl+Shift+B)"), Some("win.build"));
    build_section.append(Some("Build and Run  (F5)"), Some("win.run"));
    build_section.append(Some("Start Debugging"), Some("win.debug"));
    build_section.append(Some("Toggle Breakpoint  (F9)"), Some("win.toggle-breakpoint"));
    build_section.append(Some("Stop  (Shift+F5)"), Some("win.stop"));
    build_section.append(
        Some("Build & Toolchain Settings..."),
        Some("win.build-settings"),
    );
    app_menu.append_section(Some("Build & Debug"), &build_section);

    let edit_section = gio::Menu::new();
    edit_section.append(Some("Find  (Ctrl+F)"), Some("win.find"));
    edit_section.append(Some("Replace  (Ctrl+H)"), Some("win.replace"));
    edit_section.append(Some("Autocomplete  (Ctrl+Space)"), Some("win.lsp-complete"));
    edit_section.append(Some("Show Hover Info  (Ctrl+Shift+H)"), Some("win.lsp-hover"));
    edit_section.append(Some("Go to Definition  (F12)"), Some("win.lsp-definition"));
    edit_section.append(
        Some("Format Document  (Ctrl+K, Ctrl+D)"),
        Some("win.format-document"),
    );
    edit_section.append(
        Some("Formatting Settings (clang-format)..."),
        Some("win.format-settings"),
    );
    edit_section.append(Some("LSP & clangd Settings..."), Some("win.lsp-settings"));
    app_menu.append_section(Some("Edit"), &edit_section);

    let view_section = gio::Menu::new();
    view_section.append(Some("Toggle Explorer  (Ctrl+B)"), Some("win.toggle-sidebar"));
    view_section.append(
        Some("Toggle Bottom Panel  (Ctrl+J)"),
        Some("win.toggle-bottom"),
    );
    view_section.append(Some("Editor Font & Zoom..."), Some("win.font-settings"));
    view_section.append(Some("Zoom In  (Ctrl+=)"), Some("win.zoom-in"));
    view_section.append(Some("Zoom Out  (Ctrl+-)"), Some("win.zoom-out"));
    view_section.append(Some("Reset Zoom  (Ctrl+0)"), Some("win.zoom-reset"));
    app_menu.append_section(Some("View"), &view_section);

    let menu_btn = gtk4::MenuButton::builder()
        .icon_name("open-menu-symbolic")
        .menu_model(&app_menu)
        .tooltip_text("Main Menu")
        .build();
    menu_btn.add_css_class("codein-icon-btn");

    let home_btn = gtk4::Button::from_icon_name("go-home-symbolic");
    home_btn.add_css_class("codein-icon-btn");
    home_btn.set_tooltip_text(Some("Welcome Screen"));

    // Workspace pill on the left.
    let workspace_pill = gtk4::Box::new(gtk4::Orientation::Horizontal, 7);
    workspace_pill.add_css_class("codein-workspace-pill");
    workspace_pill.set_valign(gtk4::Align::Center);

    let ws_icon = gtk4::Image::from_icon_name(crate::app::icons::APP_ICON_NAME);
    ws_icon.set_pixel_size(18);
    let ws_name = gtk4::Label::new(Some("Codein++"));
    ws_name.set_ellipsize(pango::EllipsizeMode::End);
    let ws_badge = gtk4::Label::new(Some("Playground"));
    ws_badge.add_css_class("codein-workspace-badge");

    workspace_pill.append(&ws_icon);
    workspace_pill.append(&ws_name);
    workspace_pill.append(&ws_badge);

    // Compact C / C++ Playground language toggle + Promote button (hidden when a project is open).
    let lang_switch = gtk4::Box::new(gtk4::Orientation::Horizontal, 2);
    lang_switch.add_css_class("codein-lang-switch");
    lang_switch.set_valign(gtk4::Align::Center);

    let c_toggle = gtk4::ToggleButton::with_label("C");
    c_toggle.set_tooltip_text(Some("Switch Playground to C (main.c)"));
    let cpp_toggle = gtk4::ToggleButton::with_label("C++");
    cpp_toggle.set_tooltip_text(Some("Switch Playground to C++ (main.cpp)"));
    cpp_toggle.set_group(Some(&c_toggle));

    match initial_settings.playground_lang {
        PlaygroundLang::C => c_toggle.set_active(true),
        PlaygroundLang::Cpp => cpp_toggle.set_active(true),
    }

    lang_switch.append(&c_toggle);
    lang_switch.append(&cpp_toggle);

    let promote_top_btn = gtk4::Button::from_icon_name("folder-new-symbolic");
    promote_top_btn.add_css_class("codein-icon-btn");
    promote_top_btn.set_tooltip_text(Some("Promote Playground to Project..."));

    let spacer = gtk4::Box::new(gtk4::Orientation::Horizontal, 0);
    spacer.set_hexpand(true);

    // Clickable Target Config button -> opens Build & Toolchain Settings dialog.
    let initial_source_lang = match initial_settings.playground_lang {
        PlaygroundLang::C => SourceLanguage::C,
        PlaygroundLang::Cpp => SourceLanguage::Cpp,
    };
    let target_label = gtk4::Label::new(Some(
        &initial_settings
            .build
            .pill_summary(initial_source_lang, &inventory.borrow()),
    ));
    target_label.set_ellipsize(pango::EllipsizeMode::End);

    let target_btn = gtk4::Button::new();
    target_btn.add_css_class("codein-target-btn");
    target_btn.set_valign(gtk4::Align::Center);
    target_btn.set_child(Some(&target_label));
    target_btn.set_tooltip_text(Some("Configure Compiler, C/C++ Standard, Flags & Tools"));

    // Segmented Build / Run / Stop group.
    let run_group = gtk4::Box::new(gtk4::Orientation::Horizontal, 2);
    run_group.add_css_class("codein-run-group");
    run_group.set_valign(gtk4::Align::Center);

    let build_btn = gtk4::Button::from_icon_name("applications-engineering-symbolic");
    build_btn.set_tooltip_text(Some("Build (Ctrl+Shift+B)"));

    let run_btn = gtk4::Button::from_icon_name("media-playback-start-symbolic");
    run_btn.add_css_class("action-run");
    run_btn.set_tooltip_text(Some("Build and Run (F5)"));

    let stop_btn = gtk4::Button::from_icon_name("media-playback-stop-symbolic");
    stop_btn.add_css_class("action-stop");
    stop_btn.set_tooltip_text(Some("Stop Build or Running Program (Shift+F5)"));

    run_group.append(&build_btn);
    run_group.append(&run_btn);
    run_group.append(&stop_btn);

    let format_btn = gtk4::Button::from_icon_name("format-indent-more-symbolic");
    format_btn.add_css_class("codein-icon-btn");
    format_btn.set_tooltip_text(Some("Format Document (Ctrl+K, Ctrl+D or Ctrl+Shift+I)"));

    // Debug button in the former Appearance slot, with a dedicated symbolic ladybug icon.
    let debug_btn = gtk4::Button::from_icon_name(DEBUG_ICON_NAME);
    debug_btn.add_css_class("codein-icon-btn");
    debug_btn.set_tooltip_text(Some("Build with -g and Start Debugging (GDB)"));

    // Unified Settings & Appearance menu using the gear icon.
    let settings_menu = gio::Menu::new();

    let theme_submenu = gio::Menu::new();
    let builtin_themes_sec = gio::Menu::new();
    for theme in ThemeId::ALL {
        let item = gio::MenuItem::new(Some(theme.display_name()), None);
        item.set_action_and_target_value(
            Some("win.set-theme"),
            Some(&(theme.index() as i32).to_variant()),
        );
        builtin_themes_sec.append_item(&item);
    }
    theme_submenu.append_section(Some("Built-in Themes"), &builtin_themes_sec);

    let custom_themes_menu_sec = gio::Menu::new();
    let populate_custom_themes_menu: Rc<dyn Fn()> = {
        let sec = custom_themes_menu_sec.clone();
        Rc::new(move || {
            sec.remove_all();
            for ct in list_custom_themes() {
                let item = gio::MenuItem::new(Some(&ct.name), None);
                item.set_action_and_target_value(
                    Some("win.set-custom-theme"),
                    Some(&ct.name.to_variant()),
                );
                sec.append_item(&item);
            }
        })
    };
    populate_custom_themes_menu();
    theme_submenu.append_section(Some("Custom Themes"), &custom_themes_menu_sec);

    let custom_action_sec = gio::Menu::new();
    custom_action_sec.append(Some("Custom Theme Editor..."), Some("win.custom-themes"));
    theme_submenu.append_section(None, &custom_action_sec);

    let appearance_section = gio::Menu::new();
    appearance_section.append_submenu(Some("Color Theme"), &theme_submenu);
    appearance_section.append(Some("Custom Theme Editor..."), Some("win.custom-themes"));
    appearance_section.append(Some("Editor Font & Zoom..."), Some("win.font-settings"));
    settings_menu.append_section(Some("Appearance"), &appearance_section);

    let diag_delay_submenu = gio::Menu::new();
    for (label, ms) in [
        ("Instant (150 ms)", 150_i32),
        ("Fast (300 ms)", 300_i32),
        ("Balanced (600 ms)", 600_i32),
        ("Relaxed (1000 ms)", 1000_i32),
        ("Slow (2000 ms)", 2000_i32),
    ] {
        let item = gio::MenuItem::new(Some(label), None);
        item.set_action_and_target_value(Some("win.set-diag-delay"), Some(&ms.to_variant()));
        diag_delay_submenu.append_item(&item);
    }

    let prefs_section = gio::Menu::new();
    prefs_section.append_submenu(Some("Error Parsing Delay"), &diag_delay_submenu);
    prefs_section.append(Some("LSP & clangd Settings..."), Some("win.lsp-settings"));
    prefs_section.append(
        Some("Formatting Settings (clang-format)..."),
        Some("win.format-settings"),
    );
    prefs_section.append(
        Some("Build & Toolchain Settings..."),
        Some("win.build-settings"),
    );
    settings_menu.append_section(Some("Settings"), &prefs_section);

    let settings_btn = gtk4::MenuButton::builder()
        .icon_name("system-run-symbolic")
        .menu_model(&settings_menu)
        .tooltip_text("Settings & Appearance")
        .build();
    settings_btn.add_css_class("codein-icon-btn");

    let title_sep = gtk4::Separator::new(gtk4::Orientation::Vertical);
    let win_controls = gtk4::WindowControls::new(gtk4::PackType::End);
    win_controls.set_valign(gtk4::Align::Center);

    titlebar_box.append(&menu_btn);
    titlebar_box.append(&home_btn);
    titlebar_box.append(&workspace_pill);
    titlebar_box.append(&lang_switch);
    titlebar_box.append(&promote_top_btn);
    titlebar_box.append(&spacer);
    titlebar_box.append(&target_btn);
    titlebar_box.append(&run_group);
    titlebar_box.append(&format_btn);
    titlebar_box.append(&debug_btn);
    titlebar_box.append(&settings_btn);
    titlebar_box.append(&title_sep);
    titlebar_box.append(&win_controls);

    let titlebar_handle = gtk4::WindowHandle::new();
    titlebar_handle.set_child(Some(&titlebar_box));
    window.set_titlebar(Some(&titlebar_handle));

    // --- Left Tool Window Rail ---
    let rail = gtk4::Box::new(gtk4::Orientation::Vertical, 6);
    rail.add_css_class("codein-rail");

    // Explorer rail toggle is hidden in Playground mode and visible when a Project is open.
    let rail_explorer_btn = gtk4::ToggleButton::new();
    rail_explorer_btn.set_icon_name("folder-projects-symbolic");
    rail_explorer_btn.set_tooltip_text(Some("Project Explorer (Ctrl+B)"));
    rail_explorer_btn.set_active(initial_settings.sidebar_visible);
    rail_explorer_btn.set_visible(false);

    // Run & Debug sidebar toggle (VS Code style) — always available in both Project & Playground.
    let rail_debug_sidebar_btn = gtk4::ToggleButton::new();
    rail_debug_sidebar_btn.set_icon_name(DEBUG_ICON_NAME);
    rail_debug_sidebar_btn.set_tooltip_text(Some("Run and Debug Sidebar"));
    rail_debug_sidebar_btn.set_active(false);

    let rail_find_btn = gtk4::Button::from_icon_name("edit-find-symbolic");
    rail_find_btn.set_tooltip_text(Some("Find in File (Ctrl+F)"));

    let rail_spacer = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
    rail_spacer.set_vexpand(true);

    let rail_terminal_btn = gtk4::Button::from_icon_name("utilities-terminal-symbolic");
    rail_terminal_btn.set_tooltip_text(Some("Terminal (Ctrl+J)"));

    let rail_build_btn = gtk4::Button::from_icon_name("applications-engineering-symbolic");
    rail_build_btn.set_tooltip_text(Some("Build Output"));

    let rail_errors_btn = gtk4::Button::from_icon_name("dialog-error-symbolic");
    rail_errors_btn.set_tooltip_text(Some("Errors"));

    let rail_warnings_btn = gtk4::Button::from_icon_name("dialog-warning-symbolic");
    rail_warnings_btn.set_tooltip_text(Some("Warnings"));

    let rail_console_btn = gtk4::Button::from_icon_name(DEBUG_ICON_NAME);
    rail_console_btn.set_tooltip_text(Some("Debug Console"));

    rail.append(&rail_explorer_btn);
    rail.append(&rail_debug_sidebar_btn);
    rail.append(&rail_find_btn);
    rail.append(&rail_spacer);
    rail.append(&rail_terminal_btn);
    rail.append(&rail_build_btn);
    rail.append(&rail_errors_btn);
    rail.append(&rail_warnings_btn);
    rail.append(&rail_console_btn);

    // --- Left Sidebar: Switches cleanly between `EXPLORER` and `RUN AND DEBUG` (VS Code style) ---
    let sidebar = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
    sidebar.add_css_class("codein-sidebar");
    sidebar.set_size_request(210, -1);
    sidebar.set_visible(false);

    let explorer_pane = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
    explorer_pane.set_vexpand(true);

    let sidebar_header = gtk4::Label::new(Some("EXPLORER"));
    sidebar_header.add_css_class("codein-sidebar-header");
    sidebar_header.set_xalign(0.0);

    let project_actions_card = gtk4::Box::new(gtk4::Orientation::Vertical, 6);
    project_actions_card.add_css_class("codein-empty-card");
    let export_cmake_btn = gtk4::Button::with_label("Export CMakeLists.txt");
    export_cmake_btn.add_css_class("codein-subtle-btn");
    let back_to_pg_btn = gtk4::Button::with_label("Switch to Playground");
    back_to_pg_btn.add_css_class("codein-subtle-btn");
    project_actions_card.append(&export_cmake_btn);
    project_actions_card.append(&back_to_pg_btn);

    explorer_pane.append(&sidebar_header);
    explorer_pane.append(&project_explorer.root);
    explorer_pane.append(&project_actions_card);

    type RestoreDebugUiFn = Rc<dyn Fn(&str)>;
    let syncing_sidebar_toggle = Rc::new(RefCell::new(false));
    let restore_layout_after_debug_slot: Rc<RefCell<Option<RestoreDebugUiFn>>> =
        Rc::new(RefCell::new(None));

    // Build VS Code-style Debug UI (sidebar + floating toolbar + bottom Debug Console).
    let debug_ui_slot: Rc<RefCell<Option<DebugUi>>> = Rc::new(RefCell::new(None));
    let debug_ui = DebugUi::new(DebugUiCallbacks {
        on_continue: {
            let dbg = active_debugger.clone();
            Rc::new(move || {
                if let Some(client) = dbg.borrow().as_ref() {
                    client.continue_exec();
                }
            })
        },
        on_step_over: {
            let dbg = active_debugger.clone();
            Rc::new(move || {
                if let Some(client) = dbg.borrow().as_ref() {
                    client.step_over();
                }
            })
        },
        on_step_into: {
            let dbg = active_debugger.clone();
            Rc::new(move || {
                if let Some(client) = dbg.borrow().as_ref() {
                    client.step_into();
                }
            })
        },
        on_step_out: {
            let dbg = active_debugger.clone();
            Rc::new(move || {
                if let Some(client) = dbg.borrow().as_ref() {
                    client.step_out();
                }
            })
        },
        on_restart: {
            let dbg = active_debugger.clone();
            Rc::new(move || {
                if let Some(client) = dbg.borrow().as_ref() {
                    client.restart();
                }
            })
        },
        on_stop: {
            let dbg = active_debugger.clone();
            let restore_slot = restore_layout_after_debug_slot.clone();
            Rc::new(move || {
                if let Some(client) = dbg.borrow_mut().take() {
                    client.stop();
                }
                let restore = restore_slot.borrow().clone();
                if let Some(f) = restore {
                    f("Debug session stopped");
                }
            })
        },
        on_select_frame: {
            let dbg = active_debugger.clone();
            let editor_clone = editor.clone();
            Rc::new(move |frame: &StackFrame| {
                if let Some(client) = dbg.borrow().as_ref() {
                    client.select_frame(frame.level);
                }
                if let (Some(path), Some(line)) = (&frame.fullname, frame.line) {
                    let _ = editor_clone.highlight_debug_location(path, line);
                }
            })
        },
        on_watches_changed: {
            let dbg = active_debugger.clone();
            Rc::new(move |watches: Vec<String>| {
                if let Some(client) = dbg.borrow().as_ref() {
                    client.set_watches(watches);
                }
            })
        },
        on_console_command: {
            let dbg = active_debugger.clone();
            Rc::new(move |cmd: String| {
                if let Some(client) = dbg.borrow().as_ref() {
                    client.send_console_command(&cmd);
                }
            })
        },
        on_jump_breakpoint: {
            let editor_clone = editor.clone();
            Rc::new(move |path: PathBuf, line: u32| {
                let _ = editor_clone.open_at_location(&path, line, Some(1));
            })
        },
        on_remove_breakpoint: {
            let editor_clone = editor.clone();
            let dbg = active_debugger.clone();
            let ui_slot = debug_ui_slot.clone();
            Rc::new(move |path: PathBuf, line: u32| {
                editor_clone.remove_breakpoint(&path, line);
                if let Some(client) = dbg.borrow().as_ref() {
                    client.remove_breakpoint(&path, line);
                }
                let bps = editor_clone.all_breakpoints();
                if let Some(ui) = ui_slot.borrow().as_ref() {
                    ui.set_breakpoints(&bps);
                }
            })
        },
    });
    *debug_ui_slot.borrow_mut() = Some(debug_ui.clone());

    let sidebar_stack = gtk4::Stack::new();
    sidebar_stack.set_vexpand(true);
    sidebar_stack.add_named(&explorer_pane, Some("explorer"));
    sidebar_stack.add_named(&debug_ui.sidebar_root, Some("debug"));
    sidebar_stack.set_visible_child_name("explorer");
    sidebar.append(&sidebar_stack);

    // --- Bottom Tool Panel: Terminal | Build | Errors | Warnings | Debug Console ---
    let bottom_notebook = gtk4::Notebook::new();
    bottom_notebook.add_css_class("codein-bottom-panel");
    bottom_notebook.set_scrollable(true);
    bottom_notebook.set_show_border(false);
    bottom_notebook.set_visible(initial_settings.bottom_panel_visible);
    bottom_notebook.set_size_request(-1, 195);

    let errors_tab_text = gtk4::Label::new(Some("Errors"));
    let errors_tab_widget = gtk4::Box::new(gtk4::Orientation::Horizontal, 6);
    let errors_tab_icon = gtk4::Image::from_icon_name("dialog-error-symbolic");
    errors_tab_icon.set_pixel_size(14);
    errors_tab_icon.add_css_class("diag-error");
    errors_tab_widget.append(&errors_tab_icon);
    errors_tab_widget.append(&errors_tab_text);

    let warnings_tab_text = gtk4::Label::new(Some("Warnings"));
    let warnings_tab_widget = gtk4::Box::new(gtk4::Orientation::Horizontal, 6);
    let warnings_tab_icon = gtk4::Image::from_icon_name("dialog-warning-symbolic");
    warnings_tab_icon.set_pixel_size(14);
    warnings_tab_icon.add_css_class("diag-warning");
    warnings_tab_widget.append(&warnings_tab_icon);
    warnings_tab_widget.append(&warnings_tab_text);

    bottom_notebook.append_page(
        &terminal.root,
        Some(&make_tab_label("utilities-terminal-symbolic", "Terminal")),
    );
    bottom_notebook.append_page(
        &build_output.root,
        Some(&make_tab_label("applications-engineering-symbolic", "Build")),
    );
    bottom_notebook.append_page(&errors_panel.root, Some(&errors_tab_widget));
    bottom_notebook.append_page(&warnings_panel.root, Some(&warnings_tab_widget));
    bottom_notebook.append_page(
        &debug_ui.console_root,
        Some(&make_tab_label(DEBUG_ICON_NAME, "Debug Console")),
    );

    let bottom_actions = gtk4::Box::new(gtk4::Orientation::Horizontal, 2);
    bottom_actions.set_valign(gtk4::Align::Center);

    let clear_panel_btn = gtk4::Button::from_icon_name("edit-clear-symbolic");
    clear_panel_btn.add_css_class("codein-icon-btn");
    clear_panel_btn.set_tooltip_text(Some("Clear Active Panel"));

    let term_restart_btn = gtk4::Button::from_icon_name("view-refresh-symbolic");
    term_restart_btn.add_css_class("codein-icon-btn");
    term_restart_btn.set_tooltip_text(Some("Restart Shell"));

    let hide_bottom_btn = gtk4::Button::from_icon_name("pan-down-symbolic");
    hide_bottom_btn.add_css_class("codein-icon-btn");
    hide_bottom_btn.set_tooltip_text(Some("Hide Panel (Ctrl+J)"));

    bottom_actions.append(&clear_panel_btn);
    bottom_actions.append(&term_restart_btn);
    bottom_actions.append(&hide_bottom_btn);
    bottom_notebook.set_action_widget(&bottom_actions, gtk4::PackType::End);

    {
        let bottom_clone = bottom_notebook.clone();
        let term_clone = terminal.clone();
        let build_out_clone = build_output.clone();
        let errors_clone = errors_panel.clone();
        let warnings_clone = warnings_panel.clone();
        let debug_ui_clone = debug_ui.clone();
        let editor_clone = editor.clone();
        let last_diags_clone = last_diagnostics.clone();
        let last_dir_clone = last_build_dir.clone();
        let errors_lbl = errors_tab_text.clone();
        let warnings_lbl = warnings_tab_text.clone();
        clear_panel_btn.connect_clicked(move |_| match bottom_clone.current_page() {
            Some(0) => term_clone.clear(),
            Some(1) => build_out_clone.clear(),
            Some(2) => {
                errors_clone.clear();
                errors_lbl.set_text("Errors");
                let remaining: Vec<BuildDiagnostic> = last_diags_clone
                    .borrow()
                    .iter()
                    .filter(|d| d.severity == DiagnosticSeverity::Warning)
                    .cloned()
                    .collect();
                *last_diags_clone.borrow_mut() = remaining.clone();
                editor_clone.apply_diagnostics(&remaining, last_dir_clone.borrow().as_deref());
            }
            Some(3) => {
                warnings_clone.clear();
                warnings_lbl.set_text("Warnings");
                let remaining: Vec<BuildDiagnostic> = last_diags_clone
                    .borrow()
                    .iter()
                    .filter(|d| d.severity == DiagnosticSeverity::Error)
                    .cloned()
                    .collect();
                *last_diags_clone.borrow_mut() = remaining.clone();
                editor_clone.apply_diagnostics(&remaining, last_dir_clone.borrow().as_deref());
            }
            Some(4) => debug_ui_clone.clear_console(),
            _ => {}
        });
    }
    {
        let term_clone = terminal.clone();
        term_restart_btn.connect_clicked(move |_| term_clone.restart());
    }

    // --- Main Paned Workspace with VS Code Floating Debug Bar Overlay ---
    let editor_overlay = gtk4::Overlay::new();
    editor_overlay.set_hexpand(true);
    editor_overlay.set_vexpand(true);
    editor_overlay.set_child(Some(&editor.root));
    editor_overlay.add_overlay(&debug_ui.floating_toolbar);

    let vertical_paned = gtk4::Paned::new(gtk4::Orientation::Vertical);
    vertical_paned.set_start_child(Some(&editor_overlay));
    vertical_paned.set_end_child(Some(&bottom_notebook));
    vertical_paned.set_resize_start_child(true);
    vertical_paned.set_resize_end_child(false);
    vertical_paned.set_shrink_start_child(true);
    vertical_paned.set_shrink_end_child(true);
    vertical_paned.set_position(480);

    let horizontal_paned = gtk4::Paned::new(gtk4::Orientation::Horizontal);
    horizontal_paned.set_hexpand(true);
    horizontal_paned.set_vexpand(true);
    horizontal_paned.set_start_child(Some(&sidebar));
    horizontal_paned.set_end_child(Some(&vertical_paned));
    horizontal_paned.set_resize_start_child(false);
    horizontal_paned.set_resize_end_child(true);
    horizontal_paned.set_shrink_start_child(false);
    horizontal_paned.set_shrink_end_child(true);
    horizontal_paned.set_position(280);

    let workspace_row = gtk4::Box::new(gtk4::Orientation::Horizontal, 0);
    workspace_row.set_hexpand(true);
    workspace_row.set_vexpand(true);
    workspace_row.append(&rail);
    workspace_row.append(&horizontal_paned);

    // --- Slim Modern Status Bar ---
    let status_bar = gtk4::Box::new(gtk4::Orientation::Horizontal, 10);
    status_bar.add_css_class("codein-statusbar");

    let status_message = gtk4::Label::new(Some("Ready"));
    status_message.set_xalign(0.0);
    status_message.set_hexpand(true);
    status_message.set_ellipsize(pango::EllipsizeMode::End);

    let status_cursor = gtk4::Label::new(Some("Ln 1, Col 1"));
    let status_indent = gtk4::Label::new(Some("Spaces: 4"));
    let status_font = gtk4::Label::new(Some(&format!("{}px", initial_settings.font_size)));
    let status_encoding = gtk4::Label::new(Some("UTF-8"));
    let status_lang = gtk4::Label::new(Some("C++"));
    let status_lsp_btn = gtk4::Button::with_label(if inventory.borrow().clangd.is_available() {
        "LSP: Starting..."
    } else {
        "LSP: Install clangd"
    });
    status_lsp_btn.add_css_class("codein-status-btn");
    status_lsp_btn.set_tooltip_text(Some(
        "clangd Language Server (click to restart or install clangd)",
    ));
    let status_theme = gtk4::Label::new(Some(&initial_active_theme.display_name()));
    status_theme.add_css_class("status-accent");

    status_bar.append(&status_message);
    status_bar.append(&status_cursor);
    status_bar.append(&make_status_sep());
    status_bar.append(&status_indent);
    status_bar.append(&make_status_sep());
    status_bar.append(&status_font);
    status_bar.append(&make_status_sep());
    status_bar.append(&status_encoding);
    status_bar.append(&make_status_sep());
    status_bar.append(&status_lang);
    status_bar.append(&make_status_sep());
    status_bar.append(&status_lsp_btn);
    status_bar.append(&make_status_sep());
    status_bar.append(&status_theme);

    // --- Main Stack switching cleanly between Welcome Screen and IDE Workspace ---
    let main_stack = gtk4::Stack::new();
    main_stack.set_hexpand(true);
    main_stack.set_vexpand(true);
    main_stack.set_transition_type(gtk4::StackTransitionType::Crossfade);
    main_stack.set_transition_duration(140);

    let welcome_screen_slot: Rc<RefCell<Option<WelcomeScreen>>> = Rc::new(RefCell::new(None));

    // --- Helper: refresh target pill from current mode & build config ---
    let refresh_target_pill: Rc<dyn Fn()> = {
        let editor_clone = editor.clone();
        let settings_clone = settings.clone();
        let inv_clone = inventory.clone();
        let mode_clone = workspace_mode.clone();
        let target_label_clone = target_label.clone();

        Rc::new(move || {
            let (lang, build_cfg) = match &*mode_clone.borrow() {
                WorkspaceMode::Project { config, .. } => {
                    (config.language.to_source_language(), config.build.clone())
                }
                WorkspaceMode::Playground => {
                    let lang = editor_clone
                        .active_tab()
                        .and_then(|t| t.file_path())
                        .map(|p| SourceLanguage::from_path(&p))
                        .unwrap_or_else(|| match settings_clone.borrow().playground_lang {
                            PlaygroundLang::C => SourceLanguage::C,
                            PlaygroundLang::Cpp => SourceLanguage::Cpp,
                        });
                    (lang, settings_clone.borrow().build.clone())
                }
            };
            let text = build_cfg.pill_summary(lang, &inv_clone.borrow());
            target_label_clone.set_text(&text);
        })
    };

    // --- Helper: run installer command directly in the embedded VTE4 terminal ---
    let run_install_in_terminal: Rc<dyn Fn(String)> = {
        let main_stack_clone = main_stack.clone();
        let bottom_clone = bottom_notebook.clone();
        let term_clone = terminal.clone();
        let status_msg = status_message.clone();
        Rc::new(move |cmd| {
            main_stack_clone.set_visible_child_name("workspace");
            bottom_clone.set_visible(true);
            bottom_clone.set_current_page(Some(0));
            term_clone.run_command(&cmd);
            status_msg.set_text(
                "Running installer in Terminal — enter your sudo password if prompted",
            );
        })
    };

    // --- Helper: Start or restart `clangd` LSP client for the active workspace ---
    let restart_lsp: Rc<dyn Fn()> = {
        let lsp_slot = active_lsp.clone();
        let lsp_gen = lsp_generation.clone();
        let lsp_diags_map = lsp_diagnostics.clone();
        let lsp_pop = lsp_popovers.clone();
        let mode_clone = workspace_mode.clone();
        let playground_clone = playground.clone();
        let settings_clone = settings.clone();
        let editor_clone = editor.clone();
        let errors_clone = errors_panel.clone();
        let warnings_clone = warnings_panel.clone();
        let errors_tab_lbl = errors_tab_text.clone();
        let warnings_tab_lbl = warnings_tab_text.clone();
        let last_diags_slot = last_diagnostics.clone();
        let last_dir_slot = last_build_dir.clone();
        let status_lsp = status_lsp_btn.clone();
        let status_msg = status_message.clone();
        let pend_comp = pending_completion_id.clone();
        let pend_hover = pending_hover_id.clone();
        let pend_hover_anc = pending_hover_anchor.clone();
        let pend_hover_int = pending_hover_interactive.clone();
        let pend_def = pending_definition_id.clone();

        Rc::new(move || {
            lsp_pop.hide_all();
            editor_clone.clear_all_ctrl_links();
            if let Some(old) = lsp_slot.borrow_mut().take() {
                old.shutdown();
            }
            lsp_diags_map.borrow_mut().clear();

            let my_gen = lsp_gen.get().wrapping_add(1);
            lsp_gen.set(my_gen);

            let lsp_cfg = settings_clone.borrow().lsp.clone();
            if !lsp_cfg.enabled {
                status_lsp.remove_css_class("lsp-ready");
                status_lsp.set_label("LSP: Off");
                status_lsp.set_tooltip_text(Some(
                    "clangd Language Server is disabled — click to open LSP & clangd Settings",
                ));
                return;
            }

            let bin_name = lsp_cfg.binary_name();
            let bin_exists = if bin_name.contains('/') {
                Path::new(bin_name).is_file()
            } else {
                find_in_path(bin_name).is_some()
            };
            if !bin_exists {
                status_lsp.remove_css_class("lsp-ready");
                status_lsp.set_label("LSP: Install clangd");
                status_lsp.set_tooltip_text(Some(
                    "clangd is not installed — click to open LSP & clangd Settings or install in Terminal",
                ));
                return;
            }

            let (root_dir, lang, build_cfg, include_dirs) = match &*mode_clone.borrow() {
                WorkspaceMode::Project { root, config } => (
                    root.clone(),
                    config.language.to_source_language(),
                    config.build.clone(),
                    config.resolved_include_dirs(root),
                ),
                WorkspaceMode::Playground => {
                    let root = playground_clone
                        .borrow()
                        .as_ref()
                        .map(|pg| pg.root_dir().to_path_buf())
                        .unwrap_or_else(std::env::temp_dir);
                    let s = settings_clone.borrow().clone();
                    let lang = match s.playground_lang {
                        PlaygroundLang::C => SourceLanguage::C,
                        PlaygroundLang::Cpp => SourceLanguage::Cpp,
                    };
                    (root, lang, s.build, Vec::new())
                }
            };

            let fallback_flags = build_clangd_fallback_flags(lang, &build_cfg, &include_dirs);
            status_lsp.remove_css_class("lsp-ready");
            status_lsp.set_label("LSP: Starting...");

            match LspClient::start(&root_dir, &lsp_cfg, &fallback_flags) {
                Ok((client, rx)) => {
                    let proj_lang = Some(lang);
                    for tab in editor_clone.open_tabs_cloned() {
                        if let Some(path) = tab.file_path()
                            && let Some(lang_id) = language_id_for_path(&path, proj_lang)
                        {
                            client.sync_document(&path, lang_id, &tab.text());
                        }
                    }
                    *lsp_slot.borrow_mut() = Some(client);

                    let gen_poll = lsp_gen.clone();
                    let lsp_slot_poll = lsp_slot.clone();
                    let settings_poll = settings_clone.clone();
                    let diags_map_poll = lsp_diags_map.clone();
                    let editor_poll = editor_clone.clone();
                    let errors_poll = errors_clone.clone();
                    let warnings_poll = warnings_clone.clone();
                    let err_lbl_poll = errors_tab_lbl.clone();
                    let warn_lbl_poll = warnings_tab_lbl.clone();
                    let last_diags_poll = last_diags_slot.clone();
                    let last_dir_poll = last_dir_slot.clone();
                    let pop_poll = lsp_pop.clone();
                    let status_lsp_poll = status_lsp.clone();
                    let status_msg_poll = status_msg.clone();
                    let comp_id_poll = pend_comp.clone();
                    let hover_id_poll = pend_hover.clone();
                    let hover_anc_poll = pend_hover_anc.clone();
                    let hover_int_poll = pend_hover_int.clone();
                    let def_id_poll = pend_def.clone();
                    let root_poll = root_dir.clone();

                    glib::timeout_add_local(Duration::from_millis(25), move || {
                        if gen_poll.get() != my_gen {
                            return glib::ControlFlow::Break;
                        }
                        loop {
                            match rx.try_recv() {
                                Ok(LspEvent::Ready { server_name }) => {
                                    status_lsp_poll.add_css_class("lsp-ready");
                                    status_lsp_poll.set_label(&format!("LSP: {server_name}"));
                                    status_lsp_poll.set_tooltip_text(Some(
                                        "clangd active — click to open LSP & clangd Settings",
                                    ));
                                }
                                Ok(LspEvent::Diagnostics { path, diagnostics }) => {
                                    if !settings_poll.borrow().lsp.live_diagnostics {
                                        continue;
                                    }
                                    {
                                        let mut map = diags_map_poll.borrow_mut();
                                        if diagnostics.is_empty() {
                                            map.remove(&path);
                                        } else {
                                            map.insert(path, diagnostics);
                                        }
                                    }
                                    let mut all_diags: Vec<BuildDiagnostic> = Vec::new();
                                    for items in diags_map_poll.borrow().values() {
                                        all_diags.extend(items.iter().cloned());
                                    }
                                    let (errors, warnings) = count_errors_and_warnings(&all_diags);
                                    if errors > 0 {
                                        err_lbl_poll.set_text(&format!("Errors ({errors})"));
                                    } else {
                                        err_lbl_poll.set_text("Errors");
                                    }
                                    if warnings > 0 {
                                        warn_lbl_poll.set_text(&format!("Warnings ({warnings})"));
                                    } else {
                                        warn_lbl_poll.set_text("Warnings");
                                    }
                                    errors_poll.set_diagnostics(all_diags.clone());
                                    warnings_poll.set_diagnostics(all_diags.clone());
                                    *last_diags_poll.borrow_mut() = all_diags.clone();
                                    *last_dir_poll.borrow_mut() = Some(root_poll.clone());
                                    editor_poll.apply_diagnostics(&all_diags, Some(&root_poll));
                                }
                                Ok(LspEvent::Completions { request_id, items }) => {
                                    if request_id == comp_id_poll.get()
                                        && let Some(tab) = editor_poll.active_tab()
                                    {
                                        pop_poll.show_completions(&tab, items);
                                    }
                                }
                                Ok(LspEvent::Hover { request_id, info }) => {
                                    if request_id == hover_id_poll.get()
                                        && let Some(tab) = editor_poll.active_tab()
                                    {
                                        let anchor = *hover_anc_poll.borrow();
                                        if let Some(hover) = info {
                                            pop_poll.show_hover_at(&tab, &hover, anchor);
                                        } else if hover_int_poll.get() {
                                            status_msg_poll
                                                .set_text("No hover documentation at cursor");
                                        }
                                    }
                                }
                                Ok(LspEvent::Definition {
                                    request_id,
                                    location,
                                }) => {
                                    if request_id == def_id_poll.get() {
                                        if let Some(loc) = location {
                                            match editor_poll.open_at_location(
                                                &loc.path,
                                                loc.line,
                                                Some(loc.column),
                                            ) {
                                                Ok(()) => {
                                                    let fname = loc
                                                        .path
                                                        .file_name()
                                                        .and_then(|n| n.to_str())
                                                        .unwrap_or("file");
                                                    status_msg_poll.set_text(&format!(
                                                        "Jumped to definition: {fname}:{}",
                                                        loc.line
                                                    ));
                                                }
                                                Err(err) => status_msg_poll.set_text(&err),
                                            }
                                        } else {
                                            status_msg_poll
                                                .set_text("No definition found for symbol");
                                        }
                                    }
                                }
                                Ok(LspEvent::Exited) => {
                                    if gen_poll.get() == my_gen {
                                        *lsp_slot_poll.borrow_mut() = None;
                                        status_lsp_poll.remove_css_class("lsp-ready");
                                        status_lsp_poll.set_label("LSP: Stopped");
                                    }
                                    return glib::ControlFlow::Break;
                                }
                                Err(std::sync::mpsc::TryRecvError::Empty) => {
                                    return glib::ControlFlow::Continue;
                                }
                                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                                    return glib::ControlFlow::Break;
                                }
                            }
                        }
                    });
                }
                Err(err) => {
                    status_lsp.remove_css_class("lsp-ready");
                    status_lsp.set_label("LSP: Unavailable");
                    status_msg.set_text(&err);
                }
            }
        })
    };

    // Helper: open LSP & clangd Settings dialog.
    let open_lsp_settings: Rc<dyn Fn()> = {
        let window_clone = window.clone();
        let settings_clone = settings.clone();
        let restart_fn = restart_lsp.clone();
        let run_install = run_install_in_terminal.clone();
        let editor_clone = editor.clone();
        let lsp_pop_cfg = lsp_popovers.clone();
        let lsp_diags_cfg = lsp_diagnostics.clone();
        let errors_clone = errors_panel.clone();
        let warnings_clone = warnings_panel.clone();
        let err_lbl = errors_tab_text.clone();
        let warn_lbl = warnings_tab_text.clone();
        let status_msg = status_message.clone();

        Rc::new(move || {
            let current_cfg = settings_clone.borrow().lsp.clone();
            let settings_inner = settings_clone.clone();
            let restart_inner = restart_fn.clone();
            let editor_inner = editor_clone.clone();
            let pop_inner = lsp_pop_cfg.clone();
            let diags_inner = lsp_diags_cfg.clone();
            let err_inner = errors_clone.clone();
            let warn_inner = warnings_clone.clone();
            let err_lbl_inner = err_lbl.clone();
            let warn_lbl_inner = warn_lbl.clone();
            let status_inner = status_msg.clone();

            show_lsp_settings_dialog(
                &window_clone,
                current_cfg.clone(),
                LspDialogCallbacks {
                    on_save: Rc::new(move |updated: LspConfig| {
                        let needs_restart = current_cfg.requires_server_restart(&updated);
                        if !updated.hover_on_mouse || !updated.enabled {
                            pop_inner.hide_hover();
                        }
                        if !updated.auto_complete_on_type || !updated.enabled {
                            pop_inner.hide_completions();
                        }
                        if !updated.ctrl_click_link || !updated.enabled {
                            editor_inner.clear_all_ctrl_links();
                        }
                        if !updated.live_diagnostics || !updated.enabled {
                            diags_inner.borrow_mut().clear();
                            err_inner.clear();
                            warn_inner.clear();
                            err_lbl_inner.set_text("Errors");
                            warn_lbl_inner.set_text("Warnings");
                            editor_inner.clear_all_diagnostics();
                        }
                        {
                            let mut s = settings_inner.borrow_mut();
                            s.lsp = updated;
                            let _ = s.save();
                        }
                        if needs_restart {
                            restart_inner();
                        }
                        status_inner.set_text("LSP & clangd settings saved");
                    }),
                    on_restart: {
                        let r = restart_fn.clone();
                        let s = status_msg.clone();
                        Rc::new(move || {
                            r();
                            s.set_text("Restarted clangd language server");
                        })
                    },
                    on_install_command: run_install.clone(),
                },
            );
        })
    };

    // Helper: prompt user to install clangd when an LSP feature is requested without it.
    let prompt_install_clangd: Rc<dyn Fn()> = {
        let window_clone = window.clone();
        let run_install = run_install_in_terminal.clone();
        let status_msg = status_message.clone();
        Rc::new(move || {
            let install_cmd =
                PackageManager::detect().and_then(|pm| pm.install_command_for_tools(&["clangd"]));
            status_msg.set_text("clangd is not installed — install it for live LSP intelligence");
            show_missing_tool_dialog(
                &window_clone,
                "clangd Not Installed",
                "clangd powers live diagnostics, autocomplete, hover & Go to Definition",
                "Codein++ works normally without clangd. Install it to enable intelligent C/C++ language features:",
                install_cmd,
                run_install.clone(),
            );
        })
    };

    // Clicking the status-bar LSP indicator opens LSP & clangd Settings directly.
    {
        let open_ls = open_lsp_settings.clone();
        status_lsp_btn.connect_clicked(move |_| open_ls());
    }

    // --- Helper: open Build & Toolchain Settings dialog ---
    let open_build_settings: Rc<dyn Fn()> = {
        let window_clone = window.clone();
        let settings_clone = settings.clone();
        let inv_clone = inventory.clone();
        let mode_clone = workspace_mode.clone();
        let errors_clone = errors_panel.clone();
        let warnings_clone = warnings_panel.clone();
        let refresh_pill = refresh_target_pill.clone();
        let restart_lsp_bs = restart_lsp.clone();
        let run_install = run_install_in_terminal.clone();
        let status_msg = status_message.clone();

        Rc::new(move || {
            let (current_cfg, locked_lang) = match &*mode_clone.borrow() {
                WorkspaceMode::Project { config, .. } => (
                    config.build.clone(),
                    Some(config.language.to_source_language()),
                ),
                WorkspaceMode::Playground => (settings_clone.borrow().build.clone(), None),
            };
            let current_inv = inv_clone.borrow().clone();

            let on_save: Rc<dyn Fn(BuildConfig)> = {
                let settings_inner = settings_clone.clone();
                let mode_inner = mode_clone.clone();
                let errors_inner = errors_clone.clone();
                let warnings_inner = warnings_clone.clone();
                let refresh_inner = refresh_pill.clone();
                let restart_lsp_inner = restart_lsp_bs.clone();
                let status_inner = status_msg.clone();
                Rc::new(move |updated| {
                    errors_inner.set_show_hints(updated.show_beginner_hints);
                    warnings_inner.set_show_hints(updated.show_beginner_hints);
                    match &mut *mode_inner.borrow_mut() {
                        WorkspaceMode::Project { root, config } => {
                            config.build = updated.clone();
                            let _ = config.save_to_dir(root);
                        }
                        WorkspaceMode::Playground => {}
                    }
                    {
                        let mut s = settings_inner.borrow_mut();
                        s.build = updated;
                        let _ = s.save();
                    }
                    refresh_inner();
                    restart_lsp_inner();
                    status_inner.set_text("Build settings updated");
                })
            };

            let on_rescan: Rc<dyn Fn() -> ToolchainInventory> = {
                let inv_inner = inv_clone.clone();
                let refresh_inner = refresh_pill.clone();
                let restart_lsp_inner = restart_lsp_bs.clone();
                Rc::new(move || {
                    let fresh = ToolchainInventory::detect();
                    *inv_inner.borrow_mut() = fresh.clone();
                    refresh_inner();
                    restart_lsp_inner();
                    fresh
                })
            };

            show_build_settings_dialog(
                &window_clone,
                current_cfg,
                current_inv,
                locked_lang,
                BuildDialogCallbacks {
                    on_save,
                    on_install_command: run_install.clone(),
                    on_rescan,
                },
            );
        })
    };

    // --- Helper: open Formatting Settings (`clang-format`) dialog ---
    let open_format_settings: Rc<dyn Fn()> = {
        let window_clone = window.clone();
        let settings_clone = settings.clone();
        let run_install = run_install_in_terminal.clone();
        let status_msg = status_message.clone();

        Rc::new(move || {
            let current_fmt = settings_clone.borrow().format.clone();
            let settings_inner = settings_clone.clone();
            let status_inner = status_msg.clone();

            show_format_settings_dialog(
                &window_clone,
                current_fmt,
                FormatDialogCallbacks {
                    on_save: Rc::new(move |updated: FormatConfig| {
                        let mut s = settings_inner.borrow_mut();
                        s.format = updated;
                        let _ = s.save();
                        status_inner.set_text("Formatting settings saved");
                    }),
                    on_install_command: run_install.clone(),
                },
            );
        })
    };

    {
        let open_bs = open_build_settings.clone();
        target_btn.connect_clicked(move |_| open_bs());
    }

    // --- Helper: Switch workspace into an open Project (shows Explorer + Editor tabs) ---
    let activate_project: Rc<dyn Fn(PathBuf, ProjectConfig)> = {
        let mode_clone = workspace_mode.clone();
        let explorer_clone = project_explorer.clone();
        let editor_clone = editor.clone();
        let terminal_clone = terminal.clone();
        let settings_clone = settings.clone();
        let welcome_slot = welcome_screen_slot.clone();
        let main_stack_clone = main_stack.clone();
        let sidebar_clone = sidebar.clone();
        let sidebar_stack_for_proj = sidebar_stack.clone();
        let rail_exp_btn = rail_explorer_btn.clone();
        let rail_dbg_btn_proj = rail_debug_sidebar_btn.clone();
        let syncing_toggle = syncing_sidebar_toggle.clone();
        let ws_name_clone = ws_name.clone();
        let ws_badge_clone = ws_badge.clone();
        let lang_switch_clone = lang_switch.clone();
        let promote_top_clone = promote_top_btn.clone();
        let refresh_pill = refresh_target_pill.clone();
        let restart_lsp_proj = restart_lsp.clone();
        let errors_clone = errors_panel.clone();
        let warnings_clone = warnings_panel.clone();
        let status_msg = status_message.clone();

        Rc::new(move |root_dir: PathBuf, config: ProjectConfig| {
            let entry_path = config.entry_path(&root_dir);
            let proj_name = config.name.clone();
            let lang_badge = config.language.display_name().to_string();

            errors_clone.set_show_hints(config.build.show_beginner_hints);
            warnings_clone.set_show_hints(config.build.show_beginner_hints);
            *mode_clone.borrow_mut() = WorkspaceMode::Project {
                root: root_dir.clone(),
                config: config.clone(),
            };

            explorer_clone.set_project_root(
                Some(root_dir.clone()),
                Some(&proj_name),
                config.language,
            );
            editor_clone.set_default_extension(config.language.default_source_extension());
            editor_clone.set_show_tabs(true);
            rail_exp_btn.set_visible(true);
            let show_sidebar = settings_clone.borrow().sidebar_visible;
            sidebar_stack_for_proj.set_visible_child_name("explorer");
            sidebar_clone.set_visible(show_sidebar);
            *syncing_toggle.borrow_mut() = true;
            rail_exp_btn.set_active(show_sidebar);
            rail_dbg_btn_proj.set_active(false);
            *syncing_toggle.borrow_mut() = false;

            ws_name_clone.set_text(&proj_name);
            ws_badge_clone.set_text(&lang_badge);
            lang_switch_clone.set_visible(false);
            promote_top_clone.set_visible(false);
            main_stack_clone.set_visible_child_name("workspace");

            if entry_path.is_file() {
                let _ = editor_clone.replace_all_with_file(&entry_path);
            } else if let Some(first_src) = config.collect_source_files(&root_dir).first() {
                let _ = editor_clone.replace_all_with_file(first_src);
            }

            terminal_clone.spawn_shell(Some(&root_dir));

            {
                let mut s = settings_clone.borrow_mut();
                s.record_recent_project(&root_dir);
                let _ = s.save();
                if let Some(ws) = welcome_slot.borrow().as_ref() {
                    ws.set_recent_projects(&s.recent_projects);
                }
            }

            refresh_pill();
            restart_lsp_proj();
            status_msg.set_text(&format!("Opened project '{proj_name}' ({})", root_dir.display()));
        })
    };

    // --- Helper: Switch workspace into clean single-file Playground mode (no tabs, no sidebar) ---
    let activate_playground: Rc<dyn Fn()> = {
        let mode_clone = workspace_mode.clone();
        let playground_clone = playground.clone();
        let editor_clone = editor.clone();
        let terminal_clone = terminal.clone();
        let explorer_clone = project_explorer.clone();
        let main_stack_clone = main_stack.clone();
        let sidebar_clone = sidebar.clone();
        let rail_exp_btn = rail_explorer_btn.clone();
        let rail_dbg_btn_pg = rail_debug_sidebar_btn.clone();
        let syncing_toggle_pg = syncing_sidebar_toggle.clone();
        let ws_name_clone = ws_name.clone();
        let ws_badge_clone = ws_badge.clone();
        let lang_switch_clone = lang_switch.clone();
        let promote_top_clone = promote_top_btn.clone();
        let refresh_pill = refresh_target_pill.clone();
        let restart_lsp_pg = restart_lsp.clone();
        let status_msg = status_message.clone();

        Rc::new(move || {
            *mode_clone.borrow_mut() = WorkspaceMode::Playground;
            explorer_clone.set_project_root(None, None, ProjectLanguage::Cpp);
            editor_clone.set_show_tabs(false);
            sidebar_clone.set_visible(false);
            rail_exp_btn.set_visible(false);
            *syncing_toggle_pg.borrow_mut() = true;
            rail_exp_btn.set_active(false);
            rail_dbg_btn_pg.set_active(false);
            *syncing_toggle_pg.borrow_mut() = false;

            ws_name_clone.set_text("Codein++");
            ws_badge_clone.set_text("Playground");
            lang_switch_clone.set_visible(true);
            promote_top_clone.set_visible(true);
            main_stack_clone.set_visible_child_name("workspace");

            if let Some(pg) = playground_clone.borrow().as_ref() {
                let active_path = pg.active_source_path();
                let _ = pg.ensure_source_file(pg.active_lang());
                let _ = editor_clone.replace_all_with_file(&active_path);
                terminal_clone.spawn_shell(Some(pg.root_dir()));
            }
            refresh_pill();
            restart_lsp_pg();
            status_msg.set_text("Switched to Quick Playground");
        })
    };

    // --- Helper: New Project dialog ---
    let open_new_project_wizard: Rc<dyn Fn()> = {
        let window_clone = window.clone();
        let activate_proj = activate_project.clone();
        Rc::new(move || {
            let default_parent = std::env::var("HOME")
                .map(PathBuf::from)
                .unwrap_or_else(|_| PathBuf::from("/tmp"));
            show_new_project_dialog(&window_clone, &default_parent, activate_proj.clone());
        })
    };

    // --- Helper: Open Project folder dialog ---
    let open_project_folder_dialog: Rc<dyn Fn()> = {
        let window_clone = window.clone();
        let settings_clone = settings.clone();
        let activate_proj = activate_project.clone();
        let status_msg = status_message.clone();
        Rc::new(move || {
            let dialog = gtk4::FileDialog::builder()
                .title("Open Project Folder")
                .build();
            let settings_inner = settings_clone.clone();
            let activate_inner = activate_proj.clone();
            let status_inner = status_msg.clone();
            dialog.select_folder(Some(&window_clone), gio::Cancellable::NONE, move |res| {
                if let Ok(folder) = res
                    && let Some(path) = folder.path()
                {
                    let fallback = settings_inner.borrow().build.clone();
                    match ProjectConfig::open_or_infer(&path, fallback) {
                        Ok(cfg) => activate_inner(path, cfg),
                        Err(err) => status_inner.set_text(&err),
                    }
                }
            });
        })
    };

    // --- Helper: Export CMakeLists.txt ---
    let trigger_export_cmake: Rc<dyn Fn()> = {
        let mode_clone = workspace_mode.clone();
        let explorer_clone = project_explorer.clone();
        let editor_clone = editor.clone();
        let status_msg = status_message.clone();
        Rc::new(move || match &*mode_clone.borrow() {
            WorkspaceMode::Project { root, config } => match export_cmakelists(config, root) {
                Ok(cmake_path) => {
                    explorer_clone.refresh();
                    let _ = editor_clone.open_or_reload_file(&cmake_path);
                    status_msg.set_text(&format!("Exported {}", cmake_path.display()));
                }
                Err(err) => status_msg.set_text(&err),
            },
            WorkspaceMode::Playground => {
                status_msg.set_text(
                    "Promote the Playground to a project first before exporting CMakeLists.txt",
                );
            }
        })
    };

    // Wire ProjectExplorer file opening & status callbacks.
    {
        let editor_clone = editor.clone();
        let status_msg = status_message.clone();
        project_explorer.set_on_open_file(move |path| {
            let in_bin_dir = path
                .parent()
                .and_then(|p| p.file_name())
                .and_then(|n| n.to_str())
                == Some("bin");
            if in_bin_dir {
                let fname = path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("binary");
                status_msg.set_text(&format!(
                    "Compiled binary '{fname}' — press F5 to run or right-click → Open Containing Folder"
                ));
                return;
            }
            match editor_clone.open_file(path) {
                Ok(_) => status_msg.set_text(&format!("Opened {}", path.display())),
                Err(err) => status_msg.set_text(&err),
            }
        });
    }
    {
        let status_msg = status_message.clone();
        project_explorer.set_on_status(move |msg| status_msg.set_text(&msg));
    }

    {
        let f = trigger_export_cmake.clone();
        export_cmake_btn.connect_clicked(move |_| f());
    }
    {
        let f = activate_playground.clone();
        back_to_pg_btn.connect_clicked(move |_| f());
    }

    // --- Build Welcome Screen & register both pages in `main_stack` ---
    let welcome_screen = WelcomeScreen::new(
        initial_settings.show_welcome_on_startup,
        WelcomeCallbacks {
            on_new_project: open_new_project_wizard.clone(),
            on_open_project_dialog: open_project_folder_dialog.clone(),
            on_open_recent: {
                let settings_clone = settings.clone();
                let activate_proj = activate_project.clone();
                let status_msg = status_message.clone();
                Rc::new(move |path: PathBuf| {
                    let fallback = settings_clone.borrow().build.clone();
                    match ProjectConfig::open_or_infer(&path, fallback) {
                        Ok(cfg) => activate_proj(path, cfg),
                        Err(err) => status_msg.set_text(&err),
                    }
                })
            },
            on_open_playground: activate_playground.clone(),
            on_open_format_settings: open_format_settings.clone(),
            on_open_build_settings: open_build_settings.clone(),
            on_toggle_show_on_startup: {
                let settings_clone = settings.clone();
                Rc::new(move |show: bool| {
                    let mut s = settings_clone.borrow_mut();
                    s.show_welcome_on_startup = show;
                    let _ = s.save();
                })
            },
        },
    );
    welcome_screen.set_recent_projects(&initial_settings.recent_projects);
    *welcome_screen_slot.borrow_mut() = Some(welcome_screen.clone());

    main_stack.add_named(&welcome_screen.root, Some("welcome"));
    main_stack.add_named(&workspace_row, Some("workspace"));
    if initial_settings.show_welcome_on_startup {
        main_stack.set_visible_child_name("welcome");
    } else {
        main_stack.set_visible_child_name("workspace");
    }

    let root_box = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
    root_box.append(&main_stack);
    root_box.append(&status_bar);
    window.set_child(Some(&root_box));

    {
        let stack_clone = main_stack.clone();
        let welcome_slot = welcome_screen_slot.clone();
        let settings_clone = settings.clone();
        home_btn.connect_clicked(move |_| {
            let current = stack_clone.visible_child_name();
            if current.as_deref() == Some("welcome") {
                stack_clone.set_visible_child_name("workspace");
            } else {
                if let Some(ws) = welcome_slot.borrow().as_ref() {
                    ws.set_recent_projects(&settings_clone.borrow().recent_projects);
                }
                stack_clone.set_visible_child_name("welcome");
            }
        });
    }

    // --- Helper: Promote Playground to Project ---
    let trigger_promote_playground: Rc<dyn Fn(bool)> = {
        let window_clone = window.clone();
        let playground_clone = playground.clone();
        let editor_clone = editor.clone();
        let settings_clone = settings.clone();
        let activate_proj = activate_project.clone();
        let status_msg = status_message.clone();
        let allow_close_clone = allow_close.clone();

        Rc::new(move |close_after_promote: bool| {
            let Some(pg_snapshot) = playground_clone.borrow().clone() else {
                status_msg.set_text("Playground session is unavailable");
                return;
            };

            let active_content = editor_clone.active_tab().and_then(|tab| {
                let path = tab.file_path()?;
                if path == pg_snapshot.active_source_path() {
                    Some(tab.text())
                } else {
                    None
                }
            });

            let dialog = gtk4::FileDialog::builder()
                .title("Select Destination Folder for New Project")
                .build();

            let settings_inner = settings_clone.clone();
            let activate_inner = activate_proj.clone();
            let status_inner = status_msg.clone();
            let window_inner = window_clone.clone();
            let allow_close_inner = allow_close_clone.clone();

            dialog.select_folder(Some(&window_clone), gio::Cancellable::NONE, move |res| {
                if let Ok(folder) = res
                    && let Some(dest_dir) = folder.path()
                {
                    let project_name = dest_dir
                        .file_name()
                        .and_then(|n| n.to_str())
                        .unwrap_or("codeinpp_project");

                    match pg_snapshot.promote_to_project(
                        &dest_dir,
                        project_name,
                        active_content.as_deref(),
                    ) {
                        Ok(_) => {
                            let cfg = ProjectConfig::open_or_infer(
                                &dest_dir,
                                settings_inner.borrow().build.clone(),
                            )
                            .unwrap_or_else(|_| ProjectConfig {
                                name: project_name.to_string(),
                                build: settings_inner.borrow().build.clone(),
                                ..ProjectConfig::default()
                            });
                            let _ = cfg.save_to_dir(&dest_dir);

                            if close_after_promote {
                                let _ = pg_snapshot.cleanup();
                                allow_close_inner.set(true);
                                window_inner.close();
                            } else {
                                activate_inner(dest_dir, cfg);
                            }
                        }
                        Err(err) => status_inner.set_text(&err),
                    }
                }
            });
        })
    };

    {
        let promote = trigger_promote_playground.clone();
        promote_top_btn.connect_clicked(move |_| promote(false));
    }

    // --- Helper: Reset Playground template ---
    let trigger_reset_playground: Rc<dyn Fn()> = {
        let playground_clone = playground.clone();
        let editor_clone = editor.clone();
        let status_msg = status_message.clone();
        Rc::new(move || {
            let result = playground_clone
                .borrow()
                .as_ref()
                .map(|pg| pg.reset_active());
            match result {
                Some(Ok(path)) => {
                    let _ = editor_clone.open_or_reload_file(&path);
                    status_msg.set_text("Reset Playground file to starter template");
                }
                Some(Err(err)) => status_msg.set_text(&err),
                None => status_msg.set_text("Playground session is unavailable"),
            }
        })
    };

    // --- Playground C / C++ toggle handlers (single-file swap, no extra tabs!) ---
    let switch_playground_lang: Rc<dyn Fn(PlaygroundLang)> = {
        let playground_clone = playground.clone();
        let editor_clone = editor.clone();
        let settings_clone = settings.clone();
        let refresh_pill = refresh_target_pill.clone();
        let restart_lsp_lang = restart_lsp.clone();
        let status_msg = status_message.clone();

        Rc::new(move |lang| {
            let _ = editor_clone.save_all_backed_tabs();
            let switch_result = playground_clone
                .borrow_mut()
                .as_mut()
                .map(|pg| pg.switch_language(lang));

            match switch_result {
                Some(Ok(path)) => {
                    if let Err(err) = editor_clone.replace_all_with_file(&path) {
                        status_msg.set_text(&err);
                        return;
                    }
                    {
                        let mut s = settings_clone.borrow_mut();
                        s.playground_lang = lang;
                        let _ = s.save();
                    }
                    refresh_pill();
                    restart_lsp_lang();
                    status_msg.set_text(&format!(
                        "Switched Playground to {} ({})",
                        lang.display_name(),
                        lang.filename()
                    ));
                }
                Some(Err(err)) => status_msg.set_text(&err),
                None => {}
            }
        })
    };

    {
        let switch_fn = switch_playground_lang.clone();
        c_toggle.connect_toggled(move |btn| {
            if btn.is_active() {
                switch_fn(PlaygroundLang::C);
            }
        });
    }
    {
        let switch_fn = switch_playground_lang.clone();
        cpp_toggle.connect_toggled(move |btn| {
            if btn.is_active() {
                switch_fn(PlaygroundLang::Cpp);
            }
        });
    }

    // --- Async `clang-format` Engine ---
    let run_format_active: Rc<dyn Fn(bool)> = {
        let window_clone = window.clone();
        let editor_clone = editor.clone();
        let settings_clone = settings.clone();
        let mode_clone = workspace_mode.clone();
        let format_busy = format_in_flight.clone();
        let status_msg = status_message.clone();
        let run_install = run_install_in_terminal.clone();

        Rc::new(move |save_after_format: bool| {
            let Some(tab) = editor_clone.active_tab() else {
                return;
            };
            if format_busy.get() {
                status_msg.set_text("Formatting already in progress...");
                return;
            }

            let assume_filename = tab.base_title();
            let file_path = tab.file_path();
            if !is_c_cpp_filename(&assume_filename) {
                if save_after_format {
                    let _ = tab.save();
                } else {
                    status_msg
                        .set_text("Formatting is only enabled for C/C++ source and header files");
                }
                return;
            }

            let project_root = match &*mode_clone.borrow() {
                WorkspaceMode::Project { root, .. } => Some(root.clone()),
                WorkspaceMode::Playground => None,
            };
            let fmt_cfg = settings_clone.borrow().format.clone();
            let original_code = tab.text();

            format_busy.set(true);
            status_msg.set_text("Formatting with clang-format...");

            let rx = format_code_async(
                original_code,
                assume_filename,
                file_path,
                project_root,
                fmt_cfg,
            );

            let busy_poll = format_busy.clone();
            let status_poll = status_msg.clone();
            let window_poll = window_clone.clone();
            let run_install_poll = run_install.clone();

            glib::timeout_add_local(Duration::from_millis(16), move || match rx.try_recv() {
                Ok(outcome) => {
                    busy_poll.set(false);
                    match outcome {
                        FormatOutcome::Formatted {
                            code,
                            used_local_file,
                        } => {
                            let changed = tab.apply_formatted_text(&code);
                            if save_after_format {
                                match tab.save() {
                                    Ok(true) => {
                                        if let Some(p) = tab.file_path() {
                                            status_poll.set_text(&format!(
                                                "Formatted & saved {}",
                                                p.display()
                                            ));
                                        }
                                    }
                                    Ok(false) => {}
                                    Err(err) => status_poll.set_text(&err),
                                }
                            } else if !changed {
                                status_poll.set_text("Already formatted");
                            } else if let Some(local) = used_local_file {
                                status_poll.set_text(&format!(
                                    "Formatted using local {}",
                                    local.display()
                                ));
                            } else {
                                status_poll
                                    .set_text("Formatted using Codein++ clang-format style");
                            }
                        }
                        FormatOutcome::ToolMissing { install_command } => {
                            if save_after_format {
                                let _ = tab.save();
                                status_poll.set_text(
                                    "Saved (clang-format not installed — open Settings to install)",
                                );
                            } else {
                                status_poll
                                    .set_text("clang-format is not installed on this system");
                                show_missing_clang_format_dialog(
                                    &window_poll,
                                    install_command,
                                    run_install_poll.clone(),
                                );
                            }
                        }
                        FormatOutcome::Failed(err) => {
                            if save_after_format {
                                let _ = tab.save();
                            }
                            status_poll.set_text(&err);
                        }
                    }
                    glib::ControlFlow::Break
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => glib::ControlFlow::Continue,
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    busy_poll.set(false);
                    glib::ControlFlow::Break
                }
            });
        })
    };

    {
        let fmt_fn = run_format_active.clone();
        format_btn.connect_clicked(move |_| fmt_fn(false));
    }

    // --- Errors & Warnings panel click -> jump to file:line:col + sync beginner hints toggle ---
    {
        let on_diag_jump: Rc<dyn Fn(&BuildDiagnostic)> = {
            let editor_clone = editor.clone();
            let last_dir_clone = last_build_dir.clone();
            let last_diags_clone = last_diagnostics.clone();
            let status_msg = status_message.clone();
            Rc::new(move |diag: &BuildDiagnostic| {
                let Some(raw_file) = &diag.file else {
                    return;
                };
                let resolved = if raw_file.is_absolute() {
                    raw_file.clone()
                } else if let Some(base) = last_dir_clone.borrow().as_ref() {
                    base.join(raw_file)
                } else {
                    raw_file.clone()
                };

                let target_line = diag.line.unwrap_or(1);
                match editor_clone.open_at_location(&resolved, target_line, diag.column) {
                    Ok(()) => {
                        editor_clone.apply_diagnostics(
                            &last_diags_clone.borrow(),
                            last_dir_clone.borrow().as_deref(),
                        );
                        status_msg.set_text(&format!("Jumped to {}", diag.location_label()));
                    }
                    Err(err) => status_msg.set_text(&err),
                }
            })
        };
        {
            let f = on_diag_jump.clone();
            errors_panel.set_on_select(move |diag| f(diag));
        }
        {
            let f = on_diag_jump.clone();
            warnings_panel.set_on_select(move |diag| f(diag));
        }
        {
            let warn_peer = warnings_panel.clone();
            errors_panel.set_on_hints_toggled(move |show| warn_peer.set_show_hints(show));
        }
        {
            let err_peer = errors_panel.clone();
            warnings_panel.set_on_hints_toggled(move |show| err_peer.set_show_hints(show));
        }
    }

    // --- Helper: show the Run & Debug sidebar cleanly (VS Code style) ---
    let open_debug_sidebar: Rc<dyn Fn()> = {
        let sidebar_clone = sidebar.clone();
        let sidebar_stack_clone = sidebar_stack.clone();
        let rail_exp_btn = rail_explorer_btn.clone();
        let rail_dbg_btn = rail_debug_sidebar_btn.clone();
        let syncing_clone = syncing_sidebar_toggle.clone();
        Rc::new(move || {
            sidebar_stack_clone.set_visible_child_name("debug");
            sidebar_clone.set_visible(true);
            *syncing_clone.borrow_mut() = true;
            rail_exp_btn.set_active(false);
            rail_dbg_btn.set_active(true);
            *syncing_clone.borrow_mut() = false;
        })
    };

    // --- Helper: restore normal UI immediately when debugging finishes or Stop is pressed ---
    let restore_after_debug: Rc<dyn Fn(&str)> = {
        let dbg_slot = active_debugger.clone();
        let paused_flag = debugger_paused.clone();
        let debug_ui_clone = debug_ui.clone();
        let editor_clone = editor.clone();
        let term_clone = terminal.clone();
        let sidebar_clone = sidebar.clone();
        let sidebar_stack_clone = sidebar_stack.clone();
        let rail_exp_btn = rail_explorer_btn.clone();
        let rail_dbg_btn = rail_debug_sidebar_btn.clone();
        let syncing_clone = syncing_sidebar_toggle.clone();
        let mode_clone = workspace_mode.clone();
        let settings_clone = settings.clone();
        let status_msg = status_message.clone();

        Rc::new(move |msg: &str| {
            *dbg_slot.borrow_mut() = None;
            paused_flag.set(false);
            debug_ui_clone.set_session_state(false, false);
            debug_ui_clone.set_status("Idle");
            debug_ui_clone.clear_runtime_data();
            editor_clone.clear_debug_highlight();
            term_clone.finish_debug_tty(msg);

            match &*mode_clone.borrow() {
                WorkspaceMode::Project { .. } => {
                    let show_explorer = settings_clone.borrow().sidebar_visible;
                    sidebar_stack_clone.set_visible_child_name("explorer");
                    sidebar_clone.set_visible(show_explorer);
                    *syncing_clone.borrow_mut() = true;
                    rail_exp_btn.set_active(show_explorer);
                    rail_dbg_btn.set_active(false);
                    *syncing_clone.borrow_mut() = false;
                }
                WorkspaceMode::Playground => {
                    sidebar_clone.set_visible(false);
                    *syncing_clone.borrow_mut() = true;
                    rail_exp_btn.set_active(false);
                    rail_dbg_btn.set_active(false);
                    *syncing_clone.borrow_mut() = false;
                }
            }
            status_msg.set_text(msg);
        })
    };
    *restore_layout_after_debug_slot.borrow_mut() = Some(restore_after_debug.clone());

    // --- Sync gutter breakpoint toggles with live GDB session & Breakpoints sidebar ---
    {
        let dbg_slot = active_debugger.clone();
        let editor_clone = editor.clone();
        let debug_ui_clone = debug_ui.clone();
        let status_msg = status_message.clone();
        editor.set_on_breakpoint_toggled(move |path, line, enabled| {
            if let Some(client) = dbg_slot.borrow().as_ref() {
                if enabled {
                    client.insert_breakpoint(path, line);
                } else {
                    client.remove_breakpoint(path, line);
                }
            }
            debug_ui_clone.set_breakpoints(&editor_clone.all_breakpoints());
            let fname = path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("file");
            status_msg.set_text(&format!(
                "Breakpoint {} at {fname}:{line}",
                if enabled { "set" } else { "removed" }
            ));
        });
    }

    // --- Helper: Start GDB/MI debugging session for a freshly compiled binary ---
    type LaunchGdbFn = Rc<dyn Fn(PathBuf, Option<PathBuf>, Vec<String>)>;
    let launch_gdb_session: LaunchGdbFn = {
        let editor_clone = editor.clone();
        let debug_ui_clone = debug_ui.clone();
        let bottom_clone = bottom_notebook.clone();
        let term_clone = terminal.clone();
        let dbg_slot = active_debugger.clone();
        let paused_flag = debugger_paused.clone();
        let status_msg = status_message.clone();
        let show_dbg_sidebar = open_debug_sidebar.clone();
        let restore_dbg_ui = restore_after_debug.clone();

        Rc::new(
            move |binary: PathBuf, working_dir: Option<PathBuf>, prog_args: Vec<String>| {
                if let Some(old) = dbg_slot.borrow_mut().take() {
                    old.stop();
                }

                let breakpoints = editor_clone.all_breakpoints();
                debug_ui_clone.set_breakpoints(&breakpoints);
                let watches = debug_ui_clone.current_watches();
                debug_ui_clone.clear_runtime_data();
                debug_ui_clone.clear_console();
                debug_ui_clone.append_console(&format!(
                    "Starting GDB for {}...\n",
                    binary.display()
                ));

                // Attach a live VTE4 PTY to the debugged program so printf/cout flushes line-by-line
                // and scanf/cin accepts interactive input while stepping.
                let debug_tty = term_clone.prepare_debug_tty().ok();

                match GdbMiClient::start(
                    &binary,
                    working_dir.as_deref(),
                    &breakpoints,
                    &prog_args,
                    &watches,
                    debug_tty.as_deref(),
                ) {
                    Ok((client, rx)) => {
                        *dbg_slot.borrow_mut() = Some(client);
                        paused_flag.set(false);
                        debug_ui_clone.set_session_state(true, false);
                        debug_ui_clone.set_status("Starting...");
                        show_dbg_sidebar();
                        bottom_clone.set_visible(true);
                        // Show Terminal (page 0) for live line-by-line I/O when PTY is active.
                        bottom_clone.set_current_page(Some(if debug_tty.is_some() { 0 } else { 4 }));
                        status_msg.set_text("Debugging session started (GDB)");

                        let dbg_poll = dbg_slot.clone();
                        let paused_poll = paused_flag.clone();
                        let ui_poll = debug_ui_clone.clone();
                        let editor_poll = editor_clone.clone();
                        let status_poll = status_msg.clone();
                        let restore_poll = restore_dbg_ui.clone();

                        glib::timeout_add_local(Duration::from_millis(20), move || {
                            loop {
                                match rx.try_recv() {
                                    Ok(DebugEvent::Started) => {
                                        ui_poll.set_status("Running");
                                    }
                                    Ok(DebugEvent::Running) => {
                                        paused_poll.set(false);
                                        ui_poll.set_session_state(true, false);
                                        ui_poll.set_status("Running");
                                        editor_poll.clear_debug_highlight();
                                    }
                                    Ok(DebugEvent::Stopped(info)) => {
                                        if info.reason.is_exit() {
                                            paused_poll.set(false);
                                            ui_poll.set_session_state(true, false);
                                            editor_poll.clear_debug_highlight();
                                            let label = info.reason.display_label();
                                            ui_poll.set_status(&label);
                                            ui_poll.append_console(&format!("\n[{label}]\n"));
                                            status_poll.set_text(&label);
                                        } else {
                                            paused_poll.set(true);
                                            ui_poll.set_session_state(true, true);
                                            let short_reason = match &info.reason {
                                                crate::debug::mi_parser::StopReason::BreakpointHit => {
                                                    "Paused on breakpoint".to_string()
                                                }
                                                other => other.display_label(),
                                            };
                                            ui_poll.set_status(&short_reason);
                                            let loc = info
                                                .frame
                                                .as_ref()
                                                .map(|f| f.display_location())
                                                .unwrap_or_default();
                                            status_poll.set_text(&if loc.is_empty() {
                                                short_reason
                                            } else {
                                                format!("{short_reason} at {loc}")
                                            });

                                            if let Some(frame) = &info.frame
                                                && let (Some(path), Some(line)) =
                                                    (&frame.fullname, frame.line)
                                            {
                                                let _ = editor_poll
                                                    .highlight_debug_location(path, line);
                                            }
                                        }
                                    }
                                    Ok(DebugEvent::FramesUpdated(frames)) => {
                                        ui_poll.set_frames(&frames);
                                    }
                                    Ok(DebugEvent::LocalsUpdated(vars)) => {
                                        ui_poll.set_locals(&vars);
                                    }
                                    Ok(DebugEvent::WatchUpdated { expression, value }) => {
                                        ui_poll.update_watch_value(expression, value);
                                    }
                                    Ok(DebugEvent::ConsoleOutput(text))
                                    | Ok(DebugEvent::ProgramOutput(text)) => {
                                        ui_poll.append_console(&text);
                                    }
                                    Ok(DebugEvent::Error(err)) => {
                                        ui_poll.append_console(&format!("[error] {err}\n"));
                                    }
                                    Ok(DebugEvent::Exited(msg)) => {
                                        restore_poll(&msg);
                                        return glib::ControlFlow::Break;
                                    }
                                    Err(std::sync::mpsc::TryRecvError::Empty) => {
                                        return glib::ControlFlow::Continue;
                                    }
                                    Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                                        if dbg_poll.borrow().is_some() {
                                            restore_poll("Debug session ended");
                                        }
                                        return glib::ControlFlow::Break;
                                    }
                                }
                            }
                        });
                    }
                    Err(err) => {
                        debug_ui_clone.set_status("Error");
                        status_msg.set_text(&err);
                    }
                }
            },
        )
    };

    // --- Async Build, Build+Run & Build+Debug Engine ---
    #[derive(Clone, Copy, PartialEq, Eq)]
    enum BuildActionMode {
        CompileOnly,
        Run,
        Debug,
    }

    let trigger_build: Rc<dyn Fn(BuildActionMode)> = {
        let window_clone = window.clone();
        let main_stack_clone = main_stack.clone();
        let editor_clone = editor.clone();
        let settings_clone = settings.clone();
        let inv_clone = inventory.clone();
        let playground_clone = playground.clone();
        let mode_clone = workspace_mode.clone();
        let build_out_clone = build_output.clone();
        let explorer_for_build = project_explorer.clone();
        let errors_clone = errors_panel.clone();
        let warnings_clone = warnings_panel.clone();
        let errors_tab_lbl = errors_tab_text.clone();
        let warnings_tab_lbl = warnings_tab_text.clone();
        let bottom_clone = bottom_notebook.clone();
        let term_clone = terminal.clone();
        let status_msg = status_message.clone();
        let cancel_slot = active_build_cancel.clone();
        let last_dir_slot = last_build_dir.clone();
        let last_diags_slot = last_diagnostics.clone();
        let build_btn_clone = build_btn.clone();
        let run_btn_clone = run_btn.clone();
        let debug_btn_clone = debug_btn.clone();
        let open_bs = open_build_settings.clone();
        let launch_gdb = launch_gdb_session.clone();
        let run_install = run_install_in_terminal.clone();

        Rc::new(move |action_mode: BuildActionMode| {
            main_stack_clone.set_visible_child_name("workspace");

            if action_mode == BuildActionMode::Debug && find_in_path("gdb").is_none() {
                let install_cmd = PackageManager::detect()
                    .and_then(|pm| pm.install_command_for_tools(&["gdb"]));
                status_msg.set_text("GDB ('gdb') is not installed on this system");
                show_missing_tool_dialog(
                    &window_clone,
                    "GDB Not Installed",
                    "GDB is required for debugging C/C++ programs",
                    "Codein++ uses GDB (gdb --interpreter=mi) for breakpoints, stepping and variable inspection.",
                    install_cmd,
                    run_install.clone(),
                );
                return;
            }

            if cancel_slot.borrow().is_some() {
                status_msg.set_text("A build is already running — press Stop (Shift+F5) to cancel");
                return;
            }

            let inv_snapshot = inv_clone.borrow().clone();
            let current_mode = mode_clone.borrow().clone();

            let (invocation, working_dir, build_cfg, target_display) = match current_mode {
                WorkspaceMode::Project { root, config } => {
                    if let Err(err) = editor_clone.save_all_backed_tabs() {
                        status_msg.set_text(&err);
                        return;
                    }
                    let sources = config.collect_source_files(&root);
                    let include_dirs = config.resolved_include_dirs(&root);
                    let output_binary = config.output_binary_path(&root);
                    if let Some(parent) = output_binary.parent() {
                        let _ = fs::create_dir_all(parent);
                    }
                    let cfg = if action_mode == BuildActionMode::Debug {
                        config.build.for_debugging()
                    } else {
                        config.build.clone()
                    };
                    match cfg.build_project_invocation(
                        config.language.to_source_language(),
                        &sources,
                        &include_dirs,
                        &output_binary,
                        &inv_snapshot,
                    ) {
                        Ok(inv) => (inv, Some(root), cfg, config.name),
                        Err(err) => {
                            build_out_clone.clear();
                            build_out_clone.append_tagged(&format!("{err}\n"), Some("error"));
                            bottom_clone.set_visible(true);
                            bottom_clone.set_current_page(Some(1));
                            status_msg.set_text(&err);
                            open_bs();
                            return;
                        }
                    }
                }
                WorkspaceMode::Playground => {
                    let Some(tab) = editor_clone.active_tab() else {
                        status_msg.set_text("No active file to build");
                        return;
                    };
                    let source_path = match tab.save() {
                        Ok(true) => match tab.file_path() {
                            Some(p) => p,
                            None => return,
                        },
                        Ok(false) => {
                            let Some(pg) = playground_clone.borrow().clone() else {
                                status_msg.set_text("Please save this file (Ctrl+S) before building");
                                return;
                            };
                            let fallback_path = pg.active_source_path();
                            if let Err(err) = tab.save_to(&fallback_path) {
                                status_msg.set_text(&err);
                                return;
                            }
                            fallback_path
                        }
                        Err(err) => {
                            status_msg.set_text(&err);
                            return;
                        }
                    };
                    let output_binary =
                        resolve_output_binary(&source_path, playground_clone.borrow().as_ref());
                    let working_dir = source_path.parent().map(Path::to_path_buf);
                    let raw_cfg = settings_clone.borrow().build.clone();
                    let cfg = if action_mode == BuildActionMode::Debug {
                        raw_cfg.for_debugging()
                    } else {
                        raw_cfg
                    };
                    let label = source_path
                        .file_name()
                        .and_then(|n| n.to_str())
                        .unwrap_or("source")
                        .to_string();
                    match cfg.build_invocation(&source_path, &output_binary, &inv_snapshot) {
                        Ok(inv) => (inv, working_dir, cfg, label),
                        Err(err) => {
                            build_out_clone.clear();
                            build_out_clone.append_tagged(&format!("{err}\n"), Some("error"));
                            bottom_clone.set_visible(true);
                            bottom_clone.set_current_page(Some(1));
                            status_msg.set_text(&err);
                            open_bs();
                            return;
                        }
                    }
                }
            };

            *last_dir_slot.borrow_mut() = working_dir.clone();

            build_out_clone.clear();
            errors_clone.clear();
            warnings_clone.clear();
            editor_clone.clear_all_diagnostics();
            last_diags_slot.borrow_mut().clear();
            errors_tab_lbl.set_text("Errors");
            warnings_tab_lbl.set_text("Warnings");
            bottom_clone.set_visible(true);
            bottom_clone.set_current_page(Some(1));
            build_btn_clone.set_sensitive(false);
            run_btn_clone.set_sensitive(false);
            debug_btn_clone.set_sensitive(false);
            status_msg.set_text(&format!("Building {target_display}..."));

            let (rx, cancel_handle) = start_async_build(invocation, working_dir.clone());
            *cancel_slot.borrow_mut() = Some(cancel_handle);

            let build_out_poll = build_out_clone.clone();
            let explorer_poll = explorer_for_build.clone();
            let errors_poll = errors_clone.clone();
            let warnings_poll = warnings_clone.clone();
            let editor_poll = editor_clone.clone();
            let last_dir_poll = last_dir_slot.clone();
            let last_diags_poll = last_diags_slot.clone();
            let errors_lbl_poll = errors_tab_lbl.clone();
            let warnings_lbl_poll = warnings_tab_lbl.clone();
            let bottom_poll = bottom_clone.clone();
            let term_poll = term_clone.clone();
            let status_poll = status_msg.clone();
            let cancel_poll = cancel_slot.clone();
            let build_btn_poll = build_btn_clone.clone();
            let run_btn_poll = run_btn_clone.clone();
            let debug_btn_poll = debug_btn_clone.clone();
            let cfg_for_run = build_cfg.clone();
            let launch_gdb_poll = launch_gdb.clone();
            let wd_for_dbg = working_dir;

            glib::timeout_add_local(Duration::from_millis(20), move || {
                loop {
                    match rx.try_recv() {
                        Ok(BuildEvent::OutputLine(line)) => {
                            build_out_poll.append_line(&line);
                        }
                        Ok(BuildEvent::Finished(outcome)) => {
                            *cancel_poll.borrow_mut() = None;
                            build_btn_poll.set_sensitive(true);
                            run_btn_poll.set_sensitive(true);
                            debug_btn_poll.set_sensitive(true);

                            let (errors, warnings) = count_errors_and_warnings(&outcome.diagnostics);
                            if errors > 0 {
                                errors_lbl_poll.set_text(&format!("Errors ({errors})"));
                            } else {
                                errors_lbl_poll.set_text("Errors");
                            }
                            if warnings > 0 {
                                warnings_lbl_poll.set_text(&format!("Warnings ({warnings})"));
                            } else {
                                warnings_lbl_poll.set_text("Warnings");
                            }
                            errors_poll.set_diagnostics(outcome.diagnostics.clone());
                            warnings_poll.set_diagnostics(outcome.diagnostics.clone());
                            *last_diags_poll.borrow_mut() = outcome.diagnostics.clone();
                            editor_poll.apply_diagnostics(
                                &outcome.diagnostics,
                                last_dir_poll.borrow().as_deref(),
                            );

                            if outcome.cancelled {
                                build_out_poll.append_tagged("\nBuild cancelled.\n", Some("warning"));
                                status_poll.set_text("Build cancelled");
                            } else if outcome.success {
                                explorer_poll.refresh();
                                build_out_poll.append_tagged(
                                    &format!(
                                        "\nBuild succeeded in {} ms ({warnings} warning{}).\n",
                                        outcome.duration_ms,
                                        if warnings == 1 { "" } else { "s" }
                                    ),
                                    Some("success"),
                                );
                                match action_mode {
                                    BuildActionMode::Run => {
                                        let run_args = split_shell_words(&cfg_for_run.run_args);
                                        if cfg_for_run.use_external_terminal {
                                            match launch_in_external_terminal(
                                                &cfg_for_run.external_terminal_cmd,
                                                &outcome.output_binary,
                                                &run_args,
                                                wd_for_dbg.as_deref(),
                                            ) {
                                                Ok(term_name) => {
                                                    status_poll.set_text(&format!(
                                                        "Build succeeded ({} ms) — running in external terminal ({term_name})",
                                                        outcome.duration_ms
                                                    ));
                                                }
                                                Err(err) => {
                                                    status_poll.set_text(&format!(
                                                        "{err} — falling back to embedded Terminal"
                                                    ));
                                                    bottom_poll.set_visible(true);
                                                    bottom_poll.set_current_page(Some(0));
                                                    term_poll.run_binary(
                                                        &outcome.output_binary,
                                                        &run_args,
                                                        wd_for_dbg.as_deref(),
                                                    );
                                                }
                                            }
                                        } else {
                                            status_poll.set_text(&format!(
                                                "Build succeeded ({} ms) — running in Terminal",
                                                outcome.duration_ms
                                            ));
                                            bottom_poll.set_visible(true);
                                            bottom_poll.set_current_page(Some(0));
                                            term_poll.run_binary(
                                                &outcome.output_binary,
                                                &run_args,
                                                wd_for_dbg.as_deref(),
                                            );
                                        }
                                    }
                                    BuildActionMode::Debug => {
                                        let args = split_shell_words(&cfg_for_run.run_args);
                                        launch_gdb_poll(
                                            outcome.output_binary.clone(),
                                            wd_for_dbg.clone(),
                                            args,
                                        );
                                    }
                                    BuildActionMode::CompileOnly => {
                                        status_poll.set_text(&format!(
                                            "Build succeeded in {} ms",
                                            outcome.duration_ms
                                        ));
                                    }
                                }
                            } else {
                                let code_info = outcome
                                    .exit_code
                                    .map(|c| format!(" (exit code {c})"))
                                    .unwrap_or_default();
                                build_out_poll.append_tagged(
                                    &format!(
                                        "\nBuild failed{code_info}: {errors} error(s), {warnings} warning(s).\n"
                                    ),
                                    Some("error"),
                                );
                                status_poll.set_text(&format!(
                                    "Build failed: {errors} error(s), {warnings} warning(s)"
                                ));
                                if errors > 0 {
                                    bottom_poll.set_visible(true);
                                    bottom_poll.set_current_page(Some(2));
                                } else if warnings > 0 {
                                    bottom_poll.set_visible(true);
                                    bottom_poll.set_current_page(Some(3));
                                }
                            }
                            return glib::ControlFlow::Break;
                        }
                        Err(std::sync::mpsc::TryRecvError::Empty) => {
                            return glib::ControlFlow::Continue;
                        }
                        Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                            *cancel_poll.borrow_mut() = None;
                            build_btn_poll.set_sensitive(true);
                            run_btn_poll.set_sensitive(true);
                            debug_btn_poll.set_sensitive(true);
                            return glib::ControlFlow::Break;
                        }
                    }
                }
            });
        })
    };

    let trigger_stop: Rc<dyn Fn()> = {
        let cancel_slot = active_build_cancel.clone();
        let dbg_slot = active_debugger.clone();
        let restore_dbg_ui = restore_after_debug.clone();
        let term_clone = terminal.clone();
        let status_msg = status_message.clone();
        Rc::new(move || {
            if let Some(client) = dbg_slot.borrow_mut().take() {
                client.stop();
                restore_dbg_ui("Debug session stopped");
            } else if let Some(handle) = cancel_slot.borrow().as_ref() {
                handle.cancel();
                status_msg.set_text("Stopping build...");
            } else {
                term_clone.send_interrupt();
                status_msg.set_text("Sent interrupt (Ctrl+C) to Terminal");
            }
        })
    };

    {
        let f = trigger_build.clone();
        build_btn.connect_clicked(move |_| f(BuildActionMode::CompileOnly));
    }
    {
        let f = trigger_build.clone();
        run_btn.connect_clicked(move |_| f(BuildActionMode::Run));
    }
    {
        let f = trigger_build.clone();
        debug_btn.connect_clicked(move |_| f(BuildActionMode::Debug));
    }
    {
        let f = trigger_stop.clone();
        stop_btn.connect_clicked(move |_| f());
    }

    // --- Wire Rail buttons (VS Code Activity Bar: Explorer <-> Run & Debug sidebar) ---
    {
        let sidebar_clone = sidebar.clone();
        let sidebar_stack_clone = sidebar_stack.clone();
        let rail_dbg_btn = rail_debug_sidebar_btn.clone();
        let settings_clone = settings.clone();
        let mode_clone = workspace_mode.clone();
        let syncing_clone = syncing_sidebar_toggle.clone();
        rail_explorer_btn.connect_toggled(move |btn| {
            if *syncing_clone.borrow() {
                return;
            }
            if matches!(*mode_clone.borrow(), WorkspaceMode::Playground) {
                sidebar_clone.set_visible(false);
                return;
            }
            let active = btn.is_active();
            if active {
                sidebar_stack_clone.set_visible_child_name("explorer");
                sidebar_clone.set_visible(true);
                *syncing_clone.borrow_mut() = true;
                rail_dbg_btn.set_active(false);
                *syncing_clone.borrow_mut() = false;
                settings_clone.borrow_mut().sidebar_visible = true;
            } else {
                sidebar_clone.set_visible(false);
                settings_clone.borrow_mut().sidebar_visible = false;
            }
        });
    }

    {
        let sidebar_clone = sidebar.clone();
        let sidebar_stack_clone = sidebar_stack.clone();
        let rail_exp_btn = rail_explorer_btn.clone();
        let syncing_clone = syncing_sidebar_toggle.clone();
        let editor_clone = editor.clone();
        let debug_ui_clone = debug_ui.clone();
        rail_debug_sidebar_btn.connect_toggled(move |btn| {
            if *syncing_clone.borrow() {
                return;
            }
            let active = btn.is_active();
            if active {
                debug_ui_clone.set_breakpoints(&editor_clone.all_breakpoints());
                sidebar_stack_clone.set_visible_child_name("debug");
                sidebar_clone.set_visible(true);
                *syncing_clone.borrow_mut() = true;
                rail_exp_btn.set_active(false);
                *syncing_clone.borrow_mut() = false;
            } else {
                sidebar_clone.set_visible(false);
            }
        });
    }

    {
        let editor_clone = editor.clone();
        rail_find_btn.connect_clicked(move |_| editor_clone.show_find(false));
    }

    let select_or_toggle_bottom_page = {
        let bottom_clone = bottom_notebook.clone();
        let settings_clone = settings.clone();
        Rc::new(move |page: u32| {
            let currently_visible = bottom_clone.is_visible();
            let current_page = bottom_clone.current_page();
            if currently_visible && current_page == Some(page) {
                bottom_clone.set_visible(false);
                settings_clone.borrow_mut().bottom_panel_visible = false;
            } else {
                bottom_clone.set_visible(true);
                bottom_clone.set_current_page(Some(page));
                settings_clone.borrow_mut().bottom_panel_visible = true;
            }
        })
    };

    {
        let f = select_or_toggle_bottom_page.clone();
        rail_terminal_btn.connect_clicked(move |_| f(0));
    }
    {
        let f = select_or_toggle_bottom_page.clone();
        rail_build_btn.connect_clicked(move |_| f(1));
    }
    {
        let f = select_or_toggle_bottom_page.clone();
        rail_errors_btn.connect_clicked(move |_| f(2));
    }
    {
        let f = select_or_toggle_bottom_page.clone();
        rail_warnings_btn.connect_clicked(move |_| f(3));
    }
    {
        let f = select_or_toggle_bottom_page.clone();
        rail_console_btn.connect_clicked(move |_| f(4));
    }
    {
        let bottom_clone = bottom_notebook.clone();
        let settings_clone = settings.clone();
        hide_bottom_btn.connect_clicked(move |_| {
            bottom_clone.set_visible(false);
            settings_clone.borrow_mut().bottom_panel_visible = false;
        });
    }

    // --- Wire LSP live document sync, auto-trigger completions, tab close & Ctrl+Click Go to Definition ---
    let current_lsp_project_lang = {
        let mode_clone = workspace_mode.clone();
        let settings_clone = settings.clone();
        Rc::new(move || -> Option<SourceLanguage> {
            match &*mode_clone.borrow() {
                WorkspaceMode::Project { config, .. } => {
                    Some(config.language.to_source_language())
                }
                WorkspaceMode::Playground => Some(match settings_clone.borrow().playground_lang {
                    PlaygroundLang::C => SourceLanguage::C,
                    PlaygroundLang::Cpp => SourceLanguage::Cpp,
                }),
            }
        })
    };

    let trigger_lsp_completion: Rc<dyn Fn(bool)> = {
        let editor_clone = editor.clone();
        let lsp_slot = active_lsp.clone();
        let settings_clone = settings.clone();
        let pend_comp = pending_completion_id.clone();
        let proj_lang_fn = current_lsp_project_lang.clone();
        let prompt_fn = prompt_install_clangd.clone();
        let status_msg = status_message.clone();

        Rc::new(move |interactive: bool| {
            if !settings_clone.borrow().lsp.enabled {
                if interactive {
                    status_msg.set_text("LSP is disabled — enable it in LSP & clangd Settings");
                }
                return;
            }
            let Some(client) = lsp_slot.borrow().clone() else {
                if interactive {
                    prompt_fn();
                }
                return;
            };
            let Some(tab) = editor_clone.active_tab() else {
                return;
            };
            let Some(path) = tab.file_path() else {
                if interactive {
                    status_msg.set_text("Save this file first to enable clangd autocomplete");
                }
                return;
            };
            let Some(lang_id) = language_id_for_path(&path, proj_lang_fn()) else {
                return;
            };
            client.sync_document(&path, lang_id, &tab.text());
            let (line, col) = tab.cursor_position();
            if let Some(req_id) =
                client.request_completion(&path, line.max(1) as u32, col.max(1) as u32)
            {
                pend_comp.set(req_id);
            }
        })
    };

    let trigger_lsp_hover: Rc<dyn Fn()> = {
        let editor_clone = editor.clone();
        let lsp_slot = active_lsp.clone();
        let settings_clone = settings.clone();
        let pend_hover = pending_hover_id.clone();
        let pend_anc = pending_hover_anchor.clone();
        let pend_int = pending_hover_interactive.clone();
        let proj_lang_fn = current_lsp_project_lang.clone();
        let prompt_fn = prompt_install_clangd.clone();
        let status_msg = status_message.clone();

        Rc::new(move || {
            if !settings_clone.borrow().lsp.enabled {
                status_msg.set_text("LSP is disabled — enable it in LSP & clangd Settings");
                return;
            }
            let Some(client) = lsp_slot.borrow().clone() else {
                prompt_fn();
                return;
            };
            let Some(tab) = editor_clone.active_tab() else {
                return;
            };
            let Some(path) = tab.file_path() else {
                status_msg.set_text("Save this file first to inspect symbols with clangd");
                return;
            };
            let Some(lang_id) = language_id_for_path(&path, proj_lang_fn()) else {
                return;
            };
            client.sync_document(&path, lang_id, &tab.text());
            let (line, col) = tab.cursor_position();
            *pend_anc.borrow_mut() = None;
            pend_int.set(true);
            if let Some(req_id) = client.request_hover(&path, line.max(1) as u32, col.max(1) as u32)
            {
                pend_hover.set(req_id);
            }
        })
    };

    type LspDefFn = Rc<dyn Fn(Option<(u32, u32)>)>;
    let trigger_lsp_definition: LspDefFn = {
        let editor_clone = editor.clone();
        let lsp_slot = active_lsp.clone();
        let settings_clone = settings.clone();
        let pend_def = pending_definition_id.clone();
        let proj_lang_fn = current_lsp_project_lang.clone();
        let prompt_fn = prompt_install_clangd.clone();
        let status_msg = status_message.clone();

        Rc::new(move |explicit_pos: Option<(u32, u32)>| {
            if !settings_clone.borrow().lsp.enabled {
                status_msg.set_text("LSP is disabled — enable it in LSP & clangd Settings");
                return;
            }
            let Some(client) = lsp_slot.borrow().clone() else {
                prompt_fn();
                return;
            };
            let Some(tab) = editor_clone.active_tab() else {
                return;
            };
            let Some(path) = tab.file_path() else {
                status_msg.set_text("Save this file first to use Go to Definition");
                return;
            };
            let Some(lang_id) = language_id_for_path(&path, proj_lang_fn()) else {
                return;
            };
            client.sync_document(&path, lang_id, &tab.text());
            let (line, col) = explicit_pos.unwrap_or_else(|| {
                let (l, c) = tab.cursor_position();
                (l.max(1) as u32, c.max(1) as u32)
            });
            if let Some(req_id) = client.request_definition(&path, line, col) {
                pend_def.set(req_id);
            }
        })
    };

    // Automatic autocomplete while typing (identifiers + `.`, `->`, `::`) & debounced live `didChange`.
    {
        let lsp_slot = active_lsp.clone();
        let settings_clone = settings.clone();
        let serial = lsp_edit_serial.clone();
        let comp_serial = lsp_comp_serial.clone();
        let proj_lang_fn = current_lsp_project_lang.clone();
        let pop = lsp_popovers.clone();
        let comp_fn = trigger_lsp_completion.clone();

        editor.set_on_buffer_edited(move |tab| {
            pop.hide_hover();
            let tail = tab.chars_before_cursor();
            let prefix = tab.identifier_prefix_before_cursor();
            let is_member_trigger =
                tail.ends_with('.') || tail.ends_with("->") || tail.ends_with("::");

            if pop.is_completion_visible()
                && !is_member_trigger
                && (prefix.is_empty()
                    || tail
                        .chars()
                        .last()
                        .map(|c| c.is_whitespace() || matches!(c, ';' | '(' | ')' | '{' | '}' | ','))
                        .unwrap_or(false))
            {
                pop.hide_completions();
            }

            let lsp_cfg = settings_clone.borrow().lsp.clone();
            if !lsp_cfg.enabled || lsp_slot.borrow().is_none() {
                return;
            }
            let Some(path) = tab.file_path() else {
                return;
            };
            let Some(lang_id) = language_id_for_path(&path, proj_lang_fn()) else {
                return;
            };

            if lsp_cfg.auto_complete_on_type {
                if is_member_trigger {
                    comp_fn(false);
                    return;
                }
                let should_auto_suggest =
                    prefix.len() >= 2 || (pop.is_completion_visible() && !prefix.is_empty());
                if should_auto_suggest {
                    let next_comp = comp_serial.get().wrapping_add(1);
                    comp_serial.set(next_comp);
                    let comp_check = comp_serial.clone();
                    let comp_delay = comp_fn.clone();
                    glib::timeout_add_local_once(Duration::from_millis(160), move || {
                        if comp_check.get() == next_comp {
                            comp_delay(false);
                        }
                    });
                }
            }

            // Debounce typing using the user-configured Error Parsing Delay before syncing clangd.
            let diag_delay_ms = lsp_cfg.diagnostics_delay_ms.clamp(100, 3000) as u64;
            let next_seq = serial.get().wrapping_add(1);
            serial.set(next_seq);
            let serial_check = serial.clone();
            let lsp_delay = lsp_slot.clone();
            let tab_delay = tab.clone();
            glib::timeout_add_local_once(Duration::from_millis(diag_delay_ms), move || {
                if serial_check.get() != next_seq {
                    return;
                }
                if let Some(client) = lsp_delay.borrow().as_ref() {
                    client.sync_document(&path, lang_id, &tab_delay.text());
                }
            });
        });
    }

    // Alt+Hover tooltips & Ctrl+Hover clickable symbol link highlighting.
    {
        let lsp_slot = active_lsp.clone();
        let settings_clone = settings.clone();
        let hover_serial = lsp_hover_serial.clone();
        let pend_hover = pending_hover_id.clone();
        let pend_anc = pending_hover_anchor.clone();
        let pend_int = pending_hover_interactive.clone();
        let hovered_sym = hovered_symbol.clone();
        let ptr_pos = last_pointer_pos.clone();
        let proj_lang_fn = current_lsp_project_lang.clone();
        let pop = lsp_popovers.clone();

        editor.set_on_mouse_motion(move |tab, x, y, state| {
            *ptr_pos.borrow_mut() = Some((tab.id, x, y));
            let lsp_cfg = settings_clone.borrow().lsp.clone();
            let sym = tab.symbol_at_widget_coords(x, y);
            let ctrl_held = state.contains(gdk::ModifierType::CONTROL_MASK);
            let alt_held = state.contains(gdk::ModifierType::ALT_MASK);

            // Ctrl+Hover link highlight + hand pointer cursor.
            if lsp_cfg.enabled && lsp_cfg.ctrl_click_link && ctrl_held {
                if let Some((start, end, _, _)) = &sym {
                    tab.set_ctrl_link_range(start, end);
                } else {
                    tab.clear_ctrl_link();
                }
                pop.hide_hover();
                *hovered_sym.borrow_mut() = None;
                hover_serial.set(hover_serial.get().wrapping_add(1));
                return;
            }
            tab.clear_ctrl_link();

            // Mouse Hover appears only while holding Alt.
            if !alt_held
                || !lsp_cfg.enabled
                || !lsp_cfg.hover_on_mouse
                || pop.is_completion_visible()
                || lsp_slot.borrow().is_none()
            {
                if hovered_sym.borrow().is_some() || pop.is_hover_visible() {
                    *hovered_sym.borrow_mut() = None;
                    hover_serial.set(hover_serial.get().wrapping_add(1));
                    pop.hide_hover();
                }
                return;
            }

            let sym_key = sym.as_ref().map(|(_, _, line, col)| (tab.id, *line, *col));
            if *hovered_sym.borrow() == sym_key {
                return;
            }

            *hovered_sym.borrow_mut() = sym_key;
            pop.hide_hover();
            let next_hover = hover_serial.get().wrapping_add(1);
            hover_serial.set(next_hover);

            let Some((_, _, line_1, col_1)) = sym else {
                return;
            };
            let Some(path) = tab.file_path() else {
                return;
            };
            let Some(lang_id) = language_id_for_path(&path, proj_lang_fn()) else {
                return;
            };

            let delay_ms = lsp_cfg.hover_delay_ms.clamp(0, 1500) as u64;
            let serial_check = hover_serial.clone();
            let lsp_delay = lsp_slot.clone();
            let pend_hover_delay = pend_hover.clone();
            let pend_anc_delay = pend_anc.clone();
            let pend_int_delay = pend_int.clone();
            let tab_delay = tab.clone();
            let pop_delay = pop.clone();

            glib::timeout_add_local_once(Duration::from_millis(delay_ms), move || {
                if serial_check.get() != next_hover || pop_delay.is_completion_visible() {
                    return;
                }
                if let Some(client) = lsp_delay.borrow().as_ref() {
                    client.ensure_open(&path, lang_id, || tab_delay.text());
                    *pend_anc_delay.borrow_mut() = Some((line_1, col_1));
                    pend_int_delay.set(false);
                    if let Some(req_id) = client.request_hover(&path, line_1, col_1) {
                        pend_hover_delay.set(req_id);
                    }
                }
            });
        });
    }

    // Clear link highlight & hover tooltip when mouse leaves the editor view.
    {
        let hover_serial = lsp_hover_serial.clone();
        let hovered_sym = hovered_symbol.clone();
        let ptr_pos = last_pointer_pos.clone();
        let pop = lsp_popovers.clone();
        editor.set_on_mouse_leave(move |tab| {
            *ptr_pos.borrow_mut() = None;
            *hovered_sym.borrow_mut() = None;
            hover_serial.set(hover_serial.get().wrapping_add(1));
            tab.clear_ctrl_link();
            pop.hide_hover();
        });
    }

    // Detach popovers & send `didClose` whenever a tab closes.
    {
        let lsp_slot = active_lsp.clone();
        let pop = lsp_popovers.clone();
        editor.set_on_tab_closed(move |tab| {
            tab.clear_ctrl_link();
            pop.detach_from_view(&tab.view);
            if let Some(path) = tab.file_path()
                && let Some(client) = lsp_slot.borrow().as_ref()
            {
                client.did_close(&path);
            }
        });
    }

    // Ctrl+Click inside editor jumps to symbol definition via clangd.
    {
        let def_fn = trigger_lsp_definition.clone();
        let settings_clone = settings.clone();
        editor.set_on_ctrl_click(move |tab, line, col| {
            tab.clear_ctrl_link();
            let lsp_cfg = settings_clone.borrow().lsp.clone();
            if lsp_cfg.enabled && lsp_cfg.ctrl_click_link {
                def_fn(Some((line, col)));
            }
        });
    }

    // --- Sync status bar & target pill on editor changes ---
    {
        let editor_clone = editor.clone();
        let status_cursor_clone = status_cursor.clone();
        let status_lang_clone = status_lang.clone();
        let window_clone = window.clone();
        let refresh_pill = refresh_target_pill.clone();
        let lsp_slot = active_lsp.clone();
        let proj_lang_fn = current_lsp_project_lang.clone();

        editor.set_on_change(move || {
            if let Some(tab) = editor_clone.active_tab() {
                let (line, col) = tab.cursor_position();
                status_cursor_clone.set_text(&format!("Ln {line}, Col {col}"));
                status_lang_clone.set_text(&tab.language_name());
                if let Some(path) = tab.file_path()
                    && let Some(lang_id) = language_id_for_path(&path, proj_lang_fn())
                    && let Some(client) = lsp_slot.borrow().as_ref()
                {
                    client.ensure_open(&path, lang_id, || tab.text());
                }
                window_clone.set_title(Some(&format!("{} — Codein++", tab.display_title())));
            }
            refresh_pill();
        });
    }

    // --- Helper: apply active theme (built-in or custom) + font + zoom across UI, editor & terminal ---
    let apply_appearance: Rc<dyn Fn()> = {
        let css_provider_clone = css_provider.clone();
        let settings_clone = settings.clone();
        let editor_clone = editor.clone();
        let terminal_clone = terminal.clone();
        let status_font_clone = status_font.clone();
        let status_theme_clone = status_theme.clone();
        Rc::new(move || {
            let s = settings_clone.borrow();
            let active = s.resolve_active_theme();
            css_provider_clone.load_from_string(&active.css_with_appearance(
                &s.editor_font_family,
                s.font_size,
                s.enable_font_ligatures,
            ));
            editor_clone.apply_theme(&active);
            terminal_clone.apply_theme(&active);
            terminal_clone.apply_font(&s.editor_font_family, s.font_size);
            status_font_clone.set_text(&format!("{}px", s.font_size));
            status_theme_clone.set_text(&active.display_name());
        })
    };

    // --- Built-in theme switching action (`win.set-theme(i32)`) ---
    let set_theme_action = gio::SimpleAction::new_stateful(
        "set-theme",
        Some(glib::VariantTy::INT32),
        &(initial_settings.theme.index() as i32).to_variant(),
    );
    {
        let apply_app = apply_appearance.clone();
        let settings_clone = settings.clone();
        let status_message_clone = status_message.clone();

        set_theme_action.connect_activate(move |action, param| {
            let Some(index) = param.and_then(|v| v.get::<i32>()) else {
                return;
            };
            let theme = ThemeId::from_index(index.max(0) as u32);
            action.set_state(&index.to_variant());
            {
                let mut s = settings_clone.borrow_mut();
                s.theme = theme;
                s.custom_theme_name = None;
                let _ = s.save();
            }
            apply_app();
            status_message_clone.set_text(&format!("Theme: {}", theme.display_name()));
        });
    }
    window.add_action(&set_theme_action);

    // --- Saved custom theme switching action (`win.set-custom-theme(String)`) ---
    let set_custom_theme_action =
        gio::SimpleAction::new("set-custom-theme", Some(glib::VariantTy::STRING));
    {
        let apply_app = apply_appearance.clone();
        let settings_clone = settings.clone();
        let status_message_clone = status_message.clone();

        set_custom_theme_action.connect_activate(move |_, param| {
            let Some(name) = param.and_then(|v| v.get::<String>()) else {
                return;
            };
            if load_custom_theme_by_name(&name).is_some() {
                {
                    let mut s = settings_clone.borrow_mut();
                    s.custom_theme_name = Some(name.clone());
                    let _ = s.save();
                }
                apply_app();
                status_message_clone.set_text(&format!("Custom theme: {name}"));
            }
        });
    }
    window.add_action(&set_custom_theme_action);

    // --- Custom Theme Editor action (`win.custom-themes`) ---
    register_simple_action(&window, "custom-themes", {
        let window_clone = window.clone();
        let settings_clone = settings.clone();
        let apply_app = apply_appearance.clone();
        let refresh_menu = populate_custom_themes_menu.clone();
        let status_msg = status_message.clone();
        move || {
            let current = settings_clone.borrow().resolve_active_theme();
            let settings_apply = settings_clone.clone();
            let apply_inner = apply_app.clone();
            let menu_inner = refresh_menu.clone();
            let status_inner = status_msg.clone();

            let settings_del = settings_clone.clone();
            let apply_del = apply_app.clone();
            let menu_del = refresh_menu.clone();

            show_custom_theme_dialog(
                &window_clone,
                current,
                ThemeDialogCallbacks {
                    on_apply_custom: Rc::new(move |custom: CustomTheme| {
                        {
                            let mut s = settings_apply.borrow_mut();
                            s.custom_theme_name = Some(custom.name.clone());
                            let _ = s.save();
                        }
                        menu_inner();
                        apply_inner();
                        status_inner.set_text(&format!("Applied custom theme '{}'", custom.name));
                    }),
                    on_deleted_active: Rc::new(move || {
                        menu_del();
                        let still_valid = settings_del
                            .borrow()
                            .custom_theme_name
                            .as_deref()
                            .and_then(load_custom_theme_by_name)
                            .is_some();
                        if !still_valid {
                            {
                                let mut s = settings_del.borrow_mut();
                                s.custom_theme_name = None;
                                let _ = s.save();
                            }
                            apply_del();
                        }
                    }),
                },
            );
        }
    });

    // --- Quick Error Parsing Delay action (`win.set-diag-delay(i32)`) ---
    let set_diag_delay_action = gio::SimpleAction::new_stateful(
        "set-diag-delay",
        Some(glib::VariantTy::INT32),
        &(initial_settings.lsp.diagnostics_delay_ms as i32).to_variant(),
    );
    {
        let settings_clone = settings.clone();
        let status_msg = status_message.clone();
        set_diag_delay_action.connect_activate(move |action, param| {
            let Some(ms) = param.and_then(|v| v.get::<i32>()) else {
                return;
            };
            let clamped = ms.clamp(100, 3000);
            action.set_state(&clamped.to_variant());
            {
                let mut s = settings_clone.borrow_mut();
                s.lsp.diagnostics_delay_ms = clamped as u32;
                let _ = s.save();
            }
            status_msg.set_text(&format!("Error parsing delay set to {clamped} ms"));
        });
    }
    window.add_action(&set_diag_delay_action);

    // --- File save/open actions (with Format on Save support!) ---
    let open_save_as_dialog: Rc<dyn Fn()> = {
        let window_clone = window.clone();
        let editor_clone = editor.clone();
        let explorer_clone = project_explorer.clone();
        let status_message_clone = status_message.clone();
        Rc::new(move || {
            let Some(tab) = editor_clone.active_tab() else {
                return;
            };
            let dialog = gtk4::FileDialog::builder()
                .title("Save File As")
                .initial_name(tab.base_title())
                .build();
            let status_msg = status_message_clone.clone();
            let explorer_inner = explorer_clone.clone();
            dialog.save(Some(&window_clone), gio::Cancellable::NONE, move |res| {
                if let Ok(file) = res
                    && let Some(path) = file.path()
                {
                    match tab.save_to(&path) {
                        Ok(()) => {
                            explorer_inner.refresh();
                            status_msg.set_text(&format!("Saved {}", path.display()));
                        }
                        Err(err) => status_msg.set_text(&err),
                    }
                }
            });
        })
    };

    let trigger_save: Rc<dyn Fn()> = {
        let editor_clone = editor.clone();
        let settings_clone = settings.clone();
        let status_message_clone = status_message.clone();
        let save_as = open_save_as_dialog.clone();
        let format_and_save = run_format_active.clone();
        let lsp_slot = active_lsp.clone();
        let proj_lang_fn = current_lsp_project_lang.clone();

        Rc::new(move || {
            let Some(tab) = editor_clone.active_tab() else {
                return;
            };
            if tab.file_path().is_none() {
                save_as();
                return;
            }
            if settings_clone.borrow().format.format_on_save
                && is_c_cpp_filename(&tab.base_title())
            {
                format_and_save(true);
                return;
            }
            match tab.save() {
                Ok(true) => {
                    if let Some(path) = tab.file_path() {
                        if let Some(client) = lsp_slot.borrow().as_ref()
                            && let Some(lang_id) = language_id_for_path(&path, proj_lang_fn())
                        {
                            client.did_save(&path, lang_id, &tab.text());
                        }
                        status_message_clone.set_text(&format!("Saved {}", path.display()));
                    }
                }
                Ok(false) => save_as(),
                Err(err) => status_message_clone.set_text(&err),
            }
        })
    };

    let trigger_open: Rc<dyn Fn()> = {
        let window_clone = window.clone();
        let main_stack_clone = main_stack.clone();
        let editor_clone = editor.clone();
        let mode_clone = workspace_mode.clone();
        let status_message_clone = status_message.clone();
        Rc::new(move || {
            let dialog = gtk4::FileDialog::builder().title("Open File").build();
            let editor_inner = editor_clone.clone();
            let stack_inner = main_stack_clone.clone();
            let mode_inner = mode_clone.clone();
            let status_msg = status_message_clone.clone();
            dialog.open(Some(&window_clone), gio::Cancellable::NONE, move |res| {
                if let Ok(file) = res
                    && let Some(path) = file.path()
                {
                    let res_open = if matches!(*mode_inner.borrow(), WorkspaceMode::Playground) {
                        editor_inner.set_show_tabs(true);
                        editor_inner.open_file(&path)
                    } else {
                        editor_inner.open_file(&path)
                    };
                    match res_open {
                        Ok(_) => {
                            stack_inner.set_visible_child_name("workspace");
                            status_msg.set_text(&format!("Opened {}", path.display()));
                        }
                        Err(err) => status_msg.set_text(&err),
                    }
                }
            });
        })
    };

    // --- Register window actions ---
    register_simple_action(&window, "show-welcome", {
        let stack_clone = main_stack.clone();
        let welcome_slot = welcome_screen_slot.clone();
        let settings_clone = settings.clone();
        move || {
            if let Some(ws) = welcome_slot.borrow().as_ref() {
                ws.set_recent_projects(&settings_clone.borrow().recent_projects);
            }
            stack_clone.set_visible_child_name("welcome");
        }
    });

    register_simple_action(&window, "new-project", {
        let f = open_new_project_wizard.clone();
        move || f()
    });

    register_simple_action(&window, "open-project", {
        let f = open_project_folder_dialog.clone();
        move || f()
    });

    register_simple_action(&window, "export-cmake", {
        let f = trigger_export_cmake.clone();
        move || f()
    });

    register_simple_action(&window, "switch-playground", {
        let f = activate_playground.clone();
        move || f()
    });

    register_simple_action(&window, "new-tab", {
        let main_stack_clone = main_stack.clone();
        let editor_clone = editor.clone();
        let mode_clone = workspace_mode.clone();
        let status_message_clone = status_message.clone();
        move || {
            let ext = match &*mode_clone.borrow() {
                WorkspaceMode::Playground => {
                    status_message_clone.set_text(
                        "Playground uses a single scratchpad file — create or open a Project for multiple tabs",
                    );
                    return;
                }
                WorkspaceMode::Project { config, .. } => config.language.default_source_extension(),
            };
            main_stack_clone.set_visible_child_name("workspace");
            editor_clone.new_untitled_tab_with_ext(ext);
            status_message_clone.set_text(&format!("Created new .{ext} tab"));
        }
    });

    register_simple_action(&window, "open-file", {
        let trigger_open_clone = trigger_open.clone();
        move || trigger_open_clone()
    });

    register_simple_action(&window, "save-file", {
        let trigger_save_clone = trigger_save.clone();
        move || trigger_save_clone()
    });

    register_simple_action(&window, "save-as", {
        let open_save_as_clone = open_save_as_dialog.clone();
        move || open_save_as_clone()
    });

    register_simple_action(&window, "close-tab", {
        let editor_clone = editor.clone();
        let mode_clone = workspace_mode.clone();
        move || {
            if !matches!(*mode_clone.borrow(), WorkspaceMode::Playground) {
                editor_clone.close_active_tab();
            }
        }
    });

    register_simple_action(&window, "promote-playground", {
        let promote = trigger_promote_playground.clone();
        move || promote(false)
    });

    register_simple_action(&window, "reset-playground", {
        let reset = trigger_reset_playground.clone();
        move || reset()
    });

    register_simple_action(&window, "build", {
        let f = trigger_build.clone();
        move || f(BuildActionMode::CompileOnly)
    });

    register_simple_action(&window, "run", {
        let f = trigger_build.clone();
        move || f(BuildActionMode::Run)
    });

    register_simple_action(&window, "debug", {
        let f = trigger_build.clone();
        move || f(BuildActionMode::Debug)
    });

    register_simple_action(&window, "toggle-breakpoint", {
        let editor_clone = editor.clone();
        move || {
            let _ = editor_clone.toggle_breakpoint_at_active_cursor();
        }
    });

    register_simple_action(&window, "stop", {
        let f = trigger_stop.clone();
        move || f()
    });

    register_simple_action(&window, "build-settings", {
        let f = open_build_settings.clone();
        move || f()
    });

    register_simple_action(&window, "find", {
        let editor_clone = editor.clone();
        move || editor_clone.show_find(false)
    });

    register_simple_action(&window, "replace", {
        let editor_clone = editor.clone();
        move || editor_clone.show_find(true)
    });

    register_simple_action(&window, "format-document", {
        let fmt_fn = run_format_active.clone();
        move || fmt_fn(false)
    });

    register_simple_action(&window, "lsp-complete", {
        let comp_fn = trigger_lsp_completion.clone();
        move || comp_fn(true)
    });

    register_simple_action(&window, "lsp-hover", {
        let hover_fn = trigger_lsp_hover.clone();
        move || hover_fn()
    });

    register_simple_action(&window, "lsp-definition", {
        let def_fn = trigger_lsp_definition.clone();
        move || def_fn(None)
    });

    register_simple_action(&window, "lsp-settings", {
        let open_ls = open_lsp_settings.clone();
        move || open_ls()
    });

    register_simple_action(&window, "format-settings", {
        let open_fs = open_format_settings.clone();
        move || open_fs()
    });

    register_simple_action(&window, "toggle-sidebar", {
        let sidebar_clone = sidebar.clone();
        let sidebar_stack_clone = sidebar_stack.clone();
        let rail_btn = rail_explorer_btn.clone();
        let rail_dbg_btn = rail_debug_sidebar_btn.clone();
        let settings_clone = settings.clone();
        let mode_clone = workspace_mode.clone();
        let syncing_clone = syncing_sidebar_toggle.clone();
        move || {
            let visible = !sidebar_clone.is_visible();
            if matches!(*mode_clone.borrow(), WorkspaceMode::Playground) {
                sidebar_stack_clone.set_visible_child_name("debug");
                sidebar_clone.set_visible(visible);
                *syncing_clone.borrow_mut() = true;
                rail_dbg_btn.set_active(visible);
                *syncing_clone.borrow_mut() = false;
                return;
            }
            sidebar_clone.set_visible(visible);
            let is_debug = sidebar_stack_clone.visible_child_name().as_deref() == Some("debug");
            *syncing_clone.borrow_mut() = true;
            rail_btn.set_active(visible && !is_debug);
            rail_dbg_btn.set_active(visible && is_debug);
            *syncing_clone.borrow_mut() = false;
            settings_clone.borrow_mut().sidebar_visible = visible;
        }
    });

    register_simple_action(&window, "toggle-bottom", {
        let bottom_clone = bottom_notebook.clone();
        let settings_clone = settings.clone();
        move || {
            let visible = !bottom_clone.is_visible();
            bottom_clone.set_visible(visible);
            settings_clone.borrow_mut().bottom_panel_visible = visible;
        }
    });

    register_simple_action(&window, "font-settings", {
        let window_clone = window.clone();
        let settings_clone = settings.clone();
        let apply_app = apply_appearance.clone();
        let status_msg = status_message.clone();
        move || {
            let current = {
                let s = settings_clone.borrow();
                FontAppearance {
                    font_family: s.editor_font_family.clone(),
                    font_size: s.font_size,
                    enable_ligatures: s.enable_font_ligatures,
                }
            };
            let settings_inner = settings_clone.clone();
            let apply_inner = apply_app.clone();
            let status_inner = status_msg.clone();
            show_font_settings_dialog(
                &window_clone,
                current,
                Rc::new(move |updated: FontAppearance| {
                    {
                        let mut s = settings_inner.borrow_mut();
                        s.editor_font_family = updated.font_family.clone();
                        s.font_size = updated.font_size;
                        s.enable_font_ligatures = updated.enable_ligatures;
                        let _ = s.save();
                    }
                    apply_inner();
                    status_inner.set_text(&format!(
                        "Font: {} {}px",
                        updated.font_family, updated.font_size
                    ));
                }),
            );
        }
    });

    register_simple_action(&window, "zoom-in", {
        let settings_clone = settings.clone();
        let apply_app = apply_appearance.clone();
        let status_msg = status_message.clone();
        move || {
            let (family, size) = {
                let mut s = settings_clone.borrow_mut();
                let sz = s.zoom_in();
                let _ = s.save();
                (s.editor_font_family.clone(), sz)
            };
            apply_app();
            status_msg.set_text(&format!("Zoom In: {family} {size}px"));
        }
    });

    register_simple_action(&window, "zoom-out", {
        let settings_clone = settings.clone();
        let apply_app = apply_appearance.clone();
        let status_msg = status_message.clone();
        move || {
            let (family, size) = {
                let mut s = settings_clone.borrow_mut();
                let sz = s.zoom_out();
                let _ = s.save();
                (s.editor_font_family.clone(), sz)
            };
            apply_app();
            status_msg.set_text(&format!("Zoom Out: {family} {size}px"));
        }
    });

    register_simple_action(&window, "zoom-reset", {
        let settings_clone = settings.clone();
        let apply_app = apply_appearance.clone();
        let status_msg = status_message.clone();
        move || {
            let (family, size) = {
                let mut s = settings_clone.borrow_mut();
                let sz = s.reset_zoom();
                let _ = s.save();
                (s.editor_font_family.clone(), sz)
            };
            apply_app();
            status_msg.set_text(&format!("Zoom Reset: {family} {size}px"));
        }
    });

    // --- Global keyboard shortcuts + Visual Studio chord (`Ctrl+K, Ctrl+D`) ---
    let chord_state = Rc::new(RefCell::new(ChordState::new()));
    let key_controller = gtk4::EventControllerKey::new();
    key_controller.set_propagation_phase(gtk4::PropagationPhase::Capture);
    {
        let window_clone = window.clone();
        let status_message_clone = status_message.clone();
        let format_fn = run_format_active.clone();
        let chord_clone = chord_state.clone();
        let dbg_slot = active_debugger.clone();
        let paused_flag = debugger_paused.clone();
        let lsp_pop_key = lsp_popovers.clone();
        let editor_key = editor.clone();
        let settings_key = settings.clone();
        let ptr_pos_key = last_pointer_pos.clone();
        let lsp_slot_key = active_lsp.clone();
        let pend_hover_key = pending_hover_id.clone();
        let pend_anc_key = pending_hover_anchor.clone();
        let pend_int_key = pending_hover_interactive.clone();
        let hovered_sym_key = hovered_symbol.clone();
        let proj_lang_key = current_lsp_project_lang.clone();

        key_controller.connect_key_pressed(move |_, key, _, state| {
            let ctrl = state.contains(gdk::ModifierType::CONTROL_MASK);
            let shift = state.contains(gdk::ModifierType::SHIFT_MASK);

            // Pressing Ctrl while resting the pointer over a symbol immediately shows the link highlight.
            if matches!(key, gdk::Key::Control_L | gdk::Key::Control_R) {
                let lsp_cfg = settings_key.borrow().lsp.clone();
                if lsp_cfg.enabled
                    && lsp_cfg.ctrl_click_link
                    && let Some((tab_id, x, y)) = *ptr_pos_key.borrow()
                    && let Some(tab) = editor_key.active_tab()
                    && tab.id == tab_id
                    && let Some((start, end, _, _)) = tab.symbol_at_widget_coords(x, y)
                {
                    lsp_pop_key.hide_hover();
                    tab.set_ctrl_link_range(&start, &end);
                }
                return glib::Propagation::Proceed;
            }

            // Pressing Alt while resting the pointer over a symbol immediately triggers Hover info.
            if matches!(key, gdk::Key::Alt_L | gdk::Key::Alt_R) {
                let lsp_cfg = settings_key.borrow().lsp.clone();
                if lsp_cfg.enabled
                    && lsp_cfg.hover_on_mouse
                    && !lsp_pop_key.is_completion_visible()
                    && let Some((tab_id, x, y)) = *ptr_pos_key.borrow()
                    && let Some(tab) = editor_key.active_tab()
                    && tab.id == tab_id
                    && let Some((_, _, line_1, col_1)) = tab.symbol_at_widget_coords(x, y)
                    && let Some(path) = tab.file_path()
                    && let Some(lang_id) = language_id_for_path(&path, proj_lang_key())
                    && let Some(client) = lsp_slot_key.borrow().as_ref()
                {
                    *hovered_sym_key.borrow_mut() = Some((tab.id, line_1, col_1));
                    client.ensure_open(&path, lang_id, || tab.text());
                    *pend_anc_key.borrow_mut() = Some((line_1, col_1));
                    pend_int_key.set(false);
                    if let Some(req_id) = client.request_hover(&path, line_1, col_1) {
                        pend_hover_key.set(req_id);
                    }
                }
                return glib::Propagation::Proceed;
            }

            if matches!(key, gdk::Key::Shift_L | gdk::Key::Shift_R) {
                return glib::Propagation::Proceed;
            }

            // Let open LSP autocomplete / hover popovers consume Up/Down/Enter/Tab/Esc first.
            if !ctrl && lsp_pop_key.handle_key(key) {
                return glib::Propagation::Stop;
            }

            // Ctrl+Space triggers clangd Autocomplete; F12 triggers Go to Definition.
            if ctrl && key == gdk::Key::space {
                let _ = WidgetExt::activate_action(&window_clone, "win.lsp-complete", None);
                return glib::Propagation::Stop;
            }
            if key == gdk::Key::F12 {
                let _ = WidgetExt::activate_action(&window_clone, "win.lsp-definition", None);
                return glib::Propagation::Stop;
            }

            if key == gdk::Key::Escape && chord_clone.borrow().is_armed(Instant::now()) {
                chord_clone.borrow_mut().cancel();
                status_message_clone.set_text("Ready");
                return glib::Propagation::Stop;
            }

            // Function keys for Build/Run/Debug/Breakpoints.
            if key == gdk::Key::F5 {
                if shift {
                    let _ = WidgetExt::activate_action(&window_clone, "win.stop", None);
                } else if paused_flag.get() {
                    if let Some(client) = dbg_slot.borrow().as_ref() {
                        client.continue_exec();
                    }
                } else {
                    let _ = WidgetExt::activate_action(&window_clone, "win.run", None);
                }
                return glib::Propagation::Stop;
            }
            if key == gdk::Key::F9 {
                let _ = WidgetExt::activate_action(&window_clone, "win.toggle-breakpoint", None);
                return glib::Propagation::Stop;
            }
            if key == gdk::Key::F10 && paused_flag.get() {
                if let Some(client) = dbg_slot.borrow().as_ref() {
                    client.step_over();
                }
                return glib::Propagation::Stop;
            }
            if key == gdk::Key::F11 && paused_flag.get() {
                if let Some(client) = dbg_slot.borrow().as_ref() {
                    if shift {
                        client.step_out();
                    } else {
                        client.step_into();
                    }
                }
                return glib::Propagation::Stop;
            }

            // VS Code Zoom shortcuts (`Ctrl+=` / `Ctrl++`, `Ctrl+-`, `Ctrl+0`, plus NumPad).
            if ctrl {
                let zoom_action = match key {
                    gdk::Key::equal | gdk::Key::plus | gdk::Key::KP_Add => Some("win.zoom-in"),
                    gdk::Key::minus | gdk::Key::underscore | gdk::Key::KP_Subtract => {
                        Some("win.zoom-out")
                    }
                    gdk::Key::_0 | gdk::Key::KP_0 => Some("win.zoom-reset"),
                    _ => None,
                };
                if let Some(action) = zoom_action {
                    let _ = WidgetExt::activate_action(&window_clone, action, None);
                    return glib::Propagation::Stop;
                }
            }

            if let Some(ch) = key.to_unicode().map(|c| c.to_ascii_lowercase()) {
                match chord_clone.borrow_mut().handle_key(ch, ctrl, Instant::now()) {
                    ChordTransition::Armed(prompt) => {
                        status_message_clone.set_text(prompt);
                        return glib::Propagation::Stop;
                    }
                    ChordTransition::Triggered(ChordAction::FormatDocument) => {
                        format_fn(false);
                        return glib::Propagation::Stop;
                    }
                    ChordTransition::Cancelled => {
                        status_message_clone.set_text("Chord cancelled");
                        return glib::Propagation::Stop;
                    }
                    ChordTransition::PassThrough => {}
                }

                if ctrl {
                    let action_name = match (shift, ch) {
                        (false, 'n') => Some("new-tab"),
                        (false, 'o') => Some("open-file"),
                        (false, 's') => Some("save-file"),
                        (true, 's') => Some("save-as"),
                        (false, 'w') => Some("close-tab"),
                        (false, 'f') => Some("find"),
                        (false, 'h') => Some("replace"),
                        (true, 'h') => Some("lsp-hover"),
                        (false, 'b') => Some("toggle-sidebar"),
                        (true, 'b') => Some("build"),
                        (false, 'j') => Some("toggle-bottom"),
                        (true, 'i') => Some("format-document"),
                        _ => None,
                    };

                    if let Some(action) = action_name {
                        let _ = WidgetExt::activate_action(
                            &window_clone,
                            &format!("win.{action}"),
                            None,
                        );
                        return glib::Propagation::Stop;
                    }
                }
            }

            glib::Propagation::Proceed
        });
    }
    // Releasing Ctrl clears Ctrl+Hover link highlights; releasing Alt dismisses Alt+Hover popovers.
    {
        let editor_rel = editor.clone();
        let lsp_pop_rel = lsp_popovers.clone();
        let hovered_sym_rel = hovered_symbol.clone();
        let hover_serial_rel = lsp_hover_serial.clone();
        key_controller.connect_key_released(move |_, key, _, _| {
            if matches!(key, gdk::Key::Control_L | gdk::Key::Control_R) {
                editor_rel.clear_all_ctrl_links();
            } else if matches!(key, gdk::Key::Alt_L | gdk::Key::Alt_R) {
                *hovered_sym_rel.borrow_mut() = None;
                hover_serial_rel.set(hover_serial_rel.get().wrapping_add(1));
                lsp_pop_rel.hide_hover();
            }
        });
    }
    window.add_controller(key_controller);

    // --- Persist settings & protect unsaved project files / modified Playground on close ---
    {
        let settings_clone = settings.clone();
        let playground_clone = playground.clone();
        let mode_clone = workspace_mode.clone();
        let editor_clone = editor.clone();
        let cancel_slot = active_build_cancel.clone();
        let dbg_slot = active_debugger.clone();
        let lsp_slot = active_lsp.clone();
        let lsp_pop_close = lsp_popovers.clone();
        let allow_close_clone = allow_close.clone();
        let promote_fn = trigger_promote_playground.clone();
        let errors_clone = errors_panel.clone();
        let status_msg = status_message.clone();

        window.connect_close_request(move |win| {
            // Check for unsaved changes BEFORE tearing down LSP/GDB so Cancel leaves the IDE intact.
            if !allow_close_clone.get() {
                match &*mode_clone.borrow() {
                    WorkspaceMode::Project { .. } => {
                        let unsaved = editor_clone.unsaved_tabs();
                        if !unsaved.is_empty() {
                            show_unsaved_close_dialog(
                                win,
                                unsaved,
                                allow_close_clone.clone(),
                                status_msg.clone(),
                            );
                            return glib::Propagation::Stop;
                        }
                    }
                    WorkspaceMode::Playground => {
                        if let Some(pg) = playground_clone.borrow().clone() {
                            let dirty = pg.has_user_modifications()
                                || editor_clone.has_modified_buffer_in_dir(pg.root_dir());
                            if dirty {
                                show_playground_close_dialog(
                                    win,
                                    pg,
                                    allow_close_clone.clone(),
                                    promote_fn.clone(),
                                );
                                return glib::Propagation::Stop;
                            }
                        } else {
                            let unsaved = editor_clone.unsaved_tabs();
                            if !unsaved.is_empty() {
                                show_unsaved_close_dialog(
                                    win,
                                    unsaved,
                                    allow_close_clone.clone(),
                                    status_msg.clone(),
                                );
                                return glib::Propagation::Stop;
                            }
                        }
                    }
                }
            }

            {
                let mut s = settings_clone.borrow_mut();
                let width = win.width();
                let height = win.height();
                if width > 500 {
                    s.window_width = width;
                }
                if height > 350 {
                    s.window_height = height;
                }
                s.build.show_beginner_hints = errors_clone.show_hints();
                let _ = s.save();
            }

            if let Some(handle) = cancel_slot.borrow().as_ref() {
                handle.cancel();
            }
            if let Some(client) = dbg_slot.borrow_mut().take() {
                client.stop();
            }
            lsp_pop_close.hide_all();
            if let Some(lsp) = lsp_slot.borrow_mut().take() {
                lsp.shutdown();
            }

            if let Some(pg) = playground_clone.borrow().clone()
                && !pg.has_user_modifications()
            {
                let _ = pg.cleanup();
            }

            glib::Propagation::Proceed
        });
    }

    // Pre-open Playground file in background so clicking Quick Playground is instantaneous.
    if let Some(pg) = playground.borrow().as_ref() {
        let active_path = pg.active_source_path();
        if editor.replace_all_with_file(&active_path).is_err() {
            editor.new_starter_tab(
                pg.active_lang().filename(),
                pg.active_lang().starter_template(),
            );
        }
    } else {
        editor.new_starter_tab(
            PlaygroundLang::Cpp.filename(),
            PlaygroundLang::Cpp.starter_template(),
        );
    }

    // Start background clangd language server (gracefully skips if clangd is not installed).
    restart_lsp();

    window.present();
}

fn resolve_output_binary(source_file: &Path, playground: Option<&PlaygroundSession>) -> PathBuf {
    if let Some(pg) = playground
        && source_file.starts_with(pg.root_dir())
    {
        return pg.output_binary_path();
    }
    let stem = source_file
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("codeinpp_app");
    if let Some(parent) = source_file.parent() {
        return parent.join(format!("{stem}.out"));
    }
    std::env::temp_dir().join(format!("{stem}.out"))
}

fn show_missing_clang_format_dialog(
    parent: &gtk4::ApplicationWindow,
    install_command: Option<String>,
    on_install: Rc<dyn Fn(String)>,
) {
    show_missing_tool_dialog(
        parent,
        "clang-format Not Installed",
        "clang-format is required for code formatting",
        "Codein++ continues working normally without clang-format. To enable automatic formatting (Ctrl+K, Ctrl+D), install it with:",
        install_command,
        on_install,
    );
}

fn show_missing_tool_dialog(
    parent: &gtk4::ApplicationWindow,
    window_title: &str,
    heading_text: &str,
    description_text: &str,
    install_command: Option<String>,
    on_install: Rc<dyn Fn(String)>,
) {
    let dialog = gtk4::Window::builder()
        .title(window_title)
        .transient_for(parent)
        .modal(true)
        .resizable(false)
        .default_width(460)
        .build();
    dialog.add_css_class("codein-window");
    dialog.add_css_class("codein-dialog");

    let root = gtk4::Box::new(gtk4::Orientation::Vertical, 12);
    root.set_margin_start(20);
    root.set_margin_end(20);
    root.set_margin_top(18);
    root.set_margin_bottom(18);

    let title = gtk4::Label::new(Some(heading_text));
    title.add_css_class("codein-dialog-title");
    title.set_xalign(0.0);

    let body_text = match &install_command {
        Some(cmd) => format!("{description_text}\n\n{cmd}"),
        None => format!(
            "{description_text}\n\nInstall the package via your distribution's package manager."
        ),
    };
    let body = gtk4::Label::new(Some(&body_text));
    body.add_css_class("codein-muted");
    body.set_xalign(0.0);
    body.set_wrap(true);
    body.set_selectable(true);

    let actions = gtk4::Box::new(gtk4::Orientation::Horizontal, 8);
    actions.set_halign(gtk4::Align::End);

    let close_btn = gtk4::Button::with_label("Close");
    actions.append(&close_btn);

    if let Some(cmd) = install_command {
        let install_btn = gtk4::Button::with_label("Install in Terminal");
        install_btn.add_css_class("codein-primary-btn");
        let dlg = dialog.clone();
        install_btn.connect_clicked(move |_| {
            on_install(cmd.clone());
            dlg.close();
        });
        actions.append(&install_btn);
    }

    {
        let dlg = dialog.clone();
        close_btn.connect_clicked(move |_| dlg.close());
    }

    root.append(&title);
    root.append(&body);
    root.append(&actions);
    dialog.set_child(Some(&root));
    dialog.present();
}

fn show_unsaved_close_dialog(
    parent: &gtk4::ApplicationWindow,
    unsaved_tabs: Vec<crate::editor::tab::EditorTab>,
    allow_close: Rc<Cell<bool>>,
    status_message: gtk4::Label,
) {
    let dialog = gtk4::Window::builder()
        .title("Unsaved Changes")
        .transient_for(parent)
        .modal(true)
        .resizable(false)
        .default_width(440)
        .build();
    dialog.add_css_class("codein-window");
    dialog.add_css_class("codein-dialog");

    let root = gtk4::Box::new(gtk4::Orientation::Vertical, 14);
    root.set_margin_start(20);
    root.set_margin_end(20);
    root.set_margin_top(18);
    root.set_margin_bottom(18);

    let title = gtk4::Label::new(Some("Save changes before closing?"));
    title.add_css_class("codein-dialog-title");
    title.set_xalign(0.0);

    let file_names: Vec<String> = unsaved_tabs.iter().map(|t| format!("• {}", t.base_title())).collect();
    let body_text = format!(
        "You have unsaved edits in {} file{}:\n\n{}\n\nYour changes will be lost if you close without saving.",
        unsaved_tabs.len(),
        if unsaved_tabs.len() == 1 { "" } else { "s" },
        file_names.join("\n")
    );
    let body = gtk4::Label::new(Some(&body_text));
    body.add_css_class("codein-muted");
    body.set_xalign(0.0);
    body.set_wrap(true);

    let actions = gtk4::Box::new(gtk4::Orientation::Horizontal, 8);
    actions.set_halign(gtk4::Align::End);

    let cancel_btn = gtk4::Button::with_label("Cancel");
    let discard_btn = gtk4::Button::with_label("Discard & Close");
    discard_btn.add_css_class("codein-danger-btn");
    let save_btn = gtk4::Button::with_label("Save All & Close");
    save_btn.add_css_class("codein-primary-btn");

    actions.append(&cancel_btn);
    actions.append(&discard_btn);
    actions.append(&save_btn);

    root.append(&title);
    root.append(&body);
    root.append(&actions);
    dialog.set_child(Some(&root));

    {
        let dlg = dialog.clone();
        cancel_btn.connect_clicked(move |_| dlg.close());
    }
    {
        let dlg = dialog.clone();
        let parent_clone = parent.clone();
        let allow = allow_close.clone();
        discard_btn.connect_clicked(move |_| {
            allow.set(true);
            dlg.close();
            parent_clone.close();
        });
    }
    {
        let dlg = dialog.clone();
        let parent_clone = parent.clone();
        let allow = allow_close.clone();
        let status = status_message.clone();
        save_btn.connect_clicked(move |_| {
            for tab in &unsaved_tabs {
                match tab.save() {
                    Ok(true) => {}
                    Ok(false) => {
                        status.set_text(&format!(
                            "Please save '{}' with Ctrl+Shift+S before closing",
                            tab.base_title()
                        ));
                        dlg.close();
                        return;
                    }
                    Err(err) => {
                        status.set_text(&err);
                        dlg.close();
                        return;
                    }
                }
            }
            allow.set(true);
            dlg.close();
            parent_clone.close();
        });
    }

    dialog.present();
}

fn show_playground_close_dialog(
    parent: &gtk4::ApplicationWindow,
    playground: PlaygroundSession,
    allow_close: Rc<Cell<bool>>,
    promote_fn: Rc<dyn Fn(bool)>,
) {
    let dialog = gtk4::Window::builder()
        .title("Unsaved Playground Changes")
        .transient_for(parent)
        .modal(true)
        .resizable(false)
        .default_width(440)
        .build();
    dialog.add_css_class("codein-window");
    dialog.add_css_class("codein-dialog");

    let root = gtk4::Box::new(gtk4::Orientation::Vertical, 14);
    root.set_margin_start(20);
    root.set_margin_end(20);
    root.set_margin_top(18);
    root.set_margin_bottom(18);

    let title = gtk4::Label::new(Some("You modified code in the Playground"));
    title.add_css_class("codein-dialog-title");
    title.set_xalign(0.0);

    let body = gtk4::Label::new(Some(
        "Temporary Playground files in /tmp/codeinpp-playground are cleaned up when Codein++ closes. Would you like to promote your code to a permanent project first?",
    ));
    body.add_css_class("codein-muted");
    body.set_xalign(0.0);
    body.set_wrap(true);

    let actions = gtk4::Box::new(gtk4::Orientation::Horizontal, 8);
    actions.set_halign(gtk4::Align::End);

    let cancel_btn = gtk4::Button::with_label("Cancel");
    let discard_btn = gtk4::Button::with_label("Discard & Close");
    discard_btn.add_css_class("codein-danger-btn");
    let promote_btn = gtk4::Button::with_label("Promote to Project...");
    promote_btn.add_css_class("codein-primary-btn");

    actions.append(&cancel_btn);
    actions.append(&discard_btn);
    actions.append(&promote_btn);

    root.append(&title);
    root.append(&body);
    root.append(&actions);
    dialog.set_child(Some(&root));

    {
        let dlg = dialog.clone();
        cancel_btn.connect_clicked(move |_| dlg.close());
    }
    {
        let dlg = dialog.clone();
        let parent_clone = parent.clone();
        let pg_clone = playground.clone();
        let allow = allow_close.clone();
        discard_btn.connect_clicked(move |_| {
            let _ = pg_clone.cleanup();
            allow.set(true);
            dlg.close();
            parent_clone.close();
        });
    }
    {
        let dlg = dialog.clone();
        promote_btn.connect_clicked(move |_| {
            dlg.close();
            promote_fn(true);
        });
    }

    dialog.present();
}

fn register_simple_action<F: Fn() + 'static>(
    window: &gtk4::ApplicationWindow,
    name: &str,
    handler: F,
) {
    let action = gio::SimpleAction::new(name, None);
    action.connect_activate(move |_, _| handler());
    window.add_action(&action);
}

fn make_tab_label(icon_name: &str, text: &str) -> gtk4::Box {
    let bx = gtk4::Box::new(gtk4::Orientation::Horizontal, 6);
    let icon = gtk4::Image::from_icon_name(icon_name);
    icon.set_pixel_size(14);
    let label = gtk4::Label::new(Some(text));
    bx.append(&icon);
    bx.append(&label);
    bx
}

fn make_status_sep() -> gtk4::Label {
    let sep = gtk4::Label::new(Some("│"));
    sep.add_css_class("status-sep");
    sep
}
