use std::fs;
use std::path::{Path, PathBuf};

use crate::app::theme::{CustomTheme, ThemeId, blend_hex};

/// Concrete color table used to generate a GtkSourceView 5 XML style scheme.
#[derive(Debug, Clone)]
pub struct SchemePalette {
    pub id: String,
    pub name: String,
    pub bg: String,
    pub fg: String,
    pub current_line: String,
    pub selection_bg: String,
    pub selection_fg: String,
    pub gutter_bg: String,
    pub gutter_fg: String,
    pub gutter_current: String,
    pub bracket_bg: String,
    pub bracket_fg: String,
    pub comment: String,
    pub string: String,
    pub number: String,
    pub keyword: String,
    pub type_color: String,
    pub preprocessor: String,
    pub function: String,
    pub constant: String,
    pub operator: String,
    pub error: String,
    pub warning: String,
    pub search_bg: String,
    pub search_fg: String,
}

impl SchemePalette {
    pub fn to_xml(&self) -> String {
        let name_esc = xml_escape(&self.name);
        let id_esc = xml_escape(&self.id);
        format!(
            r##"<?xml version="1.0" encoding="UTF-8"?>
<style-scheme id="{id}" _name="{name}" version="1.0">
  <author>Codein++</author>
  <_description>{name} editor syntax scheme for Codein++</_description>

  <style name="text" foreground="{fg}" background="{bg}"/>
  <style name="selection" foreground="{selection_fg}" background="{selection_bg}"/>
  <style name="cursor" foreground="{fg}"/>
  <style name="secondary-cursor" foreground="{gutter_current}"/>
  <style name="current-line" background="{current_line}"/>
  <style name="current-line-number" foreground="{gutter_current}" background="{current_line}" bold="true"/>
  <style name="line-numbers" foreground="{gutter_fg}" background="{gutter_bg}"/>
  <style name="line-numbers-border" background="{gutter_bg}"/>
  <style name="right-margin" foreground="{gutter_fg}" background="{gutter_bg}"/>
  <style name="draw-spaces" foreground="{gutter_fg}"/>
  <style name="background-pattern" background="{bg}"/>

  <style name="bracket-match" foreground="{bracket_fg}" background="{bracket_bg}" bold="true"/>
  <style name="bracket-mismatch" foreground="#FFFFFF" background="{error}" bold="true"/>
  <style name="search-match" foreground="{search_fg}" background="{search_bg}"/>

  <!-- Generic syntax tokens -->
  <style name="def:comment" foreground="{comment}" italic="true"/>
  <style name="def:shebang" foreground="{comment}" italic="true"/>
  <style name="def:doc-comment-element" foreground="{comment}" bold="true"/>
  <style name="def:constant" foreground="{constant}"/>
  <style name="def:string" foreground="{string}"/>
  <style name="def:special-char" foreground="{preprocessor}"/>
  <style name="def:special-constant" foreground="{keyword}"/>
  <style name="def:number" foreground="{number}"/>
  <style name="def:floating-point" foreground="{number}"/>
  <style name="def:decimal" foreground="{number}"/>
  <style name="def:base-n-integer" foreground="{number}"/>
  <style name="def:boolean" foreground="{keyword}"/>
  <style name="def:identifier" foreground="{fg}"/>
  <style name="def:function" foreground="{function}"/>
  <style name="def:builtin" foreground="{function}"/>
  <style name="def:statement" foreground="{keyword}" bold="false"/>
  <style name="def:operator" foreground="{operator}"/>
  <style name="def:type" foreground="{type_color}"/>
  <style name="def:preprocessor" foreground="{preprocessor}"/>
  <style name="def:error" foreground="{error}" underline="error"/>
  <style name="def:warning" foreground="{warning}" underline="single"/>
  <style name="def:note" foreground="{type_color}" bold="true"/>

  <!-- C / C++ specific tokens -->
  <style name="c:preprocessor" foreground="{preprocessor}"/>
  <style name="c:included-file" foreground="{string}"/>
  <style name="c:common-defines" foreground="{constant}"/>
  <style name="c:keyword" foreground="{keyword}"/>
  <style name="c:storage-class" foreground="{keyword}"/>
  <style name="c:type" foreground="{type_color}"/>
  <style name="c:printf" foreground="{preprocessor}"/>
  <style name="c:signal-name" foreground="{constant}"/>
  <style name="cpp:keyword" foreground="{keyword}"/>
  <style name="cpp:type" foreground="{type_color}"/>
</style-scheme>
"##,
            id = id_esc,
            name = name_esc,
            bg = self.bg,
            fg = self.fg,
            current_line = self.current_line,
            selection_bg = self.selection_bg,
            selection_fg = self.selection_fg,
            gutter_bg = self.gutter_bg,
            gutter_fg = self.gutter_fg,
            gutter_current = self.gutter_current,
            bracket_bg = self.bracket_bg,
            bracket_fg = self.bracket_fg,
            comment = self.comment,
            string = self.string,
            number = self.number,
            keyword = self.keyword,
            type_color = self.type_color,
            preprocessor = self.preprocessor,
            function = self.function,
            constant = self.constant,
            operator = self.operator,
            error = self.error,
            warning = self.warning,
            search_bg = self.search_bg,
            search_fg = self.search_fg,
        )
    }
}

fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

impl ThemeId {
    /// Returns the custom GtkSourceView 5 scheme ID bundled with Codein++.
    pub fn custom_scheme_id(self) -> &'static str {
        match self {
            ThemeId::CodeinDark => "codein-dark",
            ThemeId::VisualStudioDark => "codein-vs-dark",
            ThemeId::MidnightSlate => "codein-midnight",
            ThemeId::HighContrastDark => "codein-high-contrast",
            ThemeId::Dracula => "codein-dracula",
            ThemeId::CatppuccinMocha => "codein-catppuccin-mocha",
            ThemeId::Nord => "codein-nord",
            ThemeId::GruvboxDark => "codein-gruvbox-dark",
            ThemeId::TokyoNight => "codein-tokyo-night",
        }
    }

    pub fn scheme_palette(self) -> SchemePalette {
        match self {
            // JetBrains New UI / Darcula Islands inspired
            ThemeId::CodeinDark => make_palette(
                "codein-dark",
                "Codein Dark",
                "#1E1F22", "#BCBEC4", "#26282E", "#214283", "#FFFFFF",
                "#4E5157", "#A1A3AB", "#3B514D", "#FFEF28",
                "#7A7E85", "#6AAB73", "#2AACB8", "#CF8E6D", "#56A8F5",
                "#B3AE60", "#56A8F5", "#C77DBB", "#BCBEC4", "#F75464",
                "#E5A50A", "#32593D", "#FFFFFF",
            ),
            // Visual Studio Dark+ authentic palette
            ThemeId::VisualStudioDark => make_palette(
                "codein-vs-dark",
                "Visual Studio Dark",
                "#1E1E1E", "#D4D4D4", "#282828", "#264F78", "#FFFFFF",
                "#858585", "#C6C6C6", "#3A3D41", "#FFD700",
                "#6A9955", "#D69D85", "#B5CEA8", "#569CD6", "#4EC9B0",
                "#9B9B9B", "#DCDCAA", "#4FC1FF", "#D4D4D4", "#F44747",
                "#CCA700", "#515C6A", "#FFFFFF",
            ),
            // Midnight Slate modern blue-dark palette
            ThemeId::MidnightSlate => make_palette(
                "codein-midnight",
                "Midnight Slate",
                "#0B1220", "#E2E8F0", "#152036", "#1E40AF", "#FFFFFF",
                "#475569", "#94A3B8", "#1E3A5F", "#38BDF8",
                "#64748B", "#34D399", "#FBBF24", "#C084FC", "#38BDF8",
                "#F472B6", "#60A5FA", "#FB7185", "#94A3B8", "#F87171",
                "#FBBF24", "#164E63", "#F8FAFC",
            ),
            // High Contrast Dark accessibility palette
            ThemeId::HighContrastDark => make_palette(
                "codein-high-contrast",
                "High Contrast Dark",
                "#000000", "#FFFFFF", "#141414", "#0055AA", "#FFFFFF",
                "#B0B0B0", "#FFD60A", "#333300", "#FFD60A",
                "#7CA668", "#CE9178", "#B5CEA8", "#569CD6", "#4EC9B0",
                "#FFD60A", "#DCDCAA", "#9CDCFE", "#FFFFFF", "#FF4D4D",
                "#FFD60A", "#665500", "#FFFFFF",
            ),
            // Dracula vibrant purple/pink/green palette
            ThemeId::Dracula => make_palette(
                "codein-dracula",
                "Dracula",
                "#282A36", "#F8F8F2", "#313442", "#44475A", "#F8F8F2",
                "#6272A4", "#F8F8F2", "#44475A", "#50FA7B",
                "#6272A4", "#F1FA8C", "#BD93F9", "#FF79C6", "#8BE9FD",
                "#FF79C6", "#50FA7B", "#BD93F9", "#FF79C6", "#FF5555",
                "#FFB86C", "#44475A", "#F8F8F2",
            ),
            // Catppuccin Mocha pastel dark palette
            ThemeId::CatppuccinMocha => make_palette(
                "codein-catppuccin-mocha",
                "Catppuccin Mocha",
                "#1E1E2E", "#CDD6F4", "#292A3D", "#45475A", "#CDD6F4",
                "#6C7086", "#BAC2DE", "#3B3E54", "#F9E2AF",
                "#6C7086", "#A6E3A1", "#FAB387", "#CBA6F7", "#89DCEB",
                "#F5C2E7", "#89B4FA", "#FAB387", "#94E2D5", "#F38BA8",
                "#F9E2AF", "#3E5767", "#CDD6F4",
            ),
            // Nord arctic calm blue-slate palette
            ThemeId::Nord => make_palette(
                "codein-nord",
                "Nord",
                "#2E3440", "#ECEFF4", "#363D4B", "#434C5E", "#ECEFF4",
                "#616E88", "#D8DEE9", "#434C5E", "#88C0D0",
                "#616E88", "#A3BE8C", "#B48EAD", "#81A1C1", "#8FBCBB",
                "#5E81AC", "#88C0D0", "#D08770", "#81A1C1", "#BF616A",
                "#EBCB8B", "#4C566A", "#ECEFF4",
            ),
            // Gruvbox Dark retro warm palette
            ThemeId::GruvboxDark => make_palette(
                "codein-gruvbox-dark",
                "Gruvbox Dark",
                "#282828", "#EBDBB2", "#32302F", "#504945", "#FBF1C7",
                "#665C54", "#FABD2F", "#504945", "#FABD2F",
                "#928374", "#B8BB26", "#D3869B", "#FB4934", "#FABD2F",
                "#8EC07C", "#B8BB26", "#FE8019", "#EBDBB2", "#FB4934",
                "#FABD2F", "#665C54", "#FBF1C7",
            ),
            // Tokyo Night iconic deep indigo/neon palette
            ThemeId::TokyoNight => make_palette(
                "codein-tokyo-night",
                "Tokyo Night",
                "#1A1B26", "#C0CAF5", "#24283B", "#2E3C64", "#C0CAF5",
                "#565F89", "#A9B1D6", "#292E42", "#7DCFFF",
                "#565F89", "#9ECE6A", "#FF9E64", "#BB9AF7", "#2AC3DE",
                "#7DCFFF", "#7AA2F7", "#FF9E64", "#89DDFF", "#F7768E",
                "#E0AF68", "#3D59A1", "#C0CAF5",
            ),
        }
    }

    /// Generates a complete GtkSourceView 5 style scheme XML document for this built-in theme.
    pub fn sourceview_scheme_xml(self) -> String {
        self.scheme_palette().to_xml()
    }
}

