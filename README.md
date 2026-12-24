<div align="center">

<img src="assets/dev.codeinpp.IDE.svg" alt="Codein++ Logo" width="128" height="128" />

# Codein++ (`codeinpp`)

**A fast, modern, native C & C++ IDE for Linux — built with Rust 🦀 + GTK4 🎨**

[![Status](https://img.shields.io/badge/status-beta%20v0.1.0-orange?style=for-the-badge)](.)
[![Language](https://img.shields.io/badge/built%20with-Rust%20%2B%20GTK4-blue?style=for-the-badge&logo=rust)](https://www.rust-lang.org/)
[![Platform](https://img.shields.io/badge/platform-Linux%20(Wayland%20%26%20X11)-2ea44f?style=for-the-badge&logo=linux)](.)
[![Built with Antigravity](https://img.shields.io/badge/AI--Assisted-Google%20Antigravity-blueviolet?style=for-the-badge)](.)
[![License: MIT](https://img.shields.io/badge/license-MIT-yellow?style=for-the-badge)](LICENSE)

*Zero-config friendly for beginners learning C/C++ — full power for everyday development, with zero Electron overhead.*

[✨ Features](#-features) • [🎨 Themes](#-themes--custom-theme-editor) • [⚙️ Settings](#️-configuration--settings) • [⌨️ Shortcuts](#️-keyboard-shortcuts) • [📦 Install](#-installation--building-from-source) • [🚀 Usage](#-quick-start-guide)

</div>

---

> [!WARNING]
> **Beta Software (`v0.1.0-beta`) — Bugs Are Expected!**
>
> Codein++ is an active **beta release**. While all core workflows are working and backed by **54 automated tests**, expect occasional bugs, edge cases, and rough edges. Keep important projects backed up with Git!

> [!NOTE]
> **AI-Assisted Development**
>
> Codein++ was built with **Google Antigravity** using **AI assistance** — architected, directed, tested, and refined to craft a fast, clean, native C/C++ IDE for the Linux desktop.

---

## 🌟 Why Codein++?

Codein++ brings together the best ergonomics from **JetBrains CLion**, **Visual Studio**, and **VS Code** in a lightweight native GTK4 desktop app:

| 🚀 Native Speed | 🎓 Beginner-Friendly | 🔧 Power-User Ready |
| :--- | :--- | :--- |
| Written in **stable Rust + GTK4** (`GtkSourceView 5` + `VTE4`) — instant startup, low RAM, native Wayland & X11 | **Zero-config** compiler detection, ready-to-run **Playground**, Allman starter templates & friendly English error hints | Full control over `gcc`/`clang`, **C99–C++23**, custom flags, `clang-format`, **GDB/MI** debugger, and **`clangd` LSP** |

---

## ✨ Features

### 🧪 Quick Playground
- Instant C / C++ scratchpad in `/tmp/codeinpp-playground` — test ideas in seconds without creating project folders.
- One-click **`C` | `C++`** switcher in the top bar with clean **Allman-style** starter code.
- Distraction-free single-file layout (no unnecessary tab strip or Explorer clutter).
- 🔄 **Reset Template** anytime, or 📁 **Promote to Project...** to turn a snippet into a full project with `codeinpp.json`.
- 🛡️ Auto-cleans temporary files on exit — with a protective prompt (*Promote to Project...* / *Discard & Close* / *Cancel*) if you made edits.

---

### 📂 Project Manager, Templates & Explorer
- 🏠 **Welcome Screen** with *New Project*, *Open Folder*, *Quick Playground*, *Recent Projects*, and quick settings access.
- 🧱 **4 Allman-style project templates**:
  - **C — Single File** (`main.c`) & **C — Structured** (`src/` + `include/`)
  - **C++ — Single File** (`main.cpp`) & **C++ — Structured** (`src/` + `include/`)
- 🎯 **Strict C / C++ separation** in Project mode (no accidental `.cpp` files mixed into `.c` projects).
- 📄 Simple `codeinpp.json` manifest + one-click **Export `CMakeLists.txt`**.
- 🟢 Auto-created **`bin/`** output folder displayed directly in the Explorer with a dedicated executable icon (`>_`).
- 🎨 **Colorful file-type icons** across both the Explorer and Editor tabs (`.c`, `.cpp`, `.h`/`.hpp`, `.json`, `CMakeLists.txt`, `.md`/`.txt`, folders, and binaries).
- 🖱️ **Right-click Context Menu** in Explorer: *Open*, *New File...*, *New Folder...*, *Rename...*, *Delete...*, *Copy Path*, *Open Containing Folder*, and *Refresh Tree*.

---

### 📝 Editor & Ergonomics
- Powered by native **`GtkSourceView 5`** with custom dark XML syntax schemes crafted for every theme.
- Multi-tab workspace, line numbers, current-line highlight, matching brackets, auto-indent, and inline **Find & Replace** (`Ctrl+F` / `Ctrl+H`).
- 🔤 Default font: **`Cascadia Mono 16px`** with programming ligatures **disabled by default** (keeping `->`, `!=`, `<=` crisp and exact — optional toggle in *Editor Font & Zoom*).
- 🔍 **Global IDE Zoom** (`Ctrl+=` / `Ctrl+-` / `Ctrl+0`): scales **both code and the entire interface** (menus, tabs, Explorer, Debug variables, dialogs) proportionally like VS Code.
- 💾 **Unsaved Changes Protection**: asks *Save All & Close* / *Discard & Close* / *Cancel* before exiting when modified files haven't been saved.

---

### 🪄 Code Formatting (`clang-format`)
- Asynchronous background formatting that preserves **cursor position** and **single-step Undo (`Ctrl+Z`)**.
- Supports the Visual Studio chord **`Ctrl+K, Ctrl+D`**, **`Ctrl+Shift+I`**, and optional **Format on Save**.
- Graphical + raw YAML **Formatting Settings** dialog, local `.clang-format` priority toggle, and one-click **Reset to Codein++ Default**.

<details>
<summary>📋 <b>View Built-in Codein++ Default <code>clang-format</code> Style</b></summary>

```yaml
BasedOnStyle: Microsoft
MaxEmptyLinesToKeep: 3
PointerAlignment: Right
ReferenceAlignment: Pointer
AllowShortIfStatementsOnASingleLine: WithoutElse
IndentCaseLabels: true
IndentCaseBlocks: true
```

</details>

---

### 🛠️ Build System, Execution & Separated Diagnostics
- Auto-detects **`gcc`**, **`g++`**, **`clang`**, **`clang++`**, **`gdb`**, **`clang-format`**, and **`clangd`**.
- Supported language standards: **`C99`**, **`C11`**, **`C17`**, **`C23`**, **`C++17`**, **`C++20`**, **`C++23`**.
- Ready-to-use compiler flag presets:
  - 🛡️ **Beginner / Safe:** `-Wall -Wextra -Wpedantic -g -O0`
  - ⚙️ **Standard:** `-Wall -Wextra -g3`
  - ⚡ **Optimized:** `-O2 -DNDEBUG`
  - ✏️ **Custom:** full manual flags + runtime arguments (`argv`)
- Runs asynchronously off the UI thread with instant **Stop (`Shift+F5`)** cancellation.
- 🔴 **Errors** and 🟡 **Warnings** live in **separate bottom tabs** (keeping GCC/Clang `note:` messages paired with their parent error/warning), with clickable jump-to-`file:line:column`, wavy inline editor underlines, and toggleable beginner tips.

---

### 💻 Embedded VTE4 Terminal & External Terminal Support
- Built-in interactive **VTE4 Terminal** supporting `scanf`, `std::cin`, and full 16-color ANSI themes — with clean binary execution (zero ugly shell wrapper commands printed!).
- 🖱️ **Right-click Context Menu** (*Copy*, *Paste*, *Select All*, *Clear Terminal*, *Restart Shell*) + `Ctrl+Shift+C` / `Ctrl+Shift+V`.
- 🪟 **Optional External Terminal** (embedded terminal stays the default): auto-detects `ptyxis`, `gnome-terminal`, `kgx`, `konsole`, `xfce4-terminal`, `alacritty`, `kitty`, `wezterm`, `foot`, `tilix`, `mate-terminal`, `terminator`, `xterm`, or any custom command.

---

### 🐞 Visual Debugger (`GDB/MI`)
- Click the **Ladybug** button in the top bar to build with debug info and launch an asynchronous `gdb --interpreter=mi2` session.
- 🔴 **Visual Gutter Breakpoints**: click the left margin or press **`F9`** (synced live with GDB; auto-stops at `main` if none are set) + golden active-line pointer arrow.
- 🧭 **VS Code-style `RUN AND DEBUG` Sidebar** (automatically replaces `EXPLORER` during debugging and restores cleanly on exit):
  - **VARIABLES → Locals** with vivid type-colored values (numbers/hex, strings, booleans/null, structs).
  - **WATCH** with inline `+` header action for live C/C++ expression evaluation.
  - **CALL STACK** with clickable frames, short filenames, and line badges.
  - **BREAKPOINTS** with click-to-jump and one-click removal.
- 🎛️ **Centered Compact Floating Debug Controls**: *Continue (`F5`)*, *Step Over (`F10`)*, *Step Into (`F11`)*, *Step Out (`Shift+F11`)*, *Restart*, and *Stop (`Shift+F5`)*.
- ⚡ **Live Line-by-Line Output While Stepping**: connects GDB's inferior to a real Linux PTY inside the embedded **Terminal** tab (`-inferior-tty-set`), so every `printf` / `std::cout` prints immediately on each step and `scanf` / `std::cin` works interactively mid-debug!
- 💬 Dedicated **Debug Console** tab for direct GDB commands (`p var`, `bt`, `x/4wx ptr`, etc.).

---

### 🧠 Language Server Intelligence (`clangd` LSP)
- Lightweight, zero-extra-crate async **JSON-RPC 2.0** client passing standards, include folders, and warning flags automatically via `fallbackFlags` (while respecting any project-local `compile_commands.json`).
- 🔴 **Live Inline Diagnostics**: real-time errors & warnings as you type, with configurable **Error Parsing Delay**.
- ✨ **Auto-Complete**: triggers automatically while typing identifiers and after `.`, `->`, `::`, or via **`Ctrl+Space`**.
- 🌈 **Syntax-Colored Hover (`Alt + Mouse Hover` or `Ctrl+Shift+H`)**: richly highlighted symbol kind, type, value, parameters, and C/C++ declaration markup.
- 🔗 **Symbol Links & Go to Definition (`Ctrl+Hover` / `Ctrl+Click` or `F12`)**: holding `Ctrl` highlights symbols as clickable blue underlined links; clicking or pressing `F12` jumps straight to the definition.
- 🧰 **Guided One-Click Installer**: works cleanly without `clangd` and detects `dnf`, `apt`, `pacman`, or `zypper` to install missing tools directly inside the embedded terminal.

---

## 🎨 Themes & Custom Theme Editor

Codein++ includes **9 built-in Dark Mode themes**, each with matching GTK4 CSS, custom `GtkSourceView 5` XML syntax highlighting, and a synchronized 16-color VTE4 terminal palette:

| Theme | Aesthetic |
| :--- | :--- |
| 🌑 **Codein Dark** *(default)* | JetBrains New UI / Darcula inspired neutral dark |
| 💙 **Visual Studio Dark** | Classic VS Dark+ with iconic `#007ACC` blue status bar |
| 🌌 **Midnight Slate** | Deep navy blue with vivid sky-cyan `#38BDF8` accents |
| ♿ **High Contrast Dark** | Pure `#000000` canvas with `#FFD60A` focus contrast for accessibility |
| 🧛 **Dracula** | Iconic purple, pink, and vibrant green dark palette |
| ☕ **Catppuccin Mocha** | Cozy pastel dark theme with soft mauve & peach tones |
| ❄️ **Nord** | Calm arctic blue-slate palette |
| 🍂 **Gruvbox Dark** | Warm retro earth-toned palette with orange/gold accents |
| 🌃 **Tokyo Night** | Deep indigo night theme with electric blue & neon accents |

### 🖌️ Custom Theme Editor
Open **Settings & Appearance (⚙) → Appearance → Custom Theme Editor...** to design your own look:
- Start from any of the **9 built-in themes** with one click.
- Pick **8 Interface Colors** & **7 Code Syntax Colors** using visual color pickers or `#RRGGBB` hex inputs.
- **Save & Apply** live (saves JSON to `~/.config/codeinpp/themes/` and generates a live GtkSourceView XML scheme).
- **Import / Export JSON** to back up or share themes with others!

---

## ⚙️ Configuration & Settings

Every preference is accessible from the top-right **Settings & Appearance (⚙)** menu:

| Menu / Dialog | What You Can Customize |
| :--- | :--- |
| 🎨 **Color Theme** | Switch between the 9 built-in dark themes and all saved custom themes |
| 🖌️ **Custom Theme Editor...** | Create, edit, delete, import, and export custom themes |
| 🔤 **Editor Font & Zoom...** | Monospace font family, size (`9–28px`), programming ligatures, live ASCII preview |
| ⏱️ **Error Parsing Delay** | Quick menu presets (`150 ms`, `300 ms`, `600 ms`, `1000 ms`, `2000 ms`) for live `clangd` diagnostics |
| 🧠 **LSP & clangd Settings...** | Toggle LSP master switch, auto-complete on type, `Alt+Hover` (+ delay), `Ctrl+Hover` links, live diagnostics (+ delay), `clangd` path, `--background-index`, `--clang-tidy`, `--header-insertion`, `--completion-style`, extra CLI flags, Restart/Install |
| 🪄 **Formatting Settings...** | Graphical `clang-format` rules, raw YAML override, *Format on Save*, local `.clang-format` priority, Reset to Default |
| 🛠️ **Build & Toolchain Settings...** | Compiler (`Auto`/`GCC`/`Clang`), C/C++ standard, preset, extra flags, `argv` arguments, **External Terminal** toggle & custom command, beginner hints, and **Toolchain & Dependencies** installer |

<details>
<summary>📁 <b>Configuration & Data Paths</b></summary>

| Path | Description |
| :--- | :--- |
| `~/.config/codeinpp/settings.json` | Global IDE settings (theme, font/zoom, recents, build, format & LSP config) |
| `~/.config/codeinpp/themes/*.json` | Saved custom JSON themes |
| `~/.local/share/codeinpp/styles/*.xml` | Generated `GtkSourceView 5` XML syntax schemes |
| `~/.local/share/codeinpp/icons/` | Bundled SVG UI, ladybug, gutter & file-type icons |
| `<project>/codeinpp.json` | Per-project manifest (language, entry point, include dirs, build config) |
| `<project>/bin/<name>` | Compiled project executable |
| `/tmp/codeinpp-playground/` | Temporary Playground workspace (cleaned up on exit) |

</details>

---

## ⌨️ Keyboard Shortcuts

| Category | Shortcut | Action |
| :--- | :--- | :--- |
| **📁 Files & Layout** | `Ctrl+N` / `Ctrl+O` | New Tab / Open File |
| | `Ctrl+S` / `Ctrl+Shift+S` | Save (*+ Format on Save*) / Save As |
| | `Ctrl+W` | Close Active Tab |
| | `Ctrl+B` / `Ctrl+J` | Toggle Left Sidebar / Bottom Panel |
| **📝 Edit & Zoom** | `Ctrl+F` / `Ctrl+H` | Find / Find & Replace |
| | `Ctrl+K, Ctrl+D` or `Ctrl+Shift+I` | Format Document (`clang-format`) |
| | `Ctrl+=` / `Ctrl+-` / `Ctrl+0` | Zoom In / Zoom Out / Reset Zoom (Code + UI) |
| **🧠 LSP (`clangd`)** | `Ctrl+Space` | Trigger Autocomplete *(also automatic on type & `.`, `->`, `::`)* |
| | `Alt + Hover` / `Ctrl+Shift+H` | Show syntax-colored Hover docs |
| | `Ctrl + Hover` | Highlight symbol as clickable link |
| | `F12` or `Ctrl + Click` | Go to Definition |
| **🛠️ Build & Debug** | `Ctrl+Shift+B` | Build |
| | `F5` / `Shift+F5` | Build & Run *(or Continue in Debug)* / Stop |
| | `F9` | Toggle Breakpoint on current line |
| | `F10` / `F11` / `Shift+F11` | Step Over / Step Into / Step Out |
| **💻 Terminal** | `Ctrl+Shift+C` / `Ctrl+Shift+V` | Copy / Paste in embedded terminal |

---

## 📦 Installation & Building from Source

### 1. System Prerequisites

Install **Rust (stable)**, **GTK4 / GtkSourceView 5 / VTE4** development headers, and your preferred C/C++ tools:

<details open>
<summary>🎩 <b>Fedora / RHEL</b></summary>

```bash
sudo dnf install -y rust cargo pkg-config \
  gtk4-devel gtksourceview5-devel vte291-gtk4-devel \
  gcc gcc-c++ gdb clang-tools-extra
```

</details>

<details>
<summary>🟠 <b>Ubuntu / Debian</b></summary>

```bash
sudo apt update && sudo apt install -y cargo pkg-config \
  libgtk-4-dev libgtksourceview-5-dev libvte-2.91-gtk4-dev \
  gcc g++ gdb clang-format clangd
```

</details>

<details>
<summary>🔵 <b>Arch Linux</b></summary>

```bash
sudo pacman -S --needed rust pkgconf \
  gtk4 gtksourceview5 vte4 \
  gcc gdb clang
```

</details>

<details>
<summary>🦎 <b>openSUSE</b></summary>

```bash
sudo zypper install -y cargo pkg-config \
  gtk4-devel gtksourceview5-devel vte-devel \
  gcc gcc-c++ gdb clang
```

</details>

> [!TIP]
> `clang`, `clang-format`, `clangd`, and `gdb` are **optional** to launch Codein++. If any tool is missing, the IDE still works cleanly and gives you a one-click **Install in Terminal** button.

### 2. Clone & Run

```bash
git clone https://github.com/Neath/codeinpp.git
cd codeinpp
cargo run
```

### 3. Build an Optimized Release Binary

```bash
cargo build --release
```

Binary output locations:
- 🚀 **Release (recommended for daily use):** `./target/release/codeinpp`
- 🧪 **Debug:** `./target/debug/codeinpp`

### 4. Optional: Desktop Launcher & App Icon (GNOME / KDE / Wayland)

Install the official SVG icon and `.desktop` launcher so **Codein++** appears in your Linux Applications menu and dock:

```bash
./scripts/install-desktop.sh
```

### 5. Optional: Install Globally (`~/.cargo/bin`)

Run `codeinpp` directly from any terminal folder:

```bash
cargo install --path .
```

---

## 🚀 Quick Start Guide

1. **🧪 Test a quick idea:** Open Codein++ → click **Quick Playground** → toggle **C** or **C++** → press **`F5`** to compile and run immediately!
2. **📂 Start a real project:** Click **New Project** → pick a template → Codein++ creates `codeinpp.json`, Allman-formatted starter files, and the visible **`bin/`** output folder.
3. **🛠️ Fix errors fast:** Press **`Ctrl+Shift+B`** or **`F5`**. Errors and warnings split neatly into **Errors** and **Warnings** tabs with beginner tips — click any diagnostic to jump straight to the exact line.
4. **🐞 Debug line-by-line:** Click the left editor margin (or press **`F9`**) to place breakpoints → click the **Ladybug** button → step with **`F10`** / **`F11`** while watching live variables update on the left and `printf`/`std::cout` stream line-by-line in the **Terminal**!
5. **🧠 Activate `clangd`:** If the status bar shows **`LSP: Install clangd`**, click it → **Install in Terminal** → enjoy live diagnostics, auto-complete, `Alt+Hover`, and `Ctrl+Click` navigation!

---

## 🏗️ Project Structure

```text
src/
├── main.rs            # Binary entry point
├── lib.rs             # Crate module exports
├── app/               # GTK4 window, 9 themes, Custom Theme Editor, SVG icons, settings, font & chord shortcuts
├── editor/            # Tabbed GtkSourceView 5 editor, breakpoint/debug gutter, inline Find & Replace
├── format/            # clang-format YAML generator, async stdin/stdout runner & Formatting Settings dialog
├── playground/        # Temporary /tmp/codeinpp-playground lifecycle & promote-to-project flow
├── project/           # Welcome Screen, codeinpp.json model, Allman templates, CMake exporter & Project Explorer
├── build/             # Compiler/tool detector, presets/flags, async runner, GCC/Clang parser, hints & Errors/Warnings tabs
├── debug/             # Async GDB/MI2 client, MI2 parser & VS Code-style Run and Debug UI
├── lsp/               # Async clangd JSON-RPC 2.0 client, parsers, LSP settings dialog & syntax-colored popovers
└── terminal/          # Embedded VTE4 terminal, context menu, clean binary runner, debug PTY & external terminal launcher
```

---

## 🧪 Testing & Development

Codein++ includes **54 automated unit and integration tests** covering theme CSS & XML schemes, custom theme persistence, Visual Studio chord shortcuts, `clang-format` YAML rules, Playground lifecycle, C/C++ project templates & CMake export, GCC/Clang/ld diagnostic parsing, beginner hints, GDB/MI2 parsing & live end-to-end debugging against host `gdb`, LSP JSON-RPC framing & parsers, Pango hover syntax highlighting, external terminal launchers, and real VTE4 debug PTY allocation.

```bash
cargo check
cargo clippy -- -D warnings
cargo test
cargo build
```

---

## ⚠️ Known Beta Limitations

Because Codein++ is a **Beta (`v0.1.0-beta`)** AI-assisted project:
- 🐧 **Linux desktop only** (primarily developed and tested on **Fedora Workstation / Wayland** with GTK 4.14+).
- 🧱 Multi-file builds use `codeinpp.json`; complex external CMake/Meson/Makefile build graphs are not yet natively parsed as build backends *(though `CMakeLists.txt` export is built in, and `clangd` automatically honors any existing `compile_commands.json`)*.
- 🐞 Debugging currently uses **GDB** (`gdb --interpreter=mi2`); LLDB support is not implemented yet.
- 🗂️ Closing an individual modified tab (`Ctrl+W`) does not yet prompt separately *(closing the window **does** ask to save all modified tabs)*.
- 🐛 Visual or behavioral edge cases may occur across different desktop environments, icon themes, or custom `clangd` setups — feedback and [bug reports](https://github.com/Neath/codeinpp/issues) are very welcome!

---

## 📜 License

Codein++ is released under the **[MIT License](LICENSE)** © 2026 Neath.
