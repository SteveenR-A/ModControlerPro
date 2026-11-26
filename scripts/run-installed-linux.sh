#!/usr/bin/env bash
set -euo pipefail
task_directory="$(dirname -- "$(readlink -f -- "${BASH_SOURCE[0]}")")"
task_binary="$task_directory/mod-controler-pro"

# Keep this application's processes separate from the application launching it.
if command -v systemd-run >/dev/null && systemctl --user show-environment >/dev/null 2>&1; then
  if systemctl --user is-active --quiet modcontroler-pro.service; then
    for task_arg in "$@"; do
      if [[ "$task_arg" == nxm://* || "$task_arg" == NXM://* ]]; then
        task_app_data="${XDG_DATA_HOME:-$HOME/.local/share}/ModControlerPro"
        mkdir -p -- "$task_app_data"
        task_nxm_tmp="$(mktemp "$task_app_data/.nxm_pending.XXXXXX")"
        printf '%s\n' "$task_arg" > "$task_nxm_tmp"
        mv -f -- "$task_nxm_tmp" "$task_app_data/nxm_pending"
        break
      fi
    done
    if [[ -n "${HYPRLAND_INSTANCE_SIGNATURE:-}" ]] && command -v hyprctl >/dev/null; then
      hyprctl eval 'hl.dispatch(hl.dsp.focus({window="class:mod-controler-pro"}))' >/dev/null 2>&1 || true
    fi
    exit 0
  fi
  task_environment=()
  for task_key in DISPLAY WAYLAND_DISPLAY XDG_RUNTIME_DIR XDG_CURRENT_DESKTOP XDG_DATA_HOME HYPRLAND_INSTANCE_SIGNATURE DBUS_SESSION_BUS_ADDRESS WEBKIT_DISABLE_DMABUF_RENDERER WEBKIT_DISABLE_COMPOSITING_MODE __NV_DISABLE_EXPLICIT_SYNC; do
    if [[ -n "${!task_key:-}" ]]; then
      task_environment+=("--setenv=$task_key=${!task_key}")
    fi
  done
  exec systemd-run --user --collect --unit=modcontroler-pro --property=Type=exec \
    --working-directory="$task_directory" "${task_environment[@]}" "$task_binary" "$@"
fi
exec setsid "$task_binary" "$@" </dev/null
