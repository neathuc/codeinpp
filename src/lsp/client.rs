use std::collections::HashMap;
use std::io::{BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::thread;

use serde_json::{Value, json};

use crate::build::parser::BuildDiagnostic;
use crate::lsp::config::LspConfig;
use crate::lsp::protocol::{
    LspCompletionItem, LspHoverInfo, LspLocation, build_initialize_request, encode_message,
    file_path_to_uri, parse_completion_response, parse_definition_response, parse_hover_response,
    parse_publish_diagnostics, read_message,
};

/// Events sent asynchronously from the background `clangd` reader thread to the GTK4 UI.
#[derive(Debug, Clone)]
pub enum LspEvent {
    Ready {
        server_name: String,
    },
    Diagnostics {
        path: PathBuf,
        diagnostics: Vec<BuildDiagnostic>,
    },
    Completions {
        request_id: u64,
        items: Vec<LspCompletionItem>,
    },
    Hover {
        request_id: u64,
        info: Option<LspHoverInfo>,
    },
    Definition {
        request_id: u64,
        location: Option<LspLocation>,
    },
    Exited,
}

#[derive(Debug, Clone)]
enum PendingRequest {
    Initialize,
    Completion,
    Hover,
    Definition,
}

/// Asynchronous JSON-RPC 2.0 client managing a background `clangd` subprocess.
#[derive(Clone)]
pub struct LspClient {
    stdin: Arc<Mutex<Option<ChildStdin>>>,
    child_pid: Arc<Mutex<Option<u32>>>,
    next_id: Arc<AtomicU64>,
    initialized: Arc<AtomicBool>,
    queued_before_ready: Arc<Mutex<Vec<Value>>>,
    pending: Arc<Mutex<HashMap<u64, PendingRequest>>>,
    open_docs: Arc<Mutex<HashMap<PathBuf, i32>>>,
}

impl LspClient {
    /// Starts `clangd` asynchronously in `root_dir` using `lsp_config` and `fallback_flags`.
    /// Returns a graceful `Err(...)` if `clangd` is not installed or fails to spawn.
    pub fn start(
        root_dir: &Path,
        lsp_config: &LspConfig,
        fallback_flags: &[String],
    ) -> Result<(Self, mpsc::Receiver<LspEvent>), String> {
        let cli_args = lsp_config.build_cli_args();
        Self::start_with_binary_and_args(
            lsp_config.binary_name(),
            &cli_args,
            root_dir,
            fallback_flags,
        )
    }

    /// Internal constructor allowing tests or custom configurations to specify binary and CLI args.
    pub fn start_with_binary_and_args(
        binary: &str,
        cli_args: &[String],
        root_dir: &Path,
        fallback_flags: &[String],
    ) -> Result<(Self, mpsc::Receiver<LspEvent>), String> {
        let mut cmd = Command::new(binary);
        cmd.args(cli_args)
            .current_dir(root_dir)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());

        let mut child = cmd
            .spawn()
            .map_err(|err| format!("Failed to start {binary}: {err}"))?;

        let pid = child.id();
        let stdin = child
            .stdin
            .take()
            .ok_or_else(|| format!("Failed to open stdin pipe to {binary}"))?;
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| format!("Failed to open stdout pipe from {binary}"))?;

        let (tx, rx) = mpsc::channel::<LspEvent>();

        let client = Self {
            stdin: Arc::new(Mutex::new(Some(stdin))),
            child_pid: Arc::new(Mutex::new(Some(pid))),
            next_id: Arc::new(AtomicU64::new(1)),
            initialized: Arc::new(AtomicBool::new(false)),
            queued_before_ready: Arc::new(Mutex::new(Vec::new())),
            pending: Arc::new(Mutex::new(HashMap::new())),
            open_docs: Arc::new(Mutex::new(HashMap::new())),
        };

        // Dedicated reader thread parses Content-Length JSON-RPC frames off the GTK main thread.
        let client_reader = client.clone();
        let tx_reader = tx.clone();
        thread::spawn(move || {
            let mut reader = BufReader::new(stdout);
            while let Ok(Some(msg)) = read_message(&mut reader) {
                handle_incoming_message(&client_reader, &tx_reader, msg);
            }
            let _ = child.wait();
            if let Ok(mut guard) = client_reader.child_pid.lock() {
                *guard = None;
            }
            let _ = tx_reader.send(LspEvent::Exited);
        });

        // Kick off LSP initialize handshake immediately.
        let init_id = client.next_id.fetch_add(1, Ordering::SeqCst);
        if let Ok(mut map) = client.pending.lock() {
            map.insert(init_id, PendingRequest::Initialize);
        }
        let init_req = build_initialize_request(init_id, root_dir, fallback_flags);
        client.write_raw(&init_req)?;

        Ok((client, rx))
    }

    /// Opens the document on the server if it has not been opened yet (no-op if already tracked).
    pub fn ensure_open<F: FnOnce() -> String>(&self, path: &Path, language_id: &str, text_fn: F) {
        let already_open = self
            .open_docs
            .lock()
            .map(|docs| docs.contains_key(path))
            .unwrap_or(true);
        if !already_open {
            let text = text_fn();
            self.sync_document(path, language_id, &text);
        }
    }

    /// Opens the document on the server if new, or sends an updated `didChange` snapshot.
    pub fn sync_document(&self, path: &Path, language_id: &str, text: &str) {
        let uri = file_path_to_uri(path);
        let next_version = {
            let Ok(mut docs) = self.open_docs.lock() else {
                return;
            };
            if let Some(ver) = docs.get_mut(path) {
                *ver += 1;
                Some(*ver)
            } else {
                docs.insert(path.to_path_buf(), 1);
                None
            }
        };

        let msg = match next_version {
            None => json!({
                "jsonrpc": "2.0",
                "method": "textDocument/didOpen",
                "params": {
                    "textDocument": {
                        "uri": uri,
                        "languageId": language_id,
                        "version": 1,
                        "text": text
                    }
                }
            }),
            Some(version) => json!({
                "jsonrpc": "2.0",
                "method": "textDocument/didChange",
                "params": {
                    "textDocument": {
                        "uri": uri,
                        "version": version
                    },
                    "contentChanges": [
                        { "text": text }
                    ]
                }
            }),
        };

        self.send_after_ready(msg);
    }

    pub fn did_save(&self, path: &Path, language_id: &str, text: &str) {
        self.sync_document(path, language_id, text);
        let msg = json!({
            "jsonrpc": "2.0",
            "method": "textDocument/didSave",
            "params": {
                "textDocument": { "uri": file_path_to_uri(path) },
                "text": text
            }
        });
        self.send_after_ready(msg);
    }

    pub fn did_close(&self, path: &Path) {
        let was_open = self
            .open_docs
            .lock()
            .map(|mut docs| docs.remove(path).is_some())
            .unwrap_or(false);
        if !was_open {
            return;
        }
        let msg = json!({
            "jsonrpc": "2.0",
            "method": "textDocument/didClose",
            "params": {
                "textDocument": { "uri": file_path_to_uri(path) }
            }
        });
        self.send_after_ready(msg);
    }

    /// Requests completions at 1-indexed `(line_1, col_1)`. Returns the request ID if sent.
    pub fn request_completion(&self, path: &Path, line_1: u32, col_1: u32) -> Option<u64> {
        self.send_position_request("textDocument/completion", PendingRequest::Completion, path, line_1, col_1)
    }

    /// Requests hover type/doc information at 1-indexed `(line_1, col_1)`.
    pub fn request_hover(&self, path: &Path, line_1: u32, col_1: u32) -> Option<u64> {
        self.send_position_request("textDocument/hover", PendingRequest::Hover, path, line_1, col_1)
    }

    /// Requests Go to Definition target at 1-indexed `(line_1, col_1)`.
    pub fn request_definition(&self, path: &Path, line_1: u32, col_1: u32) -> Option<u64> {
        self.send_position_request(
            "textDocument/definition",
            PendingRequest::Definition,
            path,
            line_1,
            col_1,
        )
    }

    /// Gracefully stops the background `clangd` process.
    pub fn shutdown(&self) {
        let shutdown_id = self.next_id.fetch_add(1, Ordering::SeqCst);
        let _ = self.write_raw(&json!({
            "jsonrpc": "2.0",
            "id": shutdown_id,
            "method": "shutdown",
            "params": null
        }));
        let _ = self.write_raw(&json!({
            "jsonrpc": "2.0",
            "method": "exit"
        }));
        if let Ok(mut guard) = self.stdin.lock() {
            *guard = None;
        }
        let pid_opt = self.child_pid.lock().ok().and_then(|mut g| g.take());
        if let Some(pid) = pid_opt {
            let pid_str = pid.to_string();
            thread::spawn(move || {
                thread::sleep(std::time::Duration::from_millis(200));
                let _ = Command::new("kill")
                    .args(["-TERM", &pid_str])
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .status();
            });
        }
    }

    fn send_position_request(
        &self,
        method: &str,
        kind: PendingRequest,
        path: &Path,
        line_1: u32,
        col_1: u32,
    ) -> Option<u64> {
        if !self.initialized.load(Ordering::SeqCst) {
            return None;
        }
        let id = self.next_id.fetch_add(1, Ordering::SeqCst);
        if let Ok(mut map) = self.pending.lock() {
            map.insert(id, kind);
        }
        let req = json!({
            "jsonrpc": "2.0",
            "id": id,
            "method": method,
            "params": {
                "textDocument": { "uri": file_path_to_uri(path) },
                "position": {
                    "line": line_1.saturating_sub(1),
                    "character": col_1.saturating_sub(1)
                }
            }
        });
        self.write_raw(&req).ok().map(|()| id)
    }

    fn send_after_ready(&self, msg: Value) {
        if self.initialized.load(Ordering::SeqCst) {
            let _ = self.write_raw(&msg);
            return;
        }
        if let Ok(mut queue) = self.queued_before_ready.lock() {
            // Re-check initialized under queue lock to avoid losing a message during handshake.
            if self.initialized.load(Ordering::SeqCst) {
                drop(queue);
                let _ = self.write_raw(&msg);
            } else {
                queue.push(msg);
            }
        }
    }

    fn flush_queued_messages(&self) {
        let queued = {
            let Ok(mut queue) = self.queued_before_ready.lock() else {
                return;
            };
            self.initialized.store(true, Ordering::SeqCst);
            std::mem::take(&mut *queue)
        };
        for msg in queued {
            let _ = self.write_raw(&msg);
        }
    }

    fn write_raw(&self, payload: &Value) -> Result<(), String> {
        let frame = encode_message(payload);
        let mut guard = self
            .stdin
            .lock()
            .map_err(|_| "LSP stdin mutex poisoned".to_string())?;
        let Some(stdin) = guard.as_mut() else {
            return Err("LSP server is not running".to_string());
        };
        stdin
            .write_all(&frame)
            .and_then(|()| stdin.flush())
            .map_err(|err| format!("Failed writing to LSP server: {err}"))
    }
}

