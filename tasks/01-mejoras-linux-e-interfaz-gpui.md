# Tarea 01 — Mejoras Linux-first y pulido visual en GPUI

- **Estado:** Implementado (validado automáticamente; pendiente comprobación manual visual en Wayland/Hyprland)
- **Fecha:** 2026-11-13
- **Alcance:** `crates/mcp-core` y `crates/mcp-gpui`

---

## Bloque A — Retoques de interfaz GPUI (Tipografía e Iconos de juegos)

### 1. Tipografía más grande, jerarquía y escala configurable
- [x] Elevar `theme.font_size` base de `13.0px` a `14.5px` / `15.0px` en [theme.rs](../crates/mcp-gpui/src/theme.rs).
- [x] Añadir `ui_scale: f32` (presets `0.95`, `1.0`, `1.15`, `1.30`) a `UiSettings` en [services.rs](../crates/mcp-core/src/services.rs) con persistencia automática en `ui_settings.json`.
- [x] Añadir selector de escala tipográfica en **Configuración → Apariencia** ([settings.rs](../crates/mcp-gpui/src/views/settings.rs)) con actualización inmediata sin reiniciar.
- [x] Revisar tamaños de texto en [titlebar.rs](../crates/mcp-gpui/src/views/titlebar.rs), [sidebar.rs](../crates/mcp-gpui/src/views/sidebar.rs), [library.rs](../crates/mcp-gpui/src/views/library.rs), [inspector.rs](../crates/mcp-gpui/src/views/inspector.rs), [overlays.rs](../crates/mcp-gpui/src/views/overlays.rs), [vortex.rs](../crates/mcp-gpui/src/views/vortex.rs), [reshade.rs](../crates/mcp-gpui/src/views/reshade.rs) y [command_palette.rs](../crates/mcp-gpui/src/views/command_palette.rs) para usar `13px` solo en metadatos/StatusBar, `14.5px–15px` en contenido principal y `17px–22px` en encabezados.
- [x] Ampliar ligeramente el ancho del `sidebar.rs` expandido (`224px` → `248px`) y del `inspector.rs` (`340px` → `360px`) para evitar truncados prematuros al aumentar la fuente.

### 2. Iconos y portadas reales de videojuegos
- [x] Ampliar `SteamDetector::get_local_steam_image` en [steam_detector.rs](../crates/mcp-core/src/engine/steam_detector.rs) para resolver icono cuadrado (`icon.jpg`) y portada (`header.jpg` / `library_600x900.jpg`) desde `appcache/librarycache/<app_id>/`.
- [x] Cachear iconos/portadas validados en `$XDG_DATA_HOME/ModControlerPro/cache/games/` (con descarga opcional en segundo plano vía `curl` una sola vez si existe `steam_app_id` y no está en disco) y decodificarlos con `GpuImageCache` + `decode_local_image_blocking` en [images.rs](../crates/mcp-gpui/src/state/images.rs).
- [x] Mostrar fallback limpio con monograma + `banner_color` de [GameProfile](../crates/mcp-core/src/engine/profiles.rs) para juegos personalizados sin imagen.
- [x] Renderizar miniatura real del juego en:
  - [x] Píldora del juego activo en [titlebar.rs](../crates/mcp-gpui/src/views/titlebar.rs) (`20×20` redondeada).
  - [x] Cabecera/selector rápido en [sidebar.rs](../crates/mcp-gpui/src/views/sidebar.rs) (visible también en modo rail colapsado).
  - [x] Tarjetas del Selector de Juegos en [overlays.rs](../crates/mcp-gpui/src/views/overlays.rs) con banner o icono + etiqueta `Steam` / `Proton` / `Manual`.
  - [x] Cabecera contextual de la biblioteca en [library.rs](../crates/mcp-gpui/src/views/library.rs).
- [x] Permitir asignar o cambiar el icono/portada de perfiles no-Steam desde **Configuración → General** ([settings.rs](../crates/mcp-gpui/src/views/settings.rs)).

---

## Bloque B — Motor Mod Manager especializado para Linux y Proton

- [x] **Extracción POSIX de `.rar` y 7-Zip:** añadir rama `#[cfg(unix)]` en `Extractor::find_7z_binary` ([extractor.rs](../crates/mcp-core/src/engine/extractor.rs)) buscando `7zz`, `7z`, `7za` y `unrar` en `$PATH` y `/usr/bin`, e informar en **Diagnóstico** si falta herramienta para `.rar`.
- [x] **Rutas *case-insensitive* en ext4/btrfs:** resolver carpetas destino existentes en `game_path` respetando su casing real (`Data/PL` ↔ `data/pl`) antes de desplegar, validar o resetear en `mcp-core`.
- [x] **Detección de prefijos Proton (`compatdata`):** localizar `<steam_library>/steamapps/compatdata/<app_id>/pfx/drive_c/` por perfil para detectar configs, guardados, logs y permisos.
- [x] **Guía Proton en ReShade Studio:** mostrar aviso y botón de copiado rápido en [reshade.rs](../crates/mcp-gpui/src/views/reshade.rs) para opciones de lanzamiento de Steam:
  ```text
  WINEDLLOVERRIDES="dxgi,d3d11=n,b" %command%
  ```
- [x] **Despliegue con `hardlink` / `reflink`:** cuando biblioteca (`$XDG_DATA_HOME`) y biblioteca Steam estén en el mismo volumen, enlazar en lugar de duplicar archivos pesados, conservando `atomic_copy` entre particiones distintas.

---

## Bloque C — Integración de escritorio Linux

- [x] Alinear `app_id` / `WMClass` de la ventana GPUI con `StartupWMClass=mod-controler-pro` en [install-linux.sh](../scripts/install-linux.sh) para mostrar el icono correcto en Hyprland, GNOME y KDE.
- [x] Implementar *Drag & Drop* de archivos `.zip`/`.7z`/`.rar` e imágenes de portada directo sobre la ventana GPUI ([app.rs](../crates/mcp-gpui/src/views/app.rs)).
- [x] Añadir soporte opcional de enlaces `nxm://` (`mcp-gpui --nxm <url>` + `MimeType=x-scheme-handler/nxm;` en `.desktop`) para recibir descargas de Nexus Mods.
- [x] Verificar disponibilidad de `xdg-desktop-portal` en **Diagnóstico** ([diagnostics.rs](../crates/mcp-core/src/engine/diagnostics.rs)) y alertar claramente si falta el backend de portal del compositor.
- [x] Publicar paquete `.tar.gz` portátil para Linux desde [release.yml](../.github/workflows/release.yml) con binario, `.desktop`, iconos e instalador.

---

## Criterios de validación al implementar

- [x] `cargo build -p mcp-gpui` sin advertencias ni errores.
- [x] `cargo test --workspace` pasando al 100%, ampliando [ui_smoke.rs](../crates/mcp-gpui/tests/ui_smoke.rs) con pruebas de escala tipográfica y carga de icono de juego con fallback.
- [ ] Comprobación manual en Linux (Wayland/Hyprland) verificando tamaño de fuente legible, miniaturas reales de Steam, `rfd` vía portal XDG y pegado de portadas (`Ctrl+V`).
