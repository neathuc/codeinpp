use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

pub const DEFAULT_PLAYGROUND_DIR: &str = "/tmp/codeinpp-playground";

/// Language mode supported by the quick Playground.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum PlaygroundLang {
    C,
    #[default]
    Cpp,
}

impl PlaygroundLang {
    pub fn filename(self) -> &'static str {
        match self {
            PlaygroundLang::C => "main.c",
            PlaygroundLang::Cpp => "main.cpp",
        }
    }

    pub fn extension(self) -> &'static str {
        match self {
            PlaygroundLang::C => "c",
            PlaygroundLang::Cpp => "cpp",
        }
    }

    pub fn display_name(self) -> &'static str {
        match self {
            PlaygroundLang::C => "C",
            PlaygroundLang::Cpp => "C++",
        }
    }

    /// Returns the clean Allman-style starter template (matching `BasedOnStyle: Microsoft`).
    pub fn starter_template(self) -> &'static str {
        match self {
            PlaygroundLang::C => {
                r#"#include <stdio.h>

int main(void)
{
    printf("Hello from Codein++ Playground (C)!\n");
    return 0;
}
"#
            }
            PlaygroundLang::Cpp => {
                r#"#include <iostream>
#include <string>
#include <vector>

int main()
{
    const std::string ide = "Codein++";
    std::vector<int> values = {10, 20, 30};

    std::cout << "Welcome to " << ide << "!" << std::endl;
    for (int value : values)
    {
        std::cout << "  -> " << value << '\n';
    }
    return 0;
}
"#
            }
        }
    }

    pub fn from_path(path: &Path) -> Option<Self> {
        let ext = path.extension()?.to_str()?.to_ascii_lowercase();
        match ext.as_str() {
            "c" => Some(PlaygroundLang::C),
            "cpp" | "cc" | "cxx" | "c++" => Some(PlaygroundLang::Cpp),
            _ => None,
        }
    }
}

/// Manages temporary C/C++ files inside `/tmp/codeinpp-playground` (or a test root).
#[derive(Debug, Clone)]
pub struct PlaygroundSession {
    root_dir: PathBuf,
    active_lang: PlaygroundLang,
}

impl PlaygroundSession {
    /// Creates or opens a Playground session in the default `/tmp/codeinpp-playground` directory.
    pub fn new_default(lang: PlaygroundLang) -> Result<Self, String> {
        Self::new_in(PathBuf::from(DEFAULT_PLAYGROUND_DIR), lang)
    }

    /// Creates or opens a Playground session in a custom directory (used by unit tests).
    pub fn new_in(root_dir: PathBuf, lang: PlaygroundLang) -> Result<Self, String> {
        fs::create_dir_all(&root_dir).map_err(|err| {
            format!(
                "Failed to create Playground directory '{}': {err}",
                root_dir.display()
            )
        })?;

        let session = Self {
            root_dir,
            active_lang: lang,
        };
        session.ensure_source_file(lang)?;
        Ok(session)
    }

    pub fn root_dir(&self) -> &Path {
        &self.root_dir
    }

    pub fn active_lang(&self) -> PlaygroundLang {
        self.active_lang
    }

    pub fn source_path(&self, lang: PlaygroundLang) -> PathBuf {
        self.root_dir.join(lang.filename())
    }

    pub fn active_source_path(&self) -> PathBuf {
        self.source_path(self.active_lang)
    }

    pub fn output_binary_path(&self) -> PathBuf {
        self.root_dir.join("playground_app")
    }

    /// Switches the active Playground language between `.c` and `.cpp`,
    /// initializing the target template if that file does not exist yet.
    pub fn switch_language(&mut self, lang: PlaygroundLang) -> Result<PathBuf, String> {
        self.active_lang = lang;
        self.ensure_source_file(lang)
    }

    /// Resets the active Playground file back to its clean Allman starter template.
    pub fn reset_active(&self) -> Result<PathBuf, String> {
        let path = self.active_source_path();
        fs::create_dir_all(&self.root_dir)
            .map_err(|err| format!("Failed to prepare Playground directory: {err}"))?;
        fs::write(&path, self.active_lang.starter_template())
            .map_err(|err| format!("Failed to reset '{}': {err}", path.display()))?;
        Ok(path)
    }

    /// Ensures the source file for `lang` exists with its starter template.
    pub fn ensure_source_file(&self, lang: PlaygroundLang) -> Result<PathBuf, String> {
        fs::create_dir_all(&self.root_dir)
            .map_err(|err| format!("Failed to prepare Playground directory: {err}"))?;
        let path = self.source_path(lang);
        if !path.exists() {
            fs::write(&path, lang.starter_template())
                .map_err(|err| format!("Failed to create '{}': {err}", path.display()))?;
        }
        Ok(path)
    }