impl CustomTheme {
    /// Generates a complete GtkSourceView 5 style scheme XML document for this custom theme.
    pub fn sourceview_scheme_xml(&self) -> String {
        let current_line = blend_hex(&self.bg_editor, &self.fg_primary, 0.06);
        let selection_bg = blend_hex(&self.bg_editor, &self.accent, 0.35);
        let gutter_fg = blend_hex(&self.bg_editor, &self.fg_muted, 0.72);
        let bracket_bg = blend_hex(&self.bg_editor, &self.accent, 0.25);
        let search_bg = blend_hex(&self.bg_editor, &self.accent, 0.42);
        let palette = SchemePalette {
            id: self.scheme_id(),
            name: self.name.clone(),
            bg: self.bg_editor.clone(),
            fg: self.fg_primary.clone(),
            current_line,
            selection_bg,
            selection_fg: "#FFFFFF".to_string(),
            gutter_bg: self.bg_editor.clone(),
            gutter_fg,
            gutter_current: self.fg_primary.clone(),
            bracket_bg,
            bracket_fg: self.accent.clone(),
            comment: self.syntax_comment.clone(),
            string: self.syntax_string.clone(),
            number: self.syntax_number.clone(),
            keyword: self.syntax_keyword.clone(),
            type_color: self.syntax_type.clone(),
            preprocessor: self.syntax_preprocessor.clone(),
            function: self.syntax_function.clone(),
            constant: self.syntax_number.clone(),
            operator: self.fg_primary.clone(),
            error: "#F75464".to_string(),
            warning: "#E5A50A".to_string(),
            search_bg,
            search_fg: "#FFFFFF".to_string(),
        };
        palette.to_xml()
    }
}

