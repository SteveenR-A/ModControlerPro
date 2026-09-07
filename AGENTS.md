# Reglas y Directrices de Antigravity (AGENTS.md)
# Proyecto: Mod Controler Pro — Universal Game Mod Manager

Este documento define la arquitectura, las directrices de codificación y los invariantes de seguridad para cualquier agente que opere en este repositorio.

---

## 🏛️ 1. Filosofía y Arquitectura del Sistema

**Mod Controler Pro** es un gestor de mods universal para videojuegos de PC, diseñado con una arquitectura híbrida de alto rendimiento:
- **Backend:** Rust con **Tauri v2**. Todo el acceso al sistema de archivos se realiza exclusivamente desde comandos Rust usando `std::fs` en hilos de bloqueo (`tokio::task::spawn_blocking`). No se utiliza el scope `fs` de Tauri en el frontend.
- **Frontend:** React 18, TypeScript, Tailwind CSS y componentes modulares con soporte para 12 temas de color dinámicos.
- **Diálogos de Sistema:** Utiliza `rfd` (Rust File Dialog) para abrir ventanas nativas del **Explorador de Archivos de Windows 11** (`IFileDialog` COM de 64 bits) tanto para carpetas como para archivos comprimidos.

---

## 🛡️ 2. Invariantes Críticos y Seguridad

1. **Safe Vanilla Reset Atómico:**
   - Bajo ninguna circunstancia se deben eliminar o modificar archivos base oficiales del juego (`.cpk`, `.pak`, ejecutables principales o DLLs del sistema).
   - El reseteo vainilla solo elimina o desactiva archivos inyectados en las carpetas temporales configuradas por el perfil (`data/pl`, `data/wp`, `~mods`, etc.).

2. **Aislamiento Estricto por Juego:**
   - Cada juego posee su propio catálogo y biblioteca aislada en el directorio de datos de la aplicación (`%APPDATA%/ModControlerPro/library/<game_id>/catalog.json`). Bajo ninguna circunstancia se deben guardar catálogos, descargas o archivos de mods dentro del árbol del repositorio (`src-tauri/library/`).
   - Los mods de un juego **nunca** deben mostrarse ni filtrarse en la biblioteca de otro juego.
   - El frontend filtra estrictamente las categorías activas basándose en `activeGame.categories`.

3. **Coexistencia con Vortex (Puente Vortex):**
   - No gestionar herramientas de motor o scripts avanzados que Vortex administre bien.
   - Gestionar exclusivamente mods planos, estéticos, trajes, armas y presets que Vortex rompe o instala de forma conflictiva.

4. **Resiliencia y Adopción Inversa:**
   - Si el usuario arrastra manualmente archivos a la carpeta del juego o existen mods previos no catalogados, el motor nunca debe lanzar un pánico ni crashear.
   - Se debe utilizar el motor de adopción (`scan_untracked_mods` / `adopt_untracked_mods`) para catalogarlos y darles el mismo control seguro.

5. **Protección ReShade (Anti-Black Screen):**
   - Proporcionar la alternancia segura de `dxgi.dll` (`dxgi.dll.disabled`) para evitar los conocidos bloqueos de pantalla negra al iniciar juegos antiguos o con monitores HDR.

6. **Gestión de Portadas y Capturas Visuales:**
   - La gestión de imágenes de vista previa se almacena de forma aislada dentro de cada carpeta del mod (`preview.<ext>`).
   - El pegado desde portapapeles y la conversión de imágenes se resuelve en Rust para garantizar persistencia local atómica sin dependencias de red.

---

## 🎨 3. Convenciones de Frontend y UI

- **Navegación Fluida:** El panel de **Configuración** debe renderizarse directamente como vista principal al seleccionarlo en la barra lateral, sin pantallas intermedias ni modales innecesarios.
- **Selección de Rutas:** Evitar campos vacíos que obliguen a escribir rutas manualmente. Siempre acompañar con el botón `[ 📂 Abrir Explorador de Windows 11 ]` conectado a `api.pickFolder()`.
- **Temas:** La aplicación soporta 12 paletas visuales completas aplicadas mediante variables CSS en `:root` y clases de `App.css`.

---

## ⚙️ 4. Guía de Ejecución y Pruebas

- **Ejecución Local Rápida:** Ejecutar `ModControlerPro.bat` desde la raíz del proyecto.
- **Validación Backend:** `cd src-tauri && cargo test` (deben pasar el 100% de los tests unitarios).
- **Validación Frontend:** `npm run build` (debe compilar limpiamente con TypeScript sin advertencias críticas).
