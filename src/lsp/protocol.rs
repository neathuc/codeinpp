use std::io::BufRead;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use crate::build::config::{BuildConfig, SourceLanguage, split_shell_words};
use crate::build::hints::beginner_hint_for_message;
use crate::build::parser::{BuildDiagnostic, DiagnosticSeverity};

/// LSP completion item kind mapped to a compact badge and CSS color class.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CompletionKind {
    Function,
    Method,
    Variable,
    Field,
    Type,
    Enum,
    Keyword,
    Macro,
    Module,
    Other,
}

impl CompletionKind {
    pub fn from_lsp_number(n: u64) -> Self {
        match n {
            2 | 4 => CompletionKind::Method,
            3 => CompletionKind::Function,
            5 => CompletionKind::Field,
            6 | 21 => CompletionKind::Variable,
            7 | 8 | 22 | 23 | 25 => CompletionKind::Type,
            9 | 17 | 19 => CompletionKind::Module,
            13 | 20 => CompletionKind::Enum,
            14 | 15 => CompletionKind::Keyword,
            12 | 24 => CompletionKind::Macro,
            _ => CompletionKind::Other,
        }
    }

    pub fn badge(self) -> &'static str {
        match self {
            CompletionKind::Function => "fn",
            CompletionKind::Method => "mth",
            CompletionKind::Variable => "var",
            CompletionKind::Field => "fld",
            CompletionKind::Type => "typ",
            CompletionKind::Enum => "enm",
            CompletionKind::Keyword => "kw",
            CompletionKind::Macro => "mac",
            CompletionKind::Module => "mod",
            CompletionKind::Other => "sym",
        }
    }

    pub fn css_class(self) -> &'static str {
        match self {
            CompletionKind::Function | CompletionKind::Method => "lsp-kind-fn",
            CompletionKind::Variable | CompletionKind::Field => "lsp-kind-var",
            CompletionKind::Type | CompletionKind::Enum => "lsp-kind-type",
            CompletionKind::Keyword => "lsp-kind-kw",
            CompletionKind::Macro | CompletionKind::Module => "lsp-kind-macro",
            CompletionKind::Other => "lsp-kind-other",
        }
    }
}

/// Normalized autocomplete suggestion returned by `clangd`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LspCompletionItem {
    pub label: String,
    pub detail: Option<String>,
    pub insert_text: String,
    pub kind: CompletionKind,
    pub sort_text: String,
}

/// Normalized hover documentation / type signature returned by `clangd`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LspHoverInfo {
    pub contents: String,
}

/// 1-indexed source file target returned by `textDocument/definition`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LspLocation {
    pub path: PathBuf,
    pub line: u32,
    pub column: u32,
}

/// Encodes a JSON-RPC 2.0 message using LSP `Content-Length` framing.
pub fn encode_message(payload: &Value) -> Vec<u8> {
    let body = payload.to_string();
    let header = format!("Content-Length: {}\r\n\r\n", body.len());
    let mut out = Vec::with_capacity(header.len() + body.len());
    out.extend_from_slice(header.as_bytes());
    out.extend_from_slice(body.as_bytes());
    out
}

/// Reads a single `Content-Length`-framed JSON-RPC message from `reader`.
/// Returns `Ok(None)` cleanly on EOF.
pub fn read_message<R: BufRead>(reader: &mut R) -> Result<Option<Value>, String> {
    let mut content_length: Option<usize> = None;
    let mut saw_any_header = false;
    let mut line = String::new();

    loop {
        line.clear();
        let bytes = reader
            .read_line(&mut line)
            .map_err(|err| format!("Failed reading LSP header: {err}"))?;
        if bytes == 0 {
            if !saw_any_header {
                return Ok(None);
            }
            return Err("Unexpected EOF while reading LSP headers".to_string());
        }

        let trimmed = line.trim_end_matches(['\r', '\n']);
        if trimmed.is_empty() {
            if saw_any_header {
                break;
            }
            continue;
        }

        saw_any_header = true;
        if let Some((name, val)) = trimmed.split_once(':')
            && name.trim().eq_ignore_ascii_case("Content-Length")
        {
            content_length = val.trim().parse::<usize>().ok();
        }
    }

    let len = content_length
        .ok_or_else(|| "Missing or invalid Content-Length header in LSP message".to_string())?;

    // Guard against absurd/corrupted frames so memory can never be exhausted.
    if len > 32 * 1024 * 1024 {
        return Err(format!("LSP frame too large ({len} bytes)"));
    }

    let mut body = vec![0u8; len];
    reader
        .read_exact(&mut body)
        .map_err(|err| format!("Failed reading LSP message body: {err}"))?;

    serde_json::from_slice::<Value>(&body)
        .map(Some)
        .map_err(|err| format!("Invalid JSON in LSP message: {err}"))
}

