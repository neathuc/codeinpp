use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::build::toolchain::ToolchainInventory;

/// Compiler family selectable by the user.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum CompilerChoice {
    #[default]
    Auto,
    Gcc,
    Clang,
}

impl CompilerChoice {
    pub const ALL: [CompilerChoice; 3] = [
        CompilerChoice::Auto,
        CompilerChoice::Gcc,
        CompilerChoice::Clang,
    ];

    pub fn display_name(self) -> &'static str {
        match self {
            CompilerChoice::Auto => "Auto (GCC / Clang)",
            CompilerChoice::Gcc => "GCC (gcc / g++)",
            CompilerChoice::Clang => "Clang (clang / clang++)",
        }
    }

    pub fn short_label(self) -> &'static str {
        match self {
            CompilerChoice::Auto => "Auto",
            CompilerChoice::Gcc => "GCC",
            CompilerChoice::Clang => "Clang",
        }
    }

    pub fn index(self) -> u32 {
        match self {
            CompilerChoice::Auto => 0,
            CompilerChoice::Gcc => 1,
            CompilerChoice::Clang => 2,
        }
    }

    pub fn from_index(index: u32) -> Self {
        Self::ALL
            .get(index as usize)
            .copied()
            .unwrap_or(CompilerChoice::Auto)
    }
}

/// Supported C language standards.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum CStandard {
    C99,
    C11,
    #[default]
    C17,
    C23,
}

impl CStandard {
    pub const ALL: [CStandard; 4] = [
        CStandard::C99,
        CStandard::C11,
        CStandard::C17,
        CStandard::C23,
    ];

    pub fn flag(self) -> &'static str {
        match self {
            CStandard::C99 => "-std=c99",
            CStandard::C11 => "-std=c11",
            CStandard::C17 => "-std=c17",
            CStandard::C23 => "-std=c23",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            CStandard::C99 => "C99",
            CStandard::C11 => "C11",
            CStandard::C17 => "C17",
            CStandard::C23 => "C23",
        }
    }

    pub fn index(self) -> u32 {
        match self {
            CStandard::C99 => 0,
            CStandard::C11 => 1,
            CStandard::C17 => 2,
            CStandard::C23 => 3,
        }
    }

    pub fn from_index(index: u32) -> Self {
        Self::ALL
            .get(index as usize)
            .copied()
            .unwrap_or(CStandard::C17)
    }
}

/// Supported C++ language standards.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum CppStandard {
    Cpp17,
    #[default]
    Cpp20,
    Cpp23,
}

impl CppStandard {
    pub const ALL: [CppStandard; 3] = [
        CppStandard::Cpp17,
        CppStandard::Cpp20,
        CppStandard::Cpp23,
    ];

    pub fn flag(self) -> &'static str {
        match self {
            CppStandard::Cpp17 => "-std=c++17",
            CppStandard::Cpp20 => "-std=c++20",
            CppStandard::Cpp23 => "-std=c++23",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            CppStandard::Cpp17 => "C++17",
            CppStandard::Cpp20 => "C++20",
            CppStandard::Cpp23 => "C++23",
        }
    }

    pub fn index(self) -> u32 {
        match self {
            CppStandard::Cpp17 => 0,
            CppStandard::Cpp20 => 1,
            CppStandard::Cpp23 => 2,
        }
    }

    pub fn from_index(index: u32) -> Self {
        Self::ALL
            .get(index as usize)
            .copied()
            .unwrap_or(CppStandard::Cpp20)
    }
}

/// Beginner-to-advanced build flag presets.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum BuildPreset {
    #[default]
    BeginnerSafe,
    Standard,
    Optimized,
    Custom,
}

impl BuildPreset {
    pub const ALL: [BuildPreset; 4] = [
        BuildPreset::BeginnerSafe,
        BuildPreset::Standard,
        BuildPreset::Optimized,
        BuildPreset::Custom,
    ];

    pub fn display_name(self) -> &'static str {
        match self {
            BuildPreset::BeginnerSafe => "Beginner / Safe (-Wall -Wextra -Wpedantic -g -O0)",
            BuildPreset::Standard => "Standard (-Wall -Wextra -g3)",
            BuildPreset::Optimized => "Optimized (-O2 -DNDEBUG)",
            BuildPreset::Custom => "Custom (manual flags only)",
        }
    }

    pub fn short_label(self) -> &'static str {
        match self {
            BuildPreset::BeginnerSafe => "Safe",
            BuildPreset::Standard => "Standard",
            BuildPreset::Optimized => "Optimized",
            BuildPreset::Custom => "Custom",
        }
    }

    pub fn flags(self) -> &'static [&'static str] {
        match self {
            BuildPreset::BeginnerSafe => &["-Wall", "-Wextra", "-Wpedantic", "-g", "-O0"],
            BuildPreset::Standard => &["-Wall", "-Wextra", "-g3"],
            BuildPreset::Optimized => &["-O2", "-DNDEBUG"],
            BuildPreset::Custom => &[],
        }
    }

    pub fn index(self) -> u32 {
        match self {
            BuildPreset::BeginnerSafe => 0,
            BuildPreset::Standard => 1,
            BuildPreset::Optimized => 2,
            BuildPreset::Custom => 3,
        }
    }

    pub fn from_index(index: u32) -> Self {
        Self::ALL
            .get(index as usize)
            .copied()
            .unwrap_or(BuildPreset::BeginnerSafe)
    }
}

