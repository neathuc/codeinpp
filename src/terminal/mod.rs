use std::cell::RefCell;
use std::fs::{self, File, OpenOptions};
use std::os::fd::AsRawFd;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::rc::Rc;

use gtk4::gdk;
use gtk4::gio;
use gtk4::glib;
use gtk4::pango;
use gtk4::prelude::*;
use vte4::prelude::*;

use crate::app::theme::{ActiveTheme, parse_rgba};
use crate::build::config::split_shell_words;
use crate::build::toolchain::find_in_path;

const KNOWN_EXTERNAL_TERMINALS: &[&str] = &[
    "ptyxis",
    "gnome-terminal",
    "kgx",
    "konsole",
    "xfce4-terminal",
    "alacritty",
    "kitty",
    "wezterm",
    "foot",
    "tilix",
    "mate-terminal",
    "terminator",
    "xterm",
];

/// Detects the preferred external Linux terminal emulator installed on PATH.
pub fn detect_external_terminal() -> Option<&'static str> {
    KNOWN_EXTERNAL_TERMINALS
        .iter()
        .copied()
        .find(|bin| find_in_path(bin).is_some())
}

/// Builds the `(executable, argv)` pair to launch a compiled binary in an external terminal,
/// changing to `working_dir` cleanly and pausing before closing so output stays readable.
pub fn build_external_terminal_invocation(
    custom_cmd: &str,
    detected: Option<&str>,
    binary: &Path,
    args: &[String],
    working_dir: Option<&Path>,
) -> Result<(String, Vec<String>), String> {
    let wd_str = working_dir
        .map(|p| p.to_string_lossy().to_string())
        .or_else(|| binary.parent().map(|p| p.to_string_lossy().to_string()))
        .unwrap_or_else(|| ".".to_string());
    let bin_str = binary.to_string_lossy().to_string();
    let wrapper = r#"cd "$1" 2>/dev/null; shift; "$@"; rc=$?; printf '\n\033[90m[Process exited with code %d]\033[0m\nPress Enter to close...' "$rc"; read -r _"#;

    let mut payload: Vec<String> = Vec::with_capacity(6 + args.len());
    payload.push("/bin/sh".to_string());
    payload.push("-c".to_string());
    payload.push(wrapper.to_string());
    payload.push("_".to_string());
    payload.push(wd_str);
    payload.push(bin_str);
    payload.extend(args.iter().cloned());

    let custom_parts = split_shell_words(custom_cmd);
    if !custom_parts.is_empty() {
        let prog = custom_parts[0].clone();
        let mut argv: Vec<String> = custom_parts[1..].to_vec();
        argv.extend(payload);
        return Ok((prog, argv));
    }

    let term = detected.ok_or_else(|| {
        "No external terminal emulator found (tried ptyxis, gnome-terminal, kgx, konsole, alacritty, kitty, xterm).".to_string()
    })?;

    let mut argv: Vec<String> = match term {
        "ptyxis" => vec!["--new-window".to_string(), "--".to_string()],
        "gnome-terminal" | "kgx" | "tilix" | "mate-terminal" => vec!["--".to_string()],
        "xfce4-terminal" | "terminator" => vec!["-x".to_string()],
        "wezterm" => vec!["start".to_string(), "--".to_string()],
        "kitty" => Vec::new(),
        _ => vec!["-e".to_string()],
    };
    argv.extend(payload);
    Ok((term.to_string(), argv))
}

/// Launches a compiled C/C++ binary inside an external Linux terminal window.
/// Returns the name of the terminal executable that was launched.
pub fn launch_in_external_terminal(
    custom_cmd: &str,
    binary: &Path,
    args: &[String],
    working_dir: Option<&Path>,
) -> Result<String, String> {
    let detected = detect_external_terminal();
    let (prog, argv) =
        build_external_terminal_invocation(custom_cmd, detected, binary, args, working_dir)?;
    let mut cmd = Command::new(&prog);
    cmd.args(&argv);
    if let Some(dir) = working_dir {
        cmd.current_dir(dir);
    }
    cmd.spawn()
        .map_err(|err| format!("Failed to launch external terminal '{prog}': {err}"))?;
    Ok(prog)
}