/// Converts a filesystem path to an RFC 8089 `file://` URI with percent-encoding.
pub fn file_path_to_uri(path: &Path) -> String {
    let raw = path.to_string_lossy();
    let mut out = String::with_capacity(raw.len() + 16);
    out.push_str("file://");
    if !raw.starts_with('/') {
        out.push('/');
    }
    for byte in raw.as_bytes() {
        let b = *byte;
        let is_safe = b.is_ascii_alphanumeric()
            || matches!(b, b'/' | b'-' | b'_' | b'.' | b'~' | b':');
        if is_safe {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// Converts a `file://` URI back into a local filesystem `PathBuf`.
pub fn uri_to_file_path(uri: &str) -> Option<PathBuf> {
    let rest = uri
        .strip_prefix("file://localhost")
        .or_else(|| uri.strip_prefix("file://"))?;
    let bytes = rest.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && let (Some(hi), Some(lo)) = (hex_val(bytes[i + 1]), hex_val(bytes[i + 2]))
        {
            decoded.push((hi << 4) | lo);
            i += 3;
            continue;
        }
        decoded.push(bytes[i]);
        i += 1;
    }
    let path_str = String::from_utf8(decoded).ok()?;
    Some(PathBuf::from(path_str))
}

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

/// Maps a source filename to the LSP `languageId` understood by `clangd`.
/// Returns `None` for non-C/C++ files (e.g. JSON, Markdown, CMakeLists.txt).
pub fn language_id_for_path(path: &Path, project_lang: Option<SourceLanguage>) -> Option<&'static str> {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())?;
    match ext.as_str() {
        "c" => Some("c"),
        "cpp" | "cc" | "cxx" | "c++" | "hpp" | "hh" | "hxx" => Some("cpp"),
        "h" => match project_lang {
            Some(SourceLanguage::C) => Some("c"),
            _ => Some("cpp"),
        },
        _ => None,
    }
}

/// Builds `clangd` `initializationOptions.fallbackFlags` directly from the workspace build config
/// so `clangd` immediately knows the selected C/C++ standard, include paths and warnings without
/// polluting the user's project directory with extra config files.
pub fn build_clangd_fallback_flags(
    lang: SourceLanguage,
    build: &BuildConfig,
    include_dirs: &[PathBuf],
) -> Vec<String> {
    let mut flags = Vec::new();
    match lang {
        SourceLanguage::C => {
            flags.push(build.c_standard.flag().to_string());
        }
        SourceLanguage::Cpp => {
            flags.push(build.cpp_standard.flag().to_string());
        }
    }

    for dir in include_dirs {
        flags.push(format!("-I{}", dir.display()));
    }

    for flag in build.preset.flags() {
        if flag.starts_with("-W") {
            flags.push((*flag).to_string());
        }
    }

    for extra in split_shell_words(&build.extra_flags) {
        // Keep preprocessor/warning/dialect flags; skip linker-only flags that clangd ignores/rejects.
        if extra.starts_with("-D")
            || extra.starts_with("-I")
            || extra.starts_with("-W")
            || extra.starts_with("-f")
            || extra.starts_with("-std=")
        {
            flags.push(extra);
        }
    }

    flags
}

/// Builds the LSP `initialize` request payload.
pub fn build_initialize_request(id: u64, root_dir: &Path, fallback_flags: &[String]) -> Value {
    let root_uri = file_path_to_uri(root_dir);
    json!({
        "jsonrpc": "2.0",
        "id": id,
        "method": "initialize",
        "params": {
            "processId": std::process::id(),
            "clientInfo": {
                "name": "Codein++",
                "version": env!("CARGO_PKG_VERSION")
            },
            "rootUri": root_uri,
            "initializationOptions": {
                "fallbackFlags": fallback_flags
            },
            "capabilities": {
                "textDocument": {
                    "synchronization": {
                        "didSave": true,
                        "dynamicRegistration": false
                    },
                    "completion": {
                        "completionItem": {
                            "snippetSupport": false,
                            "documentationFormat": ["plaintext", "markdown"]
                        }
                    },
                    "hover": {
                        "contentFormat": ["plaintext", "markdown"]
                    },
                    "definition": {
                        "linkSupport": true
                    },
                    "publishDiagnostics": {
                        "relatedInformation": false
                    }
                }
            }
        }
    })
}

/// Strips any residual LSP snippet markers like `${1:arg}` or `$0` into clean plain text.
pub fn strip_lsp_snippet(raw: &str) -> String {
    let bytes = raw.as_bytes();
    let mut out = String::with_capacity(raw.len());
    let mut i = 0;

    while i < bytes.len() {
        if bytes[i] == b'$' {
            if i + 1 < bytes.len() && bytes[i + 1] == b'{' {
                // Parse `${N:placeholder}` or `${N}`
                if let Some(close_rel) = raw[i + 2..].find('}') {
                    let inner = &raw[i + 2..i + 2 + close_rel];
                    if let Some((_, placeholder)) = inner.split_once(':') {
                        out.push_str(placeholder);
                    }
                    i += 2 + close_rel + 1;
                    continue;
                }
            } else if i + 1 < bytes.len() && bytes[i + 1].is_ascii_digit() {
                i += 2;
                while i < bytes.len() && bytes[i].is_ascii_digit() {
                    i += 1;
                }
                continue;
            }
        }
        let ch = raw[i..].chars().next().unwrap_or('\0');
        out.push(ch);
        i += ch.len_utf8();
    }

    out
}

/// Parses a `textDocument/publishDiagnostics` notification into Codein++ `BuildDiagnostic`s
/// enriched with beginner hints.
pub fn parse_publish_diagnostics(params: &Value) -> Option<(PathBuf, Vec<BuildDiagnostic>)> {
    let uri = params.get("uri")?.as_str()?;
    let path = uri_to_file_path(uri)?;
    let arr = params.get("diagnostics")?.as_array()?;

    let mut out = Vec::with_capacity(arr.len());
    for item in arr {
        let severity = match item.get("severity").and_then(Value::as_u64) {
            Some(1) => DiagnosticSeverity::Error,
            Some(2) => DiagnosticSeverity::Warning,
            _ => DiagnosticSeverity::Note,
        };
        let message = item
            .get("message")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .to_string();
        if message.is_empty() {
            continue;
        }

        let start = item.get("range").and_then(|r| r.get("start"));
        let line = start
            .and_then(|s| s.get("line"))
            .and_then(Value::as_u64)
            .map(|l| (l + 1) as u32);
        let column = start
            .and_then(|s| s.get("character"))
            .and_then(Value::as_u64)
            .map(|c| (c + 1) as u32);

        let hint = beginner_hint_for_message(&message).map(str::to_string);
        out.push(BuildDiagnostic {
            file: Some(path.clone()),
            line,
            column,
            severity,
            message,
            hint,
        });
    }

    Some((path, out))
}

/// Parses a `textDocument/completion` response (`CompletionList` or `CompletionItem[]`).
pub fn parse_completion_response(result: &Value) -> Vec<LspCompletionItem> {
    let raw_items = if let Some(arr) = result.as_array() {
        arr
    } else if let Some(arr) = result.get("items").and_then(Value::as_array) {
        arr
    } else {
        return Vec::new();
    };

    let mut items = Vec::with_capacity(raw_items.len().min(60));
    for item in raw_items {
        let Some(label) = item.get("label").and_then(Value::as_str) else {
            continue;
        };
        let clean_label = label.trim().to_string();
        if clean_label.is_empty() {
            continue;
        }

        let detail = item
            .get("detail")
            .and_then(Value::as_str)
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());

        let raw_insert = item
            .get("textEdit")
            .and_then(|te| te.get("newText"))
            .and_then(Value::as_str)
            .or_else(|| item.get("insertText").and_then(Value::as_str))
            .unwrap_or(clean_label.as_str());
        let insert_text = strip_lsp_snippet(raw_insert).trim().to_string();
        if insert_text.is_empty() {
            continue;
        }

        let kind = item
            .get("kind")
            .and_then(Value::as_u64)
            .map(CompletionKind::from_lsp_number)
            .unwrap_or(CompletionKind::Other);

        let sort_text = item
            .get("sortText")
            .and_then(Value::as_str)
            .unwrap_or(clean_label.as_str())
            .to_string();

        items.push(LspCompletionItem {
            label: clean_label,
            detail,
            insert_text,
            kind,
            sort_text,
        });
    }

    items.sort_by(|a, b| a.sort_text.cmp(&b.sort_text).then_with(|| a.label.cmp(&b.label)));
    items.truncate(50);
    items
}

