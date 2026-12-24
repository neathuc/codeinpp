use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::thread;

use crate::debug::mi_parser::{
    MiRecord, StackFrame, StoppedInfo, VariableItem, extract_breakpoint_number, extract_error_msg,
    extract_eval_value, extract_stack_frames, extract_stopped_info, extract_variables,
    parse_mi_line,
};

/// High-level events emitted by the background GDB/MI reader thread for the GTK4 UI.
#[derive(Debug, Clone)]
pub enum DebugEvent {
    Started,
    Running,
    Stopped(StoppedInfo),
    FramesUpdated(Vec<StackFrame>),
    LocalsUpdated(Vec<VariableItem>),
    WatchUpdated {
        expression: String,
        value: Result<String, String>,
    },
    ConsoleOutput(String),
    ProgramOutput(String),
    Exited(String),
    Error(String),
}

#[derive(Debug, Clone)]
enum PendingKind {
    StackFrames,
    LocalVariables,
    WatchEval(String),
    InsertBreakpoint { file: PathBuf, line: u32 },
    Generic,
}

/// Thread-safe asynchronous GDB/MI2 client backed by a dedicated reader thread.
#[derive(Clone)]
pub struct GdbMiClient {
    stdin: Arc<Mutex<Option<ChildStdin>>>,
    child_pid: Arc<Mutex<Option<u32>>>,
    next_token: Arc<AtomicU64>,
    pending: Arc<Mutex<HashMap<u64, PendingKind>>>,
    breakpoints: Arc<Mutex<HashMap<(PathBuf, u32), u32>>>,
    watches: Arc<Mutex<Vec<String>>>,
}

impl GdbMiClient {
    /// Launches `gdb --interpreter=mi2 --quiet <binary>` and begins streaming events.
    /// Pass `inferior_tty = Some("/dev/pts/N")` to stream program I/O live line-by-line on a PTY.
    pub fn start(
        binary: &Path,
        working_dir: Option<&Path>,
        initial_breakpoints: &[(PathBuf, u32)],
        program_args: &[String],
        initial_watches: &[String],
        inferior_tty: Option<&Path>,
    ) -> Result<(Self, mpsc::Receiver<DebugEvent>), String> {
        let mut cmd = Command::new("gdb");
        cmd.args([
            "--interpreter=mi2",
            "--quiet",
            "--nx",
            "-iex",
            "set debuginfod enabled off",
        ])
        .arg(binary)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        if let Some(dir) = working_dir {
            cmd.current_dir(dir);
        }

        let mut child = cmd
            .spawn()
            .map_err(|err| format!("Failed to start GDB ('gdb'): {err}"))?;

        let pid = child.id();
        let child_stdin = child
            .stdin
            .take()
            .ok_or_else(|| "Failed to attach GDB stdin pipe".to_string())?;
        let child_stdout = child
            .stdout
            .take()
            .ok_or_else(|| "Failed to attach GDB stdout pipe".to_string())?;
        let child_stderr = child.stderr.take();

        let (tx, rx) = mpsc::channel::<DebugEvent>();

        let client = Self {
            stdin: Arc::new(Mutex::new(Some(child_stdin))),
            child_pid: Arc::new(Mutex::new(Some(pid))),
            next_token: Arc::new(AtomicU64::new(1)),
            pending: Arc::new(Mutex::new(HashMap::new())),
            breakpoints: Arc::new(Mutex::new(HashMap::new())),
            watches: Arc::new(Mutex::new(initial_watches.to_vec())),
        };

        // Drain GDB stderr so it can never fill the OS pipe buffer.
        if let Some(stderr) = child_stderr {
            let tx_err = tx.clone();
            thread::spawn(move || {
                let reader = BufReader::new(stderr);
                for line in reader.lines().map_while(Result::ok) {
                    if !line.trim().is_empty() {
                        let _ = tx_err.send(DebugEvent::ConsoleOutput(format!("[gdb] {line}\n")));
                    }
                }
            });
        }

        // Dedicated stdout MI reader thread.
        {
            let client_reader = client.clone();
            let tx_reader = tx.clone();
            thread::spawn(move || {
                let _ = tx_reader.send(DebugEvent::Started);
                let reader = BufReader::new(child_stdout);
                for line in reader.lines().map_while(Result::ok) {
                    if let Some(record) = parse_mi_line(&line) {
                        handle_mi_record(&client_reader, &tx_reader, record);
                    }
                }
                let exit_msg = wait_for_gdb_exit(child);
                if let Ok(mut guard) = client_reader.child_pid.lock() {
                    *guard = None;
                }
                if let Ok(mut guard) = client_reader.stdin.lock() {
                    *guard = None;
                }
                let _ = tx_reader.send(DebugEvent::Exited(exit_msg));
            });
        }

        // Configure GDB session cleanly.
        let _ = client.send_raw("-gdb-set pagination off", PendingKind::Generic);
        let _ = client.send_raw("-gdb-set print pretty on", PendingKind::Generic);
        let _ = client.send_raw("-gdb-set mi-async off", PendingKind::Generic);

        if let Some(tty) = inferior_tty {
            let escaped = mi_escape(&tty.to_string_lossy());
            let _ = client.send_raw(
                &format!("-inferior-tty-set \"{escaped}\""),
                PendingKind::Generic,
            );
        }

        if !program_args.is_empty() {
            let escaped_args: Vec<String> = program_args
                .iter()
                .map(|a| format!("\"{}\"", mi_escape(a)))
                .collect();
            let _ = client.send_raw(
                &format!("-exec-arguments {}", escaped_args.join(" ")),
                PendingKind::Generic,
            );
        }

        if initial_breakpoints.is_empty() {
            // Beginner-friendly default: stop once at entry of `main` if no breakpoints were placed.
            let _ = client.send_raw("-break-insert -t main", PendingKind::Generic);
        } else {
            for (file, line) in initial_breakpoints {
                client.insert_breakpoint(file, *line);
            }
        }

        let _ = client.send_raw("-exec-run", PendingKind::Generic);
        Ok((client, rx))
    }

