use std::path::PathBuf;

use crate::build::hints::beginner_hint_for_message;

/// Diagnostic severity parsed from GCC, Clang, or linker output.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiagnosticSeverity {
    Error,
    Warning,
    Note,
}

impl DiagnosticSeverity {
    pub fn label(self) -> &'static str {
        match self {
            DiagnosticSeverity::Error => "Error",
            DiagnosticSeverity::Warning => "Warning",
            DiagnosticSeverity::Note => "Note",
        }
    }

    pub fn icon_name(self) -> &'static str {
        match self {
            DiagnosticSeverity::Error => "dialog-error-symbolic",
            DiagnosticSeverity::Warning => "dialog-warning-symbolic",
            DiagnosticSeverity::Note => "dialog-information-symbolic",
        }
    }
}

/// Structured compiler or linker diagnostic ready for the clickable Problems table.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BuildDiagnostic {
    pub file: Option<PathBuf>,
    pub line: Option<u32>,
    pub column: Option<u32>,
    pub severity: DiagnosticSeverity,
    pub message: String,
    pub hint: Option<String>,
}

impl BuildDiagnostic {
    pub fn location_label(&self) -> String {
        let filename = self
            .file
            .as_ref()
            .and_then(|p| p.file_name())
            .and_then(|n| n.to_str())
            .unwrap_or("linker");

        match (self.line, self.column) {
            (Some(line), Some(col)) => format!("{filename}:{line}:{col}"),
            (Some(line), None) => format!("{filename}:{line}"),
            _ => filename.to_string(),
        }
    }
}

/// Parses full stderr/stdout compiler output from GCC, G++, Clang, Clang++, and GNU ld.
pub fn parse_compiler_output(output: &str) -> Vec<BuildDiagnostic> {
    let mut diagnostics = Vec::new();
    for raw_line in output.lines() {
        let line = raw_line.trim_end();
        if line.is_empty() {
            continue;
        }
        if let Some(diag) = parse_diagnostic_line(line) {
            diagnostics.push(diag);
        }
    }
    diagnostics
}

/// Attempts to parse a single line of GCC/Clang/ld output into a `BuildDiagnostic`.
pub fn parse_diagnostic_line(line: &str) -> Option<BuildDiagnostic> {
    // 1. Standard compiler diagnostic: `<file>:<line>[:<col>]: <severity>: <message>`
    let severity_markers = [
        (": fatal error: ", DiagnosticSeverity::Error),
        (": error: ", DiagnosticSeverity::Error),
        (": warning: ", DiagnosticSeverity::Warning),
        (": note: ", DiagnosticSeverity::Note),
    ];

    for (marker, severity) in severity_markers {
        if let Some(idx) = line.find(marker) {
            let prefix = &line[..idx];
            let message = line[idx + marker.len()..].trim();
            if message.is_empty() {
                continue;
            }
            let (file, line_num, col_num) = parse_location_prefix(prefix);
            let hint = beginner_hint_for_message(message).map(str::to_string);
            return Some(BuildDiagnostic {
                file,
                line: line_num,
                column: col_num,
                severity,
                message: message.to_string(),
                hint,
            });
        }
    }

    // 2. GNU ld / lld linker errors (e.g. `main.cpp:10: undefined reference to ...`).
    if let Some(diag) = parse_linker_line(line) {
        return Some(diag);
    }

    None
}

fn parse_location_prefix(prefix: &str) -> (Option<PathBuf>, Option<u32>, Option<u32>) {
    let trimmed = prefix.trim();
    if trimmed.is_empty() {
        return (None, None, None);
    }

    // Strip leading `/usr/bin/ld: ` if present.
    let cleaned = strip_linker_prefix(trimmed);

    // Try `<path>:<line>:<col>` from the right so paths with spaces or colons work cleanly.
    if let Some((before_last, last)) = cleaned.rsplit_once(':')
        && let Ok(last_num) = last.trim().parse::<u32>()
    {
        if let Some((path_part, mid)) = before_last.rsplit_once(':')
            && let Ok(line_num) = mid.trim().parse::<u32>()
            && !path_part.trim().is_empty()
        {
            return (
                Some(PathBuf::from(path_part.trim())),
                Some(line_num),
                Some(last_num),
            );
        }
        if !before_last.trim().is_empty() {
            return (Some(PathBuf::from(before_last.trim())), Some(last_num), None);
        }
    }

    // Ignore plain tool names like `gcc`, `g++`, `clang`, `cc1plus` when no line is present.
    if matches!(
        cleaned,
        "gcc" | "g++" | "clang" | "clang++" | "cc1" | "cc1plus" | "ld"
    ) {
        return (None, None, None);
    }

    (Some(PathBuf::from(cleaned)), None, None)
}

fn strip_linker_prefix(s: &str) -> &str {
    for prefix in ["/usr/bin/ld: ", "ld: ", "ld.lld: ", "collect2: "] {
        if let Some(rest) = s.strip_prefix(prefix) {
            return rest.trim();
        }
    }
    s
}