#[allow(clippy::too_many_arguments)]
fn make_palette(
    id: &str,
    name: &str,
    bg: &str,
    fg: &str,
    current_line: &str,
    selection_bg: &str,
    selection_fg: &str,
    gutter_fg: &str,
    gutter_current: &str,
    bracket_bg: &str,
    bracket_fg: &str,
    comment: &str,
    string: &str,
    number: &str,
    keyword: &str,
    type_color: &str,
    preprocessor: &str,
    function: &str,
    constant: &str,
    operator: &str,
    error: &str,
    warning: &str,
    search_bg: &str,
    search_fg: &str,
) -> SchemePalette {
    SchemePalette {
        id: id.to_string(),
        name: name.to_string(),
        bg: bg.to_string(),
        fg: fg.to_string(),
        current_line: current_line.to_string(),
        selection_bg: selection_bg.to_string(),
        selection_fg: selection_fg.to_string(),
        gutter_bg: bg.to_string(),
        gutter_fg: gutter_fg.to_string(),
        gutter_current: gutter_current.to_string(),
        bracket_bg: bracket_bg.to_string(),
        bracket_fg: bracket_fg.to_string(),
        comment: comment.to_string(),
        string: string.to_string(),
        number: number.to_string(),
        keyword: keyword.to_string(),
        type_color: type_color.to_string(),
        preprocessor: preprocessor.to_string(),
        function: function.to_string(),
        constant: constant.to_string(),
        operator: operator.to_string(),
        error: error.to_string(),
        warning: warning.to_string(),
        search_bg: search_bg.to_string(),
        search_fg: search_fg.to_string(),
    }
}

