use std::fs;
use std::path::{Path, PathBuf};

use gtk4::gdk;
use serde::{Deserialize, Serialize};

/// Available built-in Dark Mode themes for Codein++.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum ThemeId {
    #[default]
    CodeinDark,
    VisualStudioDark,
    MidnightSlate,
    HighContrastDark,
    Dracula,
    CatppuccinMocha,
    Nord,
    GruvboxDark,
    TokyoNight,
}

/// Terminal color palette synchronized with the active IDE theme (built-in or custom).
#[derive(Debug, Clone)]
pub struct TerminalPalette {
    pub foreground: String,
    pub background: String,
    pub cursor: String,
    pub ansi_16: [String; 16],
}

/// User-defined custom theme persisted as JSON under `~/.config/codeinpp/themes/`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct CustomTheme {
    pub name: String,
    pub bg_editor: String,
    pub bg_surface: String,
    pub bg_chrome: String,
    pub border: String,
    pub fg_primary: String,
    pub fg_muted: String,
    pub accent: String,
    pub status_bg: String,
    pub syntax_keyword: String,
    pub syntax_type: String,
    pub syntax_string: String,
    pub syntax_number: String,
    pub syntax_comment: String,
    pub syntax_preprocessor: String,
    pub syntax_function: String,
}

impl Default for CustomTheme {
    fn default() -> Self {
        Self::from_builtin(ThemeId::CodeinDark, "My Custom Theme")
    }
}

impl CustomTheme {
    /// Creates a new custom theme initialized from any built-in theme's UI & syntax palette.
    pub fn from_builtin(theme: ThemeId, name: &str) -> Self {
        let ui = theme.colors();
        let syn = theme.scheme_palette();
        Self {
            name: name.to_string(),
            bg_editor: ui.bg_editor,
            bg_surface: ui.bg_surface,
            bg_chrome: ui.bg_chrome,
            border: ui.border,
            fg_primary: ui.fg_primary,
            fg_muted: ui.fg_muted,
            accent: ui.accent,
            status_bg: ui.status_bg,
            syntax_keyword: syn.keyword,
            syntax_type: syn.type_color,
            syntax_string: syn.string,
            syntax_number: syn.number,
            syntax_comment: syn.comment,
            syntax_preprocessor: syn.preprocessor,
            syntax_function: syn.function,
        }
    }

    /// URL/filename-safe slug derived from the theme name.
    pub fn slug(&self) -> String {
        let mut slug = String::new();
        for ch in self.name.chars() {
            if ch.is_ascii_alphanumeric() {
                slug.push(ch.to_ascii_lowercase());
            } else if !slug.ends_with('-') && !slug.is_empty() {
                slug.push('-');
            }
        }
        let trimmed = slug.trim_matches('-');
        if trimmed.is_empty() {
            "custom".to_string()
        } else {
            trimmed.to_string()
        }
    }

    pub fn scheme_id(&self) -> String {
        format!("codein-custom-{}", self.slug())
    }

    fn colors(&self) -> ThemeColors {
        let bg_elevated = blend_hex(&self.bg_surface, &self.fg_primary, 0.08);
        let bg_hover = blend_hex(&self.bg_surface, &self.fg_primary, 0.14);
        let bg_active_pill = blend_hex(&self.bg_surface, &self.accent, 0.32);
        let border_subtle = blend_hex(&self.bg_surface, &self.border, 0.55);
        let accent_fg = contrasting_fg(&self.accent);
        let status_fg = contrasting_fg(&self.status_bg);
        let status_accent_fg = if status_fg == "#FFFFFF" {
            self.accent.clone()
        } else {
            status_fg.clone()
        };

        ThemeColors {
            bg_chrome: normalize_hex(&self.bg_chrome, "#2B2D30"),
            bg_surface: normalize_hex(&self.bg_surface, "#232529"),
            bg_elevated,
            bg_hover,
            bg_active_pill,
            bg_editor: normalize_hex(&self.bg_editor, "#1E1F22"),
            border: normalize_hex(&self.border, "#393B40"),
            border_subtle,
            fg_primary: normalize_hex(&self.fg_primary, "#DFE1E5"),
            fg_muted: normalize_hex(&self.fg_muted, "#8C919B"),
            accent: normalize_hex(&self.accent, "#3574F0"),
            accent_fg,
            success: "#57C27B".to_string(),
            danger: "#F06068".to_string(),
            warning: "#E5B53A".to_string(),
            status_bg: normalize_hex(&self.status_bg, "#2B2D30"),
            status_fg,
            status_accent_fg,
            scrollbar_thumb: "rgba(160, 165, 175, 0.28)".to_string(),
            scrollbar_hover: "rgba(160, 165, 175, 0.52)".to_string(),
            border_px: 1,
        }
    }

    pub fn terminal_palette(&self) -> TerminalPalette {
        let bright_fg = blend_hex(&self.fg_primary, "#FFFFFF", 0.35);
        let muted = normalize_hex(&self.fg_muted, "#8C919B");
        TerminalPalette {
            foreground: normalize_hex(&self.fg_primary, "#DFE1E5"),
            background: normalize_hex(&self.bg_editor, "#1E1F22"),
            cursor: normalize_hex(&self.accent, "#3574F0"),
            ansi_16: [
                normalize_hex(&self.bg_editor, "#1E1F22"),
                "#E05555".to_string(),
                normalize_hex(&self.syntax_string, "#6AAB73"),
                normalize_hex(&self.syntax_preprocessor, "#E5A50A"),
                normalize_hex(&self.syntax_function, "#56A8F5"),
                normalize_hex(&self.syntax_keyword, "#C77DBB"),
                normalize_hex(&self.syntax_type, "#4EC9B0"),
                normalize_hex(&self.fg_primary, "#DFE1E5"),
                muted,
                "#F75464".to_string(),
                blend_hex(&self.syntax_string, "#FFFFFF", 0.2),
                blend_hex(&self.syntax_preprocessor, "#FFFFFF", 0.2),
                blend_hex(&self.syntax_function, "#FFFFFF", 0.2),
                blend_hex(&self.syntax_keyword, "#FFFFFF", 0.2),
                blend_hex(&self.syntax_type, "#FFFFFF", 0.2),
                bright_fg,
            ],
        }
    }
}

/// Active IDE theme: either one of the 8 built-in themes or a user-created CustomTheme.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ActiveTheme {
    Builtin(ThemeId),
    Custom(Box<CustomTheme>),
}

impl ActiveTheme {
    pub fn display_name(&self) -> String {
        match self {
            ActiveTheme::Builtin(id) => id.display_name().to_string(),
            ActiveTheme::Custom(ct) => ct.name.clone(),
        }
    }

    pub fn sourceview_scheme_candidates(&self) -> Vec<String> {
        match self {
            ActiveTheme::Builtin(id) => id
                .sourceview_scheme_candidates()
                .iter()
                .map(|s| (*s).to_string())
                .collect(),
            ActiveTheme::Custom(ct) => vec![
                ct.scheme_id(),
                "codein-dark".to_string(),
                "Adwaita-dark".to_string(),
            ],
        }
    }

    pub fn terminal_palette(&self) -> TerminalPalette {
        match self {
            ActiveTheme::Builtin(id) => id.terminal_palette(),
            ActiveTheme::Custom(ct) => ct.terminal_palette(),
        }
    }

    pub fn css_with_appearance(
        &self,
        font_family: &str,
        font_size: u32,
        enable_ligatures: bool,
    ) -> String {
        let colors = match self {
            ActiveTheme::Builtin(id) => id.colors(),
            ActiveTheme::Custom(ct) => ct.colors(),
        };
        render_theme_css(&colors, font_family, font_size, enable_ligatures)
    }

