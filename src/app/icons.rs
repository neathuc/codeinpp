use std::fs;
use std::path::{Path, PathBuf};

use gtk4::gdk;

pub const APP_ICON_NAME: &str = "dev.codeinpp.IDE";
pub const DEBUG_ICON_NAME: &str = "codein-ladybug";
pub const BREAKPOINT_ICON_NAME: &str = "codein-breakpoint";
pub const DEBUG_ARROW_ICON_NAME: &str = "codein-debug-arrow";
pub const STEP_OVER_ICON_NAME: &str = "codein-step-over-symbolic";
pub const STEP_INTO_ICON_NAME: &str = "codein-step-into-symbolic";
pub const STEP_OUT_ICON_NAME: &str = "codein-step-out-symbolic";

pub const FILE_ICON_C: &str = "codein-file-c";
pub const FILE_ICON_CPP: &str = "codein-file-cpp";
pub const FILE_ICON_HEADER: &str = "codein-file-header";
pub const FILE_ICON_JSON: &str = "codein-file-json";
pub const FILE_ICON_CMAKE: &str = "codein-file-cmake";
pub const FILE_ICON_TEXT: &str = "codein-file-text";
pub const FILE_ICON_BINARY: &str = "codein-file-bin";
pub const FILE_ICON_GENERIC: &str = "codein-file-generic";
pub const FILE_ICON_FOLDER: &str = "codein-folder";
pub const FILE_ICON_FOLDER_OPEN: &str = "codein-folder-open";

const APP_ICON_SVG: &str = include_str!("../../assets/dev.codeinpp.IDE.svg");

const HICOLOR_INDEX_THEME: &str = r#"[Icon Theme]
Name=Hicolor
Comment=Codein++ custom icons
Directories=scalable/actions,scalable/apps

[scalable/actions]
Size=16
MinSize=8
MaxSize=64
Type=Scalable
Context=Actions

[scalable/apps]
Size=128
MinSize=16
MaxSize=512
Type=Scalable
Context=Applications
"#;

/// Crisp 16x16 full-color ladybug SVG (no `-symbolic` suffix so GTK4 never overwrites fills).
const DEBUG_LADYBUG_SVG: &str = r##"<?xml version="1.0" encoding="UTF-8"?>
<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16">
  <path d="M6.3 3.4 L4.4 1.3 M9.7 3.4 L11.6 1.3" fill="none" stroke="#DCE0E8" stroke-width="1.25" stroke-linecap="round"/>
  <path d="M3.8 7.0 L1.3 5.8 M3.4 9.7 L1.0 9.7 M4.0 12.4 L1.6 13.8" fill="none" stroke="#DCE0E8" stroke-width="1.25" stroke-linecap="round"/>
  <path d="M12.2 7.0 L14.7 5.8 M12.6 9.7 L15.0 9.7 M12.0 12.4 L14.4 13.8" fill="none" stroke="#DCE0E8" stroke-width="1.25" stroke-linecap="round"/>
  <path d="M5.1 5.6 A2.9 2.9 0 0 1 10.9 5.6 Z" fill="#DCE0E8"/>
  <ellipse cx="8" cy="9.9" rx="4.5" ry="4.7" fill="#E84C53" stroke="#1E1F22" stroke-width="0.6"/>
  <line x1="8" y1="5.4" x2="8" y2="14.5" stroke="#1E1F22" stroke-width="1.15"/>
  <circle cx="5.7" cy="8.4" r="1.1" fill="#1E1F22"/>
  <circle cx="10.3" cy="8.4" r="1.1" fill="#1E1F22"/>
  <circle cx="5.9" cy="11.6" r="1.05" fill="#1E1F22"/>
  <circle cx="10.1" cy="11.6" r="1.05" fill="#1E1F22"/>
</svg>
"##;

/// Red breakpoint dot SVG for the editor gutter.
const BREAKPOINT_SVG: &str = r##"<?xml version="1.0" encoding="UTF-8"?>
<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16">
  <circle cx="8" cy="8" r="5.2" fill="#E5484D" stroke="#FF8A8E" stroke-width="1.2"/>
</svg>
"##;

/// Golden execution pointer arrow SVG for the active debug line in the gutter.
const DEBUG_ARROW_SVG: &str = r##"<?xml version="1.0" encoding="UTF-8"?>
<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16">
  <polygon points="3,3.2 13.4,8 3,12.8 5.2,8" fill="#F2B824" stroke="#FFF2B2" stroke-width="0.8"/>
</svg>
"##;

