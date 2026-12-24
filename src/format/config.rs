use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// Supported `BasedOnStyle` base presets in `clang-format`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum BaseStyle {
    #[default]
    Microsoft,
    Llvm,
    Google,
    Chromium,
    Mozilla,
    WebKit,
    Gnu,
}

impl BaseStyle {
    pub const ALL: [BaseStyle; 7] = [
        BaseStyle::Microsoft,
        BaseStyle::Llvm,
        BaseStyle::Google,
        BaseStyle::Chromium,
        BaseStyle::Mozilla,
        BaseStyle::WebKit,
        BaseStyle::Gnu,
    ];

    pub fn yaml_value(self) -> &'static str {
        match self {
            BaseStyle::Microsoft => "Microsoft",
            BaseStyle::Llvm => "LLVM",
            BaseStyle::Google => "Google",
            BaseStyle::Chromium => "Chromium",
            BaseStyle::Mozilla => "Mozilla",
            BaseStyle::WebKit => "WebKit",
            BaseStyle::Gnu => "GNU",
        }
    }

    pub fn index(self) -> u32 {
        Self::ALL.iter().position(|&v| v == self).unwrap_or(0) as u32
    }

    pub fn from_index(index: u32) -> Self {
        Self::ALL.get(index as usize).copied().unwrap_or_default()
    }
}

/// Supported `PointerAlignment` options in `clang-format`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum PointerAlignment {
    #[default]
    Right,
    Left,
    Middle,
}

impl PointerAlignment {
    pub const ALL: [PointerAlignment; 3] = [
        PointerAlignment::Right,
        PointerAlignment::Left,
        PointerAlignment::Middle,
    ];

    pub fn yaml_value(self) -> &'static str {
        match self {
            PointerAlignment::Right => "Right",
            PointerAlignment::Left => "Left",
            PointerAlignment::Middle => "Middle",
        }
    }

    pub fn index(self) -> u32 {
        Self::ALL.iter().position(|&v| v == self).unwrap_or(0) as u32
    }

    pub fn from_index(index: u32) -> Self {
        Self::ALL.get(index as usize).copied().unwrap_or_default()
    }
}

/// Supported `ReferenceAlignment` options in `clang-format`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum ReferenceAlignment {
    #[default]
    Pointer,
    Left,
    Right,
    Middle,
}

impl ReferenceAlignment {
    pub const ALL: [ReferenceAlignment; 4] = [
        ReferenceAlignment::Pointer,
        ReferenceAlignment::Left,
        ReferenceAlignment::Right,
        ReferenceAlignment::Middle,
    ];

    pub fn yaml_value(self) -> &'static str {
        match self {
            ReferenceAlignment::Pointer => "Pointer",
            ReferenceAlignment::Left => "Left",
            ReferenceAlignment::Right => "Right",
            ReferenceAlignment::Middle => "Middle",
        }
    }

    pub fn index(self) -> u32 {
        Self::ALL.iter().position(|&v| v == self).unwrap_or(0) as u32
    }

    pub fn from_index(index: u32) -> Self {
        Self::ALL.get(index as usize).copied().unwrap_or_default()
    }
}

/// Supported `AllowShortIfStatementsOnASingleLine` options in `clang-format`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum ShortIfStyle {
    #[default]
    WithoutElse,
    Never,
    OnlyFirstIf,
    AllIfsAndElse,
}

impl ShortIfStyle {
    pub const ALL: [ShortIfStyle; 4] = [
        ShortIfStyle::WithoutElse,
        ShortIfStyle::Never,
        ShortIfStyle::OnlyFirstIf,
        ShortIfStyle::AllIfsAndElse,
    ];

    pub fn yaml_value(self) -> &'static str {
        match self {
            ShortIfStyle::WithoutElse => "WithoutElse",
            ShortIfStyle::Never => "Never",
            ShortIfStyle::OnlyFirstIf => "OnlyFirstIf",
            ShortIfStyle::AllIfsAndElse => "AllIfsAndElse",
        }
    }

    pub fn index(self) -> u32 {
        Self::ALL.iter().position(|&v| v == self).unwrap_or(0) as u32
    }

    pub fn from_index(index: u32) -> Self {
        Self::ALL.get(index as usize).copied().unwrap_or_default()
    }
}