    /// Returns true if either `main.c` or `main.cpp` on disk differs from its starter template.
    pub fn has_user_modifications(&self) -> bool {
        for lang in [PlaygroundLang::C, PlaygroundLang::Cpp] {
            let path = self.source_path(lang);
            if let Ok(content) = fs::read_to_string(&path)
                && content.trim() != lang.starter_template().trim()
            {
                return true;
            }
        }
        false
    }

    /// Promotes the active Playground source file into a permanent project directory,
    /// writing both the source file and a starter `codeinpp.json` descriptor.
    pub fn promote_to_project(
        &self,
        destination_dir: &Path,
        project_name: &str,
        current_editor_content: Option<&str>,
    ) -> Result<PathBuf, String> {
        fs::create_dir_all(destination_dir).map_err(|err| {
            format!(
                "Failed to create project directory '{}': {err}",
                destination_dir.display()
            )
        })?;

        let source_filename = self.active_lang.filename();
        let dest_source = destination_dir.join(source_filename);

        let content = match current_editor_content {
            Some(text) => text.to_string(),
            None => fs::read_to_string(self.active_source_path())
                .unwrap_or_else(|_| self.active_lang.starter_template().to_string()),
        };

        fs::write(&dest_source, content)
            .map_err(|err| format!("Failed to write '{}': {err}", dest_source.display()))?;

        let manifest = serde_json::json!({
            "name": project_name,
            "language": self.active_lang.display_name(),
            "entry": source_filename,
            "promoted_from_playground": true
        });
        let manifest_path = destination_dir.join("codeinpp.json");
        let manifest_text = serde_json::to_string_pretty(&manifest)
            .map_err(|err| format!("Failed to serialize codeinpp.json: {err}"))?;
        fs::write(&manifest_path, manifest_text)
            .map_err(|err| format!("Failed to write '{}': {err}", manifest_path.display()))?;

        Ok(dest_source)
    }

    /// Removes all temporary files created in the Playground directory.
    pub fn cleanup(&self) -> Result<(), String> {
        if self.root_dir.exists() {
            fs::remove_dir_all(&self.root_dir).map_err(|err| {
                format!(
                    "Failed to clean up Playground directory '{}': {err}",
                    self.root_dir.display()
                )
            })?;
        }
        Ok(())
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
        std::env::temp_dir().join(format!("codeinpp-pg-test-{tag}-{nanos}"))
    }

    #[test]
    fn starter_templates_use_allman_brace_style() {
        for lang in [PlaygroundLang::C, PlaygroundLang::Cpp] {
            let tpl = lang.starter_template();
            assert!(
                tpl.contains(")\n{"),
                "Expected Allman braces in {:?} template:\n{tpl}",
                lang
            );
            assert!(
                !tpl.contains(") {"),
                "Unexpected K&R brace in {:?} template:\n{tpl}",
                lang
            );
        }
    }

    #[test]
    fn creates_switches_detects_dirty_promotes_and_cleans_up() {
        let pg_dir = unique_dir("lifecycle");
        let proj_dir = unique_dir("promoted");

        let mut session =
            PlaygroundSession::new_in(pg_dir.clone(), PlaygroundLang::Cpp).expect("init session");
        assert!(session.active_source_path().ends_with("main.cpp"));
        assert!(session.active_source_path().exists());
        assert!(!session.has_user_modifications());

        // Switch to C and verify main.c is created cleanly.
        let c_path = session
            .switch_language(PlaygroundLang::C)
            .expect("switch to C");
        assert!(c_path.ends_with("main.c"));
        assert!(c_path.exists());
        assert!(!session.has_user_modifications());

        // Modify C file -> session should report modifications.
        let custom_code = "#include <stdio.h>\nint main(void)\n{\n    puts(\"hi\");\n    return 0;\n}\n";
        fs::write(&c_path, custom_code).expect("write modified main.c");
        assert!(session.has_user_modifications());

        // Promote to a permanent project directory.
        let promoted_src = session
            .promote_to_project(&proj_dir, "demo_project", Some(custom_code))
            .expect("promote should succeed");
        assert_eq!(promoted_src, proj_dir.join("main.c"));
        assert_eq!(
            fs::read_to_string(&promoted_src).expect("read promoted source"),
            custom_code
        );
        assert!(proj_dir.join("codeinpp.json").exists());

        // Cleanup removes the temporary playground directory completely.
        session.cleanup().expect("cleanup should succeed");
        assert!(!pg_dir.exists());

        let _ = fs::remove_dir_all(&proj_dir);
    }
}