/// Parses a `textDocument/hover` response preserving markdown structure for rich Pango highlighting.
pub fn parse_hover_response(result: &Value) -> Option<LspHoverInfo> {
    let contents = result.get("contents")?;
    let raw = extract_hover_text(contents)?;
    let cleaned = raw.trim().to_string();
    if cleaned.is_empty() {
        None
    } else {
        Some(LspHoverInfo { contents: cleaned })
    }
}

fn extract_hover_text(contents: &Value) -> Option<String> {
    if let Some(s) = contents.as_str() {
        return Some(s.to_string());
    }
    if let Some(obj) = contents.as_object()
        && let Some(val) = obj.get("value").and_then(Value::as_str)
    {
        return Some(val.to_string());
    }
    if let Some(arr) = contents.as_array() {
        let parts: Vec<String> = arr.iter().filter_map(extract_hover_text).collect();
        if !parts.is_empty() {
            return Some(parts.join("\n\n"));
        }
    }
    None
}

/// Parses a `textDocument/definition` response (`Location`, `Location[]`, or `LocationLink[]`).
pub fn parse_definition_response(result: &Value) -> Option<LspLocation> {
    if result.is_null() {
        return None;
    }
    if let Some(arr) = result.as_array() {
        for item in arr {
            if let Some(loc) = parse_single_location(item) {
                return Some(loc);
            }
        }
        return None;
    }
    parse_single_location(result)
}

