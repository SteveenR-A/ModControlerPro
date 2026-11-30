#!/usr/bin/env bash
set -euo pipefail

# Instala o actualiza Mod Controler Pro (binario nativo GPUI) desde GitHub Releases.
# No requiere Rust, Cargo ni compilar localmente.
REPO="SteveenR-A/ModControlerPro"
ASSET_NAME="mod-controler-pro-linux-x64.tar.gz"
SHA_ASSET_NAME="mod-controler-pro-linux-x64.tar.gz.sha256"

PREFIX="$HOME/.local"
MODE=install
AUTOUPDATE=true
INSTALL_DEPS=false

while (($#)); do
  case "$1" in
    --prefix)
      [[ $# -ge 2 && "$2" == /* && "$2" != / ]] || {
        echo "--prefix requiere una ruta absoluta distinta de /" >&2
        exit 1
      }
      PREFIX="${2%/}"
      shift 2
      ;;
    --update)
      MODE=update
      shift
      ;;
    --uninstall)
      MODE=uninstall
      shift
      ;;
    --no-autoupdate)
      AUTOUPDATE=false
      shift
      ;;
    --install-deps)
      INSTALL_DEPS=true
      shift
      ;;
    --help|-h)
      cat <<'HELP'
Uso: bash install.sh [--install-deps] [--no-autoupdate] [--update|--uninstall] [--prefix RUTA]

Comandos tras instalar:
  modcontroler-pro              Abre Mod Controler Pro
  modcontroler-pro --version    Muestra la versión instalada
  modcontroler-pro update       Actualiza desde GitHub Releases (o usa: mcp-update)
  modcontroler-pro uninstall    Desinstala el programa conservando mods y recetas
  mcp-update                    Actualiza Mod Controler Pro al último release
HELP
      exit 0
      ;;
    *)
      echo "Opción desconocida: $1" >&2
      exit 1
      ;;
  esac
done

[[ "$(uname -s)" == Linux && "$(uname -m)" == x86_64 ]] || {
  echo "Este paquete requiere Linux x86_64." >&2
  exit 1
}
[[ "$PREFIX" != *['\"`$%']* && "$PREFIX" != *$'\n'* && "$PREFIX" != *$'\r'* ]] || {
  echo "Ruta de instalación no admitida." >&2
  exit 1
}

ROOT="$PREFIX/share/modcontroler-pro"
UNIT_DIR="${XDG_CONFIG_HOME:-$HOME/.config}/systemd/user"
DATA_DIR="${XDG_DATA_HOME:-$HOME/.local/share}"
[[ "$PREFIX" == "$HOME/.local" ]] || {
  UNIT_DIR="$ROOT/systemd"
  AUTOUPDATE=false
}

if [[ "$MODE" == uninstall ]]; then
  if [[ "$PREFIX" == "$HOME/.local" ]] && command -v systemctl >/dev/null 2>&1; then
    systemctl --user disable --now mcp-update.timer >/dev/null 2>&1 || true
    systemctl --user stop modcontroler-pro.service >/dev/null 2>&1 || true
  fi
  rm -f "$UNIT_DIR/mcp-update.service" "$UNIT_DIR/mcp-update.timer"
  rm -f "$PREFIX/bin/modcontroler-pro" "$PREFIX/bin/mcp-update" "$DATA_DIR/applications/modcontroler-pro.desktop"
  rm -rf -- "$ROOT"
  if [[ "$PREFIX" == "$HOME/.local" ]] && command -v systemctl >/dev/null 2>&1; then
    systemctl --user daemon-reload >/dev/null 2>&1 || true
  fi
  echo "Mod Controler Pro desinstalado. Se conservaron tus bibliotecas de mods, perfiles y recetas en $DATA_DIR/ModControlerPro."
  exit 0
fi

if ! getconf GNU_LIBC_VERSION >/dev/null 2>&1; then
  echo "Este paquete requiere glibc; musl no está soportado." >&2
  exit 1
