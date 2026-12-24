use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::app::theme::{ActiveTheme, ThemeId, load_custom_theme_by_name};
use crate::build::config::BuildConfig;
use crate::format::config::FormatConfig;
use crate::lsp::config::LspConfig;
use crate::playground::session::PlaygroundLang;

const MAX_RECENT_PROJECTS: usize = 8;
pub const MIN_FONT_SIZE: u32 = 9;
pub const MAX_FONT_SIZE: u32 = 28;
pub const DEFAULT_FONT_SIZE: u32 = 16;
pub const DEFAULT_FONT_FAMILY: &str = "Cascadia Mono";

/// Global IDE preferences persisted under `~/.config/codeinpp/settings.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct AppSettings {
    pub theme: ThemeId,
    pub custom_theme_name: Option<String>,
    pub window_width: i32,
    pub window_height: i32,
    pub sidebar_visible: bool,
    pub bottom_panel_visible: bool,
    pub editor_font_family: String,
    pub font_size: u32,
    pub enable_font_ligatures: bool,
    pub playground_lang: PlaygroundLang,
    pub build: BuildConfig,
    pub format: FormatConfig,
    pub lsp: LspConfig,
    pub show_welcome_on_startup: bool,
    pub recent_projects: Vec<String>,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            theme: ThemeId::CodeinDark,
            custom_theme_name: None,
            window_width: 1180,
            window_height: 760,
            sidebar_visible: true,
            bottom_panel_visible: true,
            editor_font_family: DEFAULT_FONT_FAMILY.to_string(),
            font_size: DEFAULT_FONT_SIZE,
            enable_font_ligatures: false,
            playground_lang: PlaygroundLang::Cpp,
            build: BuildConfig::default(),
            format: FormatConfig::codeinpp_default(),
            lsp: LspConfig::default(),
            show_welcome_on_startup: true,
            recent_projects: Vec::new(),
        }
    }
}

impl AppSettings {
    /// Resolves the default user configuration path (`$XDG_CONFIG_HOME/codeinpp/settings.json`).
    pub fn default_path() -> PathBuf {
        if let Ok(xdg) = std::env::var("XDG_CONFIG_HOME")
            && !xdg.trim().is_empty()
        {
            return PathBuf::from(xdg).join("codeinpp").join("settings.json");
        }
        if let Ok(home) = std::env::var("HOME")
            && !home.trim().is_empty()
        {
            return PathBuf::from(home)
                .join(".config")
                .join("codeinpp")
                .join("settings.json");
        }
        PathBuf::from("settings.json")
    }

    /// Loads settings from disk, falling back gracefully to defaults if missing or malformed.
    pub fn load_from_path(path: &Path) -> Self {
        let Ok(contents) = fs::read_to_string(path) else {
            return Self::default();
        };
        serde_json::from_str(&contents).unwrap_or_default()
    }

    /// Loads settings from the default user configuration path.
    pub fn load() -> Self {
        Self::load_from_path(&Self::default_path())
    }

    /// Saves settings to disk, creating parent directories if needed.
    pub fn save_to_path(&self, path: &Path) -> Result<(), String> {
        if let Some(parent) = path.parent()
            && !parent.as_os_str().is_empty()
        {
            fs::create_dir_all(parent)
                .map_err(|err| format!("Failed to create config directory: {err}"))?;
        }
        let json = serde_json::to_string_pretty(self)
            .map_err(|err| format!("Failed to serialize settings: {err}"))?;
        fs::write(path, json).map_err(|err| format!("Failed to write settings file: {err}"))
    }

    /// Saves settings to the default user configuration path.
    pub fn save(&self) -> Result<(), String> {
        self.save_to_path(&Self::default_path())
    }