    pub fn to_editable_custom(&self) -> CustomTheme {
        match self {
            ActiveTheme::Builtin(id) => {
                CustomTheme::from_builtin(*id, &format!("{} Custom", id.display_name()))
            }
            ActiveTheme::Custom(ct) => ct.as_ref().clone(),
        }
    }
}

struct ThemeColors {
    bg_chrome: String,
    bg_surface: String,
    bg_elevated: String,
    bg_hover: String,
    bg_active_pill: String,
    bg_editor: String,
    border: String,
    border_subtle: String,
    fg_primary: String,
    fg_muted: String,
    accent: String,
    accent_fg: String,
    success: String,
    danger: String,
    warning: String,
    status_bg: String,
    status_fg: String,
    status_accent_fg: String,
    scrollbar_thumb: String,
    scrollbar_hover: String,
    border_px: u8,
}

impl ThemeId {
    pub const ALL: [ThemeId; 9] = [
        ThemeId::CodeinDark,
        ThemeId::VisualStudioDark,
        ThemeId::MidnightSlate,
        ThemeId::HighContrastDark,
        ThemeId::Dracula,
        ThemeId::CatppuccinMocha,
        ThemeId::Nord,
        ThemeId::GruvboxDark,
        ThemeId::TokyoNight,
    ];

    pub fn display_name(self) -> &'static str {
        match self {
            ThemeId::CodeinDark => "Codein Dark",
            ThemeId::VisualStudioDark => "Visual Studio Dark",
            ThemeId::MidnightSlate => "Midnight Slate",
            ThemeId::HighContrastDark => "High Contrast Dark",
            ThemeId::Dracula => "Dracula",
            ThemeId::CatppuccinMocha => "Catppuccin Mocha",
            ThemeId::Nord => "Nord",
            ThemeId::GruvboxDark => "Gruvbox Dark",
            ThemeId::TokyoNight => "Tokyo Night",
        }
    }

    pub fn index(self) -> u32 {
        match self {
            ThemeId::CodeinDark => 0,
            ThemeId::VisualStudioDark => 1,
            ThemeId::MidnightSlate => 2,
            ThemeId::HighContrastDark => 3,
            ThemeId::Dracula => 4,
            ThemeId::CatppuccinMocha => 5,
            ThemeId::Nord => 6,
            ThemeId::GruvboxDark => 7,
            ThemeId::TokyoNight => 8,
        }
    }

    pub fn from_index(index: u32) -> Self {
        Self::ALL
            .get(index as usize)
            .copied()
            .unwrap_or(ThemeId::CodeinDark)
    }

    /// Preferred GtkSourceView 5 style scheme IDs in priority order (custom bundled scheme first).
    pub fn sourceview_scheme_candidates(self) -> &'static [&'static str] {
        match self {
            ThemeId::CodeinDark => &["codein-dark", "Adwaita-dark", "oblivion"],
            ThemeId::VisualStudioDark => &["codein-vs-dark", "Adwaita-dark", "oblivion"],
            ThemeId::MidnightSlate => &["codein-midnight", "cobalt", "Adwaita-dark"],
            ThemeId::HighContrastDark => &["codein-high-contrast", "high-contrast-inverse"],
            ThemeId::Dracula => &["codein-dracula", "Adwaita-dark", "oblivion"],
            ThemeId::CatppuccinMocha => &["codein-catppuccin-mocha", "Adwaita-dark", "oblivion"],
            ThemeId::Nord => &["codein-nord", "Adwaita-dark", "oblivion"],
            ThemeId::GruvboxDark => &["codein-gruvbox-dark", "Adwaita-dark", "oblivion"],
            ThemeId::TokyoNight => &["codein-tokyo-night", "Adwaita-dark", "oblivion"],
        }
    }

    fn colors(self) -> ThemeColors {
        match self {
            ThemeId::CodeinDark => mk_colors(
                "#2B2D30", "#232529", "#32353A", "#3B3E45", "#2E436E", "#1E1F22",
                "#393B40", "#2E3035", "#DFE1E5", "#8C919B", "#3574F0", "#FFFFFF",
                "#57965C", "#DB5C5C", "#E5A50A", "#2B2D30", "#9DA0A8", "#6B9BFA",
                "rgba(160, 165, 175, 0.22)", "rgba(160, 165, 175, 0.42)", 1,
            ),
            ThemeId::VisualStudioDark => mk_colors(
                "#323233", "#252526", "#3C3C3C", "#454547", "#094771", "#1E1E1E",
                "#3E3E42", "#2D2D30", "#CCCCCC", "#8F8F8F", "#007ACC", "#FFFFFF",
                "#4EC9B0", "#F44747", "#CCA700", "#007ACC", "#FFFFFF", "#FFFFFF",
                "rgba(121, 121, 121, 0.35)", "rgba(160, 160, 160, 0.55)", 1,
            ),
            ThemeId::MidnightSlate => mk_colors(
                "#131C2E", "#0F172A", "#1E293B", "#273549", "#164E63", "#0B1220",
                "#26354D", "#1A2538", "#E2E8F0", "#8899B0", "#38BDF8", "#0B1220",
                "#34D399", "#F87171", "#FBBF24", "#131C2E", "#94A3B8", "#38BDF8",
                "rgba(148, 163, 184, 0.24)", "rgba(148, 163, 184, 0.45)", 1,
            ),
            ThemeId::HighContrastDark => mk_colors(
                "#080808", "#050505", "#141414", "#242424", "#332B00", "#000000",
                "#D4D4D4", "#666666", "#FFFFFF", "#D8D8D8", "#FFD60A", "#000000",
                "#00FF87", "#FF5252", "#FFD60A", "#000000", "#FFFFFF", "#FFD60A",
                "rgba(255, 255, 255, 0.45)", "rgba(255, 214, 10, 0.85)", 1,
            ),
            ThemeId::Dracula => mk_colors(
                "#191A21", "#21222C", "#343746", "#44475A", "#4D3B73", "#282A36",
                "#44475A", "#323544", "#F8F8F2", "#8C98C5", "#BD93F9", "#191A21",
                "#50FA7B", "#FF5555", "#FFB86C", "#191A21", "#BD93F9", "#FF79C6",
                "rgba(189, 147, 249, 0.25)", "rgba(189, 147, 249, 0.48)", 1,
            ),
            ThemeId::CatppuccinMocha => mk_colors(
                "#11111B", "#181825", "#262639", "#313244", "#453A63", "#1E1E2E",
                "#313244", "#262637", "#CDD6F4", "#9399B2", "#CBA6F7", "#11111B",
                "#A6E3A1", "#F38BA8", "#F9E2AF", "#11111B", "#BAC2DE", "#CBA6F7",
                "rgba(203, 166, 247, 0.24)", "rgba(203, 166, 247, 0.46)", 1,
            ),
            ThemeId::Nord => mk_colors(
                "#222730", "#272C36", "#353C4A", "#3B4252", "#3B5266", "#2E3440",
                "#3B4252", "#323846", "#ECEFF4", "#9AA5B8", "#88C0D0", "#1E222A",
                "#A3BE8C", "#BF616A", "#EBCB8B", "#222730", "#D8DEE9", "#88C0D0",
                "rgba(136, 192, 208, 0.24)", "rgba(136, 192, 208, 0.46)", 1,
            ),
            ThemeId::GruvboxDark => mk_colors(
                "#17191A", "#1D2021", "#32302F", "#3C3836", "#5C4327", "#282828",
                "#3C3836", "#32302F", "#EBDBB2", "#A89984", "#FE8019", "#1D2021",
                "#B8BB26", "#FB4934", "#FABD2F", "#17191A", "#D5C4A1", "#FABD2F",
                "rgba(235, 219, 178, 0.22)", "rgba(254, 128, 25, 0.48)", 1,
            ),
            ThemeId::TokyoNight => mk_colors(
                "#13141C", "#16161E", "#24283B", "#292E42", "#2E3C64", "#1A1B26",
                "#292E42", "#202333", "#C0CAF5", "#787C99", "#7AA2F7", "#15161E",
                "#9ECE6A", "#F7768E", "#E0AF68", "#13141C", "#A9B1D6", "#7AA2F7",
                "rgba(122, 162, 247, 0.24)", "rgba(122, 162, 247, 0.48)", 1,
            ),
        }
    }

    pub fn terminal_palette(self) -> TerminalPalette {
        match self {
            ThemeId::CodeinDark => mk_term(
                "#DFE1E5", "#1E1F22", "#3574F0",
                [
                    "#1E1F22", "#E05555", "#59A869", "#E5A50A", "#3574F0", "#C77DBB", "#2AACB8",
                    "#BCBEC4", "#5F6368", "#F75464", "#6AAB73", "#F2C55C", "#548AF7", "#D68FD6",
                    "#4CC9D6", "#FFFFFF",
                ],
            ),
            ThemeId::VisualStudioDark => mk_term(
                "#D4D4D4", "#1E1E1E", "#007ACC",
                [
                    "#1E1E1E", "#F44747", "#6A9955", "#D7BA7D", "#569CD6", "#C586C0", "#4EC9B0",
                    "#D4D4D4", "#808080", "#F14C4C", "#23D18B", "#F5F543", "#3B8EEA", "#D670D6",
                    "#29B8DB", "#FFFFFF",
                ],
            ),
            ThemeId::MidnightSlate => mk_term(
                "#E2E8F0", "#0B1220", "#38BDF8",
                [
                    "#0F172A", "#F87171", "#34D399", "#FBBF24", "#38BDF8", "#C084FC", "#22D3EE",
                    "#CBD5E1", "#475569", "#FCA5A5", "#6EE7B7", "#FDE68A", "#7DD3FC", "#D8B4FE",
                    "#67E8F9", "#F8FAFC",
                ],
            ),
            ThemeId::HighContrastDark => mk_term(
                "#FFFFFF", "#000000", "#FFD60A",
                [
                    "#000000", "#FF4D4D", "#00FF87", "#FFD60A", "#4DA6FF", "#FF66FF", "#00FFFF",
                    "#FFFFFF", "#7F7F7F", "#FF8080", "#66FFB2", "#FFEE66", "#80C1FF", "#FF99FF",
                    "#80FFFF", "#FFFFFF",
                ],
            ),
            ThemeId::Dracula => mk_term(
                "#F8F8F2", "#282A36", "#BD93F9",
                [
                    "#21222C", "#FF5555", "#50FA7B", "#F1FA8C", "#BD93F9", "#FF79C6", "#8BE9FD",
                    "#F8F8F2", "#6272A4", "#FF6E6E", "#69FF94", "#FFFFA5", "#D6ACFF", "#FF92DF",
                    "#A4FFFF", "#FFFFFF",
                ],
            ),
            ThemeId::CatppuccinMocha => mk_term(
                "#CDD6F4", "#1E1E2E", "#CBA6F7",
                [
                    "#45475A", "#F38BA8", "#A6E3A1", "#F9E2AF", "#89B4FA", "#F5C2E7", "#94E2D5",
                    "#BAC2DE", "#585B70", "#F38BA8", "#A6E3A1", "#F9E2AF", "#89B4FA", "#F5C2E7",
                    "#94E2D5", "#A6ADC8",
                ],
            ),
            ThemeId::Nord => mk_term(
                "#ECEFF4", "#2E3440", "#88C0D0",
                [
                    "#3B4252", "#BF616A", "#A3BE8C", "#EBCB8B", "#81A1C1", "#B48EAD", "#88C0D0",
                    "#E5E9F0", "#4C566A", "#BF616A", "#A3BE8C", "#EBCB8B", "#81A1C1", "#B48EAD",
                    "#8FBCBB", "#ECEFF4",
                ],
            ),
            ThemeId::GruvboxDark => mk_term(
                "#EBDBB2", "#282828", "#FE8019",
                [
                    "#282828", "#CC241D", "#98971A", "#D79921", "#458588", "#B16286", "#689D6A",
                    "#A89984", "#928374", "#FB4934", "#B8BB26", "#FABD2F", "#83A598", "#D3869B",
                    "#8EC07C", "#EBDBB2",
                ],
            ),
            ThemeId::TokyoNight => mk_term(
                "#C0CAF5", "#1A1B26", "#7AA2F7",
                [
                    "#15161E", "#F7768E", "#9ECE6A", "#E0AF68", "#7AA2F7", "#BB9AF7", "#7DCFFF",
                    "#A9B1D6", "#414868", "#F7768E", "#9ECE6A", "#E0AF68", "#7AA2F7", "#BB9AF7",
                    "#7DCFFF", "#C0CAF5",
                ],
            ),
        }
    }

    pub fn css(self) -> String {
        self.css_with_appearance("Cascadia Mono", 16, false)
    }

    pub fn css_with_appearance(
        self,
        font_family: &str,
        font_size: u32,
        enable_ligatures: bool,
    ) -> String {
        let c = self.colors();
        render_theme_css(&c, font_family, font_size, enable_ligatures)
    }
}

