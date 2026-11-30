# 🎮 Mod Controler Pro — Universal Game Mod Manager

<p align="center">
  <img src="./src-tauri/icons/icon.png" width="128" height="128" alt="Mod Controler Pro Logo" />
</p>

<p align="center">
  <strong>Gestor universal de mods de alto rendimiento construido en Rust nativo con GPUI (estilo Zed).</strong><br>
  Diseñado para superar las limitaciones de Vortex en juegos con empaquetados planos, proporcionar reseteo seguro atómico y ofrecer una interfaz minimalista acelerada por GPU sin WebKitGTK.
</p>

<p align="center">
  <img src="https://img.shields.io/badge/UI-GPUI_0.9_(Zed)-blueviolet?style=for-the-badge" alt="GPUI" />
  <img src="https://img.shields.io/badge/Rust-Workspace-orange?style=for-the-badge&logo=rust" alt="Rust" />
  <img src="https://img.shields.io/badge/Windows-11_Native-0078d4?style=for-the-badge&logo=windows11" alt="Windows 11" />
  <img src="https://img.shields.io/badge/Linux-Wayland_%2F_Vulkan-1793d1?style=for-the-badge&logo=linux" alt="Linux" />
</p>

Consulta la [guía de uso y recuperación de bibliotecas](docs/GUIA_DE_USO.md) para configurar juegos, importar mods y resolver archivos faltantes, o revisa el [documento de arquitectura y migración GPUI](docs/PLAN_MIGRACION_GPUI.md) para ver el diseño completo del workspace nativo.

---

## ✨ Características Principales (Killer Features)

### 🌉 1. Puente Inteligente con Vortex (Vortex Bridge)
- **Coexistencia perfecta:** Diferencia entre las *herramientas de motor* (que Vortex administra de forma adecuada) y los *mods estéticos planos* (trajes, armas, texturas) que suelen romper la estructura del juego.
- Escanea la carpeta de descargas de Vortex de cada juego y analiza archivos `.zip` y `.7z`. Los archivos `.rar` requieren un ejecutable externo de 7-Zip detectado por el backend.

### 🛡️ 2. Safe Vanilla Reset Atómico
- Un botón dedicado que retira instantáneamente los mods inyectados en las carpetas temporales (`data/pl`, `data/wp`, `~mods`, etc.).
- Respeta los archivos base protegidos y las rutas configuradas por el perfil. Retira los despliegues registrados y restaura los respaldos correspondientes; si detecta un archivo modificado fuera de la aplicación, detiene la operación para conservarlo. Los paquetes de mods en rutas como `~mods` se gestionan por separado de los paquetes oficiales.

### 🎨 3. ReShade Studio & Protección Anti-Black Screen
- Administrador visual de presets cinemáticos para ReShade.
- **Interruptor de Pantalla Negra:** Deshabilita o rehabilita de forma segura el proxy `dxgi.dll` (`dxgi.dll.disabled`) para solucionar de inmediato los congelamientos de arranque en monitores modernos o HDR.

### 🔄 4. Resiliencia y Adopción de Mods No Catalogados (Reverse Sync)
- Si colocas mods manualmente en la carpeta del juego, el motor los detecta (`scan_untracked_mods`) y te permite **adoptarlos**, catalogarlos y darles el mismo estatus de activación/desactivación sin perder tus datos.
- La biblioteca identifica mods incompletos aunque su carpeta todavía exista. La reparación busca una copia completa en la biblioteca, el archivo comprimido fuente o la carpeta del juego, y conserva las rutas de las variantes.

### 🚀 5. Detección Automática de Bibliotecas de Steam
- Lee directamente el registro de Windows (`HKCU`/`HKLM`) y los archivos `libraryfolders.vdf` / `appmanifest_*.acf` de Steam.
- En Linux también busca instalaciones nativas, Flatpak y Snap. Las bibliotecas adicionales se leen desde `libraryfolders.vdf`.

