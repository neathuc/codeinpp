use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::thread;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::build::toolchain::{PackageManager, find_in_path};
use crate::format::config::{FormatConfig, ResolvedFormatStyle};

/// Outcome returned by the background `clang-format` worker thread.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FormatOutcome {
    /// Formatting succeeded with the resulting source text and a human-readable source note.
    Formatted {
        code: String,
        used_local_file: Option<PathBuf>,
    },
    /// `clang-format` binary was not found on the host system.
    ToolMissing { install_command: Option<String> },
    /// `clang-format` failed (e.g. invalid YAML in custom config or I/O error).
    Failed(String),
}

/// Runs `clang-format` asynchronously on a background `std::thread`, returning an `mpsc::Receiver`.
pub fn format_code_async(
    code: String,
    assume_filename: String,
    file_path: Option<PathBuf>,
    project_root: Option<PathBuf>,
    config: FormatConfig,
) -> mpsc::Receiver<FormatOutcome> {
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let outcome = run_clang_format_sync(
            &code,
            &assume_filename,
            file_path.as_deref(),
            project_root.as_deref(),
            &config,
        );
        let _ = tx.send(outcome);
    });
    rx
}

/// Executes `clang-format` synchronously via stdin/stdout (called from a worker thread or test).
pub fn run_clang_format_sync(
    code: &str,
    assume_filename: &str,
    file_path: Option<&Path>,
    project_root: Option<&Path>,
    config: &FormatConfig,
) -> FormatOutcome {
    let Some(binary) = find_in_path("clang-format") else {
        let install_command = PackageManager::detect()
            .and_then(|pm| pm.install_command_for_tools(&["clang-format"]));
        return FormatOutcome::ToolMissing { install_command };
    };

    let resolved = config.resolve_style_for_file(file_path, project_root);
    let mut temp_style_file: Option<PathBuf> = None;

    let (style_arg, used_local_file) = match resolved {
        ResolvedFormatStyle::LocalFile(local_path) => (
            format!("--style=file:{}", local_path.display()),
            Some(local_path),
        ),
        ResolvedFormatStyle::GlobalYaml(yaml) => {
            let temp_dir = std::env::temp_dir().join("codeinpp-format");
            if let Err(err) = fs::create_dir_all(&temp_dir) {
                return FormatOutcome::Failed(format!(
                    "Failed to create temporary formatting directory: {err}"
                ));
            }
            let nanos = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0);
            let cfg_path = temp_dir.join(format!("style-{nanos}.clang-format"));
            if let Err(err) = fs::write(&cfg_path, yaml) {
                return FormatOutcome::Failed(format!(
                    "Failed to write temporary clang-format config: {err}"
                ));
            }
            let arg = format!("--style=file:{}", cfg_path.display());
            temp_style_file = Some(cfg_path);
            (arg, None)
        }
    };

    let mut cmd = Command::new(binary);
    cmd.arg(format!("--assume-filename={assume_filename}"))
        .arg(style_arg)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    let mut child = match cmd.spawn() {
        Ok(child) => child,
        Err(err) => {
            cleanup_temp(temp_style_file.as_deref());
            return FormatOutcome::Failed(format!("Failed to start clang-format: {err}"));
        }
    };

    if let Some(mut stdin) = child.stdin.take()
        && let Err(err) = stdin.write_all(code.as_bytes())
    {
        cleanup_temp(temp_style_file.as_deref());
        return FormatOutcome::Failed(format!("Failed to write source code to clang-format: {err}"));
    }

    let output = match child.wait_with_output() {
        Ok(out) => out,
        Err(err) => {
            cleanup_temp(temp_style_file.as_deref());
            return FormatOutcome::Failed(format!("Failed waiting for clang-format: {err}"));
        }
    };

    cleanup_temp(temp_style_file.as_deref());

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        let msg = if stderr.is_empty() {
            format!("clang-format exited with status {}", output.status)
        } else {
            format!("clang-format error: {stderr}")
        };
        return FormatOutcome::Failed(msg);
    }

    let formatted = String::from_utf8_lossy(&output.stdout).to_string();
    FormatOutcome::Formatted {
        code: formatted,
        used_local_file,
    }
}

fn cleanup_temp(path: Option<&Path>) {
    if let Some(p) = path {
        let _ = fs::remove_file(p);
    }
}