#[allow(clippy::too_many_arguments)]
fn mk_colors(
    bg_chrome: &str,
    bg_surface: &str,
    bg_elevated: &str,
    bg_hover: &str,
    bg_active_pill: &str,
    bg_editor: &str,
    border: &str,
    border_subtle: &str,
    fg_primary: &str,
    fg_muted: &str,
    accent: &str,
    accent_fg: &str,
    success: &str,
    danger: &str,
    warning: &str,
    status_bg: &str,
    status_fg: &str,
    status_accent_fg: &str,
    scrollbar_thumb: &str,
    scrollbar_hover: &str,
    border_px: u8,
) -> ThemeColors {
    ThemeColors {
        bg_chrome: bg_chrome.to_string(),
        bg_surface: bg_surface.to_string(),
        bg_elevated: bg_elevated.to_string(),
        bg_hover: bg_hover.to_string(),
        bg_active_pill: bg_active_pill.to_string(),
        bg_editor: bg_editor.to_string(),
        border: border.to_string(),
        border_subtle: border_subtle.to_string(),
        fg_primary: fg_primary.to_string(),
        fg_muted: fg_muted.to_string(),
        accent: accent.to_string(),
        accent_fg: accent_fg.to_string(),
        success: success.to_string(),
        danger: danger.to_string(),
        warning: warning.to_string(),
        status_bg: status_bg.to_string(),
        status_fg: status_fg.to_string(),
        status_accent_fg: status_accent_fg.to_string(),
        scrollbar_thumb: scrollbar_thumb.to_string(),
        scrollbar_hover: scrollbar_hover.to_string(),
        border_px,
    }
}

fn mk_term(fg: &str, bg: &str, cursor: &str, ansi: [&str; 16]) -> TerminalPalette {
    TerminalPalette {
        foreground: fg.to_string(),
        background: bg.to_string(),
        cursor: cursor.to_string(),
        ansi_16: ansi.map(str::to_string),
    }
}

