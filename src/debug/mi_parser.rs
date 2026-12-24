use std::path::PathBuf;

/// Recursive value node in the GDB/MI output grammar (`const`, `{tuple}`, `[list]`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MiValue {
    Const(String),
    Tuple(Vec<(String, MiValue)>),
    List(Vec<MiValue>),
}

impl MiValue {
    pub fn as_str(&self) -> Option<&str> {
        match self {
            MiValue::Const(s) => Some(s.as_str()),
            _ => None,
        }
    }

    pub fn as_tuple(&self) -> Option<&[(String, MiValue)]> {
        match self {
            MiValue::Tuple(pairs) => Some(pairs.as_slice()),
            _ => None,
        }
    }

    pub fn as_list(&self) -> Option<&[MiValue]> {
        match self {
            MiValue::List(items) => Some(items.as_slice()),
            _ => None,
        }
    }

    pub fn get_field(&self, key: &str) -> Option<&MiValue> {
        self.as_tuple()?
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v)
    }

    pub fn get_str(&self, key: &str) -> Option<&str> {
        self.get_field(key)?.as_str()
    }
}

/// Top-level record emitted by `gdb --interpreter=mi2`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MiRecord {
    Result {
        token: Option<u64>,
        class: String,
        results: Vec<(String, MiValue)>,
    },
    ExecAsync {
        token: Option<u64>,
        class: String,
        results: Vec<(String, MiValue)>,
    },
    NotifyAsync {
        token: Option<u64>,
        class: String,
        results: Vec<(String, MiValue)>,
    },
    StatusAsync {
        token: Option<u64>,
        class: String,
        results: Vec<(String, MiValue)>,
    },
    ConsoleStream(String),
    TargetStream(String),
    LogStream(String),
    Prompt,
}

/// Parsed stack frame from `-stack-list-frames` or `*stopped`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StackFrame {
    pub level: u32,
    pub func: String,
    pub file: Option<String>,
    pub fullname: Option<PathBuf>,
    pub line: Option<u32>,
    pub addr: String,
}

impl StackFrame {
    pub fn display_location(&self) -> String {
        let fname = self
            .file
            .as_deref()
            .or_else(|| {
                self.fullname
                    .as_ref()
                    .and_then(|p| p.file_name())
                    .and_then(|n| n.to_str())
            })
            .unwrap_or("??");
        match self.line {
            Some(line) => format!("{fname}:{line}"),
            None => fname.to_string(),
        }
    }
}

/// Local variable or argument returned by `-stack-list-variables --all-values`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VariableItem {
    pub name: String,
    pub value: String,
    pub is_arg: bool,
}

/// Normalized stop reason extracted from `*stopped,...`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StopReason {
    BreakpointHit,
    EndSteppingRange,
    FunctionFinished,
    SignalReceived(String),
    ExitedNormally,
    Exited(i32),
    Other(String),
}

impl StopReason {
    pub fn display_label(&self) -> String {
        match self {
            StopReason::BreakpointHit => "Breakpoint hit".to_string(),
            StopReason::EndSteppingRange => "Stepped".to_string(),
            StopReason::FunctionFinished => "Function returned".to_string(),
            StopReason::SignalReceived(sig) => format!("Signal {sig}"),
            StopReason::ExitedNormally => "Program exited normally".to_string(),
            StopReason::Exited(code) => format!("Program exited (code {code})"),
            StopReason::Other(s) => s.clone(),
        }
    }

    pub fn is_exit(&self) -> bool {
        matches!(self, StopReason::ExitedNormally | StopReason::Exited(_))
    }
}

/// High-level stop event parsed from `*stopped`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoppedInfo {
    pub reason: StopReason,
    pub frame: Option<StackFrame>,
    pub thread_id: Option<String>,
}

