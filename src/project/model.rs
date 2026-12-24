use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::build::config::{BuildConfig, BuildPreset, SourceLanguage};

pub const PROJECT_MANIFEST_FILE: &str = "codeinpp.json";

/// Primary language of a Codein++ project.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum ProjectLanguage {
    C,
    #[default]
    Cpp,
}

impl ProjectLanguage {
    pub fn display_name(self) -> &'static str {
        match self {
            ProjectLanguage::C => "C",
            ProjectLanguage::Cpp => "C++",
        }
    }

    pub fn default_source_extension(self) -> &'static str {
        match self {
            ProjectLanguage::C => "c",
            ProjectLanguage::Cpp => "cpp",
        }
    }

    pub fn to_source_language(self) -> SourceLanguage {
        match self {
            ProjectLanguage::C => SourceLanguage::C,
            ProjectLanguage::Cpp => SourceLanguage::Cpp,
        }
    }
}

/// Starter templates offered when creating a new C or C++ project.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProjectTemplate {
    CppHelloWorld,
    CHelloWorld,
    CppStructured,
    CStructured,
}

impl ProjectTemplate {
    pub const ALL: [ProjectTemplate; 4] = [
        ProjectTemplate::CppHelloWorld,
        ProjectTemplate::CHelloWorld,
        ProjectTemplate::CppStructured,
        ProjectTemplate::CStructured,
    ];

    pub fn display_name(self) -> &'static str {
        match self {
            ProjectTemplate::CppHelloWorld => "C++ Hello World (Single File)",
            ProjectTemplate::CHelloWorld => "C Hello World (Single File)",
            ProjectTemplate::CppStructured => "C++ Structured Project (src/ + include/)",
            ProjectTemplate::CStructured => "C Structured Project (src/ + include/)",
        }
    }

    pub fn language(self) -> ProjectLanguage {
        match self {
            ProjectTemplate::CppHelloWorld | ProjectTemplate::CppStructured => ProjectLanguage::Cpp,
            ProjectTemplate::CHelloWorld | ProjectTemplate::CStructured => ProjectLanguage::C,
        }
    }

    pub fn from_index(idx: u32) -> Self {
        Self::ALL
            .get(idx as usize)
            .copied()
            .unwrap_or(ProjectTemplate::CppHelloWorld)
    }
}

/// Project metadata persisted in `<project_root>/codeinpp.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ProjectConfig {
    pub name: String,
    pub language: ProjectLanguage,
    pub entry: String,
    pub include_dirs: Vec<String>,
    pub build: BuildConfig,
}

impl Default for ProjectConfig {
    fn default() -> Self {
        Self {
            name: "my_project".to_string(),
            language: ProjectLanguage::Cpp,
            entry: "main.cpp".to_string(),
            include_dirs: Vec::new(),
            build: BuildConfig::default(),
        }
    }
}

impl ProjectConfig {
    /// Loads `codeinpp.json` from `project_dir`.
    pub fn load_from_dir(project_dir: &Path) -> Result<Self, String> {
        let manifest_path = project_dir.join(PROJECT_MANIFEST_FILE);
        let text = fs::read_to_string(&manifest_path)
            .map_err(|err| format!("Failed to read '{}': {err}", manifest_path.display()))?;
        serde_json::from_str(&text)
            .map_err(|err| format!("Invalid codeinpp.json in '{}': {err}", project_dir.display()))
    }

    /// Saves `codeinpp.json` into `project_dir`.
    pub fn save_to_dir(&self, project_dir: &Path) -> Result<(), String> {
        fs::create_dir_all(project_dir)
            .map_err(|err| format!("Failed to create '{}': {err}", project_dir.display()))?;
        let manifest_path = project_dir.join(PROJECT_MANIFEST_FILE);
        let json = serde_json::to_string_pretty(self)
            .map_err(|err| format!("Failed to serialize codeinpp.json: {err}"))?;
        fs::write(&manifest_path, json)
            .map_err(|err| format!("Failed to write '{}': {err}", manifest_path.display()))
    }