fn render_theme_css(
    c: &ThemeColors,
    font_family: &str,
    font_size: u32,
    enable_ligatures: bool,
) -> String {
    let b = c.border_px;
        let editor_px = font_size.clamp(9, 28);
        let output_px = editor_px.saturating_sub(1).max(11);
        let ui_scale = (editor_px as f64 / 16.0).clamp(0.75, 1.65);
        let scale_px = |base: f64| -> String { format!("{:.1}px", (base * ui_scale).clamp(9.0, 44.0)) };
        let fs_ui = scale_px(14.0);
        let fs_sm = scale_px(13.0);
        let fs_xs = scale_px(12.5);
        let fs_badge = scale_px(11.5);
        let fs_var = scale_px(15.5);
        let fs_dbg_item = scale_px(14.5);
        let fs_dialog_title = scale_px(17.0);
        let fs_welcome_title = scale_px(28.0);
        let safe_family = font_family.replace(['"', '\''], "");
        let font_stack = if safe_family.trim().is_empty()
            || safe_family.eq_ignore_ascii_case("Cascadia Mono")
        {
            "\"Cascadia Mono\", \"Cascadia Code\", \"Source Code Pro\", \"Adwaita Mono\", monospace"
                .to_string()
        } else {
            format!("\"{safe_family}\", \"Cascadia Mono\", \"Cascadia Code\", \"Source Code Pro\", monospace")
        };
        let ligatures_css = if enable_ligatures {
            "\"liga\" 1, \"calt\" 1"
        } else {
            "\"liga\" 0, \"calt\" 0"
        };
        format!(
            r#"
            /* === Base Window & Typography === */
            window.codein-window {{
                background-color: {bg_editor};
                color: {fg_primary};
                font-family: "Adwaita Sans", "Inter", "Cantarell", sans-serif;
                font-size: {fs_ui};
            }}

            scrolledwindow,
            scrolledwindow > viewport {{
                background-color: transparent;
            }}

            .codein-muted {{
                color: {fg_muted};
            }}

            /* === Custom Compact Titlebar (CLion New UI style) === */
            .codein-titlebar {{
                background-color: {bg_chrome};
                color: {fg_primary};
                border-bottom: {b}px solid {border};
                min-height: 40px;
                padding: 0 8px;
            }}

            .codein-titlebar separator.vertical {{
                background-color: {border};
                min-width: 1px;
                margin: 9px 4px;
            }}

            /* Flat modern icon buttons */
            button.codein-icon-btn,
            menubutton.codein-icon-btn > button {{
                background-color: transparent;
                background-image: none;
                box-shadow: none;
                text-shadow: none;
                border: 1px solid transparent;
                border-radius: 6px;
                color: {fg_primary};
                padding: 4px 6px;
                min-width: 28px;
                min-height: 28px;
                transition: background-color 120ms ease, color 120ms ease, border-color 120ms ease;
            }}

            button.codein-icon-btn:hover,
            menubutton.codein-icon-btn > button:hover {{
                background-color: {bg_hover};
                color: {fg_primary};
            }}

            button.codein-icon-btn:active,
            button.codein-icon-btn:checked,
            menubutton.codein-icon-btn > button:checked {{
                background-color: {bg_active_pill};
                color: {fg_primary};
            }}

            button.codein-icon-btn:disabled {{
                opacity: 0.42;
            }}

            button.codein-mini-btn {{
                min-width: 24px;
                min-height: 24px;
                padding: 2px 4px;
            }}

            /* Workspace / Mode Pill on Left */
            .codein-workspace-pill {{
                background-color: {bg_elevated};
                background-image: none;
                box-shadow: none;
                border: {b}px solid {border};
                border-radius: 7px;
                padding: 3px 10px;
                min-height: 26px;
                color: {fg_primary};
                font-size: {fs_sm};
                font-weight: 600;
            }}

            .codein-workspace-badge {{
                background-color: {bg_active_pill};
                color: {fg_primary};
                border-radius: 4px;
                padding: 1px 6px;
                font-size: {fs_badge};
                font-weight: 700;
            }}

            /* Target Config Pill + Run/Debug Segmented Group on Right */
            .codein-target-pill {{
                background-color: {bg_elevated};
                border: {b}px solid {border};
                border-radius: 7px;
                padding: 3px 10px;
                min-height: 26px;
                color: {fg_muted};
                font-size: {fs_sm};
                font-weight: 500;
            }}

            .codein-run-group {{
                background-color: {bg_elevated};
                border: {b}px solid {border};
                border-radius: 7px;
                padding: 2px;
            }}

            .codein-run-group button {{
                background-color: transparent;
                background-image: none;
                box-shadow: none;
                border: none;
                border-radius: 5px;
                min-width: 26px;
                min-height: 24px;
                padding: 2px 5px;
                color: {fg_primary};
                transition: background-color 120ms ease;
            }}

            .codein-run-group button:hover:not(:disabled) {{
                background-color: {bg_hover};
            }}

            .codein-run-group button:disabled {{
                opacity: 0.42;
            }}

            .codein-run-group button.action-run {{
                color: {success};
            }}

            .codein-run-group button.action-debug {{
                color: {warning};
            }}

            .codein-run-group button.action-stop {{
                color: {danger};
            }}

            /* Native Window Controls inside custom titlebar */
            .codein-titlebar windowcontrols {{
                margin-left: 2px;
                padding: 0;
            }}

            .codein-titlebar windowcontrols button {{
                background-color: transparent;
                background-image: none;
                box-shadow: none;
                border: none;
                border-radius: 6px;
                color: {fg_muted};
                min-width: 28px;
                min-height: 28px;
                padding: 0;
                margin: 0 2px;
                transition: background-color 120ms ease, color 120ms ease;
            }}

            .codein-titlebar windowcontrols button > image {{
                background-color: transparent;
                background-image: none;
                box-shadow: none;
                border: none;
                border-radius: 0;
                padding: 0;
                margin: 0;
                min-width: 16px;
                min-height: 16px;
            }}

            .codein-titlebar windowcontrols button:hover {{
                background-color: {bg_hover};
                color: {fg_primary};
            }}

            .codein-titlebar windowcontrols button.close:hover {{
                background-color: {danger};
                color: #FFFFFF;
            }}

            /* === Left Tool Window Rail (CLion New UI Activity Bar) === */
            .codein-rail {{
                background-color: {bg_chrome};
                border-right: {b}px solid {border};
                padding: 6px 4px;
                min-width: 40px;
            }}

            .codein-rail togglebutton,
            .codein-rail button {{
                background-color: transparent;
                background-image: none;
                box-shadow: none;
                border: 1px solid transparent;
                border-radius: 7px;
                color: {fg_muted};
                min-width: 32px;
                min-height: 32px;
                padding: 0;
                transition: background-color 120ms ease, color 120ms ease;
            }}

            .codein-rail togglebutton:hover,
            .codein-rail button:hover {{
                background-color: {bg_hover};
                color: {fg_primary};
            }}

            .codein-rail togglebutton:checked {{
                background-color: {bg_active_pill};
                color: {fg_primary};
                border-color: transparent;
            }}

            /* === Left Sidebar (Project Explorer) === */
            .codein-sidebar {{
                background-color: {bg_surface};
                color: {fg_primary};
                border-right: {b}px solid {border};
            }}

            .codein-sidebar-header {{
                padding: 11px 14px 8px 14px;
                font-size: {fs_xs};
                font-weight: 700;
                letter-spacing: 0.8px;
                color: {fg_muted};
            }}

            .codein-sidebar-section {{
                padding: 6px 12px 4px 12px;
                font-size: {fs_badge};
                font-weight: 700;
                letter-spacing: 0.7px;
                color: {fg_muted};
            }}

            .codein-project-name {{
                padding: 2px 12px 6px 12px;
                font-size: {fs_dbg_item};
                font-weight: 700;
                color: #FFFFFF;
            }}

            list.codein-file-list {{
                background-color: transparent;
                color: {fg_primary};
                padding: 2px 6px;
            }}

            list.codein-file-list row {{
                background-color: transparent;
                border-radius: 6px;
                padding: 5px 8px;
                margin: 1px 0;
                color: {fg_primary};
                transition: background-color 100ms ease;
            }}

            list.codein-file-list row:hover {{
                background-color: {bg_hover};
            }}

            list.codein-file-list row:selected {{
                background-color: {bg_active_pill};
                color: {fg_primary};
                font-weight: 500;
            }}

            list.codein-file-list row:selected .codein-muted {{
                color: {fg_primary};
            }}

            .codein-empty-card {{
                padding: 14px 12px;
                margin: 8px;
                border-radius: 8px;
                background-color: {bg_chrome};
                border: {b}px solid {border_subtle};
            }}

            /* === Editor Tabs & View === */
            .codein-editor-container {{
                background-color: {bg_editor};
            }}

            notebook.codein-editor-tabs {{
                background-color: {bg_editor};
                border: none;
            }}

            notebook.codein-editor-tabs > header {{
                background-color: {bg_chrome};
                border-bottom: {b}px solid {border};
                box-shadow: none;
                padding: 0;
                min-height: 35px;
            }}

            notebook.codein-editor-tabs > header > tabs {{
                margin: 0;
                padding: 0;
            }}

            notebook.codein-editor-tabs > header tab {{
                background-color: transparent;
                background-image: none;
                box-shadow: none;
                outline: none;
                color: {fg_muted};
                padding: 6px 8px 6px 12px;
                margin: 0;
                min-height: 23px;
                border: none;
                border-right: 1px solid {border_subtle};
                border-top: 2px solid transparent;
                border-radius: 0;
                font-size: {fs_sm};
                transition: background-color 120ms ease, color 120ms ease;
            }}

            notebook.codein-editor-tabs > header tab:hover {{
                background-color: {bg_surface};
                color: {fg_primary};
            }}

            notebook.codein-editor-tabs > header tab:checked {{
                background-color: {bg_editor};
                color: {fg_primary};
                border-top: 2px solid {accent};
                font-weight: 500;
            }}

            notebook.codein-editor-tabs > stack {{
                background-color: {bg_editor};
            }}

            button.codein-tab-close {{
                background-color: transparent;
                background-image: none;
                box-shadow: none;
                border: none;
                border-radius: 4px;
                padding: 2px;
                min-width: 18px;
                min-height: 18px;
                color: {fg_muted};
                opacity: 0.65;
            }}

            button.codein-tab-close:hover {{
                background-color: {bg_hover};
                color: {fg_primary};
                opacity: 1.0;
            }}

            .codein-tab-action-bar {{
                padding: 0 6px;
            }}

            textview.codein-editor-view {{
                background-color: {bg_editor};
                color: {fg_primary};
                font-family: {font_stack};
                font-size: {editor_px}px;
                font-feature-settings: {ligatures_css};
            }}

            textview.codein-editor-view text {{
                background-color: {bg_editor};
                color: {fg_primary};
            }}

            textview.codein-editor-view border.left {{
                background-color: {bg_editor};
                color: {fg_muted};
                border-right: 1px solid {border_subtle};
            }}

            .codein-terminal-wrap {{
                background-color: {bg_editor};
                padding: 4px 6px;
            }}

            /* === Inline Find & Replace Bar === */
            .codein-search-bar {{
                background-color: {bg_surface};
                border-bottom: {b}px solid {border};
                padding: 6px 12px;
            }}

            .codein-search-bar entry {{
                background-color: {bg_editor};
                background-image: none;
                box-shadow: none;
                color: {fg_primary};
                border: {b}px solid {border};
                border-radius: 6px;
                min-height: 28px;
                padding: 0 8px;
                font-size: {fs_sm};
            }}

            .codein-search-bar entry:focus-within {{
                border-color: {accent};
            }}

            .codein-search-bar button,
            .codein-search-bar togglebutton {{
                background-color: {bg_elevated};
                background-image: none;
                box-shadow: none;
                color: {fg_primary};
                border: {b}px solid {border};
                border-radius: 6px;
                padding: 2px 9px;
                min-height: 28px;
                font-size: {fs_xs};
            }}

            .codein-search-bar button:hover,
            .codein-search-bar togglebutton:hover {{
                background-color: {bg_hover};
            }}

            .codein-search-bar togglebutton:checked {{
                background-color: {bg_active_pill};
                border-color: {accent};
                color: {fg_primary};
            }}

            /* === Bottom Tool Panel === */
            notebook.codein-bottom-panel {{
                background-color: {bg_editor};
                border: none;
            }}

            notebook.codein-bottom-panel > header {{
                background-color: {bg_surface};
                border-top: {b}px solid {border};
                border-bottom: {b}px solid {border_subtle};
                box-shadow: none;
                min-height: 32px;
                padding: 0 6px;
            }}

            notebook.codein-bottom-panel > header tab {{
                background-color: transparent;
                background-image: none;
                box-shadow: none;
                outline: none;
                color: {fg_muted};
                padding: 5px 12px;
                margin: 0;
                border: none;
                border-bottom: 2px solid transparent;
                border-radius: 0;
                font-size: {fs_sm};
                font-weight: 500;
                transition: color 120ms ease, border-color 120ms ease;
            }}

            notebook.codein-bottom-panel > header tab:hover {{
                color: {fg_primary};
            }}

            notebook.codein-bottom-panel > header tab:checked {{
                color: {fg_primary};
                border-bottom: 2px solid {accent};
                font-weight: 600;
            }}

            notebook.codein-bottom-panel > stack {{
                background-color: {bg_editor};
            }}

            .codein-bottom-surface {{
                background-color: {bg_editor};
                color: {fg_primary};
            }}

            .codein-empty-state {{
                background-color: {bg_editor};
                color: {fg_muted};
            }}

            .codein-empty-title {{
                color: {fg_primary};
                font-size: {fs_ui};
                font-weight: 600;
            }}

            /* === Status Bar === */
            .codein-statusbar {{
                background-color: {status_bg};
                color: {status_fg};
                border-top: {b}px solid {border};
                padding: 2px 12px;
                font-size: {fs_xs};
                min-height: 24px;
            }}

            .codein-statusbar .status-accent {{
                color: {status_accent_fg};
                font-weight: 600;
            }}

            .codein-statusbar .status-sep {{
                opacity: 0.4;
            }}

            button.codein-status-btn {{
                background-color: transparent;
                background-image: none;
                box-shadow: none;
                border: none;
                border-radius: 4px;
                padding: 0 6px;
                min-height: 20px;
                color: {status_fg};
                font-size: {fs_xs};
                font-weight: 500;
            }}

            button.codein-status-btn:hover {{
                background-color: {bg_hover};
            }}

            button.codein-status-btn.lsp-ready {{
                color: {success};
                font-weight: 600;
            }}

            /* === Paned Separators & Slim Modern Scrollbars === */
            paned > separator {{
                background-color: {border};
                background-image: none;
                min-width: 1px;
                min-height: 1px;
            }}

            scrollbar {{
                background-color: transparent;
                border: none;
            }}

            scrollbar slider {{
                background-color: {scrollbar_thumb};
                border-radius: 999px;
                min-width: 6px;
                min-height: 6px;
                margin: 2px;
            }}

            scrollbar slider:hover,
            scrollbar slider:active {{
                background-color: {scrollbar_hover};
            }}

            /* === Modern Popovers & Menus === */
            popover > contents {{
                background-color: {bg_elevated};
                color: {fg_primary};
                border: {b}px solid {border};
                border-radius: 9px;
                padding: 5px;
                box-shadow: 0 8px 24px rgba(0, 0, 0, 0.45);
            }}

            popover modelbutton {{
                border-radius: 6px;
                padding: 5px 10px;
                color: {fg_primary};
                font-size: {fs_sm};
            }}

            popover modelbutton:hover {{
                background-color: {accent};
                color: {accent_fg};
            }}

            popover separator {{
                background-color: {border};
                margin: 4px 6px;
            }}

            /* === Phase 2: Playground Toggle, Build Output, Problems & Dialogs === */
            .codein-lang-switch {{
                background-color: {bg_elevated};
                border: {b}px solid {border};
                border-radius: 7px;
                padding: 2px;
            }}

            .codein-lang-switch togglebutton {{
                background-color: transparent;
                background-image: none;
                box-shadow: none;
                border: none;
                border-radius: 5px;
                color: {fg_muted};
                padding: 1px 8px;
                min-height: 22px;
                min-width: 28px;
                font-size: {fs_xs};
                font-weight: 600;
            }}

            .codein-lang-switch togglebutton:checked {{
                background-color: {bg_active_pill};
                color: {fg_primary};
            }}

            button.codein-target-btn {{
                background-color: {bg_elevated};
                background-image: none;
                box-shadow: none;
                border: {b}px solid {border};
                border-radius: 7px;
                padding: 3px 10px;
                min-height: 26px;
                color: {fg_primary};
                font-size: {fs_sm};
                font-weight: 500;
                transition: background-color 120ms ease, border-color 120ms ease;
            }}

            button.codein-target-btn:hover {{
                background-color: {bg_hover};
                border-color: {accent};
            }}

            textview.codein-output-view,
            textview.codein-output-view text {{
                background-color: {bg_editor};
                color: {fg_primary};
                font-family: {font_stack};
                font-size: {output_px}px;
                font-feature-settings: {ligatures_css};
            }}

            .codein-problems-bar {{
                background-color: {bg_surface};
                border-bottom: {b}px solid {border_subtle};
                padding: 4px 12px;
                font-size: {fs_sm};
            }}

            list.codein-problems-list {{
                background-color: {bg_editor};
                color: {fg_primary};
                padding: 4px 6px;
            }}

            list.codein-problems-list row {{
                background-color: transparent;
                border-radius: 6px;
                padding: 6px 8px;
                margin: 1px 0;
                border-bottom: 1px solid {border_subtle};
            }}

            list.codein-problems-list row:hover {{
                background-color: {bg_surface};
            }}

            list.codein-problems-list row:selected {{
                background-color: {bg_active_pill};
                color: {fg_primary};
            }}

            .diag-error {{
                color: {danger};
            }}

            .diag-warning {{
                color: {warning};
            }}

            .diag-note {{
                color: {accent};
            }}

            .diag-ok {{
                color: {success};
            }}

            .codein-diag-location {{
                color: {fg_muted};
                font-family: {font_stack};
                font-size: {fs_xs};
            }}

            .codein-diag-hint {{
                color: {warning};
                font-size: {fs_sm};
                opacity: 0.92;
            }}

            window.codein-dialog {{
                background-color: {bg_surface};
                color: {fg_primary};
            }}

            .codein-dialog-title {{
                font-size: {fs_dialog_title};
                font-weight: 700;
                color: {fg_primary};
            }}

            window.codein-dialog entry,
            window.codein-dialog dropdown > button {{
                background-color: {bg_editor};
                background-image: none;
                box-shadow: none;
                color: {fg_primary};
                border: {b}px solid {border};
                border-radius: 6px;
                min-height: 30px;
                padding: 2px 8px;
            }}

            window.codein-dialog button {{
                background-color: {bg_elevated};
                background-image: none;
                box-shadow: none;
                color: {fg_primary};
                border: {b}px solid {border};
                border-radius: 6px;
                padding: 5px 12px;
                min-height: 30px;
            }}

            window.codein-dialog button:hover {{
                background-color: {bg_hover};
            }}

            button.codein-primary-btn,
            window.codein-dialog button.codein-primary-btn {{
                background-color: {accent};
                color: {accent_fg};
                border-color: {accent};
                font-weight: 600;
            }}

            button.codein-danger-btn,
            window.codein-dialog button.codein-danger-btn {{
                background-color: {danger};
                color: #FFFFFF;
                border-color: {danger};
                font-weight: 600;
            }}

            button.codein-subtle-btn {{
                background-color: {bg_elevated};
                background-image: none;
                box-shadow: none;
                color: {fg_primary};
                border: {b}px solid {border};
                border-radius: 6px;
                padding: 4px 10px;
                min-height: 26px;
                font-size: {fs_sm};
            }}

            button.codein-subtle-btn:hover {{
                background-color: {bg_hover};
                border-color: {accent};
            }}

            /* === Phase 3: Welcome Screen & SpinButton === */
            .codein-welcome-bg {{
                background-color: {bg_editor};
                color: {fg_primary};
            }}

            .codein-welcome-title {{
                font-size: {fs_welcome_title};
                font-weight: 700;
                color: {fg_primary};
                letter-spacing: -0.4px;
            }}

            button.codein-welcome-card {{
                background-color: {bg_surface};
                background-image: none;
                box-shadow: none;
                border: {b}px solid {border};
                border-radius: 10px;
                padding: 8px;
                color: {fg_primary};
                transition: background-color 140ms ease, border-color 140ms ease;
            }}

            button.codein-welcome-card:hover {{
                background-color: {bg_elevated};
                border-color: {accent};
            }}

            list.codein-welcome-recents {{
                background-color: {bg_surface};
                border: {b}px solid {border};
                border-radius: 10px;
                padding: 4px;
            }}

            list.codein-welcome-recents row {{
                background-color: transparent;
                border-radius: 7px;
                padding: 4px 6px;
                transition: background-color 100ms ease;
            }}

            list.codein-welcome-recents row:hover {{
                background-color: {bg_elevated};
            }}

            window.codein-dialog spinbutton {{
                background-color: {bg_editor};
                color: {fg_primary};
                border: {b}px solid {border};
                border-radius: 6px;
                min-height: 30px;
            }}

            /* === Phase 4: VS Code-style Run & Debug Sidebar + Floating Controls === */
            .codein-debug-float {{
                background-color: {bg_elevated};
                border: {b}px solid {border};
                border-radius: 7px;
                padding: 2px 5px;
                box-shadow: 0 4px 14px rgba(0, 0, 0, 0.45);
            }}

            .codein-debug-float button {{
                background-color: transparent;
                background-image: none;
                box-shadow: none;
                border: none;
                border-radius: 5px;
                min-width: 26px;
                min-height: 24px;
                padding: 2px 5px;
                color: {fg_primary};
                transition: background-color 120ms ease;
            }}

            .codein-debug-float button:hover:not(:disabled) {{
                background-color: {bg_hover};
            }}

            .codein-debug-float button:disabled {{
                opacity: 0.34;
            }}

            .codein-debug-float button.dbg-continue {{
                color: #75BEFF;
            }}

            .codein-debug-float button.dbg-step {{
                color: #75BEFF;
            }}

            .codein-debug-float button.dbg-restart {{
                color: #89D185;
            }}

            .codein-debug-float button.dbg-stop {{
                color: #F48771;
            }}

            .codein-vscode-section {{
                border-top: 1px solid {border};
            }}

            .codein-vscode-section-bar {{
                padding: 3px 8px;
                min-height: 28px;
            }}

            .codein-vscode-section-bar:hover {{
                background-color: {bg_hover};
            }}

            button.codein-vscode-section-toggle {{
                background-color: transparent;
                background-image: none;
                box-shadow: none;
                border: none;
                padding: 2px 2px;
                min-height: 22px;
                color: {fg_primary};
            }}

            .codein-vscode-section-title {{
                font-size: {fs_xs};
                font-weight: 700;
                letter-spacing: 0.6px;
                color: {fg_primary};
            }}

            button.codein-vscode-subheader {{
                background-color: transparent;
                background-image: none;
                box-shadow: none;
                border: none;
                border-radius: 4px;
                padding: 4px 12px;
                margin: 1px 4px;
                min-height: 24px;
                color: {fg_primary};
            }}

            button.codein-vscode-subheader:hover {{
                background-color: {bg_hover};
            }}

            .codein-vscode-sublabel {{
                font-size: {fs_dbg_item};
                font-weight: 600;
                color: {fg_primary};
            }}

            .codein-bp-file {{
                font-size: {fs_dbg_item};
                color: {fg_primary};
            }}

            .codein-stack-status {{
                font-size: {fs_xs};
                font-weight: 600;
                color: {fg_muted};
            }}

            list.codein-vscode-list {{
                background-color: transparent;
                color: {fg_primary};
                padding: 2px 0;
            }}

            list.codein-vscode-list row {{
                background-color: transparent;
                border: none;
                border-radius: 5px;
                padding: 5px 10px;
                margin: 1px 4px;
            }}

            list.codein-vscode-list row:hover {{
                background-color: {bg_hover};
            }}

            list.codein-vscode-list row:selected {{
                background-color: {bg_active_pill};
                color: {fg_primary};
            }}

            /* Vivid VS Code variable syntax colors */
            .codein-var-name {{
                color: #C586C0;
                font-family: {font_stack};
                font-size: {fs_var};
                font-weight: 500;
            }}

            .codein-var-eq {{
                color: {fg_muted};
                font-family: {font_stack};
                font-size: {fs_var};
            }}

            .codein-var-value {{
                font-family: {font_stack};
                font-size: {fs_var};
            }}

            .codein-val-number {{
                color: #B5CEA8;
            }}

            .codein-val-string {{
                color: #CE9178;
            }}

            .codein-val-bool {{
                color: #569CD6;
            }}

            .codein-val-other {{
                color: #9CDCFE;
            }}

            .codein-stack-func {{
                color: {fg_primary};
                font-family: {font_stack};
                font-size: {fs_dbg_item};
            }}

            .codein-line-badge {{
                background-color: {bg_elevated};
                color: {fg_primary};
                border-radius: 999px;
                padding: 1px 8px;
                min-height: 20px;
                font-family: {font_stack};
                font-size: {fs_xs};
                font-weight: 600;
            }}

            .codein-debug-console-bar {{
                background-color: {bg_surface};
                border-top: {b}px solid {border_subtle};
                padding: 6px 10px;
            }}

            entry.codein-debug-entry {{
                background-color: {bg_editor};
                background-image: none;
                box-shadow: none;
                color: {fg_primary};
                border: {b}px solid {border};
                border-radius: 6px;
                min-height: 30px;
                padding: 0 10px;
                font-family: {font_stack};
                font-size: {fs_ui};
            }}

            entry.codein-debug-entry:focus-within {{
                border-color: {accent};
            }}

            /* === Phase 5: LSP Autocomplete & Hover Popovers === */
            popover.codein-lsp-popover > contents {{
                background-color: {bg_elevated};
                color: {fg_primary};
                border: {b}px solid {border};
                border-radius: 8px;
                padding: 4px;
                box-shadow: 0 10px 28px rgba(0, 0, 0, 0.55);
            }}

            list.codein-lsp-list {{
                background-color: transparent;
                color: {fg_primary};
                padding: 2px;
            }}

            list.codein-lsp-list row {{
                background-color: transparent;
                border: none;
                border-radius: 5px;
                padding: 4px 8px;
                margin: 1px 0;
            }}

            list.codein-lsp-list row:hover {{
                background-color: {bg_hover};
            }}

            list.codein-lsp-list row:selected {{
                background-color: {bg_active_pill};
                color: {fg_primary};
            }}

            .lsp-kind-badge {{
                background-color: {bg_surface};
                border-radius: 4px;
                padding: 1px 5px;
                font-family: {font_stack};
                font-size: {fs_badge};
                font-weight: 700;
            }}

            .lsp-kind-fn {{
                color: #DCDCAA;
            }}

            .lsp-kind-var {{
                color: #9CDCFE;
            }}

            .lsp-kind-type {{
                color: #4EC9B0;
            }}

            .lsp-kind-kw {{
                color: #C586C0;
            }}

            .lsp-kind-macro {{
                color: #CE9178;
            }}

            .lsp-kind-other {{
                color: {fg_muted};
            }}

            .codein-lsp-label {{
                font-family: {font_stack};
                font-size: {fs_ui};
                font-weight: 500;
                color: {fg_primary};
            }}

            .codein-lsp-detail {{
                font-family: {font_stack};
                font-size: {fs_xs};
                color: {fg_muted};
            }}

            .codein-lsp-hover-text {{
                font-family: {font_stack};
                font-size: {fs_sm};
                color: {fg_primary};
                padding: 6px 8px;
            }}
            "#,
            bg_chrome = c.bg_chrome,
            bg_surface = c.bg_surface,
            bg_elevated = c.bg_elevated,
            bg_hover = c.bg_hover,
            bg_active_pill = c.bg_active_pill,
            bg_editor = c.bg_editor,
            border = c.border,
            border_subtle = c.border_subtle,
            fg_primary = c.fg_primary,
            fg_muted = c.fg_muted,
            accent = c.accent,
            accent_fg = c.accent_fg,
            success = c.success,
            danger = c.danger,
            warning = c.warning,
            status_bg = c.status_bg,
            status_fg = c.status_fg,
            status_accent_fg = c.status_accent_fg,
            scrollbar_thumb = c.scrollbar_thumb,
            scrollbar_hover = c.scrollbar_hover,
            b = b,
            font_stack = font_stack,
            editor_px = editor_px,
            output_px = output_px,
            ligatures_css = ligatures_css,
            fs_ui = fs_ui,
            fs_sm = fs_sm,
            fs_xs = fs_xs,
            fs_badge = fs_badge,
            fs_var = fs_var,
            fs_dbg_item = fs_dbg_item,
            fs_dialog_title = fs_dialog_title,
            fs_welcome_title = fs_welcome_title,
        )
}

