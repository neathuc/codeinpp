use serde::{Deserialize, Serialize};

use crate::build::config::split_shell_words;

/// Controls whether `clangd` automatically inserts `#include` headers on completion.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum HeaderInsertion {
    #[default]
    Never,
    Iwyu,
}

impl HeaderInsertion {
    pub const ALL: [HeaderInsertion; 2] = [HeaderInsertion::Never, HeaderInsertion::Iwyu];

    pub fn flag_value(self) -> &'static str {
        match self {
            HeaderInsertion::Never => "never",
            HeaderInsertion::Iwyu => "iwyu",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            HeaderInsertion::Never => "Never (--header-insertion=never)",
            HeaderInsertion::Iwyu => "Include What You Use (--header-insertion=iwyu)",
        }
    }

    pub fn index(self) -> u32 {
        match self {
            HeaderInsertion::Never => 0,
            HeaderInsertion::Iwyu => 1,
        }
    }

    pub fn from_index(index: u32) -> Self {
        Self::ALL
            .get(index as usize)
            .copied()
            .unwrap_or(HeaderInsertion::Never)
    }
}

/// Controls how `clangd` formats overloaded completion entries.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum CompletionStyle {
    #[default]
    Detailed,
    Bundled,
}

impl CompletionStyle {
    pub const ALL: [CompletionStyle; 2] = [CompletionStyle::Detailed, CompletionStyle::Bundled];

    pub fn flag_value(self) -> &'static str {
        match self {
            CompletionStyle::Detailed => "detailed",
            CompletionStyle::Bundled => "bundled",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            CompletionStyle::Detailed => "Detailed (--completion-style=detailed)",
            CompletionStyle::Bundled => "Bundled (--completion-style=bundled)",
        }
    }

    pub fn index(self) -> u32 {
        match self {
            CompletionStyle::Detailed => 0,
            CompletionStyle::Bundled => 1,
        }
    }

    pub fn from_index(index: u32) -> Self {
        Self::ALL
            .get(index as usize)
            .copied()
            .unwrap_or(CompletionStyle::Detailed)
    }
}

/// Persistent user configuration for LSP intelligence features and `clangd` CLI options.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct LspConfig {
    pub enabled: bool,
    pub auto_complete_on_type: bool,
    pub hover_on_mouse: bool,
    pub ctrl_click_link: bool,
    pub live_diagnostics: bool,
    pub diagnostics_delay_ms: u32,
    pub hover_delay_ms: u32,
    pub clangd_path: String,
    pub background_index: bool,
    pub clang_tidy: bool,
    pub header_insertion: HeaderInsertion,
    pub completion_style: CompletionStyle,
    pub extra_args: String,
}

impl Default for LspConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            auto_complete_on_type: true,
            hover_on_mouse: true,
            ctrl_click_link: true,
            live_diagnostics: true,
            diagnostics_delay_ms: 300,
            hover_delay_ms: 150,
            clangd_path: "clangd".to_string(),
            background_index: true,
            clang_tidy: false,
            header_insertion: HeaderInsertion::Never,
            completion_style: CompletionStyle::Detailed,
            extra_args: String::new(),
        }
    }
}

impl LspConfig {
    /// Executable name or path for `clangd`, falling back safely to `"clangd"`.
    pub fn binary_name(&self) -> &str {
        let trimmed = self.clangd_path.trim();
        if trimmed.is_empty() {
            "clangd"
        } else {
            trimmed
        }
    }

    /// Builds the full argument vector passed when spawning `clangd`.
    pub fn build_cli_args(&self) -> Vec<String> {
        let mut args = vec![
            if self.background_index {
                "--background-index".to_string()
            } else {
                "--background-index=false".to_string()
            },
            if self.clang_tidy {
                "--clang-tidy".to_string()
            } else {
                "--clang-tidy=false".to_string()
            },
            format!("--header-insertion={}", self.header_insertion.flag_value()),
            format!("--completion-style={}", self.completion_style.flag_value()),
            "--log=error".to_string(),
        ];

        for extra in split_shell_words(&self.extra_args) {
            if !extra.is_empty() {
                args.push(extra);
            }
        }
        args
    }

    /// Returns true if server-side process settings changed enough to warrant restarting `clangd`.
    pub fn requires_server_restart(&self, other: &Self) -> bool {
        self.enabled != other.enabled
            || self.binary_name() != other.binary_name()
            || self.background_index != other.background_index
            || self.clang_tidy != other.clang_tidy
            || self.header_insertion != other.header_insertion
            || self.completion_style != other.completion_style
            || self.extra_args.trim() != other.extra_args.trim()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_lsp_config_enables_all_interactive_features_and_builds_clean_args() {
        let cfg = LspConfig::default();
        assert!(cfg.enabled);
        assert!(cfg.auto_complete_on_type);
        assert!(cfg.hover_on_mouse);
        assert!(cfg.ctrl_click_link);
        assert!(cfg.live_diagnostics);
        assert_eq!(cfg.binary_name(), "clangd");

        let args = cfg.build_cli_args();
        assert!(args.contains(&"--background-index".to_string()));
        assert!(args.contains(&"--clang-tidy=false".to_string()));
        assert!(args.contains(&"--header-insertion=never".to_string()));
        assert!(args.contains(&"--completion-style=detailed".to_string()));
    }

    #[test]
    fn custom_clangd_options_and_restart_detection_work() {
        let base = LspConfig::default();
        let mut ui_only = base.clone();
        ui_only.hover_on_mouse = false;
        ui_only.auto_complete_on_type = false;
        assert!(!base.requires_server_restart(&ui_only));

        let mut server_changed = base.clone();
        server_changed.clang_tidy = true;
        server_changed.header_insertion = HeaderInsertion::Iwyu;
        server_changed.extra_args = "--limit-results=40 --query-driver=/usr/bin/g++".to_string();
        assert!(base.requires_server_restart(&server_changed));

        let args = server_changed.build_cli_args();
        assert!(args.contains(&"--clang-tidy".to_string()));
        assert!(args.contains(&"--header-insertion=iwyu".to_string()));
        assert!(args.contains(&"--limit-results=40".to_string()));
        assert!(args.contains(&"--query-driver=/usr/bin/g++".to_string()));
    }
}