fi

if [[ "$INSTALL_DEPS" == true && "$MODE" != update ]]; then
  DISTRO_FAMILY=""
  if [[ -r /etc/os-release ]]; then
    . /etc/os-release
    case " ${ID:-} ${ID_LIKE:-} " in
      *' arch '*) DISTRO_FAMILY=arch ;;
      *' debian '*) DISTRO_FAMILY=debian ;;
      *' fedora '*) DISTRO_FAMILY=fedora ;;
    esac
  fi
  ADMIN=()
  [[ "$EUID" == 0 ]] || ADMIN=(sudo)
  if [[ "$DISTRO_FAMILY" == arch ]]; then
    "${ADMIN[@]}" pacman -S --needed ca-certificates curl python tar coreutils util-linux libxkbcommon libxkbcommon-x11 wayland vulkan-icd-loader libxcb fontconfig freetype2 xdg-utils
  elif [[ "$DISTRO_FAMILY" == debian ]]; then
    "${ADMIN[@]}" apt-get update
    "${ADMIN[@]}" apt-get install -y ca-certificates curl python3 tar coreutils util-linux libxkbcommon0 libxkbcommon-x11-0 libwayland-client0 libvulkan1 libxcb1 libfontconfig1 libfreetype6 xdg-utils
  elif [[ "$DISTRO_FAMILY" == fedora ]]; then
    "${ADMIN[@]}" dnf install -y ca-certificates curl python3 tar coreutils util-linux libxkbcommon libxkbcommon-x11 wayland-client vulkan-loader libxcb fontconfig freetype xdg-utils
  else
    echo "Instala curl, python3, libxkbcommon, wayland/xcb, vulkan-loader, fontconfig y xdg-utils con el gestor de tu distro." >&2
  fi
fi

for command_name in curl python3 sha256sum flock; do
  command -v "$command_name" >/dev/null 2>&1 || {
    echo "Falta '$command_name'. Ejecuta de nuevo con --install-deps." >&2
    exit 1
  }
done

mkdir -p "$ROOT"
exec 9>"$ROOT/install.lock"
flock -n 9 || {
  echo "Hay otra instalación o actualización de Mod Controler Pro en curso." >&2
  exit 1
}

TEMP_DIR=$(mktemp -d "$ROOT/.install.XXXXXX")
trap 'rm -rf -- "$TEMP_DIR"' EXIT

curl --fail --silent --show-error --location --proto '=https' --proto-redir '=https' --tlsv1.2 \
  --connect-timeout 15 --max-time 60 \
  -H "Accept: application/vnd.github+json" \
  -H "User-Agent: ModControlerPro-Updater" \
  "https://api.github.com/repos/$REPO/releases/latest" -o "$TEMP_DIR/release.json"

python3 - "$TEMP_DIR/release.json" "$ROOT/current" "$ASSET_NAME" "$SHA_ASSET_NAME" "$REPO" > "$TEMP_DIR/package" <<'PY'
import json, re, sys
from pathlib import Path
from urllib.parse import urlsplit

release = json.loads(Path(sys.argv[1]).read_text(encoding="utf-8"))
installed = Path(sys.argv[2])
asset_name = sys.argv[3]
sha_asset_name = sys.argv[4]
repo = sys.argv[5]

raw_tag = release.get("tag_name", "")
if not re.fullmatch(r"v?\d+\.\d+\.\d+", raw_tag):
    raise SystemExit(f"Versión no válida en GitHub Release: {raw_tag!r}")
version = "v" + raw_tag.removeprefix("v")

if installed.is_symlink():
    def parts(v):
        return tuple(map(int, v.strip().removeprefix("v").split(".")))
    installed_version = installed.readlink().name
    if re.fullmatch(r"v\d+\.\d+\.\d+", installed_version) and parts(version) <= parts(installed_version):
        print("current")
        raise SystemExit(0)