/// Directory storing user-created custom JSON themes (`~/.config/codeinpp/themes`).
pub fn custom_themes_dir() -> PathBuf {
    if let Ok(xdg) = std::env::var("XDG_CONFIG_HOME")
        && !xdg.trim().is_empty()
    {
        return PathBuf::from(xdg).join("codeinpp").join("themes");
    }
    if let Ok(home) = std::env::var("HOME")
        && !home.trim().is_empty()
    {
        return PathBuf::from(home)
            .join(".config")
            .join("codeinpp")
            .join("themes");
    }
    PathBuf::from("themes")
}

pub fn list_custom_themes_in_dir(dir: &Path) -> Vec<CustomTheme> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) == Some("json")
            && let Ok(text) = fs::read_to_string(&path)
            && let Ok(theme) = serde_json::from_str::<CustomTheme>(&text)
        {
            out.push(theme);
        }
    }
    out.sort_by_key(|t| t.name.to_lowercase());
    out
}

pub fn list_custom_themes() -> Vec<CustomTheme> {
    list_custom_themes_in_dir(&custom_themes_dir())
}

pub fn load_custom_theme_by_name(name: &str) -> Option<CustomTheme> {
    list_custom_themes()
        .into_iter()
        .find(|t| t.name.eq_ignore_ascii_case(name))
}