/// Complete user-configurable build and execution parameters.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct BuildConfig {
    pub compiler: CompilerChoice,
    pub c_standard: CStandard,
    pub cpp_standard: CppStandard,
    pub preset: BuildPreset,
    pub extra_flags: String,
    pub run_args: String,
    pub show_beginner_hints: bool,
    pub use_external_terminal: bool,
    pub external_terminal_cmd: String,
}

impl Default for BuildConfig {
    fn default() -> Self {
        Self {
            compiler: CompilerChoice::Auto,
            c_standard: CStandard::C17,
            cpp_standard: CppStandard::Cpp20,
            preset: BuildPreset::BeginnerSafe,
            extra_flags: String::new(),
            run_args: String::new(),
            show_beginner_hints: true,
            use_external_terminal: false,
            external_terminal_cmd: String::new(),
        }
    }
}

/// Resolved language of a source file being compiled.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SourceLanguage {
    C,
    Cpp,
}

impl SourceLanguage {
    pub fn from_path(path: &Path) -> Self {
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .map(|s| s.to_ascii_lowercase());
        match ext.as_deref() {
            Some("c") => SourceLanguage::C,
            _ => SourceLanguage::Cpp,
        }
    }
}

/// Concrete command line ready to spawn for compilation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompileInvocation {
    pub compiler_binary: String,
    pub args: Vec<String>,
    pub output_binary: String,
}

impl BuildConfig {
    /// Returns a copy of this configuration guaranteed to include debug symbols (`-g -O0`)
    /// for GDB sessions, even when the user's normal preset is `Optimized`.
    pub fn for_debugging(&self) -> Self {
        let mut copy = self.clone();
        if copy.preset == BuildPreset::Optimized {
            copy.preset = BuildPreset::Standard;
        }
        let existing = split_shell_words(&copy.extra_flags);
        let mut additions = Vec::new();
        if !existing.iter().any(|f| f.starts_with("-g")) && copy.preset == BuildPreset::Custom {
            additions.push("-g");
        }
        if !existing.iter().any(|f| f.starts_with("-O")) {
            additions.push("-O0");
        }
        if !additions.is_empty() {
            if !copy.extra_flags.trim().is_empty() {
                copy.extra_flags.push(' ');
            }
            copy.extra_flags.push_str(&additions.join(" "));
        }
        copy
    }

    /// Produces a compact pill label for the top bar, e.g. `GCC • C++20 • Safe`.
    pub fn pill_summary(&self, lang: SourceLanguage, inventory: &ToolchainInventory) -> String {
        let compiler_label = match self.compiler {
            CompilerChoice::Auto => match lang {
                SourceLanguage::C => {
                    if inventory.gcc.is_available() {
                        "GCC"
                    } else if inventory.clang.is_available() {
                        "Clang"
                    } else {
                        "No Compiler"
                    }
                }
                SourceLanguage::Cpp => {
                    if inventory.gxx.is_available() {
                        "G++"
                    } else if inventory.clangxx.is_available() {
                        "Clang++"
                    } else {
                        "No Compiler"
                    }
                }
            },
            CompilerChoice::Gcc => match lang {
                SourceLanguage::C => "GCC",
                SourceLanguage::Cpp => "G++",
            },
            CompilerChoice::Clang => match lang {
                SourceLanguage::C => "Clang",
                SourceLanguage::Cpp => "Clang++",
            },
        };

        let std_label = match lang {
            SourceLanguage::C => self.c_standard.label(),
            SourceLanguage::Cpp => self.cpp_standard.label(),
        };

        format!(
            "{compiler_label} • {std_label} • {}",
            self.preset.short_label()
        )
    }