### 📂 6. Integración Nativa con el Explorador de Windows 11
- Selección de carpetas y archivos con un solo clic mediante **cuadros de diálogo nativos de 64 bits** (`rfd` / `IFileDialog` COM).
- Olvídate de copiar y pegar rutas largas a mano.
- En Linux utiliza el selector de archivos disponible mediante `rfd`.

### 🎭 7. Cuadrícula de 12 Temas Prémium
- Paletas de ricing de alta fidelidad: **YoRHa (Oficial NieR)**, **Mellow**, **Catppuccin Mocha**, **Cyberpunk 2077**, **Tokyo Night**, **Dracula**, **Rosé Pine**, **Gruvbox Dark**, **Everforest**, **Oxocarbon (OLED)**, **Nord Ártico** y **Kanagawa**.
- El tema seleccionado se conserva al reiniciar la aplicación.

### 📸 8. Galería Visual y Portadas de Aspecto / Trajes
- **Detección Automática:** Carga automáticamente las capturas y portadas empaquetadas en las carpetas de mods.
- **Asignación con 1 Clic:** Selecciona capturas desde el explorador de Windows 11 o el menú contextual.
- **Pegado Rápido de Portapapeles (`Ctrl + V`):** Toma una captura con `Win + Shift + S` o copia una imagen del navegador y pégala directamente sobre la tarjeta del mod.
- Las portadas asignadas se validan y optimizan en Rust (JPEG calidad 88 cuando no hay transparencia, PNG cuando hay canal alfa) con un máximo de 20 MiB, 8192 píxeles por lado y reducción hasta 1280 píxeles para portadas/galería (1920 píxeles en lectura general) sin ampliar imágenes pequeñas. También puedes asignar o pegar portadas individuales por paquete o variante, elegir el encuadre (`Superior`, `Centrado`, `Ajustar completa`) y difuminar portadas `+18` en la biblioteca.
- El botón de pegado lee el portapapeles nativo desde Rust, con soporte para Windows, X11 y Wayland. `Ctrl+V` también admite la imagen entregada por el escritorio; su validación y conversión se realizan en Rust.
- Si una portada no puede leerse o mostrarse, la tarjeta ofrece **Reintentar** y **Cambiar portada**. Quitarla se conserva al recargar, incluso si el mod contiene otra captura, y una portada personalizada nunca es sobrescrita automáticamente al actualizar desde Nexus. La detección automática prioriza `preview.*` y reconoce `cover`, `thumbnail` y `screenshot`; no elige texturas arbitrarias.

### 📋 9. Texto Seleccionable y Copiado Instantáneo
- Permite seleccionar el nombre del mod con el cursor o copiarlo al portapapeles con 1 clic con confirmación visual en verde.