/// Parses `tty-index:\t<N>` from Linux `/proc/self/fdinfo/<master_fd>` to obtain `/dev/pts/<N>`.
pub fn parse_tty_index_from_fdinfo(fdinfo: &str) -> Option<u32> {
    for line in fdinfo.lines() {
        if let Some(rest) = line.strip_prefix("tty-index:") {
            return rest.trim().parse::<u32>().ok();
        }
    }
    None
}

/// Keeps a fresh VTE4 PTY slave open during GDB debugging so output streams line-by-line
/// immediately without a conflicting shell session leader.
struct DebugTtySession {
    _pty: vte4::Pty,
    _keepalive: File,
}

/// Interactive embedded terminal powered by VTE4 with right-click Copy/Paste context menu,
/// clean binary execution, and live PTY attachment for GDB debugging.
#[derive(Clone)]
pub struct EmbeddedTerminal {
    pub root: gtk4::Box,
    terminal: vte4::Terminal,
    current_dir: Rc<RefCell<Option<PathBuf>>>,
    active_debug_tty: Rc<RefCell<Option<DebugTtySession>>>,
}

impl EmbeddedTerminal {
    pub fn new(initial_theme: &ActiveTheme, working_dir: Option<&Path>) -> Self {
        let root = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
        root.add_css_class("codein-bottom-surface");
        root.add_css_class("codein-terminal-wrap");
        root.set_hexpand(true);
        root.set_vexpand(true);

        let terminal = vte4::Terminal::new();
        terminal.set_scrollback_lines(5000);
        terminal.set_scroll_on_output(true);
        terminal.set_scroll_on_keystroke(true);
        terminal.set_mouse_autohide(true);
        terminal.set_hexpand(true);
        terminal.set_vexpand(true);

        let font = pango::FontDescription::from_string("Cascadia Mono, Source Code Pro, Monospace 11");
        terminal.set_font(Some(&font));

        let scroller = gtk4::ScrolledWindow::builder()
            .hexpand(true)
            .vexpand(true)
            .child(&terminal)
            .build();

        root.append(&scroller);

        let embedded = Self {
            root: root.clone(),
            terminal: terminal.clone(),
            current_dir: Rc::new(RefCell::new(working_dir.map(|p| p.to_path_buf()))),
            active_debug_tty: Rc::new(RefCell::new(None)),
        };

        // --- Right-click context menu (Copy, Paste, Select All, Clear, Restart Shell) ---
        let menu = gio::Menu::new();
        let edit_sec = gio::Menu::new();
        edit_sec.append(Some("Copy  (Ctrl+Shift+C)"), Some("term.copy"));
        edit_sec.append(Some("Paste  (Ctrl+Shift+V)"), Some("term.paste"));
        edit_sec.append(Some("Select All"), Some("term.select-all"));
        menu.append_section(None, &edit_sec);

        let ctrl_sec = gio::Menu::new();
        ctrl_sec.append(Some("Clear Terminal"), Some("term.clear"));
        ctrl_sec.append(Some("Restart Shell"), Some("term.restart"));
        menu.append_section(None, &ctrl_sec);

        let action_group = gio::SimpleActionGroup::new();

        let copy_action = gio::SimpleAction::new("copy", None);
        {
            let t = terminal.clone();
            copy_action.connect_activate(move |_, _| {
                t.copy_clipboard_format(vte4::Format::Text);
            });
        }
        action_group.add_action(&copy_action);

        let paste_action = gio::SimpleAction::new("paste", None);
        {
            let t = terminal.clone();
            paste_action.connect_activate(move |_, _| {
                t.paste_clipboard();
            });
        }
        action_group.add_action(&paste_action);

        let select_all_action = gio::SimpleAction::new("select-all", None);
        {
            let t = terminal.clone();
            select_all_action.connect_activate(move |_, _| {
                t.select_all();
            });
        }
        action_group.add_action(&select_all_action);

        let clear_action = gio::SimpleAction::new("clear", None);
        {
            let emb = embedded.clone();
            clear_action.connect_activate(move |_, _| {
                emb.clear();
            });
        }
        action_group.add_action(&clear_action);

        let restart_action = gio::SimpleAction::new("restart", None);
        {
            let emb = embedded.clone();
            restart_action.connect_activate(move |_, _| {
                emb.restart();
            });
        }
        action_group.add_action(&restart_action);

        root.insert_action_group("term", Some(&action_group));

        let context_popover = gtk4::PopoverMenu::from_model(Some(&menu));
        context_popover.set_parent(&terminal);
        context_popover.set_has_arrow(false);
        context_popover.set_halign(gtk4::Align::Start);

        // Right-click gesture on VTE4 terminal opens the context menu at pointer location.
        {
            let pop = context_popover.clone();
            let t = terminal.clone();
            let copy_act = copy_action.clone();
            let right_click = gtk4::GestureClick::new();
            right_click.set_button(3);
            right_click.set_propagation_phase(gtk4::PropagationPhase::Capture);
            right_click.connect_pressed(move |gesture, _, x, y| {
                gesture.set_state(gtk4::EventSequenceState::Claimed);
                copy_act.set_enabled(t.has_selection());
                pop.set_pointing_to(Some(&gdk::Rectangle::new(x as i32, y as i32, 1, 1)));
                pop.popup();
            });
            terminal.add_controller(right_click);
        }

        // Standard Linux terminal shortcuts: Ctrl+Shift+C (Copy) and Ctrl+Shift+V (Paste).
        {
            let t = terminal.clone();
            let key_ctrl = gtk4::EventControllerKey::new();
            key_ctrl.set_propagation_phase(gtk4::PropagationPhase::Capture);
            key_ctrl.connect_key_pressed(move |_, key, _, state| {
                let ctrl = state.contains(gdk::ModifierType::CONTROL_MASK);
                let shift = state.contains(gdk::ModifierType::SHIFT_MASK);
                if ctrl && shift {
                    match key.to_unicode().map(|c| c.to_ascii_lowercase()) {
                        Some('c') => {
                            if t.has_selection() {
                                t.copy_clipboard_format(vte4::Format::Text);
                            }
                            return glib::Propagation::Stop;
                        }
                        Some('v') => {
                            t.paste_clipboard();
                            return glib::Propagation::Stop;
                        }
                        _ => {}
                    }
                }
                glib::Propagation::Proceed
            });
            terminal.add_controller(key_ctrl);
        }

        embedded.apply_theme(initial_theme);
        embedded.spawn_shell(working_dir);
        embedded
    }

