# Plan de migración de Tauri v2 + React a GPUI (estilo Zed)

Este documento define la propuesta de diseño visual y el plan técnico por fases para migrar la interfaz de **Mod Controler Pro** desde **Tauri v2 + React 19 / WebKitGTK** hacia **GPUI** (el framework de interfaz gráfica acelerado por GPU desarrollado para el editor [Zed](https://zed.dev/)).

> **Estado actual:** **Implementado en `mcp-core` + `mcp-gpui`** (`gpui-kit 0.9.1`). La aplicación nativa GPUI estilo Zed compila y pasa pruebas automatizadas en el workspace (`cargo test --workspace`), conservando `src-tauri` y `src/` de forma segura como respaldo legado hasta su retiro confirmado por el usuario.

---

## 1. Por qué migrar a GPUI

El backend del gestor ya está escrito en Rust (`src-tauri/src/engine/`). Mantener Tauri + React introduce complejidad específica de WebView que GPUI elimina por diseño:

1. **Adiós a WebKitGTK y parches de compositor en Linux:** Actualmente `src-tauri/src/lib.rs` debe activar `WEBKIT_DISABLE_DMABUF_RENDERER=1` en sesiones Hyprland y desactivar desenfoques/animaciones para evitar bloqueos gráficos, además de mantener `vendor/glib` por la dependencia de GTK 3. GPUI renderiza directamente sobre GPU (Vulkan en Linux, DirectX 11 en Windows).
2. **Menos memoria y arranque instantáneo:** Se eliminan WebView2 / WebKitGTK, el bundle JS/CSS, las conversiones Base64 / `data:` URLs (`get_mod_image_data_url`) para portadas locales y el puente JSON IPC entre JavaScript y Rust.
3. **Un solo lenguaje y tipado de extremo a extremo:** El estado de la interfaz y el motor de archivos comparten estructuras Rust (`GameProfile`, `GameCatalog`, `ModItem`, `ActivationPreview`, `DiagnosticReport`) sin duplicar interfaces en `src/types/index.ts`.
4. **Estética moderna, minimalista y consistente:** Permite adoptar el lenguaje visual de Zed (superficies planas, bordes de 1 px, tipografía nítida, paleta de comandos con teclado y alta densidad sin ruido visual).

---

## 2. Propuesta de diseño visual (minimalista, estilo Zed)

La interfaz actual (`src/components/*.tsx` y `src/App.css`) cumple todas las funciones, pero combina gradientes, sombras difusas, desenfoques y varios modales superpuestos. La propuesta para GPUI busca **claridad estructural, menos cromo visual y velocidad operativa**.

### 2.1 Principios visuales

- **Superficies planas con bordes sutiles:** Reemplazar `shadow-*`, `blur-*` y degradados decorativos por capas bien diferenciadas (`surface_base`, `surface_panel`, `surface_elevated`, `surface_hover`) separadas por líneas de `1px` (`border_variant`).
- **Tipografía con jerarquía clara:**
  - Fuente UI sans-serif limpia para títulos, nombres de mods y acciones.
  - Fuente monoespaciada (`JetBrains Mono` o equivalente) para conteos, tamaños en MB/GB, hashes, rutas, versiones, ranuras (`slot`) y atajos de teclado.
- **Un solo acento activo por contexto:** Reservar `--accent` para el elemento seleccionado/foco, el estado activo en verde/esmeralda (`status_active`) y los avisos de reparación o bloqueo en ámbar/rojo (`status_warning`, `status_error`).
- **Cero modales anidados innecesarios:** Convertir los flujos secundarios pesados en **paneles laterales deslizables (inspector)** o vistas integradas en el área principal, dejando únicamente un **Command Palette (`Ctrl+K`)** y confirmaciones destructivas concretas como overlays.

### 2.2 Estructura de pantalla (Workspace de 3 zonas)

```text
┌────────────────────────────────────────────────────────────────────────────┐
│ [Icon] Mod Controler Pro   [ Juego Activo ▾ ]   [ 🔍 Buscar / Ctrl+K ]   [+ Importar] [Reset] [▶ Jugar] │
├──────────────────┬─────────────────────────────────────────────────────────┤
│                  │ Filtros: [Todos] [Activos] [Incompletos] [Sin portada]  │
│  NAVEGACIÓN      │ Orden: [Activos + Nombre ▾]   Vista: [⊞] [☰]            │
│  • Biblioteca    ├─────────────────────────────────────────────────────────┤
│  • Vortex Bridge │                                                         │
│  • ReShade       │   ┌───────────┐  ┌───────────┐  ┌───────────┐          │
│  • Diagnóstico   │   │ preview   │  │ preview   │  │ preview   │          │
│  • Configuración │   │           │  │           │  │           │          │
│                  │   ├───────────┤  ├───────────┤  ├───────────┤          │
│  CATEGORÍAS      │   │ Nombre    │  │ Nombre    │  │ Nombre    │          │
│  Todas      (42) │   │ Slot • MB │  │ Var • MB  │  │ ⚠ Falta   │          │
│  Trajes     (18) │   └───────────┘  └───────────┘  └───────────┘          │
│  Armas      (12) │                                                         │
│  Texturas   (12) │   (Barra inferior contextual si hay selección múltiple) │
├──────────────────┴─────────────────────────────────────────────────────────┤
│ Watcher: Activo (2 rutas) │ Juego: Cerrado │ Última acción: Mod activado   │
└────────────────────────────────────────────────────────────────────────────┘
```

1. **Titlebar unificada (40–44 px):**
   - Controles integrados (sin barra nativa redundante en Hyprland; integrada en Windows).
   - **Píldora de juego activo** con estado (`En ejecución` / `Cerrado`) que abre el selector rápido.
   - **Buscador global / Command Palette (`Ctrl+K`)**: inspirado en Zed, permite filtrar mods, cambiar de juego, aplicar un *Mod Set*, lanzar el diagnóstico o ejecutar *Safe Vanilla Reset* sin soltar el teclado.
   - Botones de acción primaria sobrios: **Importar**, **Safe Vanilla Reset** y **Iniciar juego**.
2. **Sidebar estrecho (210–230 px, colapsable a rail de iconos):**
   - Navegación limpia de 1 línea por sección (sin tarjetas pesadas ni fondos difuminados detrás del texto).
   - Lista de categorías generadas dinámicamente desde `activeGame.categories`, mostrando un punto indicador cuando la categoría es de ranura única (`slot_based`) y el conteo alineado a la derecha.
3. **Canvas principal + Inspector contextual:**
   - **Modo Cuadrícula (por defecto):** tarjetas compactas con portada `16:10` o `4:3` cargada directamente como textura GPU desde `preview.<ext>`, título de máx. 2 líneas, metadatos en una sola fila (categoría + tamaño) y un interruptor limpio de activación. Los controles secundarios (pegar portada `Ctrl+V`, copiar nombre, renombrar, abrir carpeta) viven en un menú contextual limpio o en la barra superior de la tarjeta al pasar el cursor.
   - **Modo Lista densa (nuevo):** vista tabular estilo editor para gestionar bibliotecas grandes de un vistazo (checkbox, nombre, categoría/ranura, variante, tamaño, estado).
   - **Panel Inspector derecho (opcional/bajo demanda):** al pulsar un mod con variantes o componentes (`ModVariant` / `ModComponent`) o al abrir **Revisión de activación (`ActivationPreview`)**, se despliega un panel lateral derecho con ancho fijo sin tapar la biblioteca.
4. **Status Bar inferior (24–28 px, estilo Zed):**
   - Muestra estado del `ModWatcher`, última notificación del historial (con clic para abrir el registro de actividad) y acciones rápidas sobre la selección múltiple / *Mod Sets*.

### 2.3 Sistema de temas (paridad con los 12 temas actuales)

Los 12 temas definidos en `src/lib/themes.ts` y `src/App.css` (`yorha`, `mellow`, `catppuccin`, `cyberpunk`, `tokyo_night`, `dracula`, `rose_pine`, `gruvbox`, `everforest`, `oxocarbon`, `nord`, `kanagawa`) se migran a un `struct ThemePalette` tipado en Rust con tokens semánticos equivalentes a los de Zed:

- `bg_primary`, `bg_secondary`, `bg_card`, `bg_card_hover`
- `border_subtle`, `border_active`
- `text_main`, `text_muted`
- `accent`, `accent_hover`
- `status_active` (emerald), `status_warning`, `status_danger`

La preferencia de tema y la vista preferida (cuadrícula/lista, sidebar colapsado) pasan de `localStorage` (`mcp_theme`) a un archivo `ui_settings.json` dentro de `app_data_dir()`.

---

## 3. Análisis del acoplamiento actual en el repositorio

El diagnóstico del código actual muestra que la separación entre motor y UI está muy avanzada:

- **`src-tauri/src/engine/` (21 módulos):** 20 módulos son **Rust puro sin dependencias de Tauri**. El único archivo acoplado es `src-tauri/src/engine/watcher.rs`, que importa `tauri::{AppHandle, Emitter}` para emitir `"watcher-status"` y `"game-state-changed"`.
- **`src-tauri/src/commands.rs` (2,101 líneas, ~52 comandos):** Contiene el `AppState` compartible y algo de lógica de orquestación mezclada con `tauri::State` (por ejemplo `install_proposal`, `batch_import_vortex`, `export_steam_game_image`, `save_game_path`, `repair_orphaned_mods`, `preview_activation`).
- **`src-tauri/Cargo.toml` + `vendor/glib`:** El parche local de `glib 0.18` existe únicamente por GTK 3 (`tauri` / `rfd` con backend GTK en Linux). En GPUI puro se puede evaluar el uso de `rfd` vía portal XDG (`xdg-desktop-portal` con feature `xdg-portal`) para no arrastrar GTK 3 ni `vendor/glib`.
- **`src/` (15 componentes React + 6 módulos en `src/lib/`):** Representa toda la capa de presentación, filtros de vista (`libraryView.ts`), ordenación, prevención de condiciones de carrera por cambio de juego (`gameDataRequests.ts`) y llamadas IPC (`api.ts`).

---

## 4. Arquitectura objetivo (Workspace de Cargo)

Antes de escribir vistas en GPUI, conviene reorganizar el proyecto como un **Cargo Workspace** para mantener ambos frontends compilando durante la transición sin duplicar el motor:

```text
ModControlerPro/
├── Cargo.toml                 # Workspace root: members = ["crates/mcp-core", "crates/mcp-gpui", "src-tauri"]
├── crates/
│   ├── mcp-core/              # Motor puro: perfiles, catálogo, instalador, watcher desacoplado, servicios
│   │   ├── src/
│   │   │   ├── engine/        # Movido desde src-tauri/src/engine/
│   │   │   ├── services/      # Casos de uso extraídos de commands.rs (sin tauri::State)
│   │   │   ├── state.rs       # AppCoreState (sin dependencias de UI)
│   │   │   └── error.rs       # AppError
│   │   └── tests/             # Todos los tests de integración actuales
│   └── mcp-gpui/              # Nueva aplicación nativa GPUI
│       ├── src/
│       │   ├── app.rs         # Root workspace, ciclo de vida, Tokio/GPUI async bridge
│       │   ├── theme.rs       # Los 12 temas + ThemePalette + ui_settings.json
│       │   ├── state/         # Modelos reactivos (Entity<LibraryState>, race-free request tokens)
│       │   ├── components/    # Primitivas minimalistas (Button, Badge, Input, SplitPane, Modal)
│       │   └── views/         # Titlebar, Sidebar, LibraryGrid/List, Inspector, CommandPalette,
│       │                      # ImportView, VortexView, ReShadeView, SettingsDiagnosticsView
│       └── assets/            # Icono de app y fuentes embebidas si aplica
├── src-tauri/                 # Adaptador Tauri v2 (se mantiene hasta completar paridad en mcp-gpui)
└── docs/
```

---

## 5. Plan de migración por fases

### Fase 0 — Desacoplamiento del motor (`mcp-core`)
**Objetivo:** Sacar el 100% de la lógica de negocio de `src-tauri` sin romper `npm run tauri dev` ni `cargo test`.

1. Crear el workspace raíz y el crate `crates/mcp-core`.
2. Mover `engine/*` y `error.rs` a `mcp-core`.
3. Desacoplar `watcher.rs`: sustituir `tauri::{AppHandle, Emitter}` por un canal estándar o trait `WatcherNotifier` (`on_status(WatcherStatus)`, `on_game_state_changed()`). `src-tauri` implementará ese trait emitiendo eventos Tauri; `mcp-gpui` lo conectará a un canal `async` para refrescar sus `Entity`.
4. Extraer de `src-tauri/src/commands.rs` toda la lógica que no sea glue de Tauri hacia `mcp-core::services` (`AppCore`). `commands.rs` quedará reducido a adaptadores finos de una llamada a `AppCore` + `spawn_blocking`.
5. Mover `src-tauri/tests/*` y `src-tauri/examples/check_installation.rs` a `mcp-core` (o hacer que apunten a `mcp-core`).

**Criterio de salida:** `cargo test --workspace` y `npm run build` / `npm test` siguen pasando al 100%.

### Fase 1 — Esqueleto GPUI y validación multiplataforma
**Objetivo:** Arrancar una ventana GPUI nativa estable en **Linux (Wayland/Hyprland)** y **Windows 11**, con el sistema de temas y el puente async hacia `mcp-core`.

1. Elegir y fijar la dependencia GPUI: evaluar el crate `gpui` (alineado con una versión estable conocida o `gpui-component` / `gpui-kit` para inputs de texto, scrollbars y popovers) verificando compilación limpia en `ubuntu-24.04` y `windows-latest`.
2. Implementar el puente de tareas en segundo plano: ejecutar `mcp-core` en hilos de Tokio (`spawn_blocking`) y despachar resultados al hilo UI de GPUI mediante `cx.spawn` / canales, replicando el **control de secuencia por juego** (`gameDataRequests.ts`) para que respuestas tardías de un juego anterior nunca sobrescriban el juego activo.
3. Implementar `theme.rs` con los 12 temas y persistencia en `$XDG_DATA_HOME/ModControlerPro/ui_settings.json` / `%APPDATA%/ModControlerPro/ui_settings.json`.
4. Configurar ventana sin marco / *client-side decorations* limpia en Hyprland (respetando tamaño mínimo `520x360`) y barra integrada en Windows 11.

**Criterio de salida:** Ventana GPUI compilando y abriendo en Linux (Hyprland) y Windows 11, cambiando entre los 12 temas y cargando `profiles.json` real.

### Fase 2 — Núcleo de la experiencia: Biblioteca, Portadas y Command Palette
**Objetivo:** Reemplazar la vista principal de mods (`App.tsx`, `Sidebar.tsx`, `TopBar.tsx`, `VirtualModGrid.tsx`, `ModCard.tsx`) con un rendimiento superior al WebView.

1. **Carga directa de imágenes sin Base64:** Leer `preview.png` directamente con `mcp-core::images` / `gpui::RenderImage` en memoria compartida, con caché LRU por `(mod_path, preview_revision)` e invalidación limpia al pegar o quitar portada.
2. **Grilla virtualizada y modo lista:** Implementar virtualización real de filas (`uniform_list` calculando columnas dinámicas según el ancho del viewport) para manejar bibliotecas de cientos de mods a 120 FPS.
3. **Filtros, ordenación, selección y Mod Sets:** Portar exactamente la lógica de `src/lib/libraryView.ts` y `src/lib/libraryData.ts` a Rust (`all`, `active`, `orphaned`, `missing_preview`; orden por nombre, fecha o tamaño; selección múltiple y guardar/cargar *Mod Sets*).
4. **Command Palette (`Ctrl+K`) y atajos:** Cambio rápido de juego, filtro instantáneo de acciones y pegado directo de portapapeles (`Ctrl+V`) sobre la tarjeta enfocada usando `arboard` + validación en `mcp-core::images`.

**Criterio de salida:** Navegar, buscar, filtrar, activar/desactivar mods individuales, gestionar variantes/componentes y pegar portadas desde la UI en GPUI.

### Fase 3 — Flujos completos de gestión e integraciones
**Objetivo:** Alcanzar paridad funcional del 100% con la versión Tauri actual.

1. **Revisión de activación (`ActivationPreview`) y Safe Vanilla Reset:** Panel de revisión previa de archivos (`create`, `replace`, `remove`, `blocked`) con ejecución segura.
2. **Adopción y reparación:** Banners no intrusivos y flujo guiado para `scan_untracked_mods` / `adopt_untracked_mods` y `repair_orphaned_mods` / `repair_single_mod`.
3. **Importador de archivos y Selector de juegos:**
   - Análisis e instalación de `.zip`, `.7z` y `.rar` (con 7-Zip externo) usando diálogos `rfd` nativos.
   - Selector de juegos + detección de bibliotecas Steam (`detect_steam_games`, selección de disco alternativo, perfil personalizado).
4. **Vortex Bridge y ReShade Studio:** Vistas dedicadas respetando la visibilidad condicional (`supports_vortex_bridge`, `supports_reshade`, toggle seguro de `dxgi.dll.disabled`).
5. **Configuración, Diagnóstico, Backups e Historial:** Vista unificada de rutas, importación desde Windows 11, botón *Diagnosticar juego*, restauración de hasta 10 copias de seguridad y visor de las últimas 200 notificaciones.

**Criterio de salida:** Todas las acciones de usuario documentadas en `docs/GUIA_DE_USO.md` funcionan íntegramente desde `mcp-gpui`.

### Fase 4 — Pruebas, empaquetado y retiro de Tauri/React
**Objetivo:** Consolidar la aplicación nativa única y limpiar la deuda técnica del stack web.

1. **Pruebas automatizadas:**
   - Conservar todas las pruebas de `mcp-core` (`test_adoption`, `test_detector`, `test_installer`, `test_library_import`, `test_maintenance`, `test_repair`, `test_steam_detector`, `test_regressions`).
   - Portar las pruebas de comportamiento de estado actualmente en `tests/*.test.ts` (aislamiento de respuestas asíncronas por juego, estados de carga/error, filtros y orden) a tests unitarios en `mcp-gpui`.
2. **CI/CD (`validate.yml` y `release.yml`):**
   - Actualizar dependencias del sistema en Linux (Vulkan/Wayland/X11 en lugar de `libwebkit2gtk-4.1-dev` y `libgtk-3-dev`) y verificar compilación Windows (teniendo presente el conflicto de `link.exe` de `uutils-coreutils` documentado en `.agents/rules/coreutils-environment.md`).
3. **Scripts e instaladores:** Actualizar `ModControlerPro.sh`, `ModControlerPro.bat` y `scripts/install-linux.sh` para compilar y lanzar `mcp-gpui` directamente, sin `npm` ni Node.js.
4. **Retiro controlado:** Una vez validada la release en Windows 11 y Linux, archivar/eliminar `src/`, `src-tauri/`, `tests/`, `package.json`, `playwright.config.ts` y `vendor/glib`.

---

## 6. Mapeo rápido de componentes (React → GPUI)

| Módulo actual (`src/`) | Destino en `crates/mcp-gpui` | Notas de diseño |
| --- | --- | --- |
| `App.tsx` + `lib/api.ts` | `app.rs` + `state/` | Sin IPC JSON; llamadas directas a `mcp-core` + estado por `Entity` |
| `Sidebar.tsx` | `views/sidebar.rs` | Rail limpio/colapsable, categorías con conteos monoespaciados |
| `TopBar.tsx` | `views/titlebar.rs` + `views/command_palette.rs` | Buscador unificado + atajo `Ctrl+K` estilo Zed |
| `VirtualModGrid.tsx` + `ModCard.tsx` | `views/library.rs` + `views/mod_card.rs` | Virtualización por filas + vista lista densa + texturas GPU nativas |
| `ActivationReview.tsx` | `views/inspector.rs` | Panel lateral derecho en lugar de modal bloqueante |
| `ImportModal.tsx` | `views/import_sheet.rs` | Flujo limpio con tabla de mapeo de archivos |
| `GameSelectorModal.tsx` | `views/game_picker.rs` | Selector rápido estilo switcher + detección Steam |
| `VortexBridgeTab.tsx` | `views/vortex.rs` | Tabla compacta de descargas con filtrado de sistema |
| `ReShadeStudio.tsx` | `views/reshade.rs` | Selector de presets + switch anti-black screen (`dxgi.dll`) |
| `SettingsView.tsx` + `MaintenancePanel.tsx` | `views/settings.rs` + `views/diagnostics.rs` | Pestañas internas limpias (Rutas, Temas, Diagnóstico, Backups, Historial) |
| `Toast.tsx` | `views/status_bar.rs` + notificaciones | Status bar inferior discreta + toasts no invasivos |

---

## 7. Riesgos técnicos y mitigaciones

| Riesgo | Impacto | Mitigación |
| --- | --- | --- |
| **API de `gpui` en evolución (pre-1.0)** | Cambios entre versiones al compilar | Fijar versión/revisión exacta en `Cargo.lock` y apoyarse en `gpui-component` / `gpui-kit` para inputs de texto, scrollbars y popovers complejos. |
| **Entrada de texto, IME y portapapeles** | Campos de búsqueda o renombrado con comportamiento desigual entre Wayland y Windows | Usar componentes de input probados (`gpui-component`) y conservar `arboard` en `mcp-core` como respaldo para imágenes del portapapeles. |
| **Diálogos nativos sin GTK 3 en Linux** | Si `rfd` usa GTK 3 se arrastra `glib` | Configurar `rfd` con `xdg-portal` en Linux (y `IFileDialog` nativo en Windows) validando en Hyprland antes de retirar `vendor/glib`. |
| **Dependencias gráficas en CI/CD** | Fallos de shaders o drivers en runners sin GPU física | Verificar en `validate.yml` la compilación + tests lógicos sin ventana y validar renderizado en equipos reales Windows 11 y Linux. |

---

## 8. Invariantes que NO cambian durante la migración

Toda la migración debe respetar las reglas definidas en [AGENTS.md](../AGENTS.md) y [.agents/rules/engine-safety.md](../.agents/rules/engine-safety.md):

1. **Safe Vanilla Reset atómico:** nunca tocar `.cpk`, `.pak`, ejecutables ni DLLs del sistema fuera de `safe_reset_targets`.
2. **Aislamiento estricto por juego:** datos siempre en `%APPDATA%/ModControlerPro` (Windows) o `$XDG_DATA_HOME/ModControlerPro` / `~/.local/share/ModControlerPro` (Linux), nunca dentro del repositorio.
3. **Operaciones en `spawn_blocking`:** ninguna lectura masiva o hash en el hilo de renderizado de GPUI.
4. **Caché MD5 (`.hash_cache.json`), adopción inversa y protección ReShade (`dxgi.dll.disabled`)** preservadas íntegras en `mcp-core`.