pub fn save_custom_theme_to_dir(theme: &CustomTheme, dir: &Path) -> Result<PathBuf, String> {
    fs::create_dir_all(dir)
        .map_err(|err| format!("Failed to create themes directory '{}': {err}", dir.display()))?;
    let path = dir.join(format!("{}.json", theme.slug()));
    let json = serde_json::to_string_pretty(theme)
        .map_err(|err| format!("Failed to serialize custom theme: {err}"))?;
    fs::write(&path, json)
        .map_err(|err| format!("Failed to write custom theme '{}': {err}", path.display()))?;
    Ok(path)
}

pub fn save_custom_theme(theme: &CustomTheme) -> Result<PathBuf, String> {
    let path = save_custom_theme_to_dir(theme, &custom_themes_dir())?;
    let _ = crate::app::schemes::install_custom_scheme(theme);
    Ok(path)
}

pub fn delete_custom_theme(name: &str) -> Result<(), String> {
    let dir = custom_themes_dir();
    if let Some(theme) = load_custom_theme_by_name(name) {
        let json_path = dir.join(format!("{}.json", theme.slug()));
        if json_path.is_file() {
            fs::remove_file(&json_path)
                .map_err(|err| format!("Failed to delete theme '{}': {err}", json_path.display()))?;
        }
        let xml_path = crate::app::schemes::schemes_dir().join(format!("{}.xml", theme.scheme_id()));
        let _ = fs::remove_file(xml_path);
    }
    Ok(())
}