### 🔎 10. Navegador Nexus Mods y Gestor de Descargas
- **Exploración integrada:** busca mods por nombre, ordena por populares o actualizados y filtra contenido adulto sin salir de la aplicación.
- **Agrupación por mod (`nexus_mod_id`):** por defecto, varios archivos descargados de un mismo mod (variantes `MAIN`, `OPTIONAL`, `UPDATE`) se agrupan en una sola tarjeta con subcarpetas aisladas (`nx_<file_id>`) para activar, desactivar o eliminar cada parte individualmente. Las ediciones `MAIN` / `OLD_VERSION` del mismo mod y categoría son mutuamente excluyentes incluso si tienen distinto `.pak` (p. ej. CNS vs estándar), mientras que `OPTIONAL` / `UPDATE` conviven si no pisan rutas. Desde la ficha o **Configuración → Nexus** se puede cambiar a tarjetas separadas.
- **Ficha completa con pestañas:** Descripción, Archivos, Imágenes, Logs y Stats, con requisitos, mods que lo usan, estado de virus y enlaces a Posts/Bugs.
- **API Key personal:** se valida contra Nexus y se guarda localmente en el directorio de datos (permisos `0600` en Linux). No se envía a terceros.
- **Instalación directa y caché local:** con cuenta Premium descarga e instala el archivo elegido desde la ficha; con cuenta Free abre el flujo `nxm://` del sitio. El manejador `nxm://` se registra desde la propia interfaz y los enlaces se reenvían a la instancia ya abierta. Si el comprimido ya está descargado en caché (`cache/nexus_downloads/`), la ficha muestra **En caché** + **Instalar local** en 1 clic (también en cuentas Free) y **Reintentar** en Descargas reutiliza ese archivo sin volver a descargarlo.
- **Gestor de descargas y caché:** progreso y etapa por archivo (consulta, descarga, instalación), reintento de fallos reutilizando caché, limpieza automática opcional de archivos comprimidos tras extraer y botón para limpiar la caché de Nexus desde **Configuración → Nexus**.
- **Imágenes:** Nexus no expone la galería del mod por API. Se reutilizan miniaturas ya cacheadas, se guardan la portada (con respaldo en `thumbnail_url`) y hasta 5 capturas incrustadas en la descripción (descartando banners de donación/redes). La galería completa se abre en la web con **Ver todas en Nexus**.

---

## Diagnóstico, selección y recuperación

- **Biblioteca:** estados separados para carga, fallo y biblioteca vacía; un fallo del escaneo de mods externos no oculta el catálogo cargado correctamente. Los filtros permiten ver activos, incompletos o mods sin portada; el orden puede cambiarse a fecha o tamaño.
- **Selección y conjuntos:** selecciona varios mods, guarda su selección con un nombre por juego y vuelve a cargarla después. Los conjuntos guardan qué mods seleccionar; las variantes y componentes conservan su configuración actual. Cargar un conjunto no activa nada por sí solo.
- **Revisión de activación:** muestra archivos nuevos, reemplazos, retiradas y conflictos antes de confirmar. Una selección no puede desplegar destinos repetidos ni dos mods de la misma ranura. Las operaciones se aplican en orden, se detienen al primer fallo e informan cuántas terminaron; los mods ya procesados no se revierten como un conjunto.
- **Configuración → Diagnosticar juego:** comprueba la ruta, lectura de la instalación, escritura de la biblioteca, catálogo, archivos faltantes, portadas y mods externos. Los resultados incluyen accesos a reparación y recuperación.
- **Copias de seguridad:** cada cambio de catálogo o perfiles conserva la versión anterior (hasta 10 por archivo). Puedes restaurarla desde Configuración. Se recuperan metadatos y configuración; estas copias no contienen los archivos de los mods ni del juego. El catálogo vuelve a contrastarse con los archivos reales.
- **Historial:** conserva las últimas 200 notificaciones de operaciones y errores, filtradas por juego, con copia de detalles. Un fallo del watcher se muestra en la interfaz junto a la actualización manual.

## 🏗️ Arquitectura Técnica

```
ModControlerPro/
├── Cargo.toml               # Cargo workspace raíz (mcp-core, mcp-gpui, src-tauri legado)
├── crates/
│   ├── mcp-core/            # Motor puro en Rust (catálogo, instalador, reset, Steam, Vortex, watcher, servicios)
│   └── mcp-gpui/            # Interfaz nativa acelerada por GPU con GPUI (gpui-kit 0.9.1) estilo Zed
│       ├── src/
│       │   ├── theme.rs     # 12 temas dinámicos mapeados a ThemeColor
│       │   ├── state/       # Caché GPU BGRA para portadas, filtros, ordenación y control de concurrencia
│       │   └── views/       # TitleBar, Sidebar, Library (Grid + Lista densa), Inspector, Nexus, Descargas, Ctrl+K Palette, Vortex, ReShade, Settings y Overlays
│       └── tests/           # Tests unitarios y headless GPUI (ui_smoke.rs)
├── src/ & src-tauri/        # Shell legado Tauri v2 + React conservado temporalmente hasta confirmar retiro
├── docs/                    # Guía de uso, recuperación y arquitectura GPUI
├── scripts/                 # Instalación y lanzamiento de la versión Linux
├── AGENTS.md                # Reglas globales de Antigravity para el repositorio
├── ModControlerPro.bat      # Lanzamiento nativo en Windows
└── ModControlerPro.sh       # Lanzamiento nativo en Linux
```