    pub fn continue_exec(&self) {
        let _ = self.send_raw("-exec-continue", PendingKind::Generic);
    }

    pub fn step_over(&self) {
        let _ = self.send_raw("-exec-next", PendingKind::Generic);
    }

    pub fn step_into(&self) {
        let _ = self.send_raw("-exec-step", PendingKind::Generic);
    }

    pub fn step_out(&self) {
        let _ = self.send_raw("-exec-finish", PendingKind::Generic);
    }

    pub fn restart(&self) {
        let _ = self.send_raw("-exec-run", PendingKind::Generic);
    }

    pub fn select_frame(&self, level: u32) {
        let _ = self.send_raw(&format!("-stack-select-frame {level}"), PendingKind::Generic);
        self.refresh_inspection();
    }

    pub fn insert_breakpoint(&self, file: &Path, line: u32) {
        let loc = format!("\"{}:{line}\"", mi_escape(&file.to_string_lossy()));
        let _ = self.send_raw(
            &format!("-break-insert {loc}"),
            PendingKind::InsertBreakpoint {
                file: file.to_path_buf(),
                line,
            },
        );
    }

    pub fn remove_breakpoint(&self, file: &Path, line: u32) {
        let bp_num = self
            .breakpoints
            .lock()
            .ok()
            .and_then(|mut map| map.remove(&(file.to_path_buf(), line)));
        if let Some(num) = bp_num {
            let _ = self.send_raw(&format!("-break-delete {num}"), PendingKind::Generic);
        }
    }

    pub fn set_watches(&self, expressions: Vec<String>) {
        if let Ok(mut guard) = self.watches.lock() {
            *guard = expressions;
        }
        self.evaluate_all_watches();
    }

    pub fn evaluate_watch(&self, expression: &str) {
        let trimmed = expression.trim();
        if trimmed.is_empty() {
            return;
        }
        let cmd = format!("-data-evaluate-expression \"{}\"", mi_escape(trimmed));
        let _ = self.send_raw(&cmd, PendingKind::WatchEval(trimmed.to_string()));
    }

    pub fn evaluate_all_watches(&self) {
        let list = self
            .watches
            .lock()
            .map(|g| g.clone())
            .unwrap_or_default();
        for expr in list {
            self.evaluate_watch(&expr);
        }
    }