/// Parses a single line of GDB/MI2 output without panicking on malformed input.
pub fn parse_mi_line(raw_line: &str) -> Option<MiRecord> {
    let line = raw_line.trim_end_matches(['\r', '\n']);
    if line.is_empty() {
        return None;
    }
    if line.trim() == "(gdb)" {
        return Some(MiRecord::Prompt);
    }

    let mut parser = Cursor::new(line);

    // Stream records begin with `~`, `@`, or `&` followed by a C-escaped string.
    match parser.peek() {
        Some('~') => {
            parser.advance();
            let text = parser.parse_c_string().unwrap_or_default();
            return Some(MiRecord::ConsoleStream(text));
        }
        Some('@') => {
            parser.advance();
            let text = parser.parse_c_string().unwrap_or_default();
            return Some(MiRecord::TargetStream(text));
        }
        Some('&') => {
            parser.advance();
            let text = parser.parse_c_string().unwrap_or_default();
            return Some(MiRecord::LogStream(text));
        }
        _ => {}
    }

    let token = parser.parse_optional_token();
    let kind = parser.peek()?;
    if !matches!(kind, '^' | '*' | '+' | '=') {
        return None;
    }
    parser.advance();

    let class = parser.parse_identifier();
    if class.is_empty() {
        return None;
    }

    let mut results = Vec::new();
    while parser.peek() == Some(',') {
        parser.advance();
        if let Some(pair) = parser.parse_result_pair() {
            results.push(pair);
        } else {
            break;
        }
    }

    match kind {
        '^' => Some(MiRecord::Result {
            token,
            class,
            results,
        }),
        '*' => Some(MiRecord::ExecAsync {
            token,
            class,
            results,
        }),
        '=' => Some(MiRecord::NotifyAsync {
            token,
            class,
            results,
        }),
        '+' => Some(MiRecord::StatusAsync {
            token,
            class,
            results,
        }),
        _ => None,
    }
}

pub fn find_result<'a>(results: &'a [(String, MiValue)], key: &str) -> Option<&'a MiValue> {
    results.iter().find(|(k, _)| k == key).map(|(_, v)| v)
}

pub fn extract_stopped_info(results: &[(String, MiValue)]) -> StoppedInfo {
    let reason_str = find_result(results, "reason")
        .and_then(MiValue::as_str)
        .unwrap_or("stopped");

    let reason = match reason_str {
        "breakpoint-hit" => StopReason::BreakpointHit,
        "end-stepping-range" => StopReason::EndSteppingRange,
        "function-finished" => StopReason::FunctionFinished,
        "exited-normally" => StopReason::ExitedNormally,
        "exited" => {
            let code = find_result(results, "exit-code")
                .and_then(MiValue::as_str)
                .and_then(|s| i32::from_str_radix(s.trim_start_matches("0"), 8).ok().or_else(|| s.parse().ok()))
                .unwrap_or(1);
            StopReason::Exited(code)
        }
        "signal-received" => {
            let sig = find_result(results, "signal-name")
                .and_then(MiValue::as_str)
                .unwrap_or("SIGNAL")
                .to_string();
            StopReason::SignalReceived(sig)
        }
        other => StopReason::Other(other.to_string()),
    };

    let frame = find_result(results, "frame").and_then(parse_frame_value);
    let thread_id = find_result(results, "thread-id")
        .and_then(MiValue::as_str)
        .map(str::to_string);

    StoppedInfo {
        reason,
        frame,
        thread_id,
    }
}

pub fn extract_stack_frames(results: &[(String, MiValue)]) -> Vec<StackFrame> {
    let Some(stack_val) = find_result(results, "stack") else {
        return Vec::new();
    };
    let Some(items) = stack_val.as_list() else {
        return Vec::new();
    };
    items.iter().filter_map(parse_frame_value).collect()
}

pub fn extract_variables(results: &[(String, MiValue)]) -> Vec<VariableItem> {
    let Some(vars_val) = find_result(results, "variables") else {
        return Vec::new();
    };
    let Some(items) = vars_val.as_list() else {
        return Vec::new();
    };
    items
        .iter()
        .filter_map(|item| {
            let name = item.get_str("name")?.to_string();
            let value = item
                .get_str("value")
                .unwrap_or("<unavailable>")
                .to_string();
            let is_arg = item.get_str("arg").map(|s| s == "1").unwrap_or(false);
            Some(VariableItem {
                name,
                value,
                is_arg,
            })
        })
        .collect()
}

pub fn extract_eval_value(results: &[(String, MiValue)]) -> Option<String> {
    find_result(results, "value")
        .and_then(MiValue::as_str)
        .map(str::to_string)
}

pub fn extract_error_msg(results: &[(String, MiValue)]) -> String {
    find_result(results, "msg")
        .and_then(MiValue::as_str)
        .unwrap_or("Unknown GDB error")
        .to_string()
}