fn handle_incoming_message(client: &LspClient, tx: &mpsc::Sender<LspEvent>, msg: Value) {
    let has_method = msg.get("method").and_then(Value::as_str).is_some();
    let has_id = msg.get("id").is_some();

    // Server-to-client request (e.g. `window/workDoneProgress/create`): acknowledge with null result.
    if has_method && has_id {
        if let Some(id_val) = msg.get("id") {
            let _ = client.write_raw(&json!({
                "jsonrpc": "2.0",
                "id": id_val,
                "result": null
            }));
        }
        return;
    }

    // Server notification (e.g. `textDocument/publishDiagnostics`).
    if let Some(method) = msg.get("method").and_then(Value::as_str) {
        if method == "textDocument/publishDiagnostics"
            && let Some(params) = msg.get("params")
            && let Some((path, diagnostics)) = parse_publish_diagnostics(params)
        {
            let _ = tx.send(LspEvent::Diagnostics { path, diagnostics });
        }
        return;
    }

    // Response to one of our pending requests.
    let Some(id) = msg.get("id").and_then(Value::as_u64) else {
        return;
    };
    let pending_kind = client
        .pending
        .lock()
        .ok()
        .and_then(|mut map| map.remove(&id));

    let Some(kind) = pending_kind else {
        return;
    };

    let result = msg.get("result").cloned().unwrap_or(Value::Null);
    match kind {
        PendingRequest::Initialize => {
            let server_name = result
                .get("serverInfo")
                .and_then(|info| info.get("name"))
                .and_then(Value::as_str)
                .unwrap_or("clangd")
                .to_string();

            let _ = client.write_raw(&json!({
                "jsonrpc": "2.0",
                "method": "initialized",
                "params": {}
            }));
            client.flush_queued_messages();
            let _ = tx.send(LspEvent::Ready { server_name });
        }
        PendingRequest::Completion => {
            let items = parse_completion_response(&result);
            let _ = tx.send(LspEvent::Completions {
                request_id: id,
                items,
            });
        }
        PendingRequest::Hover => {
            let info = parse_hover_response(&result);
            let _ = tx.send(LspEvent::Hover {
                request_id: id,
                info,
            });
        }
        PendingRequest::Definition => {
            let location = parse_definition_response(&result);
            let _ = tx.send(LspEvent::Definition {
                request_id: id,
                location,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::env;

    #[test]
    fn missing_lsp_binary_returns_graceful_error_without_panic() {
        let res = LspClient::start_with_binary_and_args(
            "codeinpp-definitely-nonexistent-clangd-binary",
            &[],
            &env::temp_dir(),
            &[],
        );
        assert!(res.is_err());
    }
}