    pub fn refresh_inspection(&self) {
        let _ = self.send_raw("-stack-list-frames", PendingKind::StackFrames);
        let _ = self.send_raw(
            "-stack-list-variables --all-values",
            PendingKind::LocalVariables,
        );
        self.evaluate_all_watches();
    }

    pub fn send_console_command(&self, command: &str) {
        let trimmed = command.trim();
        if trimmed.is_empty() {
            return;
        }
        let cmd = format!("-interpreter-exec console \"{}\"", mi_escape(trimmed));
        let _ = self.send_raw(&cmd, PendingKind::Generic);
    }

    pub fn stop(&self) {
        let _ = self.send_raw("-gdb-exit", PendingKind::Generic);
        if let Ok(mut guard) = self.stdin.lock() {
            *guard = None;
        }
        let pid_opt = self.child_pid.lock().ok().and_then(|mut g| g.take());
        if let Some(pid) = pid_opt {
            let pid_str = pid.to_string();
            let _ = Command::new("kill")
                .args(["-TERM", &pid_str])
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();
            // Guarantee GDB terminates even if the inferior is blocked on stdin/syscall.
            thread::spawn(move || {
                thread::sleep(std::time::Duration::from_millis(250));
                let _ = Command::new("kill")
                    .args(["-KILL", &pid_str])
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .status();
            });
        }
    }

    fn send_raw(&self, command: &str, kind: PendingKind) -> Result<(), String> {
        let token = self.next_token.fetch_add(1, Ordering::SeqCst);
        if let Ok(mut map) = self.pending.lock() {
            map.insert(token, kind);
        }

        let mut guard = self
            .stdin
            .lock()
            .map_err(|_| "GDB stdin mutex poisoned".to_string())?;
        let Some(stdin) = guard.as_mut() else {
            return Err("GDB session is no longer running".to_string());
        };
        writeln!(stdin, "{token}{command}")
            .and_then(|()| stdin.flush())
            .map_err(|err| format!("Failed writing to GDB: {err}"))
    }
}

fn handle_mi_record(client: &GdbMiClient, tx: &mpsc::Sender<DebugEvent>, record: MiRecord) {
    match record {
        MiRecord::ExecAsync { class, results, .. } => match class.as_str() {
            "running" => {
                let _ = tx.send(DebugEvent::Running);
            }
            "stopped" => {
                let info = extract_stopped_info(&results);
                let is_exit = info.reason.is_exit();
                let _ = tx.send(DebugEvent::Stopped(info));
                if !is_exit {
                    client.refresh_inspection();
                }
            }
            _ => {}
        },
        MiRecord::Result {
            token,
            class,
            results,
        } => {
            let pending_kind = token.and_then(|t| {
                client
                    .pending
                    .lock()
                    .ok()
                    .and_then(|mut map| map.remove(&t))
            });

            match (class.as_str(), pending_kind) {
                ("done", Some(PendingKind::StackFrames)) => {
                    let frames = extract_stack_frames(&results);
                    let _ = tx.send(DebugEvent::FramesUpdated(frames));
                }
                ("done", Some(PendingKind::LocalVariables)) => {
                    let vars = extract_variables(&results);
                    let _ = tx.send(DebugEvent::LocalsUpdated(vars));
                }
                ("done", Some(PendingKind::WatchEval(expr))) => {
                    let value = extract_eval_value(&results)
                        .unwrap_or_else(|| "<unavailable>".to_string());
                    let _ = tx.send(DebugEvent::WatchUpdated {
                        expression: expr,
                        value: Ok(value),
                    });
                }
                ("error", Some(PendingKind::WatchEval(expr))) => {
                    let err = extract_error_msg(&results);
                    let _ = tx.send(DebugEvent::WatchUpdated {
                        expression: expr,
                        value: Err(err),
                    });
                }
                ("done", Some(PendingKind::InsertBreakpoint { file, line })) => {
                    if let Some(num) = extract_breakpoint_number(&results)
                        && let Ok(mut map) = client.breakpoints.lock()
                    {
                        map.insert((file, line), num);
                    }
                }
                ("error", _) => {
                    let err = extract_error_msg(&results);
                    let _ = tx.send(DebugEvent::Error(err));
                }
                _ => {}
            }
        }
        MiRecord::ConsoleStream(text) => {
            let _ = tx.send(DebugEvent::ConsoleOutput(text));
        }
        MiRecord::TargetStream(text) => {
            let _ = tx.send(DebugEvent::ProgramOutput(text));
        }
        MiRecord::LogStream(_) | MiRecord::NotifyAsync { .. } | MiRecord::StatusAsync { .. } | MiRecord::Prompt => {}
    }
}

