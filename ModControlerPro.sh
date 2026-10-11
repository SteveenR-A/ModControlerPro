#!/usr/bin/env bash
set -euo pipefail
cd -- "$(dirname -- "${BASH_SOURCE[0]}")"
task_root="$PWD"
task_mode="native"
if [[ "${1:-}" == "--dev" ]]; then
  task_mode="dev"
  shift
fi
if [[ "$task_mode" == "dev" ]]; then
  [[ -d node_modules ]] || npm ci
  task_command=(npm run tauri dev "$@")
else
  task_binary="$task_root/src-tauri/target/standalone/mod-controler-pro"
  if [[ ! -x "$task_binary" ]]; then
    [[ -d node_modules ]] || npm ci
    npm run tauri build -- --debug --no-bundle
    mkdir -p "$(dirname -- "$task_binary")"
    cp src-tauri/target/debug/mod-controler-pro "$task_binary"
  fi
  task_command=("$task_binary" "$@")
fi

# A separate user service also separates the cgroup from the app opening this script.
if command -v systemd-run >/dev/null && systemctl --user show-environment >/dev/null 2>&1; then
  task_service="modcontroler-pro"
  [[ "$task_mode" != "dev" ]] || task_service="modcontroler-pro-dev"
  if systemctl --user is-active --quiet "$task_service.service"; then
    echo "Mod Controler Pro ya está en ejecución."
    exit 0
  fi
  task_environment=()
  for task_key in DISPLAY WAYLAND_DISPLAY XDG_RUNTIME_DIR XDG_CURRENT_DESKTOP XDG_DATA_HOME HYPRLAND_INSTANCE_SIGNATURE DBUS_SESSION_BUS_ADDRESS WEBKIT_DISABLE_DMABUF_RENDERER WEBKIT_DISABLE_COMPOSITING_MODE __NV_DISABLE_EXPLICIT_SYNC; do
    if [[ -n "${!task_key:-}" ]]; then
      task_environment+=("--setenv=$task_key=${!task_key}")
    fi
  done
  exec systemd-run --user --collect --unit="$task_service" --property=Type=exec \
    --working-directory="$task_root" "${task_environment[@]}" "${task_command[@]}"
fi
exec setsid "${task_command[@]}" </dev/null