assets = release.get("assets", [])
asset = next((a for a in assets if a.get("name") == asset_name), None)
if not asset:
    raise SystemExit(f"No se encontró el paquete {asset_name} en el release {version}.")

dl_url = asset.get("browser_download_url", "")
u = urlsplit(dl_url)
expected_prefix = f"/{repo}/releases/download/{raw_tag}/{asset_name}"
if u.scheme != "https" or u.hostname != "github.com" or u.path != expected_prefix:
    raise SystemExit(f"Origen del paquete no esperado: {dl_url}")

size = asset.get("size", 0)
if type(size) is not int or not (0 < size <= 256 * 1024 * 1024):
    raise SystemExit("Tamaño de paquete no válido")

digest = asset.get("digest") or ""
sha256_hex = digest[7:] if re.fullmatch(r"sha256:[a-f0-9]{64}", digest) else ""
sha_url = ""
if not sha256_hex:
    sha_asset = next((a for a in assets if a.get("name") == sha_asset_name), None)
    if sha_asset:
        su = urlsplit(sha_asset.get("browser_download_url", ""))
        if su.scheme == "https" and su.hostname == "github.com":
            sha_url = sha_asset["browser_download_url"]

print(version, dl_url, size, sha256_hex, sha_url, sep="\n")
PY

mapfile -t PACKAGE < "$TEMP_DIR/package"
if [[ "${PACKAGE[0]}" == "current" ]]; then
  echo "Mod Controler Pro ya está en la última versión."
  exit 0
fi

VERSION="${PACKAGE[0]}"
DL_URL="${PACKAGE[1]}"
EXPECTED_SIZE="${PACKAGE[2]}"
SHA256_HEX="${PACKAGE[3]:-}"
SHA_URL="${PACKAGE[4]:-}"

echo "Descargando Mod Controler Pro $VERSION..."
curl --fail --silent --show-error --location --proto '=https' --proto-redir '=https' --tlsv1.2 \
  --connect-timeout 15 --max-time 600 --max-filesize "$EXPECTED_SIZE" \
  "$DL_URL" -o "$TEMP_DIR/package.tar.gz"

ACTUAL_SIZE="$(stat -c %s "$TEMP_DIR/package.tar.gz")"
[[ "$ACTUAL_SIZE" == "$EXPECTED_SIZE" ]] || {
  echo "Descarga incompleta ($ACTUAL_SIZE != $EXPECTED_SIZE)." >&2
  exit 1
}

if [[ -z "$SHA256_HEX" && -n "$SHA_URL" ]]; then
  curl --fail --silent --show-error --location --proto '=https' --proto-redir '=https' --tlsv1.2 \
    --connect-timeout 15 --max-time 60 "$SHA_URL" -o "$TEMP_DIR/package.sha256"
  SHA256_HEX="$(awk '{print $1}' "$TEMP_DIR/package.sha256" | tr -d '\r\n')"
fi

if [[ -n "$SHA256_HEX" ]]; then
  printf '%s  %s\n' "$SHA256_HEX" "$TEMP_DIR/package.tar.gz" | sha256sum --check --status
fi

mkdir -p "$TEMP_DIR/release"
python3 - "$TEMP_DIR/package.tar.gz" "$TEMP_DIR/release" <<'PY'
import sys, tarfile
from pathlib import Path

allowed_files = {
    "mod-controler-pro",
    "run-installed-linux.sh",
    "update.sh",
    "icons/32x32.png",
    "icons/64x64.png",
    "icons/128x128.png",
    "icons/icon.png",
}
dest_root = Path(sys.argv[2]).resolve()
found = set()