    /// Resolves the exact compiler binary name and arguments for a source file.
    pub fn build_invocation(
        &self,
        source_file: &Path,
        output_binary: &Path,
        inventory: &ToolchainInventory,
    ) -> Result<CompileInvocation, String> {
        let lang = SourceLanguage::from_path(source_file);
        let compiler_binary = self.resolve_compiler_binary(lang, inventory)?;

        let mut args: Vec<String> = Vec::new();
        let std_flag = match lang {
            SourceLanguage::C => self.c_standard.flag(),
            SourceLanguage::Cpp => self.cpp_standard.flag(),
        };
        args.push(std_flag.to_string());

        for &flag in self.preset.flags() {
            args.push(flag.to_string());
        }

        // Keep diagnostic output clean and parseable (disable color escape codes for the parser).
        args.push("-fdiagnostics-color=never".to_string());

        for extra in split_shell_words(&self.extra_flags) {
            args.push(extra);
        }

        args.push(source_file.to_string_lossy().to_string());
        args.push("-o".to_string());
        let output_str = output_binary.to_string_lossy().to_string();
        args.push(output_str.clone());

        Ok(CompileInvocation {
            compiler_binary,
            args,
            output_binary: output_str,
        })
    }

    /// Resolves a multi-file compiler invocation for a full project with optional include directories.
    pub fn build_project_invocation(
        &self,
        lang: SourceLanguage,
        source_files: &[std::path::PathBuf],
        include_dirs: &[std::path::PathBuf],
        output_binary: &Path,
        inventory: &ToolchainInventory,
    ) -> Result<CompileInvocation, String> {
        if source_files.is_empty() {
            return Err("No C or C++ source files were found in this project.".to_string());
        }

        let compiler_binary = self.resolve_compiler_binary(lang, inventory)?;
        let mut args: Vec<String> = Vec::new();

        let std_flag = match lang {
            SourceLanguage::C => self.c_standard.flag(),
            SourceLanguage::Cpp => self.cpp_standard.flag(),
        };
        args.push(std_flag.to_string());

        for &flag in self.preset.flags() {
            args.push(flag.to_string());
        }

        args.push("-fdiagnostics-color=never".to_string());

        for inc in include_dirs {
            if inc.exists() {
                args.push(format!("-I{}", inc.to_string_lossy()));
            }
        }

        for extra in split_shell_words(&self.extra_flags) {
            args.push(extra);
        }

        for src in source_files {
            args.push(src.to_string_lossy().to_string());
        }

        args.push("-o".to_string());
        let output_str = output_binary.to_string_lossy().to_string();
        args.push(output_str.clone());

        Ok(CompileInvocation {
            compiler_binary,
            args,
            output_binary: output_str,
        })
    }

    fn resolve_compiler_binary(
        &self,
        lang: SourceLanguage,
        inventory: &ToolchainInventory,
    ) -> Result<String, String> {
        match (self.compiler, lang) {
            (CompilerChoice::Auto, SourceLanguage::C) => {
                if inventory.gcc.is_available() {
                    Ok("gcc".to_string())
                } else if inventory.clang.is_available() {
                    Ok("clang".to_string())
                } else {
                    Err("No C compiler (gcc or clang) was found on your system.".to_string())
                }
            }
            (CompilerChoice::Auto, SourceLanguage::Cpp) => {
                if inventory.gxx.is_available() {
                    Ok("g++".to_string())
                } else if inventory.clangxx.is_available() {
                    Ok("clang++".to_string())
                } else {
                    Err("No C++ compiler (g++ or clang++) was found on your system.".to_string())
                }
            }
            (CompilerChoice::Gcc, SourceLanguage::C) => {
                if inventory.gcc.is_available() {
                    Ok("gcc".to_string())
                } else {
                    Err("GCC ('gcc') is selected but not installed on your system.".to_string())
                }
            }
            (CompilerChoice::Gcc, SourceLanguage::Cpp) => {
                if inventory.gxx.is_available() {
                    Ok("g++".to_string())
                } else {
                    Err("G++ ('g++') is selected but not installed on your system.".to_string())
                }
            }
            (CompilerChoice::Clang, SourceLanguage::C) => {
                if inventory.clang.is_available() {
                    Ok("clang".to_string())
                } else {
                    Err("Clang ('clang') is selected but not installed on your system.".to_string())
                }
            }
            (CompilerChoice::Clang, SourceLanguage::Cpp) => {
                if inventory.clangxx.is_available() {
                    Ok("clang++".to_string())
                } else {
                    Err(
                        "Clang++ ('clang++') is selected but not installed on your system."
                            .to_string(),
                    )
                }
            }
        }
    }

    /// Formats a safe shell command to run the compiled binary inside VTE4 with `run_args`.
    pub fn format_terminal_run_command(&self, binary_path: &Path) -> String {
        let mut parts = vec![shell_escape(&binary_path.to_string_lossy())];
        for arg in split_shell_words(&self.run_args) {
            parts.push(shell_escape(&arg));
        }
        let cmd = parts.join(" ");
        format!(
            "{cmd}; __codein_rc=$?; printf '\\n\\033[90m[Process exited with code %d]\\033[0m\\n' \"$__codein_rc\"\n"
        )
    }
}