    /// Records a project directory at the top of the recent projects list (deduplicated).
    pub fn record_recent_project(&mut self, project_dir: &Path) {
        let normalized = fs::canonicalize(project_dir)
            .unwrap_or_else(|_| project_dir.to_path_buf())
            .to_string_lossy()
            .to_string();
        self.recent_projects.retain(|existing| existing != &normalized);
        self.recent_projects.insert(0, normalized);
        self.recent_projects.truncate(MAX_RECENT_PROJECTS);
    }

    pub fn zoom_in(&mut self) -> u32 {
        self.font_size = self.font_size.saturating_add(1).clamp(MIN_FONT_SIZE, MAX_FONT_SIZE);
        self.font_size
    }

    pub fn zoom_out(&mut self) -> u32 {
        self.font_size = self.font_size.saturating_sub(1).clamp(MIN_FONT_SIZE, MAX_FONT_SIZE);
        self.font_size
    }

    pub fn reset_zoom(&mut self) -> u32 {
        self.font_size = DEFAULT_FONT_SIZE;
        self.font_size
    }

    /// Resolves the currently active theme (saved custom theme if selected and present, else built-in).
    pub fn resolve_active_theme(&self) -> ActiveTheme {
        if let Some(name) = &self.custom_theme_name
            && let Some(custom) = load_custom_theme_by_name(name)
        {
            return ActiveTheme::Custom(Box::new(custom));
        }
        ActiveTheme::Builtin(self.theme)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::build::config::{BuildPreset, CompilerChoice, CppStandard};
    use std::time::{SystemTime, UNIX_EPOCH};

    fn unique_temp_path(name: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        std::env::temp_dir()
            .join(format!("codeinpp-test-settings-{nanos}"))
            .join(name)
    }

    #[test]
    fn round_trips_settings_json() {
        let path = unique_temp_path("settings.json");
        let mut original = AppSettings {
            theme: ThemeId::VisualStudioDark,
            custom_theme_name: Some("My Custom".to_string()),
            window_width: 1440,
            window_height: 900,
            sidebar_visible: false,
            bottom_panel_visible: true,
            editor_font_family: "Liberation Mono".to_string(),
            font_size: 14,
            enable_font_ligatures: false,
            playground_lang: PlaygroundLang::C,
            build: BuildConfig {
                compiler: CompilerChoice::Clang,
                cpp_standard: CppStandard::Cpp23,
                preset: BuildPreset::Optimized,
                extra_flags: "-lm".to_string(),
                run_args: "--fast".to_string(),
                show_beginner_hints: false,
                ..BuildConfig::default()
            },
            format: FormatConfig {
                format_on_save: true,
                ..FormatConfig::codeinpp_default()
            },
            lsp: LspConfig {
                clang_tidy: true,
                hover_delay_ms: 300,
                ..LspConfig::default()
            },
            show_welcome_on_startup: false,
            recent_projects: Vec::new(),
        };
        original.record_recent_project(Path::new("/tmp/project_a"));
        original.record_recent_project(Path::new("/tmp/project_b"));
        original.record_recent_project(Path::new("/tmp/project_a"));
        assert_eq!(original.recent_projects.len(), 2);
        assert_eq!(original.recent_projects[0], "/tmp/project_a");

        assert_eq!(original.zoom_in(), 15);
        assert_eq!(original.zoom_out(), 14);
        assert_eq!(original.reset_zoom(), DEFAULT_FONT_SIZE);
        original.font_size = 14;

        original.save_to_path(&path).expect("save should succeed");
        let loaded = AppSettings::load_from_path(&path);
        assert_eq!(loaded, original);

        if let Some(parent) = path.parent() {
            let _ = fs::remove_dir_all(parent);
        }
    }

    #[test]
    fn corrupt_settings_file_falls_back_to_default() {
        let path = unique_temp_path("corrupt.json");
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let _ = fs::write(&path, "{ not valid json !!!");

        let loaded = AppSettings::load_from_path(&path);
        assert_eq!(loaded, AppSettings::default());

        if let Some(parent) = path.parent() {
            let _ = fs::remove_dir_all(parent);
        }
    }
}
