#!/usr/bin/env bash
set -euo pipefail
task_root="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd)"
task_no_build=false
case "${1:-}" in
  --no-build) task_no_build=true ;;
  --help|-h)
    echo "Uso: $0 [--no-build]"
    echo "Instala Mod Controler Pro (GPUI nativo) para el usuario actual, conservando biblioteca y configuración."
    exit 0 ;;
  "") ;;
  *) echo "Opción desconocida: $1" >&2; exit 1 ;;
esac
[[ $# -le 1 ]] || { echo "Demasiados argumentos." >&2; exit 1; }
[[ "$(uname -s)" == Linux ]] || { echo "Este instalador requiere Linux." >&2; exit 1; }
cd -- "$task_root"
task_release=""
if [[ "$task_no_build" == true ]] && [[ -x "$task_root/mod-controler-pro" ]]; then
  task_release="$task_root/mod-controler-pro"
else
  if [[ "$task_no_build" == false ]]; then
    cargo build --release -p mcp-gpui
  fi
  task_target="${CARGO_TARGET_DIR:-$task_root/target}"
  task_release="$task_target/${CARGO_BUILD_TARGET:+$CARGO_BUILD_TARGET/}release/mcp-gpui"
fi
[[ -x "$task_release" ]] || { echo "No se encontró el ejecutable release: $task_release" >&2; exit 1; }
task_lib="$HOME/.local/lib/modcontroler-pro"
task_bin="$HOME/.local/bin"
task_data="${XDG_DATA_HOME:-$HOME/.local/share}"
if [[ "$task_bin" == *['\\"`$%']* || "$task_bin" == *$'\n'* ]]; then
  echo "La ruta de instalación contiene caracteres no admitidos por el acceso de escritorio." >&2
  exit 1
fi
mkdir -p -- "$task_lib" "$task_bin" "$task_data/applications"
task_temp="$(mktemp "$task_lib/.mod-controler-pro.XXXXXX")"
trap 'rm -f -- "$task_temp"' EXIT
install -m755 -- "$task_release" "$task_temp"
if command -v strip >/dev/null; then
  strip --strip-debug "$task_temp"
fi
mv -f -- "$task_temp" "$task_lib/mod-controler-pro"
install -m755 -- scripts/run-installed-linux.sh "$task_lib/launch.sh"
ln -sfn -- "$task_lib/launch.sh" "$task_bin/modcontroler-pro"
for task_size in 32x32 64x64 128x128; do
  install -Dm644 -- "src-tauri/icons/$task_size.png" "$task_data/icons/hicolor/$task_size/apps/modcontroler-pro.png"
done
install -Dm644 -- src-tauri/icons/icon.png "$task_data/icons/hicolor/512x512/apps/modcontroler-pro.png"
cat > "$task_data/applications/modcontroler-pro.desktop" <<EOF
[Desktop Entry]
Name=Mod Controler Pro
Comment=Gestor de mods universal nativo en Rust (GPUI)
Exec="$task_bin/modcontroler-pro" %u
Icon=modcontroler-pro
Terminal=false
Type=Application
Categories=Game;
MimeType=x-scheme-handler/nxm;
StartupWMClass=mod-controler-pro
Keywords=mods;steam;nier;gpui;nexus;
EOF
chmod 644 "$task_data/applications/modcontroler-pro.desktop"
if command -v update-desktop-database >/dev/null; then
  update-desktop-database "$task_data/applications" >/dev/null 2>&1 || true
fi
if command -v gtk-update-icon-cache >/dev/null; then
  gtk-update-icon-cache -f -t "$task_data/icons/hicolor" >/dev/null 2>&1 || true
fi
echo "Mod Controler Pro (GPUI) instalado en $task_lib/mod-controler-pro"
echo "Acceso del menú: $task_data/applications/modcontroler-pro.desktop"