/// Complete `clang-format` settings persisted by Codein++.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct FormatConfig {
    pub based_on_style: BaseStyle,
    /// Optional explicit IndentWidth (None uses the base style's default — 4 for Microsoft).
    pub indent_width: Option<u32>,
    pub max_empty_lines_to_keep: u32,
    pub pointer_alignment: PointerAlignment,
    pub reference_alignment: ReferenceAlignment,
    pub allow_short_if_statements_on_a_single_line: ShortIfStyle,
    pub indent_case_labels: bool,
    pub indent_case_blocks: bool,
    /// When enabled, `custom_yaml` is passed verbatim to `clang-format` instead of graphical fields.
    pub use_custom_yaml: bool,
    pub custom_yaml: String,
    /// Automatically format the active C/C++ document on save (off by default).
    pub format_on_save: bool,
    /// Prefer a `.clang-format` file inside the project tree over the IDE global style (on by default).
    pub prefer_project_clang_format: bool,
}

impl Default for FormatConfig {
    fn default() -> Self {
        Self::codeinpp_default()
    }
}

/// Resolved formatting style source for a given C/C++ file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ResolvedFormatStyle {
    /// A `.clang-format` / `_clang-format` file was found inside the project directory tree.
    LocalFile(PathBuf),
    /// Global Codein++ YAML configuration should be applied.
    GlobalYaml(String),
}

impl FormatConfig {
    /// Returns the built-in Codein++ default `clang-format` configuration.
    pub fn codeinpp_default() -> Self {
        Self {
            based_on_style: BaseStyle::Microsoft,
            indent_width: None,
            max_empty_lines_to_keep: 3,
            pointer_alignment: PointerAlignment::Right,
            reference_alignment: ReferenceAlignment::Pointer,
            allow_short_if_statements_on_a_single_line: ShortIfStyle::WithoutElse,
            indent_case_labels: true,
            indent_case_blocks: true,
            use_custom_yaml: false,
            custom_yaml: String::new(),
            format_on_save: false,
            prefer_project_clang_format: true,
        }
    }

    /// Generates YAML from the graphical fields.
    pub fn generate_yaml_from_fields(&self) -> String {
        let mut lines = Vec::with_capacity(8);
        lines.push(format!("BasedOnStyle: {}", self.based_on_style.yaml_value()));
        if let Some(width) = self.indent_width {
            lines.push(format!("IndentWidth: {width}"));
        }
        lines.push(format!(
            "MaxEmptyLinesToKeep: {}",
            self.max_empty_lines_to_keep
        ));
        lines.push(format!(
            "PointerAlignment: {}",
            self.pointer_alignment.yaml_value()
        ));
        lines.push(format!(
            "ReferenceAlignment: {}",
            self.reference_alignment.yaml_value()
        ));
        lines.push(format!(
            "AllowShortIfStatementsOnASingleLine: {}",
            self.allow_short_if_statements_on_a_single_line.yaml_value()
        ));
        lines.push(format!("IndentCaseLabels: {}", self.indent_case_labels));
        lines.push(format!("IndentCaseBlocks: {}", self.indent_case_blocks));
        lines.join("\n") + "\n"
    }

    /// Returns the effective global YAML (either custom override or generated from graphical fields).
    pub fn effective_yaml(&self) -> String {
        if self.use_custom_yaml && !self.custom_yaml.trim().is_empty() {
            let mut text = self.custom_yaml.trim().to_string();
            text.push('\n');
            text
        } else {
            self.generate_yaml_from_fields()
        }
    }

    /// Determines whether to honor a local `.clang-format` file or use the IDE's global YAML.
    pub fn resolve_style_for_file(
        &self,
        file_path: Option<&Path>,
        project_root: Option<&Path>,
    ) -> ResolvedFormatStyle {
        if self.prefer_project_clang_format
            && let Some(path) = file_path
            && let Some(local_cfg) = find_local_clang_format(path, project_root)
        {
            return ResolvedFormatStyle::LocalFile(local_cfg);
        }
        ResolvedFormatStyle::GlobalYaml(self.effective_yaml())
    }
}

/// Checks whether a filename/path has a C/C++ source or header extension suitable for `clang-format`.
pub fn is_c_cpp_filename(name: &str) -> bool {
    let Some((_, ext)) = name.rsplit_once('.') else {
        return false;
    };
    matches!(
        ext.to_ascii_lowercase().as_str(),
        "c" | "h" | "cpp" | "cc" | "cxx" | "c++" | "hpp" | "hh" | "hxx" | "inl"
    )
}