with tarfile.open(sys.argv[1], "r:gz") as archive:
    for member in archive.getmembers():
        clean = member.name.lstrip("./")
        if not clean or member.isdir():
            continue
        if member.issym() or member.islnk() or not member.isfile():
            raise SystemExit(f"Entrada no permitida en el archivo: {member.name}")
        if clean not in allowed_files:
            raise SystemExit(f"Archivo inesperado en el paquete: {clean}")
        if not (0 < member.size <= 256 * 1024 * 1024):
            raise SystemExit(f"Tamaño inválido en {clean}")
        target = (dest_root / clean).resolve()
        if dest_root not in target.parents:
            raise SystemExit(f"Ruta fuera de destino: {clean}")
        target.parent.mkdir(parents=True, exist_ok=True)
        with archive.extractfile(member) as src:
            target.write_bytes(src.read())
        found.add(clean)

missing = allowed_files - found
if missing:
    raise SystemExit(f"Faltan archivos en el paquete: {sorted(missing)}")
PY

chmod 755 "$TEMP_DIR/release/mod-controler-pro" "$TEMP_DIR/release/run-installed-linux.sh" "$TEMP_DIR/release/update.sh"

LINKER_OUTPUT="$(ldd "$TEMP_DIR/release/mod-controler-pro" 2>&1 || true)"
if [[ "$LINKER_OUTPUT" == *'not found'* ]]; then
  echo "Faltan bibliotecas del sistema para ejecutar Mod Controler Pro. Ejecuta con --install-deps; se conserva la versión anterior." >&2
  exit 1
fi

if [[ "$PREFIX" == "$HOME/.local" ]] && command -v systemctl >/dev/null 2>&1; then
  systemctl --user stop modcontroler-pro.service >/dev/null 2>&1 || true
fi

mkdir -p "$ROOT/releases" "$PREFIX/bin" "$DATA_DIR/applications"
if [[ -e "$ROOT/releases/$VERSION" ]]; then
  rm -rf -- "$ROOT/releases/$VERSION"
fi
mv "$TEMP_DIR/release" "$ROOT/releases/$VERSION"

PREVIOUS="$(readlink "$ROOT/current" || true)"
ln -s "releases/$VERSION" "$TEMP_DIR/current"
mv -Tf "$TEMP_DIR/current" "$ROOT/current"
if [[ -n "$PREVIOUS" && "$PREVIOUS" != "releases/$VERSION" ]]; then
  ln -s "$PREVIOUS" "$TEMP_DIR/previous"
  mv -Tf "$TEMP_DIR/previous" "$ROOT/previous"
fi

printf '#!/usr/bin/env bash\nROOT=%q\nPREFIX=%q\n' "$ROOT" "$PREFIX" > "$TEMP_DIR/modcontroler-pro"
cat >> "$TEMP_DIR/modcontroler-pro" <<'LAUNCHER'
set -euo pipefail
case "${1:-}" in
  --version|-V|version)
    printf 'Mod Controler Pro %s\n' "$(basename "$(readlink "$ROOT/current")")"
    ;;
  update)
    shift
    exec bash "$ROOT/update.sh" --prefix "$PREFIX" --update "$@"
    ;;
  uninstall)
    shift
    exec bash "$ROOT/update.sh" --prefix "$PREFIX" --uninstall "$@"
    ;;
  --help|-h)
    echo "Uso: modcontroler-pro [--version | update | uninstall]. Sin argumentos abre la aplicación."
    ;;
  *)
    exec bash "$ROOT/current/run-installed-linux.sh" "$@"
    ;;
esac
LAUNCHER
install -m 755 "$TEMP_DIR/modcontroler-pro" "$PREFIX/bin/modcontroler-pro"

install -m 755 "$ROOT/current/update.sh" "$TEMP_DIR/updater"
mv -Tf "$TEMP_DIR/updater" "$ROOT/update.sh"

printf '#!/usr/bin/env bash\nexec bash %q --prefix %q --update "$@"\n' "$ROOT/update.sh" "$PREFIX" > "$TEMP_DIR/mcp-update"
install -m 755 "$TEMP_DIR/mcp-update" "$PREFIX/bin/mcp-update"

