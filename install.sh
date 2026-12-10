#!/usr/bin/env bash
# Builds Tasks in release mode and installs it for the current user (no sudo).
set -euo pipefail
cd "$(dirname "$0")"

command -v cargo >/dev/null || { echo "Precisa do Rust: https://rustup.rs" >&2; exit 1; }

cargo build --release
install -Dm755 target/release/tasks "$HOME/.local/bin/tasks"
install -Dm644 assets/tasks.svg "$HOME/.local/share/icons/hicolor/scalable/apps/tasks.svg"
install -d "$HOME/.local/share/applications"
cat > "$HOME/.local/share/applications/tasks.desktop" <<DESKTOP
[Desktop Entry]
Type=Application
Name=Tasks
Comment=Cards simples de tarefas
Exec=$HOME/.local/bin/tasks
Icon=tasks
Terminal=false
Categories=Utility;
StartupWMClass=tasks
DESKTOP
gtk-update-icon-cache -q -t "$HOME/.local/share/icons/hicolor" 2>/dev/null || true
update-desktop-database "$HOME/.local/share/applications" 2>/dev/null || true

echo "Instalado. Abra \"Tasks\" pelo menu ou rode: tasks"