/// Parses a `#RRGGBB` hex string into `(r, g, b)` bytes.
pub fn parse_hex_rgb(hex: &str) -> Option<(u8, u8, u8)> {
    let clean = hex.trim().trim_start_matches('#');
    if clean.len() != 6 {
        return None;
    }
    let r = u8::from_str_radix(&clean[0..2], 16).ok()?;
    let g = u8::from_str_radix(&clean[2..4], 16).ok()?;
    let b = u8::from_str_radix(&clean[4..6], 16).ok()?;
    Some((r, g, b))
}

/// Validates and normalizes a `#RRGGBB` hex string, returning `fallback` if invalid.
pub fn normalize_hex(hex: &str, fallback: &str) -> String {
    if let Some((r, g, b)) = parse_hex_rgb(hex) {
        format!("#{r:02X}{g:02X}{b:02X}")
    } else {
        fallback.to_string()
    }
}

/// Formats a `gdk::RGBA` as an uppercase `#RRGGBB` hex string.
pub fn rgba_to_hex(rgba: &gdk::RGBA) -> String {
    let r = (rgba.red().clamp(0.0, 1.0) * 255.0).round() as u8;
    let g = (rgba.green().clamp(0.0, 1.0) * 255.0).round() as u8;
    let b = (rgba.blue().clamp(0.0, 1.0) * 255.0).round() as u8;
    format!("#{r:02X}{g:02X}{b:02X}")
}