    /// Opens an existing `codeinpp.json` project, or infers sensible defaults for any C/C++ folder.
    pub fn open_or_infer(project_dir: &Path, fallback_build: BuildConfig) -> Result<Self, String> {
        if !project_dir.is_dir() {
            return Err(format!(
                "Project path '{}' is not a directory.",
                project_dir.display()
            ));
        }

        let manifest_path = project_dir.join(PROJECT_MANIFEST_FILE);
        if manifest_path.is_file()
            && let Ok(cfg) = Self::load_from_dir(project_dir)
        {
            return Ok(cfg);
        }

        // Infer project layout from existing source files when opening a plain folder.
        let name = project_dir
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("project")
            .to_string();

        let all_sources = scan_source_files_recursive(project_dir);
        let has_cpp = all_sources.iter().any(|p| is_cpp_source(p));
        let language = if has_cpp || !all_sources.iter().any(|p| is_c_source(p)) {
            ProjectLanguage::Cpp
        } else {
            ProjectLanguage::C
        };

        let entry = all_sources
            .iter()
            .find(|p| {
                p.file_name()
                    .and_then(|n| n.to_str())
                    .map(|n| n.eq_ignore_ascii_case("main.cpp") || n.eq_ignore_ascii_case("main.c"))
                    .unwrap_or(false)
            })
            .or_else(|| all_sources.first())
            .and_then(|p| p.strip_prefix(project_dir).ok())
            .map(|rel| rel.to_string_lossy().to_string())
            .unwrap_or_else(|| match language {
                ProjectLanguage::C => "main.c".to_string(),
                ProjectLanguage::Cpp => "main.cpp".to_string(),
            });

        let mut include_dirs = Vec::new();
        if project_dir.join("include").is_dir() {
            include_dirs.push("include".to_string());
        }

        Ok(Self {
            name,
            language,
            entry,
            include_dirs,
            build: fallback_build,
        })
    }