const STEP_OVER_SVG: &str = r##"<?xml version="1.0" encoding="UTF-8"?>
<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16">
  <path d="M2.5 9.2 A5.5 5.5 0 0 1 13.2 8.2" fill="none" stroke="#bebebe" stroke-width="1.5" stroke-linecap="round"/>
  <polyline points="10.2,8.4 13.4,8.4 13.4,5.2" fill="none" stroke="#bebebe" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"/>
  <circle cx="8" cy="12.2" r="1.6" fill="#bebebe"/>
</svg>
"##;

const STEP_INTO_SVG: &str = r##"<?xml version="1.0" encoding="UTF-8"?>
<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16">
  <line x1="8" y1="2.2" x2="8" y2="9.4" stroke="#bebebe" stroke-width="1.5" stroke-linecap="round"/>
  <polyline points="4.8,6.6 8,9.8 11.2,6.6" fill="none" stroke="#bebebe" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"/>
  <circle cx="8" cy="13.0" r="1.6" fill="#bebebe"/>
</svg>
"##;

const STEP_OUT_SVG: &str = r##"<?xml version="1.0" encoding="UTF-8"?>
<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16">
  <line x1="8" y1="9.8" x2="8" y2="2.6" stroke="#bebebe" stroke-width="1.5" stroke-linecap="round"/>
  <polyline points="4.8,5.6 8,2.4 11.2,5.6" fill="none" stroke="#bebebe" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"/>
  <circle cx="8" cy="13.0" r="1.6" fill="#bebebe"/>
</svg>
"##;

/// C source file icon (`.c`): vibrant VS Code blue `C` arc.
const FILE_ICON_C_SVG: &str = r##"<?xml version="1.0" encoding="UTF-8"?>
<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16">
  <rect x="1.5" y="1.5" width="13" height="13" rx="3" fill="#214266" stroke="#58A6FF" stroke-width="1.1"/>
  <path d="M10.6 5.6 A3.3 3.3 0 1 0 10.6 10.4" fill="none" stroke="#79C0FF" stroke-width="2.0" stroke-linecap="round"/>
</svg>
"##;

/// C++ source file icon (`.cpp`/`.cc`/`.cxx`): crisp blue/cyan `C+` badge.
const FILE_ICON_CPP_SVG: &str = r##"<?xml version="1.0" encoding="UTF-8"?>
<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16">
  <rect x="1.5" y="1.5" width="13" height="13" rx="3" fill="#1C3D52" stroke="#4EC9B0" stroke-width="1.1"/>
  <path d="M7.6 5.6 A2.7 2.7 0 1 0 7.6 10.4" fill="none" stroke="#61AFEF" stroke-width="1.8" stroke-linecap="round"/>
  <path d="M10.4 6.2 V9.8 M8.6 8.0 H12.2" fill="none" stroke="#4EC9B0" stroke-width="1.45" stroke-linecap="round"/>
</svg>
"##;

/// C/C++ header file icon (`.h`/`.hpp`): vivid purple `H` badge.
const FILE_ICON_HEADER_SVG: &str = r##"<?xml version="1.0" encoding="UTF-8"?>
<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16">
  <rect x="1.5" y="1.5" width="13" height="13" rx="3" fill="#3B244B" stroke="#C586C0" stroke-width="1.1"/>
  <path d="M5.2 4.6 V11.4 M10.8 4.6 V11.4 M5.2 8.0 H10.8" fill="none" stroke="#E0A8E0" stroke-width="1.8" stroke-linecap="round"/>
</svg>
"##;

/// JSON config file icon (`.json`): warm gold `{ }` braces.
const FILE_ICON_JSON_SVG: &str = r##"<?xml version="1.0" encoding="UTF-8"?>
<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16">
  <path d="M6.2 3.2 C4.6 3.2 4.6 4.4 4.6 5.6 C4.6 6.8 3.6 8.0 2.8 8.0 C3.6 8.0 4.6 9.2 4.6 10.4 C4.6 11.6 4.6 12.8 6.2 12.8" fill="none" stroke="#F0C674" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"/>
  <path d="M9.8 3.2 C11.4 3.2 11.4 4.4 11.4 5.6 C11.4 6.8 12.4 8.0 13.2 8.0 C12.4 8.0 11.4 9.2 11.4 10.4 C11.4 11.6 11.4 12.8 9.8 12.8" fill="none" stroke="#F0C674" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"/>
</svg>
"##;

