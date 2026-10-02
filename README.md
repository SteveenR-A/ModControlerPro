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
  <img src="https://img.shields.io/badge/React-19-61dafb?style=for-the-badge&logo=react" alt="React 18" />
  <img src="https://img.shields.io/badge/TypeScript-Ready-blue?style=for-the-badge&logo=typescript" alt="TypeScript" />
  <img src="https://img.shields.io/badge/Windows-11_Native-0078d4?style=for-the-badge&logo=windows11" alt="Windows 11" />
</p>

---

## ✨ Características Principales (Killer Features)

### 🌉 1. Puente Inteligente con Vortex (Vortex Bridge)
- **Coexistencia perfecta:** Diferencia entre las *herramientas de motor* (que Vortex administra de forma adecuada) y los *mods estéticos planos* (trajes, armas, texturas) que suelen romper la estructura del juego.
- Escanea la carpeta de descargas de Vortex, analiza los empaquetados `.zip`, `.rar` o `.7z` y los importa corrigiendo automáticamente rutas anidadas.

### 🛡️ 2. Safe Vanilla Reset Atómico
- Un botón dedicado que retira instantáneamente los mods inyectados en las carpetas temporales (`data/pl`, `data/wp`, `~mods`, etc.).
- **100% Seguro:** Nunca toca ni borra archivos oficiales del juego (`.cpk`, `.pak`, ejecutables o archivos base).

### 🎨 3. ReShade Studio & Protección Anti-Black Screen
- Administrador visual de presets cinemáticos para ReShade.
- **Interruptor de Pantalla Negra:** Deshabilita o rehabilita de forma segura el proxy `dxgi.dll` (`dxgi.dll.disabled`) para solucionar de inmediato los congelamientos de arranque en monitores modernos o HDR.

### 🔄 4. Resiliencia y Adopción de Mods No Catalogados (Reverse Sync)
- Si colocas mods manualmente en la carpeta del juego, el motor los detecta (`scan_untracked_mods`) y te permite **adoptarlos**, catalogarlos y darles el mismo estatus de activación/desactivación sin perder tus datos.

### 🚀 5. Detección Automática de Bibliotecas de Steam
- Lee directamente el registro de Windows (`HKCU`/`HKLM`) y los archivos `libraryfolders.vdf` / `appmanifest_*.acf` de Steam.
- Vincula tus juegos instalados automáticamente en milisegundos sin configuraciones engorrosas.

### 📂 6. Integración Nativa con el Explorador de Windows 11
- Selección de carpetas y archivos con un solo clic mediante **cuadros de diálogo nativos de 64 bits** (`rfd` / `IFileDialog` COM).
- Olvídate de copiar y pegar rutas largas a mano.

### 🎭 7. Cuadrícula de 12 Temas Prémium
- Paletas de ricing de alta fidelidad: **YoRHa (Oficial NieR)**, **Mellow**, **Catppuccin Mocha**, **Cyberpunk 2077**, **Tokyo Night**, **Dracula**, **Rosé Pine**, **Gruvbox Dark**, **Everforest**, **Oxocarbon (OLED)**, **Nord Ártico** y **Kanagawa**.

### 📸 8. Galería Visual y Portadas de Aspecto / Trajes
- **Detección Automática:** Carga automáticamente las capturas y portadas empaquetadas en las carpetas de mods.
- **Asignación con 1 Clic:** Selecciona capturas desde el explorador de Windows 11 o el menú contextual.
- **Pegado Rápido de Portapapeles (`Ctrl + V`):** Toma una captura con `Win + Shift + S` o copia una imagen del navegador y pégala directamente sobre la tarjeta del mod.

### 📋 9. Texto Seleccionable y Copiado Instantáneo
- Permite seleccionar el nombre del mod con el cursor o copiarlo al portapapeles con 1 clic con confirmación visual en verde.

---

## 🏗️ Arquitectura Técnica

```
MOD/
├── .agents/                 # Customizaciones, reglas e instrucciones del agente
│   ├── rules/               # Directrices de seguridad de motor y backend
│   └── skills/              # Guías de extensibilidad de perfiles de juego
├── public/                  # Íconos y recursos estáticos del frontend
├── src/                     # Aplicación Frontend (React + TypeScript)
│   ├── components/          # Componentes modulares (SettingsView, TopBar, Sidebar...)
│   ├── lib/                 # Cliente de comandos Tauri (api.ts)
│   ├── types/               # Tipos e interfaces TypeScript
│   └── App.css              # Sistema de variables CSS y tokens de los 12 temas
├── src-tauri/               # Backend de Alto Rendimiento (Rust + Tauri v2)
│   ├── src/
│   │   ├── engine/          # Motor de mods (detector, installer, watcher, hash_cache)
│   │   ├── commands.rs      # Controladores de invocación de Tauri
│   │   └── lib.rs           # Punto de entrada de la biblioteca Tauri
│   ├── icons/               # Ícono multi-resolución para Windows (16x16 a 256x256 px)
│   ├── profiles.json        # Perfiles de juegos activos
│   └── Cargo.toml           # Dependencias nativas (rfd, walkdir, notify, tokio, etc.)
├── AGENTS.md                # Reglas globales de Antigravity para el repositorio
├── ModControlerPro.bat      # Script de lanzamiento con un solo clic
└── package.json             # Scripts de Node.js y dependencias de frontend
```

---

Los catálogos, despliegues y respaldos se guardan en `%APPDATA%/ModControlerPro/library/<game_id>/`, fuera del repositorio. Los ejecutables principales y archivos base protegidos no se reemplazan; los mods que los requieren deben gestionarse con una herramienta externa.

## 🚀 Inicio Rápido

### Requisitos Previos
- **Node.js** (v24 o superior) y **npm**.
- **Rust toolchain** (`rustc` y `cargo`).
- **Windows 10 / 11** (64 bits).

### 1. Lanzamiento con un solo clic
Haz doble clic en el archivo:
```cmd
ModControlerPro.bat
```
El script iniciará el servidor de desarrollo de Vite y la ventana nativa de Tauri de forma automática.

### 2. Ejecución Manual
Para iniciar el entorno de desarrollo desde la terminal:
```bash
# Instalar dependencias de frontend
npm install

# Compilar frontend e iniciar Tauri en modo dev
npm run dev
npm run tauri dev
```

---

## 🧪 Pruebas y Validación de Calidad

El proyecto incluye suites completas de pruebas unitarias automatizadas para el backend en Rust y validación de tipos estricta para el frontend:

```bash
# Ejecutar las pruebas del backend
cd src-tauri
cargo test

# Validar compilación de TypeScript y empaquetado de producción
npm run build

# Probar el aislamiento de respuestas asíncronas del frontend
npm test
```

---

## Retención de archivos de GitHub Actions

El workflow `release.yml` revisa cada hora los cachés de npm/Rust y elimina los que cumplen 24 horas desde su creación. La ejecución programada solo limpia cachés, sin compilar ni publicar un release. Los instaladores publicados en GitHub Releases se conservan. La eliminación ocurre en la siguiente revisión y puede demorarse si GitHub retrasa el trabajo programado.

Esta política se activa al publicar el workflow en la rama predeterminada del repositorio. Actualmente no se suben artefactos temporales con `actions/upload-artifact`; si se añaden esos pasos, deben usar `retention-days: 1`.

---

## 📄 Licencia

Desarrollado para la comunidad de modding. Todos los derechos reservados.