    /// Synchronizes VTE4 foreground, background, cursor and 16-color ANSI palette with the IDE theme.
    pub fn apply_theme(&self, theme: &ActiveTheme) {
        let palette = theme.terminal_palette();
        let fg = parse_rgba(&palette.foreground);
        let bg = parse_rgba(&palette.background);
        let cursor = parse_rgba(&palette.cursor);

        let ansi: Vec<gdk::RGBA> = palette.ansi_16.iter().map(|hex| parse_rgba(hex)).collect();
        let ansi_refs: Vec<&gdk::RGBA> = ansi.iter().collect();

        self.terminal.set_colors(Some(&fg), Some(&bg), &ansi_refs);
        self.terminal.set_color_cursor(Some(&cursor));
    }

    /// Updates the terminal font family and size (synchronized with IDE font & zoom settings).
    pub fn apply_font(&self, font_family: &str, font_size: u32) {
        let term_pt = font_size.saturating_sub(3).clamp(9, 24);
        let desc_str = if font_family.trim().is_empty()
            || font_family.eq_ignore_ascii_case("Cascadia Mono")
        {
            format!("Cascadia Mono, Source Code Pro, Adwaita Mono, Monospace {term_pt}")
        } else {
            format!("{font_family}, Source Code Pro, Monospace {term_pt}")
        };
        let font = pango::FontDescription::from_string(&desc_str);
        self.terminal.set_font(Some(&font));
    }