/// CMake file icon (`CMakeLists.txt`, `.cmake`): classic 3-color CMake triangle.
const FILE_ICON_CMAKE_SVG: &str = r##"<?xml version="1.0" encoding="UTF-8"?>
<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16">
  <polygon points="8,2.0 2.2,13.4 8.4,8.6" fill="#4DA3F7"/>
  <polygon points="8,2.0 13.8,13.4 9.3,10.2" fill="#E05D5D"/>
  <polygon points="2.2,13.4 13.8,13.4 8.8,10.0" fill="#6CC070"/>
</svg>
"##;

/// Markdown / text / config dotfile icon.
const FILE_ICON_TEXT_SVG: &str = r##"<?xml version="1.0" encoding="UTF-8"?>
<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16">
  <path d="M3.2 2.0 H10.2 L12.8 4.6 V14.0 H3.2 Z" fill="#233247" stroke="#7AA2F7" stroke-width="1.15" stroke-linejoin="round"/>
  <line x1="5.2" y1="7.2" x2="10.8" y2="7.2" stroke="#A9C4FF" stroke-width="1.2" stroke-linecap="round"/>
  <line x1="5.2" y1="9.7" x2="10.8" y2="9.7" stroke="#A9C4FF" stroke-width="1.2" stroke-linecap="round"/>
  <line x1="5.2" y1="12.0" x2="8.6" y2="12.0" stroke="#A9C4FF" stroke-width="1.2" stroke-linecap="round"/>
</svg>
"##;

/// Compiled executable binary icon: crisp emerald `>_` terminal badge.
const FILE_ICON_BINARY_SVG: &str = r##"<?xml version="1.0" encoding="UTF-8"?>
<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16">
  <rect x="1.5" y="2.0" width="13" height="12" rx="2.6" fill="#1C3B2B" stroke="#57C27B" stroke-width="1.15"/>
  <polyline points="4.4,5.7 7.1,8.0 4.4,10.3" fill="none" stroke="#85E89D" stroke-width="1.55" stroke-linecap="round" stroke-linejoin="round"/>
  <line x1="8.3" y1="10.3" x2="11.6" y2="10.3" stroke="#85E89D" stroke-width="1.55" stroke-linecap="round"/>
</svg>
"##;

/// Generic file icon.
const FILE_ICON_GENERIC_SVG: &str = r##"<?xml version="1.0" encoding="UTF-8"?>
<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16">
  <path d="M3.2 2.0 H10.2 L12.8 4.6 V14.0 H3.2 Z" fill="none" stroke="#9DA5B4" stroke-width="1.25" stroke-linejoin="round"/>
  <path d="M10.0 2.0 V4.8 H12.8" fill="none" stroke="#9DA5B4" stroke-width="1.15" stroke-linejoin="round"/>
</svg>
"##;

/// Closed folder icon in warm VS Code amber.
const FILE_ICON_FOLDER_SVG: &str = r##"<?xml version="1.0" encoding="UTF-8"?>
<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16">
  <path d="M1.8 4.0 C1.8 3.2 2.4 2.7 3.2 2.7 H6.4 L7.8 4.2 H12.8 C13.6 4.2 14.2 4.8 14.2 5.6 V12.2 C14.2 13.0 13.6 13.5 12.8 13.5 H3.2 C2.4 13.5 1.8 13.0 1.8 12.2 Z" fill="#DCB67A" stroke="#A6824B" stroke-width="0.8"/>
</svg>
"##;

/// Open folder icon in warm VS Code amber.
const FILE_ICON_FOLDER_OPEN_SVG: &str = r##"<?xml version="1.0" encoding="UTF-8"?>
<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16">
  <path d="M1.8 4.0 C1.8 3.2 2.4 2.7 3.2 2.7 H6.4 L7.8 4.2 H12.4 C13.1 4.2 13.6 4.7 13.6 5.4 V6.6 H3.4 L1.8 12.2 Z" fill="#C49E62"/>
  <path d="M2.9 6.6 H14.5 L13.1 12.6 C12.9 13.2 12.4 13.5 11.8 13.5 H2.8 C2.1 13.5 1.7 13.0 1.9 12.3 Z" fill="#E8C78A" stroke="#A6824B" stroke-width="0.75"/>
</svg>
"##;

