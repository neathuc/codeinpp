use std::io::{BufRead, BufReader};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::thread;
use std::time::Instant;

use crate::build::config::CompileInvocation;
use crate::build::parser::{BuildDiagnostic, parse_compiler_output};

/// Events streamed from the background compiler thread back to the GTK4 main loop.
#[derive(Debug, Clone)]
pub enum BuildEvent {
    OutputLine(String),
    Finished(BuildOutcome),
}

/// Final result of a background compilation run.
#[derive(Debug, Clone)]
pub struct BuildOutcome {
    pub success: bool,
    pub cancelled: bool,
    pub exit_code: Option<i32>,
    pub duration_ms: u128,
    pub output_binary: PathBuf,
    pub diagnostics: Vec<BuildDiagnostic>,
    pub error_message: Option<String>,
}

/// Thread-safe handle allowing the UI's Stop button to terminate an active build process.
#[derive(Clone, Default)]
pub struct BuildCancelHandle {
    cancelled: Arc<AtomicBool>,
    child_pid: Arc<Mutex<Option<u32>>>,
}

impl BuildCancelHandle {
    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::SeqCst);
        if let Ok(guard) = self.child_pid.lock()
            && let Some(pid) = *guard
        {
            // Terminate the active compiler subprocess gracefully without unsafe code.
            let _ = Command::new("kill")
                .args(["-TERM", &pid.to_string()])
                .status();
        }
    }

    pub fn is_cancelled(&self) -> bool {
        self.cancelled.load(Ordering::SeqCst)
    }

    fn set_child(&self, child: &Child) {
        if let Ok(mut guard) = self.child_pid.lock() {
            *guard = Some(child.id());
        }
    }

    fn clear_child(&self) {
        if let Ok(mut guard) = self.child_pid.lock() {
            *guard = None;
        }
    }
}

