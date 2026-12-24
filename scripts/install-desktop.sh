#!/usr/bin/env bash
set -euo pipefail

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
BIN_PATH="$REPO_ROOT/target/release/codeinpp"

if [[ ! -x "$BIN_PATH" ]]; then
    echo "Building Codein++ in release mode..."
    cargo build --release --manifest-path "$REPO_ROOT/Cargo.toml"
fi

ICON_DIR="${XDG_DATA_HOME:-$HOME/.local/share}/icons/hicolor/scalable/apps"
APP_DIR="${XDG_DATA_HOME:-$HOME/.local/share}/applications"

mkdir -p "$ICON_DIR" "$APP_DIR"
cp "$REPO_ROOT/assets/dev.codeinpp.IDE.svg" "$ICON_DIR/dev.codeinpp.IDE.svg"
sed "s|^Exec=.*|Exec=$BIN_PATH|" "$REPO_ROOT/assets/dev.codeinpp.IDE.desktop" \
    > "$APP_DIR/dev.codeinpp.IDE.desktop"

if command -v gtk-update-icon-cache >/dev/null 2>&1; then
    gtk-update-icon-cache -f -t "${XDG_DATA_HOME:-$HOME/.local/share}/icons/hicolor" >/dev/null 2>&1 || true
fi
if command -v update-desktop-database >/dev/null 2>&1; then
    update-desktop-database "$APP_DIR" >/dev/null 2>&1 || true
fi

echo "Installed Codein++ icon and desktop launcher!"
echo "  Icon:     $ICON_DIR/dev.codeinpp.IDE.svg"
echo "  Launcher: $APP_DIR/dev.codeinpp.IDE.desktop"