/// Returns the best matching Codein++ icon name for a filename (used in Project Explorer & Editor tabs).
pub fn file_icon_name_for_filename(name: &str, is_dir: bool, is_open: bool) -> &'static str {
    if is_dir {
        return if is_open {
            FILE_ICON_FOLDER_OPEN
        } else {
            FILE_ICON_FOLDER
        };
    }

    let lower = name.to_ascii_lowercase();
    if lower == "cmakelists.txt" || lower.ends_with(".cmake") {
        return FILE_ICON_CMAKE;
    }
    if lower == ".clang-format" || lower == ".clangd" || lower == ".gitignore" {
        return FILE_ICON_TEXT;
    }

    let ext = Path::new(&lower)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("");
    match ext {
        "c" => FILE_ICON_C,
        "cpp" | "cc" | "cxx" | "c++" => FILE_ICON_CPP,
        "h" | "hpp" | "hh" | "hxx" => FILE_ICON_HEADER,
        "json" => FILE_ICON_JSON,
        "md" | "txt" | "yml" | "yaml" | "toml" | "ini" => FILE_ICON_TEXT,
        _ => FILE_ICON_GENERIC,
    }
}

/// Returns the best matching Codein++ icon name for a filesystem path.
pub fn file_icon_name_for_path(path: &Path, is_dir: bool, is_open: bool) -> &'static str {
    if is_dir {
        return if is_open {
            FILE_ICON_FOLDER_OPEN
        } else {
            FILE_ICON_FOLDER
        };
    }

    let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
    let by_name = file_icon_name_for_filename(name, false, false);
    if by_name != FILE_ICON_GENERIC {
        return by_name;
    }

    // Highlight compiled binaries inside `bin/` or with Unix executable permission.
    let in_bin_dir = path
        .parent()
        .and_then(|p| p.file_name())
        .and_then(|n| n.to_str())
        == Some("bin");
    if in_bin_dir || is_unix_executable(path) {
        return FILE_ICON_BINARY;
    }

    FILE_ICON_GENERIC
}

#[cfg(unix)]
fn is_unix_executable(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    fs::metadata(path)
        .map(|m| m.is_file() && (m.permissions().mode() & 0o111) != 0)
        .unwrap_or(false)
}

#[cfg(not(unix))]
fn is_unix_executable(_path: &Path) -> bool {
    false
}

fn icons_root_dir() -> PathBuf {
    if let Ok(xdg) = std::env::var("XDG_DATA_HOME")
        && !xdg.trim().is_empty()
    {
        return PathBuf::from(xdg).join("codeinpp").join("icons");
    }
    if let Ok(home) = std::env::var("HOME")
        && !home.trim().is_empty()
    {
        return PathBuf::from(home)
            .join(".local")
            .join("share")
            .join("codeinpp")
            .join("icons");
    }
    std::env::temp_dir().join("codeinpp-icons")
}

pub fn write_icons_to_dir(icons_root: &Path) -> Result<PathBuf, String> {
    let hicolor_dir = icons_root.join("hicolor");
    let actions_dir = hicolor_dir.join("scalable").join("actions");
    let apps_dir = hicolor_dir.join("scalable").join("apps");
    fs::create_dir_all(&actions_dir).map_err(|err| {
        format!(
            "Failed to create icons directory '{}': {err}",
            actions_dir.display()
        )
    })?;
    fs::create_dir_all(&apps_dir).map_err(|err| {
        format!(
            "Failed to create app icons directory '{}': {err}",
            apps_dir.display()
        )
    })?;
    fs::write(hicolor_dir.join("index.theme"), HICOLOR_INDEX_THEME)
        .map_err(|err| format!("Failed to write hicolor index.theme: {err}"))?;

    // Write the official scalable application icon.
    let app_icon_path = apps_dir.join(format!("{APP_ICON_NAME}.svg"));
    fs::write(&app_icon_path, APP_ICON_SVG)
        .map_err(|err| format!("Failed to write '{}': {err}", app_icon_path.display()))?;
    let _ = fs::write(icons_root.join(format!("{APP_ICON_NAME}.svg")), APP_ICON_SVG);

    let icons = [
        (DEBUG_ICON_NAME, DEBUG_LADYBUG_SVG),
        (BREAKPOINT_ICON_NAME, BREAKPOINT_SVG),
        (DEBUG_ARROW_ICON_NAME, DEBUG_ARROW_SVG),
        (STEP_OVER_ICON_NAME, STEP_OVER_SVG),
        (STEP_INTO_ICON_NAME, STEP_INTO_SVG),
        (STEP_OUT_ICON_NAME, STEP_OUT_SVG),
        (FILE_ICON_C, FILE_ICON_C_SVG),
        (FILE_ICON_CPP, FILE_ICON_CPP_SVG),
        (FILE_ICON_HEADER, FILE_ICON_HEADER_SVG),
        (FILE_ICON_JSON, FILE_ICON_JSON_SVG),
        (FILE_ICON_CMAKE, FILE_ICON_CMAKE_SVG),
        (FILE_ICON_TEXT, FILE_ICON_TEXT_SVG),
        (FILE_ICON_BINARY, FILE_ICON_BINARY_SVG),
        (FILE_ICON_GENERIC, FILE_ICON_GENERIC_SVG),
        (FILE_ICON_FOLDER, FILE_ICON_FOLDER_SVG),
        (FILE_ICON_FOLDER_OPEN, FILE_ICON_FOLDER_OPEN_SVG),
    ];

    let mut primary_path = PathBuf::new();
    for (name, svg) in icons {
        let path = actions_dir.join(format!("{name}.svg"));
        fs::write(&path, svg)
            .map_err(|err| format!("Failed to write '{}': {err}", path.display()))?;
        let _ = fs::write(icons_root.join(format!("{name}.svg")), svg);
        if name == DEBUG_ICON_NAME {
            primary_path = path;
        }
    }
    Ok(primary_path)
}

