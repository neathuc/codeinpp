use std::path::{Path, PathBuf};
use std::process::Command;

/// Describes an external developer tool detected on the user's Linux system.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToolInfo {
    pub binary: &'static str,
    pub path: Option<PathBuf>,
    pub version: Option<String>,
}

impl ToolInfo {
    pub fn is_available(&self) -> bool {
        self.path.is_some()
    }
}

/// Supported Linux package managers for guided installation of missing dependencies.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PackageManager {
    Dnf,
    Apt,
    Pacman,
    Zypper,
}

impl PackageManager {
    pub fn detect() -> Option<Self> {
        if find_in_path("dnf").is_some() {
            Some(PackageManager::Dnf)
        } else if find_in_path("apt-get").is_some() || find_in_path("apt").is_some() {
            Some(PackageManager::Apt)
        } else if find_in_path("pacman").is_some() {
            Some(PackageManager::Pacman)
        } else if find_in_path("zypper").is_some() {
            Some(PackageManager::Zypper)
        } else {
            None
        }
    }

    pub fn display_name(self) -> &'static str {
        match self {
            PackageManager::Dnf => "DNF (Fedora/RHEL)",
            PackageManager::Apt => "APT (Debian/Ubuntu)",
            PackageManager::Pacman => "Pacman (Arch Linux)",
            PackageManager::Zypper => "Zypper (openSUSE)",
        }
    }

    /// Builds a ready-to-run shell install command for the requested missing tool binaries.
    pub fn install_command_for_tools(self, missing_tools: &[&str]) -> Option<String> {
        if missing_tools.is_empty() {
            return None;
        }
        let mut packages: Vec<&'static str> = Vec::new();
        for &tool in missing_tools {
            let pkg = match (self, tool) {
                (PackageManager::Dnf, "gcc") => "gcc",
                (PackageManager::Dnf, "g++") => "gcc-c++",
                (PackageManager::Dnf, "clang" | "clang++") => "clang",
                (PackageManager::Dnf, "clang-format" | "clangd") => "clang-tools-extra",
                (PackageManager::Dnf, "gdb") => "gdb",

                (PackageManager::Apt, "gcc") => "gcc",
                (PackageManager::Apt, "g++") => "g++",
                (PackageManager::Apt, "clang" | "clang++") => "clang",
                (PackageManager::Apt, "clang-format") => "clang-format",
                (PackageManager::Apt, "clangd") => "clangd",
                (PackageManager::Apt, "gdb") => "gdb",

                (PackageManager::Pacman, "gcc" | "g++") => "gcc",
                (PackageManager::Pacman, "clang" | "clang++" | "clang-format" | "clangd") => {
                    "clang"
                }
                (PackageManager::Pacman, "gdb") => "gdb",

                (PackageManager::Zypper, "gcc") => "gcc",
                (PackageManager::Zypper, "g++") => "gcc-c++",
                (PackageManager::Zypper, "clang" | "clang++" | "clang-format" | "clangd") => {
                    "clang"
                }
                (PackageManager::Zypper, "gdb") => "gdb",

                _ => continue,
            };
            if !packages.contains(&pkg) {
                packages.push(pkg);
            }
        }

        if packages.is_empty() {
            return None;
        }

        let pkg_list = packages.join(" ");
        let cmd = match self {
            PackageManager::Dnf => format!("sudo dnf install -y {pkg_list}"),
            PackageManager::Apt => format!("sudo apt update && sudo apt install -y {pkg_list}"),
            PackageManager::Pacman => format!("sudo pacman -S --needed {pkg_list}"),
            PackageManager::Zypper => format!("sudo zypper install -y {pkg_list}"),
        };
        Some(cmd)
    }
}

/// Snapshot of all C/C++ compilers and companion tools installed on the host.
#[derive(Debug, Clone)]
pub struct ToolchainInventory {
    pub gcc: ToolInfo,
    pub gxx: ToolInfo,
    pub clang: ToolInfo,
    pub clangxx: ToolInfo,
    pub gdb: ToolInfo,
    pub clang_format: ToolInfo,
    pub clangd: ToolInfo,
    pub package_manager: Option<PackageManager>,
}