/// Blends two `#RRGGBB` colors linearly (`t = 0.0` yields `a`, `t = 1.0` yields `b`).
pub fn blend_hex(a: &str, b: &str, t: f32) -> String {
    let (r1, g1, b1) = parse_hex_rgb(a).unwrap_or((30, 31, 34));
    let (r2, g2, b2) = parse_hex_rgb(b).unwrap_or((223, 225, 229));
    let f = t.clamp(0.0, 1.0);
    let mix = |c1: u8, c2: u8| -> u8 {
        ((c1 as f32) * (1.0 - f) + (c2 as f32) * f).round().clamp(0.0, 255.0) as u8
    };
    format!("#{:02X}{:02X}{:02X}", mix(r1, r2), mix(g1, g2), mix(b1, b2))
}

/// Picks crisp dark or white text color for optimal contrast against `bg_hex`.
pub fn contrasting_fg(bg_hex: &str) -> String {
    let (r, g, b) = parse_hex_rgb(bg_hex).unwrap_or((30, 31, 34));
    let lum = 0.299 * (r as f32) + 0.587 * (g as f32) + 0.114 * (b as f32);
    if lum > 150.0 {
        "#111318".to_string()
    } else {
        "#FFFFFF".to_string()
    }
}

/// Parses a hex color string like "#1E1F22" into `gdk::RGBA`, falling back to white if invalid.
pub fn parse_rgba(hex: &str) -> gdk::RGBA {
    hex.parse::<gdk::RGBA>()
        .unwrap_or_else(|_| gdk::RGBA::new(1.0, 1.0, 1.0, 1.0))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn all_nine_themes_have_unique_names_and_valid_css() {
        assert_eq!(ThemeId::ALL.len(), 9);
        let names: Vec<&str> = ThemeId::ALL.iter().map(|t| t.display_name()).collect();
        for expected in [
            "Codein Dark",
            "Visual Studio Dark",
            "Midnight Slate",
            "High Contrast Dark",
            "Dracula",
            "Catppuccin Mocha",
            "Nord",
            "Gruvbox Dark",
            "Tokyo Night",
        ] {
            assert!(names.contains(&expected), "missing {expected}");
        }

        for (i, &theme) in ThemeId::ALL.iter().enumerate() {
            assert_eq!(ThemeId::from_index(i as u32), theme);
            assert_eq!(theme.index(), i as u32);
            let css = theme.css();
            assert!(css.contains(".codein-titlebar"));
            assert!(css.contains(".codein-rail"));
            assert!(css.contains(".codein-statusbar"));
            assert!(!theme.sourceview_scheme_candidates().is_empty());
        }
    }

    #[test]
    fn custom_theme_roundtrips_json_and_generates_css_and_terminal_palette() {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let dir = std::env::temp_dir().join(format!("codeinpp-test-custom-themes-{nanos}"));

        let mut custom = CustomTheme::from_builtin(ThemeId::CatppuccinMocha, "Synthwave Neon");
        custom.accent = "#FF2E97".to_string();
        let saved = save_custom_theme_to_dir(&custom, &dir).expect("save custom theme");
        assert!(saved.is_file());

        let loaded = list_custom_themes_in_dir(&dir);
        assert_eq!(loaded.len(), 1);
        assert_eq!(loaded[0], custom);

        let active = ActiveTheme::Custom(Box::new(custom));
        let css = active.css_with_appearance("Cascadia Mono", 16, false);
        assert!(css.contains("#FF2E97"));
        assert_eq!(active.terminal_palette().cursor, "#FF2E97");

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn invalid_theme_index_falls_back_to_default() {
        assert_eq!(ThemeId::from_index(999), ThemeId::CodeinDark);
    }

    #[test]
    fn parses_hex_and_rgba_colors_accurately() {
        let hex = parse_rgba("#FF4D5E");
        assert!(hex.red() > 0.99);
        assert!(hex.alpha() > 0.99);

        let translucent = parse_rgba("rgba(255, 77, 94, 0.22)");
        assert!(translucent.red() > 0.99);
        assert!((translucent.alpha() - 0.22).abs() < 0.02);
    }

    #[test]
    fn global_zoom_scales_both_code_and_ui_fonts() {
        let base_css = ThemeId::CodeinDark.css_with_appearance("Cascadia Mono", 16, false);
        let zoomed_css = ThemeId::CodeinDark.css_with_appearance("Cascadia Mono", 20, false);
        assert!(base_css.contains("font-size: 14.0px;"));
        assert!(base_css.contains("font-size: 15.5px;"));
        assert!(zoomed_css.contains("font-size: 17.5px;"));
        assert!(zoomed_css.contains("font-size: 19.4px;"));
    }
}