/// Returns the standard Linux user icon directory (`$XDG_DATA_HOME/icons` or `~/.local/share/icons`)
/// so GNOME/Wayland docks and app launchers automatically pick up `dev.codeinpp.IDE`.
fn user_hicolor_apps_dir() -> Option<PathBuf> {
    if let Ok(xdg) = std::env::var("XDG_DATA_HOME")
        && !xdg.trim().is_empty()
    {
        return Some(PathBuf::from(xdg).join("icons/hicolor/scalable/apps"));
    }
    if let Ok(home) = std::env::var("HOME")
        && !home.trim().is_empty()
    {
        return Some(PathBuf::from(home).join(".local/share/icons/hicolor/scalable/apps"));
    }
    None
}

/// Writes Codein++'s bundled icons and registers the directory with GTK4's IconTheme.
pub fn install_and_register_icons() {
    let root = icons_root_dir();
    if write_icons_to_dir(&root).is_ok()
        && let Some(display) = gdk::Display::default()
    {
        let theme = gtk4::IconTheme::for_display(&display);
        theme.add_search_path(&root);
    }

    // Best-effort install into the user's standard hicolor theme for desktop/dock integration.
    if let Some(apps_dir) = user_hicolor_apps_dir()
        && fs::create_dir_all(&apps_dir).is_ok()
    {
        let _ = fs::write(apps_dir.join(format!("{APP_ICON_NAME}.svg")), APP_ICON_SVG);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn writes_valid_symbolic_ladybug_and_gutter_icons() {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let dir = std::env::temp_dir().join(format!("codeinpp-icons-test-{nanos}"));

        let svg_path = write_icons_to_dir(&dir).expect("write icon svgs");
        assert!(svg_path.is_file());
        assert!(dir.join("hicolor/index.theme").is_file());
        assert!(
            dir.join(format!("hicolor/scalable/apps/{APP_ICON_NAME}.svg"))
                .is_file()
        );
        for icon in [
            BREAKPOINT_ICON_NAME,
            DEBUG_ARROW_ICON_NAME,
            FILE_ICON_C,
            FILE_ICON_CPP,
            FILE_ICON_HEADER,
            FILE_ICON_JSON,
            FILE_ICON_CMAKE,
            FILE_ICON_FOLDER,
            FILE_ICON_FOLDER_OPEN,
        ] {
            assert!(
                dir.join(format!("hicolor/scalable/actions/{icon}.svg"))
                    .is_file()
            );
        }

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn maps_file_extensions_and_folders_to_distinct_icons() {
        assert_eq!(file_icon_name_for_filename("main.c", false, false), FILE_ICON_C);
        assert_eq!(file_icon_name_for_filename("app.cpp", false, false), FILE_ICON_CPP);
        assert_eq!(file_icon_name_for_filename("math.h", false, false), FILE_ICON_HEADER);
        assert_eq!(file_icon_name_for_filename("types.hpp", false, false), FILE_ICON_HEADER);
        assert_eq!(file_icon_name_for_filename("codeinpp.json", false, false), FILE_ICON_JSON);
        assert_eq!(file_icon_name_for_filename("CMakeLists.txt", false, false), FILE_ICON_CMAKE);
        assert_eq!(file_icon_name_for_filename("README.md", false, false), FILE_ICON_TEXT);
        assert_eq!(file_icon_name_for_filename("src", true, false), FILE_ICON_FOLDER);
        assert_eq!(file_icon_name_for_filename("src", true, true), FILE_ICON_FOLDER_OPEN);
    }
}