    /// Creates a brand new project directory populated with clean Allman-style starter files.
    pub fn create_new(
        parent_dir: &Path,
        project_name: &str,
        template: ProjectTemplate,
        preset: BuildPreset,
    ) -> Result<(PathBuf, Self), String> {
        let trimmed_name = project_name.trim();
        if trimmed_name.is_empty() {
            return Err("Project name cannot be empty.".to_string());
        }
        if trimmed_name.contains('/') || trimmed_name.contains('\\') || trimmed_name == "." || trimmed_name == ".." {
            return Err("Project name cannot contain path separators.".to_string());
        }

        let project_dir = parent_dir.join(trimmed_name);
        fs::create_dir_all(&project_dir).map_err(|err| {
            format!(
                "Failed to create project directory '{}': {err}",
                project_dir.display()
            )
        })?;

        let build = BuildConfig {
            preset,
            ..BuildConfig::default()
        };

        let (entry, include_dirs) = match template {
            ProjectTemplate::CppHelloWorld => {
                let main_cpp = format!(
                    r#"#include <iostream>

int main()
{{
    std::cout << "Hello from {trimmed_name}!" << std::endl;
    return 0;
}}
"#
                );
                fs::write(project_dir.join("main.cpp"), main_cpp)
                    .map_err(|err| format!("Failed to write main.cpp: {err}"))?;
                ("main.cpp".to_string(), Vec::new())
            }
            ProjectTemplate::CHelloWorld => {
                let main_c = format!(
                    r#"#include <stdio.h>

int main(void)
{{
    printf("Hello from {trimmed_name}!\n");
    return 0;
}}
"#
                );
                fs::write(project_dir.join("main.c"), main_c)
                    .map_err(|err| format!("Failed to write main.c: {err}"))?;
                ("main.c".to_string(), Vec::new())
            }
            ProjectTemplate::CppStructured => {
                fs::create_dir_all(project_dir.join("src"))
                    .map_err(|err| format!("Failed to create src/: {err}"))?;
                fs::create_dir_all(project_dir.join("include"))
                    .map_err(|err| format!("Failed to create include/: {err}"))?;

                let header = r#"#pragma once

#include <string>

std::string build_greeting(const std::string &target);
"#;
                let impl_cpp = r#"#include "greeter.hpp"

std::string build_greeting(const std::string &target)
{
    return "Hello from " + target + "!";
}
"#;
                let main_cpp = format!(
                    r#"#include <iostream>
#include "greeter.hpp"

int main()
{{
    std::cout << build_greeting("{trimmed_name}") << std::endl;
    return 0;
}}
"#
                );
                fs::write(project_dir.join("include/greeter.hpp"), header)
                    .map_err(|err| format!("Failed to write include/greeter.hpp: {err}"))?;
                fs::write(project_dir.join("src/greeter.cpp"), impl_cpp)
                    .map_err(|err| format!("Failed to write src/greeter.cpp: {err}"))?;
                fs::write(project_dir.join("src/main.cpp"), main_cpp)
                    .map_err(|err| format!("Failed to write src/main.cpp: {err}"))?;
                ("src/main.cpp".to_string(), vec!["include".to_string()])
            }
            ProjectTemplate::CStructured => {
                fs::create_dir_all(project_dir.join("src"))
                    .map_err(|err| format!("Failed to create src/: {err}"))?;
                fs::create_dir_all(project_dir.join("include"))
                    .map_err(|err| format!("Failed to create include/: {err}"))?;

                let header = r#"#ifndef GREETER_H
#define GREETER_H

void print_greeting(const char *target);

#endif
"#;
                let impl_c = r#"#include <stdio.h>
#include "greeter.h"

void print_greeting(const char *target)
{
    printf("Hello from %s!\n", target);
}
"#;
                let main_c = format!(
                    r#"#include "greeter.h"

int main(void)
{{
    print_greeting("{trimmed_name}");
    return 0;
}}
"#
                );
                fs::write(project_dir.join("include/greeter.h"), header)
                    .map_err(|err| format!("Failed to write include/greeter.h: {err}"))?;
                fs::write(project_dir.join("src/greeter.c"), impl_c)
                    .map_err(|err| format!("Failed to write src/greeter.c: {err}"))?;
                fs::write(project_dir.join("src/main.c"), main_c)
                    .map_err(|err| format!("Failed to write src/main.c: {err}"))?;
                ("src/main.c".to_string(), vec!["include".to_string()])
            }
        };

        let config = Self {
            name: trimmed_name.to_string(),
            language: template.language(),
            entry,
            include_dirs,
            build,
        };
        fs::create_dir_all(project_dir.join("bin"))
            .map_err(|err| format!("Failed to create bin/: {err}"))?;
        config.save_to_dir(&project_dir)?;
        Ok((project_dir, config))
    }

    pub fn entry_path(&self, project_dir: &Path) -> PathBuf {
        project_dir.join(&self.entry)
    }

    pub fn resolved_include_dirs(&self, project_dir: &Path) -> Vec<PathBuf> {
        self.include_dirs
            .iter()
            .map(|rel| project_dir.join(rel))
            .collect()
    }

    pub fn output_binary_path(&self, project_dir: &Path) -> PathBuf {
        let safe_name: String = self
            .name
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() || c == '_' || c == '-' { c } else { '_' })
            .collect();
        let bin_name = if safe_name.is_empty() {
            "app".to_string()
        } else {
            safe_name
        };
        project_dir.join("bin").join(bin_name)
    }

    /// Collects strictly C sources for C projects, or strictly C++ sources for C++ projects.
    pub fn collect_source_files(&self, project_dir: &Path) -> Vec<PathBuf> {
        let all = scan_source_files_recursive(project_dir);
        all.into_iter()
            .filter(|p| match self.language {
                ProjectLanguage::C => is_c_source(p),
                ProjectLanguage::Cpp => is_cpp_source(p),
            })
            .collect()
    }
}

fn is_c_source(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .map(|e| e.eq_ignore_ascii_case("c"))
        .unwrap_or(false)
}