/// Resolves the directory where Codein++ stores its generated GtkSourceView 5 style schemes.
pub fn schemes_dir() -> PathBuf {
    if let Ok(xdg) = std::env::var("XDG_DATA_HOME")
        && !xdg.trim().is_empty()
    {
        return PathBuf::from(xdg).join("codeinpp").join("styles");
    }
    if let Ok(home) = std::env::var("HOME")
        && !home.trim().is_empty()
    {
        return PathBuf::from(home)
            .join(".local")
            .join("share")
            .join("codeinpp")
            .join("styles");
    }
    std::env::temp_dir().join("codeinpp-styles")
}

/// Writes all 8 built-in GtkSourceView 5 XML style schemes into `dir`.
pub fn write_schemes_to_dir(dir: &Path) -> Result<(), String> {
    fs::create_dir_all(dir)
        .map_err(|err| format!("Failed to create styles directory '{}': {err}", dir.display()))?;
    for theme in ThemeId::ALL {
        let filename = format!("{}.xml", theme.custom_scheme_id());
        let path = dir.join(filename);
        fs::write(&path, theme.sourceview_scheme_xml())
            .map_err(|err| format!("Failed to write style scheme '{}': {err}", path.display()))?;
    }
    Ok(())
}

/// Writes a single user-defined custom theme XML scheme and rescans GtkSourceView 5 immediately.
pub fn install_custom_scheme(theme: &CustomTheme) -> Result<(), String> {
    let dir = schemes_dir();
    fs::create_dir_all(&dir)
        .map_err(|err| format!("Failed to create styles directory '{}': {err}", dir.display()))?;
    let path = dir.join(format!("{}.xml", theme.scheme_id()));
    fs::write(&path, theme.sourceview_scheme_xml())
        .map_err(|err| format!("Failed to write custom scheme '{}': {err}", path.display()))?;
    let manager = sourceview5::StyleSchemeManager::default();
    if let Some(dir_str) = dir.to_str() {
        manager.prepend_search_path(dir_str);
    }
    manager.force_rescan();
    Ok(())
}

/// Installs all built-in + saved custom style schemes and registers their directory with GtkSourceView 5.
pub fn install_and_register_schemes() {
    let dir = schemes_dir();
    if write_schemes_to_dir(&dir).is_ok() {
        for custom in crate::app::theme::list_custom_themes() {
            let path = dir.join(format!("{}.xml", custom.scheme_id()));
            let _ = fs::write(&path, custom.sourceview_scheme_xml());
        }
        if let Some(dir_str) = dir.to_str() {
            let manager = sourceview5::StyleSchemeManager::default();
            manager.prepend_search_path(dir_str);
            manager.force_rescan();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn generates_valid_xml_for_all_nine_builtin_themes_and_custom_theme() {
        assert_eq!(ThemeId::ALL.len(), 9);
        for theme in ThemeId::ALL {
            let xml = theme.sourceview_scheme_xml();
            assert!(xml.starts_with("<?xml version=\"1.0\""));
            assert!(xml.contains(&format!("id=\"{}\"", theme.custom_scheme_id())));
            assert!(xml.contains("<style name=\"text\""));
            assert!(xml.contains("<style name=\"c:keyword\""));
            assert!(xml.contains("</style-scheme>"));
        }

        let custom = CustomTheme::from_builtin(ThemeId::Dracula, "My Neon & Dark");
        let xml = custom.sourceview_scheme_xml();
        assert!(xml.contains(&format!("id=\"{}\"", custom.scheme_id())));
        assert!(xml.contains("My Neon &amp; Dark"));
        assert!(xml.contains("</style-scheme>"));
    }

    #[test]
    fn writes_all_eight_scheme_files_to_directory() {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let dir = std::env::temp_dir().join(format!("codeinpp-test-schemes-{nanos}"));

        write_schemes_to_dir(&dir).expect("should write scheme files");
        for theme in ThemeId::ALL {
            let file = dir.join(format!("{}.xml", theme.custom_scheme_id()));
            assert!(file.exists(), "expected {} to exist", file.display());
        }

        let _ = fs::remove_dir_all(&dir);
    }
}