/// Splits a flag or argument string into tokens, respecting single and double quotes.
pub fn split_shell_words(input: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut current = String::new();
    let mut in_single = false;
    let mut in_double = false;
    let mut escaped = false;

    for ch in input.chars() {
        if escaped {
            current.push(ch);
            escaped = false;
            continue;
        }
        match ch {
            '\\' if !in_single => escaped = true,
            '\'' if !in_double => in_single = !in_single,
            '"' if !in_single => in_double = !in_double,
            c if c.is_whitespace() && !in_single && !in_double => {
                if !current.is_empty() {
                    words.push(std::mem::take(&mut current));
                }
            }
            _ => current.push(ch),
        }
    }
    if !current.is_empty() {
        words.push(current);
    }
    words
}

/// Escapes a single argument for safe execution inside POSIX shells (bash/zsh/sh).
pub fn shell_escape(arg: &str) -> String {
    if arg.is_empty() {
        return "''".to_string();
    }
    if arg
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.' | '/' | ':' | '=' | '+'))
    {
        return arg.to_string();
    }
    let escaped = arg.replace('\'', "'\\''");
    format!("'{escaped}'")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::build::toolchain::ToolInfo;
    use std::path::PathBuf;

    fn mock_inventory(has_gcc: bool, has_clang: bool) -> ToolchainInventory {
        let mk = |bin: &'static str, ok: bool| ToolInfo {
            binary: bin,
            path: ok.then(|| PathBuf::from(format!("/usr/bin/{bin}"))),
            version: ok.then(|| format!("{bin} 1.0")),
        };
        ToolchainInventory {
            gcc: mk("gcc", has_gcc),
            gxx: mk("g++", has_gcc),
            clang: mk("clang", has_clang),
            clangxx: mk("clang++", has_clang),
            gdb: mk("gdb", true),
            clang_format: mk("clang-format", false),
            clangd: mk("clangd", false),
            package_manager: None,
        }
    }

    #[test]
    fn builds_cpp20_beginner_invocation_with_extra_flags() {
        let cfg = BuildConfig {
            compiler: CompilerChoice::Auto,
            cpp_standard: CppStandard::Cpp20,
            preset: BuildPreset::BeginnerSafe,
            extra_flags: "-pthread -DAPP_NAME=\"Codein Plus\"".to_string(),
            ..BuildConfig::default()
        };
        let inv = cfg
            .build_invocation(
                Path::new("/tmp/codeinpp-playground/main.cpp"),
                Path::new("/tmp/codeinpp-playground/playground_app"),
                &mock_inventory(true, false),
            )
            .expect("invocation should succeed");

        assert_eq!(inv.compiler_binary, "g++");
        assert_eq!(BuildPreset::Standard.flags(), &["-Wall", "-Wextra", "-g3"]);
        assert!(inv.args.contains(&"-std=c++20".to_string()));
        assert!(inv.args.contains(&"-Wall".to_string()));
        assert!(inv.args.contains(&"-Wextra".to_string()));
        assert!(inv.args.contains(&"-pthread".to_string()));
        assert!(inv.args.contains(&"-DAPP_NAME=Codein Plus".to_string()));
    }

    #[test]
    fn selects_clang_when_gcc_is_missing_in_auto_mode() {
        let cfg = BuildConfig {
            c_standard: CStandard::C17,
            preset: BuildPreset::Optimized,
            ..BuildConfig::default()
        };
        let inv = cfg
            .build_invocation(
                Path::new("/tmp/test/main.c"),
                Path::new("/tmp/test/app"),
                &mock_inventory(false, true),
            )
            .expect("auto should fall back to clang");

        assert_eq!(inv.compiler_binary, "clang");
        assert!(inv.args.contains(&"-std=c17".to_string()));
        assert!(inv.args.contains(&"-O2".to_string()));
    }

    #[test]
    fn returns_clear_error_when_selected_compiler_is_missing() {
        let cfg = BuildConfig {
            compiler: CompilerChoice::Clang,
            ..BuildConfig::default()
        };
        let err = cfg
            .build_invocation(
                Path::new("main.cpp"),
                Path::new("app"),
                &mock_inventory(true, false),
            )
            .expect_err("should fail when clang++ is missing");
        assert!(err.contains("Clang++"));
    }

    #[test]
    fn splits_and_escapes_shell_arguments_safely() {
        let tokens = split_shell_words(r#"--name "Hello World" 'single arg' plain"#);
        assert_eq!(tokens, vec!["--name", "Hello World", "single arg", "plain"]);
        assert_eq!(shell_escape("simple_arg"), "simple_arg");
        assert_eq!(shell_escape("has space"), "'has space'");
        assert_eq!(shell_escape("it's"), "'it'\\''s'");
    }
}
