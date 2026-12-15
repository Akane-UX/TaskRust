#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
BIN_SRC="$ROOT/target/release/taskrust"

if [[ ! -x "$BIN_SRC" ]]; then
    echo "Building TaskRust-X01 (release)..."
    cargo build --manifest-path "$ROOT/Cargo.toml" --release
fi

mkdir -p "$HOME/.local/bin" "$HOME/.local/share/applications"
install -m 755 "$BIN_SRC" "$HOME/.local/bin/taskrust"
install -m 644 "$ROOT/assets/taskrust.desktop" "$HOME/.local/share/applications/taskrust.desktop"

echo "Installed: $HOME/.local/bin/taskrust"
echo "Desktop entry: $HOME/.local/share/applications/taskrust.desktop"
echo ""
echo "Tip (Hyprland Ctrl+Alt+Del optional binding):"
echo '  bind = CTRL ALT, Delete, exec, taskrust'