fn is_cpp_source(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .map(|e| {
            matches!(
                e.to_ascii_lowercase().as_str(),
                "cpp" | "cc" | "cxx" | "c++"
            )
        })
        .unwrap_or(false)
}

pub fn should_ignore_dir_name(name: &str) -> bool {
    matches!(
        name,
        ".git" | "build" | "target" | ".cache" | ".vscode" | ".idea" | "node_modules" | "cmake-build-debug"
    )
}

fn scan_source_files_recursive(root: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    collect_recursive(root, &mut out);
    out.sort();
    out
}

fn collect_recursive(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name();
        let name_str = name.to_string_lossy();
        if path.is_dir() {
            if !should_ignore_dir_name(&name_str) && name_str != "bin" {
                collect_recursive(&path, out);
            }
        } else if is_c_source(&path) || is_cpp_source(&path) {
            out.push(path);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn unique_dir(tag: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        std::env::temp_dir().join(format!("codeinpp-proj-test-{tag}-{nanos}"))
    }

    #[test]
    fn creates_structured_cpp_project_with_allman_templates_and_roundtrips_manifest() {
        let parent = unique_dir("cpp-structured");
        fs::create_dir_all(&parent).expect("create parent");

        let (proj_dir, cfg) = ProjectConfig::create_new(
            &parent,
            "space_app",
            ProjectTemplate::CppStructured,
            BuildPreset::Standard,
        )
        .expect("project creation should succeed");

        assert_eq!(cfg.name, "space_app");
        assert_eq!(cfg.language, ProjectLanguage::Cpp);
        assert_eq!(cfg.build.preset, BuildPreset::Standard);
        assert!(proj_dir.join("codeinpp.json").is_file());
        assert!(proj_dir.join("include/greeter.hpp").is_file());

        let main_text = fs::read_to_string(proj_dir.join("src/main.cpp")).expect("read main.cpp");
        assert!(main_text.contains("int main()\n{"));

        let loaded = ProjectConfig::load_from_dir(&proj_dir).expect("reload manifest");
        assert_eq!(loaded, cfg);

        let sources = loaded.collect_source_files(&proj_dir);
        assert_eq!(sources.len(), 2);

        let _ = fs::remove_dir_all(&parent);
    }

    #[test]
    fn open_or_infer_handles_plain_c_folder_without_manifest() {
        let dir = unique_dir("plain-c");
        fs::create_dir_all(&dir).expect("create plain dir");
        fs::write(dir.join("main.c"), "int main(void)\n{\n    return 0;\n}\n")
            .expect("write main.c");

        let inferred = ProjectConfig::open_or_infer(&dir, BuildConfig::default())
            .expect("should infer C project");
        assert_eq!(inferred.language, ProjectLanguage::C);
        assert_eq!(inferred.entry, "main.c");

        // Adding a stray .cpp file must not be mixed into a C project's source list.
        fs::write(dir.join("stray.cpp"), "int f() { return 1; }\n").expect("write stray.cpp");
        let c_sources = inferred.collect_source_files(&dir);
        assert_eq!(c_sources.len(), 1);
        assert!(c_sources[0].ends_with("main.c"));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn cpp_project_does_not_mix_c_sources() {
        let dir = unique_dir("strict-cpp");
        fs::create_dir_all(&dir).expect("create dir");
        fs::write(dir.join("main.cpp"), "int main()\n{\n    return 0;\n}\n").expect("write main.cpp");
        fs::write(dir.join("legacy.c"), "int helper(void)\n{\n    return 1;\n}\n").expect("write legacy.c");

        let cfg = ProjectConfig {
            language: ProjectLanguage::Cpp,
            ..ProjectConfig::default()
        };
        let cpp_sources = cfg.collect_source_files(&dir);
        assert_eq!(cpp_sources.len(), 1);
        assert!(cpp_sources[0].ends_with("main.cpp"));

        let _ = fs::remove_dir_all(&dir);
    }
}