fn parse_linker_line(line: &str) -> Option<BuildDiagnostic> {
    let lower = line.to_ascii_lowercase();
    let is_linker_error = lower.contains("undefined reference to")
        || lower.contains("multiple definition of")
        || lower.contains("cannot find -l");

    if !is_linker_error {
        return None;
    }

    let cleaned = strip_linker_prefix(line.trim());

    // Pattern like `/tmp/main.cpp:10:(.text+0x15): undefined reference to 'foo'`
    // or `/tmp/main.cpp:10: undefined reference to 'foo'`
    for marker in [": undefined reference to", ": multiple definition of", ": cannot find -l"] {
        if let Some(idx) = cleaned.to_ascii_lowercase().find(marker) {
            let mut prefix = cleaned[..idx].trim();
            // Drop trailing `:(section+offset)` from GNU ld >= 2.38
            if let Some(paren_idx) = prefix.rfind(":(") {
                prefix = &prefix[..paren_idx];
            }
            let message = cleaned[idx + 2..].trim();
            let (file, line_num, col_num) = parse_location_prefix(prefix);
            let hint = beginner_hint_for_message(message).map(str::to_string);
            return Some(BuildDiagnostic {
                file,
                line: line_num,
                column: col_num,
                severity: DiagnosticSeverity::Error,
                message: message.to_string(),
                hint,
            });
        }
    }

    let hint = beginner_hint_for_message(cleaned).map(str::to_string);
    Some(BuildDiagnostic {
        file: None,
        line: None,
        column: None,
        severity: DiagnosticSeverity::Error,
        message: cleaned.to_string(),
        hint,
    })
}

/// Counts `(errors, warnings)` in a list of diagnostics.
pub fn count_errors_and_warnings(diagnostics: &[BuildDiagnostic]) -> (usize, usize) {
    let mut errors = 0;
    let mut warnings = 0;
    for d in diagnostics {
        match d.severity {
            DiagnosticSeverity::Error => errors += 1,
            DiagnosticSeverity::Warning => warnings += 1,
            DiagnosticSeverity::Note => {}
        }
    }
    (errors, warnings)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_gcc_and_clang_errors_warnings_notes_and_spaces_in_path() {
        let sample = r#"
/tmp/codeinpp-playground/main.cpp: In function 'int main()':
/tmp/codeinpp-playground/main.cpp:8:5: error: expected ';' before 'return'
    8 |     return 0;
      |     ^~~~~~
/home/user/My Projects/demo.c:12:9: warning: unused variable 'count' [-Wunused-variable]
/home/user/My Projects/demo.c:1:10: fatal error: my_missing.h: No such file or directory
/tmp/codeinpp-playground/main.cpp:4:6: note: declared here
"#;

        let diags = parse_compiler_output(sample);
        assert_eq!(diags.len(), 4);

        assert_eq!(diags[0].file, Some(PathBuf::from("/tmp/codeinpp-playground/main.cpp")));
        assert_eq!(diags[0].line, Some(8));
        assert_eq!(diags[0].column, Some(5));
        assert_eq!(diags[0].severity, DiagnosticSeverity::Error);
        assert_eq!(diags[0].message, "expected ';' before 'return'");
        assert!(diags[0].hint.is_some());

        assert_eq!(diags[1].file, Some(PathBuf::from("/home/user/My Projects/demo.c")));
        assert_eq!(diags[1].line, Some(12));
        assert_eq!(diags[1].column, Some(9));
        assert_eq!(diags[1].severity, DiagnosticSeverity::Warning);
        assert!(diags[1].hint.is_some());

        assert_eq!(diags[2].severity, DiagnosticSeverity::Error);
        assert_eq!(diags[2].line, Some(1));
        assert!(diags[2].hint.as_deref().unwrap_or("").contains("#include"));

        assert_eq!(diags[3].severity, DiagnosticSeverity::Note);

        let (errors, warnings) = count_errors_and_warnings(&diags);
        assert_eq!((errors, warnings), (2, 1));
    }

    #[test]
    fn parses_modern_gnu_ld_linker_errors() {
        let sample = r#"
/usr/bin/ld: /tmp/cc8a9s.o: in function `main':
/tmp/codeinpp-playground/main.cpp:10:(.text+0x15): undefined reference to `compute_sum(int, int)'
/usr/bin/ld: cannot find -lmissinglib: No such file or directory
collect2: error: ld returned 1 exit status
"#;

        let diags = parse_compiler_output(sample);
        assert!(diags.len() >= 2);
        assert_eq!(diags[0].file, Some(PathBuf::from("/tmp/codeinpp-playground/main.cpp")));
        assert_eq!(diags[0].line, Some(10));
        assert_eq!(diags[0].severity, DiagnosticSeverity::Error);
        assert!(diags[0].message.contains("undefined reference"));
        assert!(diags[0].hint.as_deref().unwrap_or("").contains("Linker error"));

        assert!(diags.iter().any(|d| d.message.contains("cannot find -lmissinglib")));
    }
}