/// Spawns a compiler invocation on a background `std::thread`, streaming all stdout/stderr
/// lines via an `mpsc::Receiver<BuildEvent>` and returning a `BuildCancelHandle`.
pub fn start_async_build(
    invocation: CompileInvocation,
    working_dir: Option<PathBuf>,
) -> (mpsc::Receiver<BuildEvent>, BuildCancelHandle) {
    let (tx, rx) = mpsc::channel::<BuildEvent>();
    let cancel_handle = BuildCancelHandle::default();
    let cancel_worker = cancel_handle.clone();

    thread::spawn(move || {
        let started = Instant::now();
        let output_binary = PathBuf::from(&invocation.output_binary);

        let cmd_preview = format!(
            "$ {} {}",
            invocation.compiler_binary,
            invocation.args.join(" ")
        );
        let _ = tx.send(BuildEvent::OutputLine(cmd_preview));

        let mut cmd = Command::new(&invocation.compiler_binary);
        cmd.args(&invocation.args)
            .env("LC_MESSAGES", "C")
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        if let Some(dir) = working_dir {
            cmd.current_dir(dir);
        }

        let mut child = match cmd.spawn() {
            Ok(child) => child,
            Err(err) => {
                let msg = format!(
                    "Failed to launch compiler '{}': {err}",
                    invocation.compiler_binary
                );
                let _ = tx.send(BuildEvent::OutputLine(msg.clone()));
                let _ = tx.send(BuildEvent::Finished(BuildOutcome {
                    success: false,
                    cancelled: false,
                    exit_code: None,
                    duration_ms: started.elapsed().as_millis(),
                    output_binary,
                    diagnostics: Vec::new(),
                    error_message: Some(msg),
                }));
                return;
            }
        };

        cancel_worker.set_child(&child);

        let collected = Arc::new(Mutex::new(String::new()));

        // Read stderr and stdout concurrently on lightweight helper threads to avoid pipe deadlock.
        let stderr_handle = child.stderr.take().map(|stderr| {
            let tx_err = tx.clone();
            let collected_err = collected.clone();
            thread::spawn(move || {
                let reader = BufReader::new(stderr);
                for line in reader.lines().map_while(Result::ok) {
                    if let Ok(mut buf) = collected_err.lock() {
                        buf.push_str(&line);
                        buf.push('\n');
                    }
                    let _ = tx_err.send(BuildEvent::OutputLine(line));
                }
            })
        });

        let stdout_handle = child.stdout.take().map(|stdout| {
            let tx_out = tx.clone();
            let collected_out = collected.clone();
            thread::spawn(move || {
                let reader = BufReader::new(stdout);
                for line in reader.lines().map_while(Result::ok) {
                    if let Ok(mut buf) = collected_out.lock() {
                        buf.push_str(&line);
                        buf.push('\n');
                    }
                    let _ = tx_out.send(BuildEvent::OutputLine(line));
                }
            })
        });

        let wait_result = child.wait();
        cancel_worker.clear_child();

        if let Some(handle) = stderr_handle {
            let _ = handle.join();
        }
        if let Some(handle) = stdout_handle {
            let _ = handle.join();
        }

        let full_output = collected
            .lock()
            .map(|guard| guard.clone())
            .unwrap_or_default();
        let diagnostics = parse_compiler_output(&full_output);
        let duration_ms = started.elapsed().as_millis();
        let cancelled = cancel_worker.is_cancelled();

        let (success, exit_code, error_message) = match wait_result {
            Ok(status) => (
                status.success() && !cancelled,
                status.code(),
                if cancelled {
                    Some("Build cancelled by user.".to_string())
                } else {
                    None
                },
            ),
            Err(err) => (
                false,
                None,
                Some(format!("Failed while waiting for compiler process: {err}")),
            ),
        };

        let _ = tx.send(BuildEvent::Finished(BuildOutcome {
            success,
            cancelled,
            exit_code,
            duration_ms,
            output_binary,
            diagnostics,
            error_message,
        }));
    });

    (rx, cancel_handle)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::build::config::BuildConfig;
    use crate::build::toolchain::ToolchainInventory;
    use crate::playground::session::PlaygroundLang;
    use std::fs;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn unique_dir(tag: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        std::env::temp_dir().join(format!("codeinpp-runner-test-{tag}-{nanos}"))
    }

    fn collect_outcome(rx: mpsc::Receiver<BuildEvent>) -> BuildOutcome {
        for event in rx {
            if let BuildEvent::Finished(outcome) = event {
                return outcome;
            }
        }
        panic!("build channel closed without Finished event");
    }

    #[test]
    fn compiles_valid_and_invalid_cpp_with_host_compiler() {
        let inventory = ToolchainInventory::detect();
        if !inventory.has_any_cpp_compiler() {
            return;
        }

        let dir = unique_dir("host-cpp");
        fs::create_dir_all(&dir).expect("create temp test dir");
        let cfg = BuildConfig::default();

        // 1. Valid Allman template compiles cleanly.
        let good_src = dir.join("good.cpp");
        let good_bin = dir.join("good_app");
        fs::write(&good_src, PlaygroundLang::Cpp.starter_template()).expect("write good.cpp");
        let inv_ok = cfg
            .build_invocation(&good_src, &good_bin, &inventory)
            .expect("build invocation");
        let (rx_ok, _cancel_ok) = start_async_build(inv_ok, Some(dir.clone()));
        let outcome_ok = collect_outcome(rx_ok);
        assert!(outcome_ok.success, "expected clean build of starter template");
        assert!(good_bin.exists(), "expected compiled binary to exist");

        // 2. Broken C++ code produces structured diagnostics with line number and hint.
        let bad_src = dir.join("bad.cpp");
        let bad_bin = dir.join("bad_app");
        fs::write(
            &bad_src,
            "#include <iostream>\nint main()\n{\n    int x = 42\n    return x;\n}\n",
        )
        .expect("write bad.cpp");
        let inv_bad = cfg
            .build_invocation(&bad_src, &bad_bin, &inventory)
            .expect("build invocation");
        let (rx_bad, _cancel_bad) = start_async_build(inv_bad, Some(dir.clone()));
        let outcome_bad = collect_outcome(rx_bad);
        assert!(!outcome_bad.success, "expected broken C++ to fail build");
        assert!(
            !outcome_bad.diagnostics.is_empty(),
            "expected parsed diagnostics from host compiler"
        );
        assert!(
            outcome_bad.diagnostics.iter().any(|d| d.hint.is_some()),
            "expected at least one beginner hint for missing semicolon: {:?}",
            outcome_bad.diagnostics
        );

        let _ = fs::remove_dir_all(&dir);
    }
}
