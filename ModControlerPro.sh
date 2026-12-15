#!/usr/bin/env bash
set -euo pipefail
cd -- "$(dirname -- "${BASH_SOURCE[0]}")"
task_root="$PWD"
task_mode="native"

case "${1:-}" in
  --dev)
    task_mode="dev"
    shift
    ;;
  --rebuild)
    task_mode="rebuild"
    shift
    ;;
esac

if [[ "$task_mode" == "dev" ]]; then
  task_command=(cargo run -p mcp-gpui -- "$@")
else
  task_binary="$task_root/target/standalone/mod-controler-pro"
  if [[ "$task_mode" == "rebuild" || ! -x "$task_binary" ]]; then
    cargo build --release -p mcp-gpui
    mkdir -p "$(dirname -- "$task_binary")"
    cp "$task_root/target/release/mcp-gpui" "$task_binary"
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
  for task_key in DISPLAY WAYLAND_DISPLAY XDG_RUNTIME_DIR XDG_CURRENT_DESKTOP XDG_DATA_HOME HYPRLAND_INSTANCE_SIGNATURE DBUS_SESSION_BUS_ADDRESS __NV_DISABLE_EXPLICIT_SYNC VK_DRIVER_FILES VK_ICD_FILENAMES ZED_DEVICE_ID WGPU_BACKEND; do
    if [[ -n "${!task_key:-}" ]]; then
      task_environment+=("--setenv=$task_key=${!task_key}")
    fi
  done
  exec systemd-run --user --collect --unit="$task_service" --property=Type=exec \
    --working-directory="$task_root" "${task_environment[@]}" "${task_command[@]}"
fi
exec setsid "${task_command[@]}" </dev/null