pub fn extract_breakpoint_number(results: &[(String, MiValue)]) -> Option<u32> {
    find_result(results, "bkpt")?
        .get_str("number")?
        .parse::<u32>()
        .ok()
}

fn parse_frame_value(val: &MiValue) -> Option<StackFrame> {
    // GDB encodes stack list items either directly as `{level="0",...}` or wrapped in `frame={...}`.
    let tuple_val = val.get_field("frame").unwrap_or(val);
    let level = tuple_val
        .get_str("level")
        .and_then(|s| s.parse::<u32>().ok())
        .unwrap_or(0);
    let func = tuple_val.get_str("func").unwrap_or("??").to_string();
    let file = tuple_val.get_str("file").map(str::to_string);
    let fullname = tuple_val.get_str("fullname").map(PathBuf::from);
    let line = tuple_val
        .get_str("line")
        .and_then(|s| s.parse::<u32>().ok());
    let addr = tuple_val.get_str("addr").unwrap_or("").to_string();

    Some(StackFrame {
        level,
        func,
        file,
        fullname,
        line,
        addr,
    })
}

/// Lightweight zero-dependency recursive-descent cursor for GDB/MI syntax.
struct Cursor<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> Cursor<'a> {
    fn new(input: &'a str) -> Self {
        Self {
            bytes: input.as_bytes(),
            pos: 0,
        }
    }

    fn peek(&self) -> Option<char> {
        self.bytes.get(self.pos).map(|&b| b as char)
    }

    fn advance(&mut self) -> Option<char> {
        let ch = self.peek()?;
        self.pos += 1;
        Some(ch)
    }

    fn parse_optional_token(&mut self) -> Option<u64> {
        let start = self.pos;
        while let Some(c) = self.peek() {
            if c.is_ascii_digit() {
                self.pos += 1;
            } else {
                break;
            }
        }
        if self.pos > start {
            std::str::from_utf8(&self.bytes[start..self.pos])
                .ok()
                .and_then(|s| s.parse::<u64>().ok())
        } else {
            None
        }
    }

    fn parse_identifier(&mut self) -> String {
        let start = self.pos;
        while let Some(c) = self.peek() {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                self.pos += 1;
            } else {
                break;
            }
        }
        String::from_utf8_lossy(&self.bytes[start..self.pos]).to_string()
    }

    fn parse_result_pair(&mut self) -> Option<(String, MiValue)> {
        let key = self.parse_identifier();
        if key.is_empty() || self.peek() != Some('=') {
            return None;
        }
        self.advance(); // consume '='
        let value = self.parse_value()?;
        Some((key, value))
    }

    fn parse_value(&mut self) -> Option<MiValue> {
        match self.peek()? {
            '"' => self.parse_c_string().map(MiValue::Const),
            '{' => self.parse_tuple(),
            '[' => self.parse_list(),
            _ => None,
        }
    }

    fn parse_c_string(&mut self) -> Option<String> {
        if self.peek() != Some('"') {
            return None;
        }
        self.advance(); // consume opening '"'
        let mut out = String::new();
        while self.pos < self.bytes.len() {
            let b = self.bytes[self.pos];
            self.pos += 1;
            if b == b'"' {
                return Some(out);
            }
            if b == b'\\' && self.pos < self.bytes.len() {
                let esc = self.bytes[self.pos];
                self.pos += 1;
                match esc {
                    b'n' => out.push('\n'),
                    b'r' => out.push('\r'),
                    b't' => out.push('\t'),
                    b'"' => out.push('"'),
                    b'\\' => out.push('\\'),
                    other => out.push(other as char),
                }
            } else if b < 0x80 {
                out.push(b as char);
            } else {
                // Collect multi-byte UTF-8 sequence safely.
                let start = self.pos - 1;
                while self.pos < self.bytes.len() && (self.bytes[self.pos] & 0xC0) == 0x80 {
                    self.pos += 1;
                }
                out.push_str(&String::from_utf8_lossy(&self.bytes[start..self.pos]));
            }
        }
        Some(out)
    }

    fn parse_tuple(&mut self) -> Option<MiValue> {
        if self.peek() != Some('{') {
            return None;
        }
        self.advance();
        let mut pairs = Vec::new();
        if self.peek() == Some('}') {
            self.advance();
            return Some(MiValue::Tuple(pairs));
        }
        while let Some(pair) = self.parse_result_pair() {
            pairs.push(pair);
            if self.peek() == Some(',') {
                self.advance();
            } else {
                break;
            }
        }
        if self.peek() == Some('}') {
            self.advance();
        }
        Some(MiValue::Tuple(pairs))
    }

    fn parse_list(&mut self) -> Option<MiValue> {
        if self.peek() != Some('[') {
            return None;
        }
        self.advance();
        let mut items = Vec::new();
        if self.peek() == Some(']') {
            self.advance();
            return Some(MiValue::List(items));
        }
        loop {
            match self.peek() {
                Some('"' | '{' | '[') => {
                    if let Some(val) = self.parse_value() {
                        items.push(val);
                    } else {
                        break;
                    }
                }
                Some(_) => {
                    // GDB lists can contain `key=value` items like `[frame={...},frame={...}]`.
                    if let Some((k, v)) = self.parse_result_pair() {
                        items.push(MiValue::Tuple(vec![(k, v)]));
                    } else {
                        break;
                    }
                }
                None => break,
            }
            if self.peek() == Some(',') {
                self.advance();
            } else {
                break;
            }
        }
        if self.peek() == Some(']') {
            self.advance();
        }
        Some(MiValue::List(items))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_stopped_breakpoint_hit_with_frame() {
        let line = r#"*stopped,reason="breakpoint-hit",disp="keep",bkptno="1",frame={addr="0x0000000000401136",func="main",args=[],file="main.cpp",fullname="/tmp/codeinpp-playground/main.cpp",line="10",arch="i386:x86-64"},thread-id="1",stopped-threads="all""#;
        let rec = parse_mi_line(line).expect("should parse *stopped");
        let MiRecord::ExecAsync { class, results, .. } = rec else {
            panic!("expected ExecAsync");
        };
        assert_eq!(class, "stopped");
        let info = extract_stopped_info(&results);
        assert_eq!(info.reason, StopReason::BreakpointHit);
        assert_eq!(info.thread_id.as_deref(), Some("1"));
        let frame = info.frame.expect("frame should be present");
        assert_eq!(frame.func, "main");
        assert_eq!(frame.line, Some(10));
        assert_eq!(
            frame.fullname,
            Some(PathBuf::from("/tmp/codeinpp-playground/main.cpp"))
        );
    }

    #[test]
    fn parses_stack_frames_and_local_variables_with_escapes() {
        let stack_line = r#"7^done,stack=[frame={level="0",addr="0x401122",func="compute",file="math.cpp",fullname="/proj/src/math.cpp",line="18"},frame={level="1",addr="0x401190",func="main",file="main.cpp",fullname="/proj/src/main.cpp",line="9"}]"#;
        let MiRecord::Result {
            token,
            class,
            results,
        } = parse_mi_line(stack_line).expect("parse stack")
        else {
            panic!("expected Result");
        };
        assert_eq!(token, Some(7));
        assert_eq!(class, "done");
        let frames = extract_stack_frames(&results);
        assert_eq!(frames.len(), 2);
        assert_eq!(frames[0].func, "compute");
        assert_eq!(frames[0].line, Some(18));
        assert_eq!(frames[1].level, 1);
        assert_eq!(frames[1].func, "main");

        let vars_line = r#"8^done,variables=[{name="count",arg="1",value="42"},{name="label",value="\"hello\\nworld\""}]"#;
        let MiRecord::Result { results, .. } = parse_mi_line(vars_line).expect("parse vars") else {
            panic!("expected Result");
        };
        let vars = extract_variables(&results);
        assert_eq!(vars.len(), 2);
        assert_eq!(vars[0].name, "count");
        assert_eq!(vars[0].value, "42");
        assert!(vars[0].is_arg);
        assert_eq!(vars[1].name, "label");
        assert_eq!(vars[1].value, r#""hello\nworld""#);
    }

    #[test]
    fn handles_console_streams_and_malformed_lines_safely() {
        let console = parse_mi_line(r#"~"Hello from program\n""#).expect("parse console");
        assert_eq!(
            console,
            MiRecord::ConsoleStream("Hello from program\n".to_string())
        );
        assert_eq!(parse_mi_line("(gdb) "), Some(MiRecord::Prompt));
        assert_eq!(parse_mi_line("random garbage without mi prefix"), None);
    }
}