for size in 32x32 64x64 128x128; do
  install -Dm644 "$ROOT/current/icons/$size.png" "$DATA_DIR/icons/hicolor/$size/apps/modcontroler-pro.png"
done
install -Dm644 "$ROOT/current/icons/icon.png" "$DATA_DIR/icons/hicolor/512x512/apps/modcontroler-pro.png"

cat > "$DATA_DIR/applications/modcontroler-pro.desktop" <<DESKTOP
[Desktop Entry]
Name=Mod Controler Pro
Comment=Gestor de mods universal nativo en Rust (GPUI)
Exec="$PREFIX/bin/modcontroler-pro" %u
Icon=modcontroler-pro
Terminal=false
Type=Application
Categories=Game;
MimeType=x-scheme-handler/nxm;
StartupWMClass=mod-controler-pro
Keywords=mods;steam;nier;silksong;stellarblade;gpui;nexus;
DESKTOP
chmod 644 "$DATA_DIR/applications/modcontroler-pro.desktop"

if command -v xdg-mime >/dev/null 2>&1; then
  xdg-mime default modcontroler-pro.desktop x-scheme-handler/nxm >/dev/null 2>&1 || true
fi
if command -v update-desktop-database >/dev/null 2>&1; then
  update-desktop-database "$DATA_DIR/applications" >/dev/null 2>&1 || true
fi
if command -v gtk-update-icon-cache >/dev/null 2>&1; then
  gtk-update-icon-cache -f -t "$DATA_DIR/icons/hicolor" >/dev/null 2>&1 || true
fi

if [[ "$AUTOUPDATE" == true && "$MODE" != update ]]; then
  mkdir -p "$UNIT_DIR"
  cat > "$UNIT_DIR/mcp-update.service" <<UNIT
[Unit]
Description=Actualizar Mod Controler Pro desde GitHub Releases
[Service]
Type=oneshot
ExecStart=/bin/bash "$ROOT/update.sh" --update
UNIT
  cat > "$UNIT_DIR/mcp-update.timer" <<'UNIT'
[Unit]
Description=Comprobar actualizaciones de Mod Controler Pro cada día
[Timer]
OnCalendar=daily
RandomizedDelaySec=1h
Persistent=true
[Install]
WantedBy=timers.target
UNIT
  if command -v systemctl >/dev/null 2>&1 && systemctl --user daemon-reload && systemctl --user enable --now mcp-update.timer; then
    echo "Actualizaciones automáticas diarias activadas (mcp-update.timer)."
  else
    echo "Usa 'mcp-update' para actualizar manualmente cuando haya una nueva versión." >&2
  fi
fi

# Mantener la versión actual y una versión anterior.
for directory in "$ROOT"/releases/v*; do
  [[ "$directory" == "$ROOT/releases/$VERSION" || "$directory" == "$ROOT/$PREVIOUS" ]] && continue
  [[ -d "$directory" && ! -L "$directory" ]] && rm -rf -- "$directory"
done

if [[ "$PREFIX" == "$HOME/.local" && ":$PATH:" != *":$PREFIX/bin:"* ]]; then
  PATH_LINE='export PATH="$HOME/.local/bin:$PATH"'
  for profile in "$HOME/.profile" "$HOME/.bashrc" "$HOME/.zshrc"; do
    if [[ -f "$profile" ]] && ! grep -Fqx "$PATH_LINE" "$profile" 2>/dev/null; then
      printf '\n# Mod Controler Pro: comandos de usuario\n%s\n' "$PATH_LINE" >> "$profile"
    fi
  done
  echo 'Abre otra terminal o ejecuta: export PATH="$HOME/.local/bin:$PATH"'
fi

echo "Mod Controler Pro $VERSION instalado correctamente."
echo "Comandos disponibles: modcontroler-pro | mcp-update"
