# 🎮 Mod Controler Pro — Universal Game Mod Manager

<p align="center">
  <img src="./src-tauri/icons/icon.png" width="128" height="128" alt="Mod Controler Pro Logo" />
</p>

<p align="center">
  <strong>Gestor universal de mods de alto rendimiento construido con Tauri v2, Rust y React.</strong><br>
  Diseñado para superar las limitaciones de Vortex en juegos con empaquetados planos, proporcionar reseteo seguro atómico y ofrecer una experiencia visual prémium.
</p>

<p align="center">
  <img src="https://img.shields.io/badge/Tauri-v2.0-blue?style=for-the-badge&logo=tauri" alt="Tauri v2" />
  <img src="https://img.shields.io/badge/Rust-Backend-orange?style=for-the-badge&logo=rust" alt="Rust" />
  <img src="https://img.shields.io/badge/React-19-61dafb?style=for-the-badge&logo=react" alt="React 19" />
  <img src="https://img.shields.io/badge/TypeScript-Ready-blue?style=for-the-badge&logo=typescript" alt="TypeScript" />
  <img src="https://img.shields.io/badge/Windows-11_Native-0078d4?style=for-the-badge&logo=windows11" alt="Windows 11" />
</p>

Consulta la [guía de uso y recuperación de bibliotecas](docs/GUIA_DE_USO.md) para configurar juegos, importar mods y resolver archivos faltantes.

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
- Las portadas asignadas se guardan dentro de la carpeta del mod; los fallos al guardarlas o leer el portapapeles se muestran en la interfaz.

### 📋 9. Texto Seleccionable y Copiado Instantáneo
- Permite seleccionar el nombre del mod con el cursor o copiarlo al portapapeles con 1 clic con confirmación visual en verde.

---

## 🏗️ Arquitectura Técnica

```
ModControlerPro/
├── .agents/                 # Customizaciones, reglas e instrucciones del agente
│   ├── rules/               # Directrices de seguridad de motor y backend
│   └── skills/              # Guías de extensibilidad de perfiles de juego
├── public/                  # Íconos y recursos estáticos del frontend
├── src/                     # Aplicación Frontend (React + TypeScript)
│   ├── components/          # Componentes modulares (SettingsView, TopBar, Sidebar...)
│   ├── lib/                 # Cliente Tauri, temas y control de respuestas asíncronas
│   ├── types/               # Tipos e interfaces TypeScript
│   └── App.css              # Sistema de variables CSS y tokens de los 12 temas
├── src-tauri/               # Backend de Alto Rendimiento (Rust + Tauri v2)
│   ├── src/
│   │   ├── engine/          # Catálogo, instalación, reparación, importación, Steam y watcher
│   │   ├── commands.rs      # Controladores de invocación de Tauri
│   │   └── lib.rs           # Punto de entrada de la biblioteca Tauri
│   ├── icons/               # Ícono multi-resolución para Windows (16x16 a 256x256 px)
│   ├── tests/               # Pruebas de integración con archivos temporales
│   ├── examples/            # Diagnóstico de Steam e importación desde terminal
│   ├── tauri.linux.conf.json # Configuración de empaquetado Linux
│   └── Cargo.toml           # Dependencias nativas (rfd, walkdir, notify, tokio, etc.)
├── tests/                   # Pruebas del control de respuestas asíncronas
├── docs/                    # Guía de uso y recuperación
├── scripts/                 # Instalación y lanzamiento de la versión Linux
├── AGENTS.md                # Reglas globales de Antigravity para el repositorio
├── ModControlerPro.bat      # Lanzamiento en Windows
├── ModControlerPro.sh       # Lanzamiento en Linux
└── package.json             # Scripts de Node.js y dependencias de frontend
```

---

Los perfiles activos se guardan en `profiles.json` dentro del directorio de datos del usuario. Los catálogos, despliegues y respaldos se guardan en `library/<game_id>/` dentro de ese mismo directorio, fuera del repositorio. En Windows la raíz es `%APPDATA%/ModControlerPro`; en Linux es `$XDG_DATA_HOME/ModControlerPro` o `~/.local/share/ModControlerPro`. Los ejecutables principales y archivos base protegidos no se reemplazan; los mods que los requieren deben gestionarse con una herramienta externa.

## 🚀 Inicio Rápido