fn parse_single_location(item: &Value) -> Option<LspLocation> {
    // LocationLink format (`targetUri` + `targetSelectionRange` or `targetRange`)
    if let Some(uri) = item.get("targetUri").and_then(Value::as_str) {
        let path = uri_to_file_path(uri)?;
        let range = item
            .get("targetSelectionRange")
            .or_else(|| item.get("targetRange"))?;
        let start = range.get("start")?;
        let line = start.get("line").and_then(Value::as_u64)? as u32 + 1;
        let column = start.get("character").and_then(Value::as_u64).unwrap_or(0) as u32 + 1;
        return Some(LspLocation { path, line, column });
    }

    // Standard Location format (`uri` + `range`)
    let uri = item.get("uri").and_then(Value::as_str)?;
    let path = uri_to_file_path(uri)?;
    let start = item.get("range")?.get("start")?;
    let line = start.get("line").and_then(Value::as_u64)? as u32 + 1;
    let column = start.get("character").and_then(Value::as_u64).unwrap_or(0) as u32 + 1;
    Some(LspLocation { path, line, column })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    #[test]
    fn encodes_and_decodes_content_length_json_rpc_frames() {
        let msg1 = json!({"jsonrpc": "2.0", "id": 1, "method": "initialize"});
        let msg2 = json!({"jsonrpc": "2.0", "method": "initialized", "params": {}});
        let mut wire = encode_message(&msg1);
        wire.extend_from_slice(&encode_message(&msg2));

        let mut cursor = Cursor::new(wire);
        assert_eq!(read_message(&mut cursor).unwrap(), Some(msg1));
        assert_eq!(read_message(&mut cursor).unwrap(), Some(msg2));
        assert_eq!(read_message(&mut cursor).unwrap(), None);
    }

    #[test]
    fn converts_file_paths_and_uris_with_spaces_cleanly() {
        let path = PathBuf::from("/home/dev/my project/main file.cpp");
        let uri = file_path_to_uri(&path);
        assert_eq!(uri, "file:///home/dev/my%20project/main%20file.cpp");
        assert_eq!(uri_to_file_path(&uri), Some(path));
    }

    #[test]
    fn generates_clangd_fallback_flags_from_build_config() {
        let mut cfg = BuildConfig::default();
        cfg.extra_flags = "-DDEBUG=1 -lm -Wextra".to_string();
        let flags = build_clangd_fallback_flags(
            SourceLanguage::Cpp,
            &cfg,
            &[PathBuf::from("/proj/include")],
        );
        assert!(flags.contains(&"-std=c++20".to_string()));
        assert!(flags.contains(&"-I/proj/include".to_string()));
        assert!(flags.contains(&"-DDEBUG=1".to_string()));
        assert!(!flags.contains(&"-lm".to_string()));
    }

    #[test]
    fn parses_publish_diagnostics_with_beginner_hints() {
        let params = json!({
            "uri": "file:///tmp/demo/main.cpp",
            "diagnostics": [
                {
                    "range": { "start": { "line": 4, "character": 12 }, "end": { "line": 4, "character": 13 } },
                    "severity": 1,
                    "message": "expected ';' after expression"
                },
                {
                    "range": { "start": { "line": 2, "character": 8 }, "end": { "line": 2, "character": 9 } },
                    "severity": 2,
                    "message": "unused variable 'x'"
                }
            ]
        });

        let (path, diags) = parse_publish_diagnostics(&params).unwrap();
        assert_eq!(path, PathBuf::from("/tmp/demo/main.cpp"));
        assert_eq!(diags.len(), 2);
        assert_eq!(diags[0].severity, DiagnosticSeverity::Error);
        assert_eq!(diags[0].line, Some(5));
        assert_eq!(diags[0].column, Some(13));
        assert!(diags[0].hint.is_some());
        assert_eq!(diags[1].severity, DiagnosticSeverity::Warning);
        assert_eq!(diags[1].line, Some(3));
    }

    #[test]
    fn parses_completions_hover_and_definition_responses() {
        let comp = json!({
            "isIncomplete": false,
            "items": [
                {
                    "label": "push_back",
                    "kind": 2,
                    "detail": "void (const int &)",
                    "insertText": "push_back(${1:val})$0",
                    "sortText": "1"
                },
                {
                    "label": "size",
                    "kind": 2,
                    "detail": "size_t () const",
                    "sortText": "0"
                }
            ]
        });
        let parsed = parse_completion_response(&comp);
        assert_eq!(parsed.len(), 2);
        assert_eq!(parsed[0].label, "size");
        assert_eq!(parsed[1].insert_text, "push_back(val)");
        assert_eq!(parsed[1].kind, CompletionKind::Method);

        let hover = json!({
            "contents": {
                "kind": "markdown",
                "value": "```cpp\nint printf(const char *fmt, ...)\n```\nPrints formatted output."
            }
        });
        let hover_info = parse_hover_response(&hover).unwrap();
        assert!(hover_info.contents.contains("int printf"));

        let def = json!([{
            "targetUri": "file:///proj/include/math.h",
            "targetSelectionRange": {
                "start": { "line": 14, "character": 4 },
                "end": { "line": 14, "character": 10 }
            }
        }]);
        let loc = parse_definition_response(&def).unwrap();
        assert_eq!(loc.path, PathBuf::from("/proj/include/math.h"));
        assert_eq!(loc.line, 15);
        assert_eq!(loc.column, 5);
    }
}