fn wait_for_gdb_exit(mut child: Child) -> String {
    match child.wait() {
        Ok(status) => format!("Debug session ended ({status})"),
        Err(err) => format!("Debug session ended ({err})"),
    }
}

fn mi_escape(input: &str) -> String {
    input.replace('\\', "\\\\").replace('"', "\\\"")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::build::toolchain::ToolchainInventory;
    use crate::debug::mi_parser::StopReason;
    use std::fs;
    use std::time::{Duration, SystemTime, UNIX_EPOCH};

    fn unique_dir(tag: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        std::env::temp_dir().join(format!("codeinpp-gdb-test-{tag}-{nanos}"))
    }

    #[test]
    fn debugs_real_cpp_program_with_host_gdb_breakpoint_locals_watch_and_step() {
        let inv = ToolchainInventory::detect();
        if !inv.gxx.is_available() || !inv.gdb.is_available() {
            return;
        }

        let dir = unique_dir("e2e");
        fs::create_dir_all(&dir).expect("create temp dir");
        let src = dir.join("sample.cpp");
        let bin = dir.join("sample_app");
        let code = r#"#include <iostream>

int main()
{
    int a = 10;
    int b = 32;
    int sum = a + b;
    std::cout << sum << std::endl;
    return 0;
}
"#;
        fs::write(&src, code).expect("write sample.cpp");

        let status = Command::new("g++")
            .args(["-std=c++20", "-g", "-O0"])
            .arg(&src)
            .arg("-o")
            .arg(&bin)
            .status()
            .expect("run g++");
        assert!(status.success(), "g++ build failed");

        // Place breakpoint at line 7 (`int sum = a + b;`) and watch `a + b`.
        let (client, rx) = GdbMiClient::start(
            &bin,
            Some(&dir),
            &[(src.clone(), 7)],
            &[],
            &["a + b".to_string()],
            None,
        )
        .expect("start gdb/mi");

        let mut hit_bp = false;
        let mut saw_locals = false;
        let mut saw_watch = false;
        let mut stepped = false;

        let deadline = std::time::Instant::now() + Duration::from_secs(8);
        while std::time::Instant::now() < deadline {
            match rx.recv_timeout(Duration::from_millis(500)) {
                Ok(DebugEvent::Stopped(info)) => {
                    if info.reason == StopReason::BreakpointHit {
                        hit_bp = true;
                        assert_eq!(info.frame.as_ref().and_then(|f| f.line), Some(7));
                    } else if info.reason == StopReason::EndSteppingRange {
                        stepped = true;
                        break;
                    }
                }
                Ok(DebugEvent::LocalsUpdated(vars)) => {
                    if vars.iter().any(|v| v.name == "a" && v.value == "10")
                        && vars.iter().any(|v| v.name == "b" && v.value == "32")
                    {
                        saw_locals = true;
                        if hit_bp && saw_watch && !stepped {
                            client.step_over();
                        }
                    }
                }
                Ok(DebugEvent::WatchUpdated { expression, value }) => {
                    if expression == "a + b" && value.as_deref() == Ok("42") {
                        saw_watch = true;
                        if hit_bp && saw_locals && !stepped {
                            client.step_over();
                        }
                    }
                }
                Ok(DebugEvent::Exited(_)) => break,
                Ok(_) => {}
                Err(_) => break,
            }
        }

        client.stop();
        assert!(hit_bp, "expected GDB to hit breakpoint on line 7");
        assert!(saw_locals, "expected GDB to report local variables a=10, b=32");
        assert!(saw_watch, "expected GDB to evaluate watch expression 'a + b' == 42");
        assert!(stepped, "expected GDB step_over to advance to next line");

        let _ = fs::remove_dir_all(&dir);
    }
}