    fn resolve_dir(&self, working_dir: Option<&Path>) -> Option<String> {
        if let Some(dir) = working_dir {
            *self.current_dir.borrow_mut() = Some(dir.to_path_buf());
        }
        working_dir
            .and_then(|p| p.to_str())
            .map(|s| s.to_string())
            .or_else(|| {
                self.current_dir
                    .borrow()
                    .as_deref()
                    .and_then(|p| p.to_str())
                    .map(|s| s.to_string())
            })
            .or_else(|| {
                std::env::current_dir()
                    .ok()
                    .and_then(|p| p.to_str().map(|s| s.to_string()))
            })
    }

    /// Spawns the user's default interactive shell inside the embedded terminal.
    pub fn spawn_shell(&self, working_dir: Option<&Path>) {
        *self.active_debug_tty.borrow_mut() = None;
        let shell = std::env::var("SHELL").unwrap_or_else(|_| "/bin/bash".to_string());
        let dir_str = self.resolve_dir(working_dir);

        self.terminal.reset(true, true);
        self.terminal.spawn_async(
            vte4::PtyFlags::DEFAULT,
            dir_str.as_deref(),
            &[shell.as_str()],
            &[],
            glib::SpawnFlags::DEFAULT,
            || {},
            -1,
            gio::Cancellable::NONE,
            |_| {},
        );
    }

    /// Allocates a clean Linux PTY attached directly to this VTE4 terminal so GDB's debugged
    /// inferior writes `printf`/`std::cout` line-by-line in real time and accepts live `scanf`/`cin`.
    pub fn prepare_debug_tty(&self) -> Result<PathBuf, String> {
        *self.active_debug_tty.borrow_mut() = None;
        let pty = vte4::Pty::new_sync(vte4::PtyFlags::DEFAULT, gio::Cancellable::NONE)
            .map_err(|err| format!("Failed to allocate debug PTY: {err}"))?;
        let raw_fd = pty.fd().as_raw_fd();
        let fdinfo = fs::read_to_string(format!("/proc/self/fdinfo/{raw_fd}"))
            .map_err(|err| format!("Failed to inspect PTY fdinfo: {err}"))?;
        let idx = parse_tty_index_from_fdinfo(&fdinfo)
            .ok_or_else(|| "Could not determine /dev/pts index for debug PTY".to_string())?;
        let pts_path = PathBuf::from(format!("/dev/pts/{idx}"));

        // Holding one open slave handle prevents POLLHUP on VTE4 before GDB opens the TTY
        // and keeps all program output visible after the inferior exits.
        let keepalive = OpenOptions::new()
            .read(true)
            .write(true)
            .open(&pts_path)
            .map_err(|err| format!("Failed to open debug TTY '{}': {err}", pts_path.display()))?;

        self.terminal.reset(true, true);
        self.terminal.set_pty(Some(&pty));
        *self.active_debug_tty.borrow_mut() = Some(DebugTtySession {
            _pty: pty,
            _keepalive: keepalive,
        });
        Ok(pts_path)
    }

    /// Prints a subtle completion notice below the live debug output without clearing it.
    pub fn finish_debug_tty(&self, notice: &str) {
        if self.active_debug_tty.borrow().is_some() {
            let banner = format!("\r\n\x1b[90m[{notice}]\x1b[0m\r\n");
            self.terminal.feed(banner.as_bytes());
        }
    }

