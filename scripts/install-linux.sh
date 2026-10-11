#!/usr/bin/env bash
set -euo pipefail
task_root="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd)"
task_no_build=false
case "${1:-}" in
  --no-build) task_no_build=true ;;
  --help|-h)
    echo "Uso: $0 [--no-build]"
    echo "Instala Mod Controler Pro para el usuario actual, conservando biblioteca y configuración."
    exit 0 ;;
  "") ;;
  *) echo "Opción desconocida: $1" >&2; exit 1 ;;
esac
[[ $# -le 1 ]] || { echo "Demasiados argumentos." >&2; exit 1; }
[[ "$(uname -s)" == Linux ]] || { echo "Este instalador requiere Linux." >&2; exit 1; }
cd -- "$task_root"
if [[ "$task_no_build" == false ]]; then
  npm run tauri -- build --no-bundle
fi
task_target="$(cargo metadata --manifest-path src-tauri/Cargo.toml --offline --no-deps --format-version 1 |
  node -e 'let data=""; process.stdin.on("data", chunk => data += chunk); process.stdin.on("end", () => process.stdout.write(JSON.parse(data).target_directory));')"
task_release="$task_target/${CARGO_BUILD_TARGET:+$CARGO_BUILD_TARGET/}release/mod-controler-pro"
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
# Retain the build's symbols in target/release; the installed copy needs no debug data.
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
Comment=Gestor de mods para videojuegos
Exec="$task_bin/modcontroler-pro"
Icon=modcontroler-pro
Terminal=false
Type=Application
Categories=Game;
StartupWMClass=mod-controler-pro
Keywords=mods;steam;nier;
EOF
chmod 644 "$task_data/applications/modcontroler-pro.desktop"
if command -v update-desktop-database >/dev/null; then
  update-desktop-database "$task_data/applications" >/dev/null 2>&1 || true
fi
if command -v gtk-update-icon-cache >/dev/null; then
  gtk-update-icon-cache -f -t "$task_data/icons/hicolor" >/dev/null 2>&1 || true
fi
echo "Mod Controler Pro instalado en $task_lib/mod-controler-pro"
echo "Acceso del menú: $task_data/applications/modcontroler-pro.desktop"