---

Los perfiles activos se guardan en `profiles.json` dentro del directorio de datos del usuario. Los catálogos, despliegues y respaldos se guardan en `library/<game_id>/` dentro de ese mismo directorio, fuera del repositorio. En Windows la raíz es `%APPDATA%/ModControlerPro`; en Linux es `$XDG_DATA_HOME/ModControlerPro` o `~/.local/share/ModControlerPro`. Los ejecutables principales y archivos base protegidos no se reemplazan; los mods que los requieren deben gestionarse con una herramienta externa.

## 🚀 Instalación Rápida en Linux (sin compilar)

Instala la última versión compilada directamente desde GitHub Releases en una sola línea:

```bash
curl -fsSL https://raw.githubusercontent.com/SteveenR-A/ModControlerPro/master/scripts/install.sh | bash
```

Si te faltan bibliotecas del sistema (Vulkan, Wayland/X11, `libxkbcommon`), añade `--install-deps`:

```bash
curl -fsSL https://raw.githubusercontent.com/SteveenR-A/ModControlerPro/master/scripts/install.sh | bash -s -- --install-deps
```

Comandos disponibles tras instalar:
- `modcontroler-pro` — abre la aplicación (y registra enlaces `nxm://`).
- `mcp-update` — actualiza Mod Controler Pro a la última versión publicada desde GitHub Releases (también activa un timer diario opcional `mcp-update.timer`).
- `modcontroler-pro uninstall` — desinstala el binario conservando tus mods, perfiles y recetas en `~/.local/share/ModControlerPro`.