    /// Runs a compiled C/C++ binary directly on the VTE4 PTY without echoing any wrapper
    /// shell command, displaying only the program's output, exit status, and a fresh shell prompt.
    pub fn run_binary(&self, binary: &Path, args: &[String], working_dir: Option<&Path>) {
        *self.active_debug_tty.borrow_mut() = None;
        let dir_str = self.resolve_dir(working_dir);
        let wrapper = r#""$@"; rc=$?; printf '\n\033[90m[Process exited with code %d]\033[0m\n' "$rc"; exec "${SHELL:-/bin/bash}""#;
        let binary_str = binary.to_string_lossy().to_string();

        let mut argv: Vec<&str> = Vec::with_capacity(5 + args.len());
        argv.push("/bin/sh");
        argv.push("-c");
        argv.push(wrapper);
        argv.push("_");
        argv.push(&binary_str);
        for arg in args {
            argv.push(arg.as_str());
        }

        self.terminal.reset(true, true);
        self.terminal.spawn_async(
            vte4::PtyFlags::DEFAULT,
            dir_str.as_deref(),
            &argv,
            &[],
            glib::SpawnFlags::DEFAULT,
            || {},
            -1,
            gio::Cancellable::NONE,
            |_| {},
        );
        self.terminal.grab_focus();
    }

    pub fn restart(&self) {
        self.spawn_shell(None);
    }

    pub fn clear(&self) {
        self.terminal.reset(true, true);
        self.terminal.feed_child(b"\n");
    }

    pub fn focus(&self) {
        self.terminal.grab_focus();
    }

    /// Sends a visible shell command into the interactive VTE4 terminal (used for guided
    /// package installations so the user sees the exact `sudo dnf/apt/pacman` command).
    pub fn run_command(&self, command: &str) {
        let mut payload = command.to_string();
        if !payload.ends_with('\n') {
            payload.push('\n');
        }
        self.terminal.feed_child(payload.as_bytes());
        self.terminal.grab_focus();
    }

    /// Sends Ctrl+C (`SIGINT`) to the embedded terminal to stop a running program.
    pub fn send_interrupt(&self) {
        self.terminal.feed_child(b"\x03");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_ptyxis_and_custom_external_terminal_invocations() {
        let (prog, argv) = build_external_terminal_invocation(
            "",
            Some("ptyxis"),
            Path::new("/tmp/demo/app"),
            &["--fast".to_string()],
            Some(Path::new("/tmp/demo")),
        )
        .expect("ptyxis invocation");
        assert_eq!(prog, "ptyxis");
        assert_eq!(argv[0], "--new-window");
        assert_eq!(argv[1], "--");
        assert_eq!(argv[2], "/bin/sh");
        assert!(argv.contains(&"/tmp/demo/app".to_string()));
        assert!(argv.contains(&"--fast".to_string()));

        let (custom_prog, custom_argv) = build_external_terminal_invocation(
            "alacritty -e",
            None,
            Path::new("/tmp/demo/app"),
            &[],
            Some(Path::new("/tmp/demo")),
        )
        .expect("custom terminal invocation");
        assert_eq!(custom_prog, "alacritty");
        assert_eq!(custom_argv[0], "-e");
        assert_eq!(custom_argv[1], "/bin/sh");
    }

    #[test]
    fn returns_clear_error_when_no_external_terminal_exists() {
        let res = build_external_terminal_invocation("", None, Path::new("/tmp/app"), &[], None);
        assert!(res.is_err());
    }

    #[test]
    fn parses_linux_pty_index_and_allocates_real_vte_debug_tty() {
        let sample = "pos:\t0\nflags:\t02100002\ntty-index:\t7\n";
        assert_eq!(parse_tty_index_from_fdinfo(sample), Some(7));

        let pty = vte4::Pty::new_sync(vte4::PtyFlags::DEFAULT, gio::Cancellable::NONE)
            .expect("allocate vte4 Pty");
        let raw_fd = pty.fd().as_raw_fd();
        let fdinfo = fs::read_to_string(format!("/proc/self/fdinfo/{raw_fd}"))
            .expect("read /proc/self/fdinfo");
        let idx = parse_tty_index_from_fdinfo(&fdinfo).expect("parse tty-index");
        let pts_path = PathBuf::from(format!("/dev/pts/{idx}"));
        assert!(pts_path.exists(), "expected {} to exist", pts_path.display());
        let _keepalive = OpenOptions::new()
            .read(true)
            .write(true)
            .open(&pts_path)
            .expect("open unlocked pts slave");
    }
}