impl ToolchainInventory {
    /// Probes the host environment for installed compilers and companion tools.
    pub fn detect() -> Self {
        Self {
            gcc: probe_tool("gcc"),
            gxx: probe_tool("g++"),
            clang: probe_tool("clang"),
            clangxx: probe_tool("clang++"),
            gdb: probe_tool("gdb"),
            clang_format: probe_tool("clang-format"),
            clangd: probe_tool("clangd"),
            package_manager: PackageManager::detect(),
        }
    }

    pub fn has_any_c_compiler(&self) -> bool {
        self.gcc.is_available() || self.clang.is_available()
    }

    pub fn has_any_cpp_compiler(&self) -> bool {
        self.gxx.is_available() || self.clangxx.is_available()
    }

    /// Returns tool binaries that are currently missing from the system.
    pub fn missing_tools(&self) -> Vec<&'static str> {
        let mut missing = Vec::new();
        for tool in [
            &self.gcc,
            &self.gxx,
            &self.clang,
            &self.clangxx,
            &self.gdb,
            &self.clang_format,
            &self.clangd,
        ] {
            if !tool.is_available() {
                missing.push(tool.binary);
            }
        }
        missing
    }

    /// Returns a distro-appropriate shell command to install all missing C/C++ tools.
    pub fn recommended_install_command(&self) -> Option<String> {
        let missing = self.missing_tools();
        self.package_manager?.install_command_for_tools(&missing)
    }

    /// Returns a human-readable multi-line summary of detected tools.
    pub fn summary_lines(&self) -> Vec<(String, bool, String)> {
        [
            (&self.gcc, "C Compiler (GCC)"),
            (&self.gxx, "C++ Compiler (G++)"),
            (&self.clang, "C Compiler (Clang)"),
            (&self.clangxx, "C++ Compiler (Clang++)"),
            (&self.gdb, "Debugger (GDB)"),
            (&self.clang_format, "Code Formatter (clang-format)"),
            (&self.clangd, "Language Server (clangd)"),
        ]
        .into_iter()
        .map(|(tool, label)| {
            let detail = match (&tool.path, &tool.version) {
                (Some(_), Some(ver)) => ver.clone(),
                (Some(path), None) => path.display().to_string(),
                (None, _) => "Not installed".to_string(),
            };
            (label.to_string(), tool.is_available(), detail)
        })
        .collect()
    }
}

fn probe_tool(binary: &'static str) -> ToolInfo {
    let path = find_in_path(binary);
    let version = path.as_deref().and_then(read_tool_version);
    ToolInfo {
        binary,
        path,
        version,
    }
}

fn read_tool_version(path: &Path) -> Option<String> {
    let output = Command::new(path).arg("--version").output().ok()?;
    let stdout = String::from_utf8_lossy(&output.stdout);
    stdout
        .lines()
        .next()
        .map(|line| line.trim().to_string())
        .filter(|line| !line.is_empty())
}

/// Searches `$PATH` for an executable file named `binary`.
pub fn find_in_path(binary: &str) -> Option<PathBuf> {
    let path_var = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&path_var) {
        let candidate = dir.join(binary);
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fedora_dnf_install_command_deduplicates_packages() {
        let cmd = PackageManager::Dnf
            .install_command_for_tools(&["clang", "clang++", "clang-format", "clangd", "gdb"])
            .expect("should build dnf command");
        assert_eq!(cmd, "sudo dnf install -y clang clang-tools-extra gdb");
    }

    #[test]
    fn apt_and_pacman_install_commands_map_correctly() {
        let apt = PackageManager::Apt
            .install_command_for_tools(&["g++", "clang-format", "clangd"])
            .expect("should build apt command");
        assert_eq!(
            apt,
            "sudo apt update && sudo apt install -y g++ clang-format clangd"
        );

        let pacman = PackageManager::Pacman
            .install_command_for_tools(&["gcc", "g++", "clang", "clangd"])
            .expect("should build pacman command");
        assert_eq!(pacman, "sudo pacman -S --needed gcc clang");
    }

    #[test]
    fn empty_missing_list_returns_none() {
        assert_eq!(PackageManager::Dnf.install_command_for_tools(&[]), None);
    }
}