/// Walks upward from `file_path`'s parent directory looking for `.clang-format` or `_clang-format`,
/// stopping at `project_root` (when supplied) so unrelated directories above the project are ignored.
pub fn find_local_clang_format(file_path: &Path, project_root: Option<&Path>) -> Option<PathBuf> {
    let start_dir = if file_path.is_dir() {
        file_path
    } else {
        file_path.parent()?
    };

    let stop_boundary = project_root
        .and_then(|r| std::fs::canonicalize(r).ok())
        .or_else(|| project_root.map(Path::to_path_buf));

    let mut current = std::fs::canonicalize(start_dir).unwrap_or_else(|_| start_dir.to_path_buf());
    loop {
        for candidate_name in [".clang-format", "_clang-format"] {
            let candidate = current.join(candidate_name);
            if candidate.is_file() {
                return Some(candidate);
            }
        }

        if let Some(boundary) = &stop_boundary
            && &current == boundary
        {
            break;
        }

        let Some(parent) = current.parent() else {
            break;
        };
        if parent == current {
            break;
        }
        // Without an explicit project root, only check the file's own directory to avoid unexpected
        // global dotfiles in `/home` or `/tmp`.
        if stop_boundary.is_none() {
            break;
        }
        current = parent.to_path_buf();
    }

    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn unique_dir(tag: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        std::env::temp_dir().join(format!("codeinpp-fmt-test-{tag}-{nanos}"))
    }

    #[test]
    fn codeinpp_default_generates_exact_requested_yaml() {
        let cfg = FormatConfig::codeinpp_default();
        assert!(!cfg.format_on_save);
        assert!(cfg.prefer_project_clang_format);

        let expected = "\
BasedOnStyle: Microsoft
MaxEmptyLinesToKeep: 3
PointerAlignment: Right
ReferenceAlignment: Pointer
AllowShortIfStatementsOnASingleLine: WithoutElse
IndentCaseLabels: true
IndentCaseBlocks: true
";
        assert_eq!(cfg.effective_yaml(), expected);
    }

    #[test]
    fn graphical_edits_and_custom_yaml_override_work_and_reset_cleanly() {
        let mut cfg = FormatConfig::codeinpp_default();
        cfg.based_on_style = BaseStyle::Google;
        cfg.indent_width = Some(2);
        cfg.pointer_alignment = PointerAlignment::Left;
        cfg.indent_case_blocks = false;

        let yaml = cfg.effective_yaml();
        assert!(yaml.contains("BasedOnStyle: Google"));
        assert!(yaml.contains("IndentWidth: 2"));
        assert!(yaml.contains("PointerAlignment: Left"));
        assert!(yaml.contains("IndentCaseBlocks: false"));

        cfg.use_custom_yaml = true;
        cfg.custom_yaml = "BasedOnStyle: LLVM\nColumnLimit: 100".to_string();
        assert_eq!(cfg.effective_yaml(), "BasedOnStyle: LLVM\nColumnLimit: 100\n");

        let reset = FormatConfig::codeinpp_default();
        assert!(reset.effective_yaml().starts_with("BasedOnStyle: Microsoft\n"));
        assert!(!reset.use_custom_yaml);
    }

    #[test]
    fn prefers_local_project_clang_format_when_enabled() {
        let root = unique_dir("local-priority");
        let src_dir = root.join("src");
        fs::create_dir_all(&src_dir).expect("create project dirs");
        let local_cfg = root.join(".clang-format");
        fs::write(&local_cfg, "BasedOnStyle: LLVM\n").expect("write local .clang-format");
        let main_cpp = src_dir.join("main.cpp");
        fs::write(&main_cpp, "int main(){return 0;}\n").expect("write main.cpp");

        let mut cfg = FormatConfig::codeinpp_default();
        let resolved = cfg.resolve_style_for_file(Some(&main_cpp), Some(&root));
        assert!(matches!(resolved, ResolvedFormatStyle::LocalFile(_)));

        // Disabling preference forces global Codein++ YAML even when `.clang-format` exists.
        cfg.prefer_project_clang_format = false;
        let resolved_global = cfg.resolve_style_for_file(Some(&main_cpp), Some(&root));
        assert!(matches!(resolved_global, ResolvedFormatStyle::GlobalYaml(_)));

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn identifies_c_and_cpp_filenames() {
        assert!(is_c_cpp_filename("main.c"));
        assert!(is_c_cpp_filename("engine.cpp"));
        assert!(is_c_cpp_filename("types.hpp"));
        assert!(is_c_cpp_filename("header.h"));
        assert!(!is_c_cpp_filename("README.md"));
        assert!(!is_c_cpp_filename("CMakeLists.txt"));
    }
}