### Requisitos Previos
- **Node.js** (v24 o superior) y **npm**.
- **Rust toolchain** (`rustc` y `cargo`).
- **Windows 10 / 11** (64 bits), o **Linux** con GTK 3 y WebKitGTK 4.1.
- En Linux, consulta los [prerrequisitos oficiales de Tauri](https://v2.tauri.app/start/prerequisites/).

### 1. Lanzamiento con un solo clic
Haz doble clic en el archivo:
```cmd
ModControlerPro.bat
```
El script iniciará el servidor de desarrollo de Vite y la ventana nativa de Tauri de forma automática.

### 2. Ejecución Manual
Para iniciar el entorno de desarrollo desde la terminal:
```bash
# Instalar las versiones del archivo package-lock.json
npm ci

# Iniciar Vite y la ventana nativa mediante Tauri
npm run tauri dev
```

Para trabajar únicamente con la interfaz en el navegador, usa `npm run dev`. Los comandos de archivos, catálogos y juegos requieren la ventana de Tauri.

---

## Linux, Steam e importación desde Windows 11

Para instalar la versión optimizada para el usuario actual, ejecuta `bash scripts/install-linux.sh`. Aparecerá **Mod Controler Pro** en el menú de aplicaciones y podrás iniciarlo con `~/.local/bin/modcontroler-pro`. El ejecutable se guarda en `~/.local/lib/modcontroler-pro`, conservando los mods y la configuración existentes. Para actualizar una compilación release ya generada, usa `bash scripts/install-linux.sh --no-build`.

En Linux puedes iniciar la aplicación con `./ModControlerPro.sh`. El lanzador usa un ejecutable con la interfaz incluida, lo compila si hace falta y lo conserva en `src-tauri/target/standalone/`, separado del binario de pruebas. Si esa copia ya existe, la reutiliza; para probar cambios de código usa `./ModControlerPro.sh --dev`, y para actualizar la aplicación instalada vuelve a ejecutar `bash scripts/install-linux.sh`. En escritorios con systemd lo abre en un servicio de usuario independiente para que cerrar la app no afecte a la aplicación desde la que se lanzó.

Las sesiones de Hyprland se detectan automáticamente y la ventana se abre sin barra de título. En Windows se mantienen los controles nativos. En Hyprland la ventana permite tamaños desde 520×360 y la interfaz se adapta al mosaico. Se utiliza el renderizador compatible de WebKitGTK para evitar bloqueos gráficos; puede consumir más CPU que la ruta DMABUF. En este modo se desactivan los desenfoques de fondo y las animaciones continuas para reducir el coste de desplazamiento. El ajuste afecta únicamente a este proceso y respeta un valor explícito de `WEBKIT_DISABLE_DMABUF_RENDERER`. Consulta la [guía oficial de problemas gráficos de Tauri](https://v2.tauri.app/develop/debug/linux-graphics/).

La detección de Steam lee las bibliotecas adicionales de `libraryfolders.vdf`, incluidos los formatos antiguo y moderno. En Linux busca Steam nativo, Flatpak y Snap; en Windows conserva la detección desde el registro y las carpetas habituales. Si la biblioteca está en otro disco, usa **Juegos → Steam → Seleccionar biblioteca Steam en otro disco**. Los perfiles existentes se vinculan por AppID; los juegos sin perfil pueden añadirse desde esa misma vista. Los juegos Steam en Linux se inician mediante Steam para respetar Proton.

Los datos se guardan en `%APPDATA%/ModControlerPro` en Windows y `$XDG_DATA_HOME/ModControlerPro` (por defecto `~/.local/share/ModControlerPro`) en Linux. Cada juego conserva su propia biblioteca fuera del repositorio.

Para recuperar los mods anteriores, abre **Configuración → Recuperar biblioteca de Windows 11**, selecciona el juego y el directorio `ModControlerPro` de `AppData/Roaming` de tu instalación Windows o su copia. Se copian los archivos, portadas y variantes del juego seleccionado; los mods existentes se omiten y las carpetas ausentes o los mods incompletos se indican en el resultado, sin incorporarlos al catálogo de destino. Las rutas se ajustan al destino y los mods quedan sin activar. El importador no copia registros de despliegue ni modifica la instalación del juego o los originales. Las descargas de Vortex se configuran por juego desde Configuración.

Para comprobar las instalaciones Steam desde una terminal:

```bash
cargo run --manifest-path src-tauri/Cargo.toml --example check_installation
```

Para importar los catálogos de los perfiles disponibles sin abrir la interfaz:

```bash
cargo run --manifest-path src-tauri/Cargo.toml --example check_installation -- --import-windows /ruta/AppData/Roaming/ModControlerPro
```

Para generar el ejecutable Linux sin empaquetarlo, usa `npm run tauri build -- --debug --no-bundle`. El archivo `tauri.linux.conf.json` configura los paquetes Linux; Windows conserva el instalador NSIS.

---

## 🧪 Pruebas y Validación de Calidad

Ejecuta estos comandos desde la raíz del repositorio:

```bash
# Ejecutar las pruebas del backend sin cambiar de directorio
cargo test --manifest-path src-tauri/Cargo.toml

# Validar compilación de TypeScript y empaquetado de producción
npm run build

# Probar el aislamiento de respuestas asíncronas del frontend
npm test
```

Las pruebas del backend cubren detección, instalación y reseteo, adopción, Steam, importación de bibliotecas y reparación. Los casos de reparación e importación usan directorios temporales; no deben operar sobre bibliotecas personales ni instalaciones reales. Las cuatro pruebas de `GameDataRequests` verifican el cambio de juego, la prioridad de la respuesta más reciente y el descarte de errores antiguos.

En la revisión del **10 de octubre de 2026** pasaron **56 pruebas de Rust en Linux**, las **4 pruebas asíncronas del frontend** y la compilación `npm run build`. Para ejecutar Rust sin acceso a la red, con las dependencias ya descargadas, añade `--offline`. Para ver cada caso del frontend en Node 26 se utilizó además `node --test --test-isolation=none tests/gameDataRequests.test.ts`.

La validación automática no sustituye la comprobación manual de los diálogos nativos, el portapapeles y el funcionamiento con juegos reales en Windows. El workflow de Windows ejecuta build y pruebas antes de generar el instalador; su resultado debe comprobarse en GitHub Actions.

---

## Retención de archivos de GitHub Actions

El workflow `release.yml` revisa cada hora los cachés de npm/Rust y elimina los que cumplen 24 horas desde su creación. La ejecución programada solo limpia cachés, sin compilar ni publicar un release. Los instaladores publicados en GitHub Releases se conservan. La eliminación ocurre en la siguiente revisión y puede demorarse si GitHub retrasa el trabajo programado.

Esta política se activa al publicar el workflow en la rama predeterminada del repositorio. Actualmente no se suben artefactos temporales con `actions/upload-artifact`; si se añaden esos pasos, deben usar `retention-days: 1`.

---

## 📄 Licencia

Desarrollado para la comunidad de modding. Todos los derechos reservados.