### 📜 Recetas Declarativas (`TOML` / `JSON`) y Dependencias
Las reglas de carpetas por juego, overrides por mod (`mod_overrides`) y dependencias automáticas (`dependencies`) viven fuera del binario en el repositorio comunitario [**SteveenR-A/ModControlerPro-Recipes**](https://github.com/SteveenR-A/ModControlerPro-Recipes). Puedes abrir la carpeta local (`~/.local/share/ModControlerPro/recipes/`), recargar recetas sin reiniciar o sincronizarlas desde GitHub en **Configuración → Herramientas**.

---

## 🛠️ Compilación desde el código fuente

### Requisitos Previos
- **Rust toolchain** (`rustc` y `cargo`).
- **Windows 10 / 11** (64 bits, DirectX 11), o **Linux** (Vulkan + Wayland/X11 + `libxkbcommon-dev`). *No requiere Node.js ni WebKitGTK para ejecutar la interfaz GPUI.*

### 1. Lanzamiento con un solo clic
- **Windows:** Haz doble clic en `ModControlerPro.bat` (o ejecuta `ModControlerPro.bat --dev` para modo debug).
- **Linux:** Ejecuta `./ModControlerPro.sh` (compila y reutiliza `target/standalone/mod-controler-pro`, con `--dev` para debug o `--rebuild` para recompilar release).

### 2. Ejecución Manual
```bash
# Ejecutar la aplicación nativa GPUI en modo desarrollo
cargo run -p mcp-gpui

# Compilar binario release optimizado
cargo build --release -p mcp-gpui
```

---

## Linux, Steam e importación desde Windows 11

Para instalar la versión optimizada para el usuario actual, ejecuta `bash scripts/install-linux.sh`. Aparecerá **Mod Controler Pro** en el menú de aplicaciones y podrás iniciarlo con `~/.local/bin/modcontroler-pro`. El ejecutable `mcp-gpui` se instala en `~/.local/lib/modcontroler-pro/mod-controler-pro`, conservando los mods y la configuración existentes. Para actualizar una compilación release ya generada, usa `bash scripts/install-linux.sh --no-build`.

La aplicación GPUI renderiza directamente sobre GPU (Vulkan en Linux, DirectX 11 en Windows) sin WebKitGTK ni parches de compositor, manteniendo soporte nativo para tiling en Hyprland desde `520×360`, paleta global de comandos (`Ctrl+K`), inspector lateral derecho (`Esc` para cerrar) y pegado de portadas desde portapapeles (`Ctrl+V`).

La detección de Steam lee las bibliotecas adicionales de `libraryfolders.vdf`, incluidos los formatos antiguo y moderno. En Linux busca Steam nativo, Flatpak y Snap; en Windows conserva la detección desde el registro y las carpetas habituales. Los perfiles existentes se vinculan por AppID; los juegos sin perfil pueden añadirse desde el selector de juegos. Los juegos Steam en Linux se inician mediante Steam para respetar Proton.

Los datos se guardan en `%APPDATA%/ModControlerPro` en Windows y `$XDG_DATA_HOME/ModControlerPro` (por defecto `~/.local/share/ModControlerPro`) en Linux. Cada juego conserva su propia biblioteca fuera del repositorio.

Para comprobar las instalaciones Steam o importar catálogos desde terminal:

```bash
cargo run --manifest-path src-tauri/Cargo.toml --example check_installation
cargo run --manifest-path src-tauri/Cargo.toml --example check_installation -- --import-windows /ruta/AppData/Roaming/ModControlerPro
```

---

## 🧪 Pruebas y Validación de Calidad

Ejecuta estos comandos desde la raíz del repositorio:

```bash
# Compilar y probar todo el workspace Rust (mcp-core, mcp-gpui y src-tauri)
cargo test --workspace

# Compilar binario nativo GPUI
cargo build -p mcp-gpui
```

Las pruebas automatizadas de `mcp-core` cubren detección, instalación, Safe Vanilla Reset, adopción, Steam, importación de bibliotecas, reparación, imágenes reales en cinco formatos, recuperación de copias, conjuntos y revisión de conflictos usando directorios temporales aislados. También validan el parseo GraphQL de Nexus (búsqueda, detalle, etiquetas `LegacyTag`, requisitos, archivos y galería) y el filtrado de banners de donación. Las pruebas de `mcp-gpui` validan filtros, ordenación natural, control de concurrencia de cargas (`GameRequestTracker`), decodificación PNG a `RenderImage` BGRA, los 12 temas dinámicos y navegación/overlays en ventana headless (`#[gpui_kit::test]`).

Los diálogos nativos (`rfd`), el portapapeles real del compositor/escritorio, el arranque de ventana GPU en Windows 11 / Hyprland y el lanzamiento de juegos reales requieren comprobación manual.

El workflow `validate.yml` ejecuta `cargo build -p mcp-gpui` y `cargo test --workspace` en Linux y Windows en cada PR y push a `master`/`main`; `release.yml` genera los ejecutables nativos GPUI para Windows x64 y Linux x64 al publicar tags `v*`.

---

## 🗺️ Arquitectura GPUI Implementada

La migración arquitectónica descrita en [docs/PLAN_MIGRACION_GPUI.md](docs/PLAN_MIGRACION_GPUI.md) ya está implementada con `mcp-core` + `mcp-gpui`. Los archivos legados de Tauri/React (`src/`, `src-tauri/`, `tests/`, `package.json`, `vendor/glib`) se conservan intactos como respaldo coexisting hasta confirmar el retiro explícito por parte del usuario.

---

## 📄 Licencia

Desarrollado para la comunidad de modding. Todos los derechos reservados.
