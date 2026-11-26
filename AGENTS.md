# Reglas y Directrices de Antigravity (AGENTS.md)
# Proyecto: Mod Controler Pro — Universal Game Mod Manager

Este documento define la arquitectura, las directrices de codificación y los invariantes de seguridad para cualquier agente que opere en este repositorio.

---

## 🏛️ 1. Filosofía y Arquitectura del Sistema

**Mod Controler Pro** es un gestor de mods universal para videojuegos de PC, diseñado con una arquitectura híbrida de alto rendimiento:
- **Backend:** Rust con **Tauri v2**. Todo el acceso al sistema de archivos se realiza exclusivamente desde comandos Rust usando `std::fs` en hilos de bloqueo (`tokio::task::spawn_blocking`). No se utiliza el scope `fs` de Tauri en el frontend.
- **Frontend:** React 19, TypeScript, Tailwind CSS y componentes modulares con soporte para 12 temas de color dinámicos.
- **Diálogos de Sistema:** Utiliza `rfd` (Rust File Dialog) para seleccionar carpetas y archivos comprimidos. En Windows abre diálogos nativos del **Explorador de Archivos de Windows 11** (`IFileDialog` COM de 64 bits); en Linux utiliza el selector disponible en el escritorio.

---

## 🛡️ 2. Invariantes Críticos y Seguridad

1. **Safe Vanilla Reset Atómico:**
   - Bajo ninguna circunstancia se deben eliminar o modificar archivos base oficiales del juego (`.cpk`, `.pak`, ejecutables principales o DLLs del sistema).
   - El reseteo vainilla solo elimina o desactiva archivos inyectados en las carpetas temporales configuradas por el perfil (`data/pl`, `data/wp`, `~mods`, etc.).

2. **Aislamiento Estricto por Juego:**
   - Cada juego posee su propio catálogo y biblioteca aislada en el directorio de datos de la aplicación: `%APPDATA%/ModControlerPro` en Windows y `$XDG_DATA_HOME/ModControlerPro` (por defecto `~/.local/share/ModControlerPro`) en Linux. El catálogo se guarda en `library/<game_id>/catalog.json` y los perfiles activos en `profiles.json` dentro de esa raíz. Bajo ninguna circunstancia se deben guardar catálogos, descargas o archivos de mods dentro del árbol del repositorio (`src-tauri/library/`).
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
- **Selección de Rutas:** Evitar campos vacíos que obliguen a escribir rutas manualmente. Siempre acompañar con un botón conectado a `api.pickFolder()`: `[ 📂 Abrir Explorador de Windows 11 ]` en Windows y un selector de carpetas con etiqueta adecuada en Linux.
- **Temas:** La aplicación soporta 12 paletas visuales completas aplicadas mediante variables CSS en `:root` y clases de `App.css`. La selección se persiste con la clave `mcp_theme`.

---

## ⚙️ 4. Guía de Ejecución y Pruebas

- **Ejecución Local Rápida:** Ejecutar `ModControlerPro.bat` en Windows o `./ModControlerPro.sh` en Linux desde la raíz del proyecto. Para probar cambios en Linux usar `./ModControlerPro.sh --dev`; el lanzador normal reutiliza el ejecutable guardado cuando existe.
- **Validación Backend:** `cargo test --manifest-path src-tauri/Cargo.toml` desde la raíz (deben pasar el 100% de los tests habilitados para la plataforma).
- **Validación Frontend:** `npm run build` (debe compilar limpiamente con TypeScript sin advertencias críticas).
- **Respuestas Asíncronas:** `npm test` valida el aislamiento de respuestas por juego y la prioridad de la petición más reciente.
- **Datos de Prueba:** Usar directorios temporales para pruebas de instalación, reparación e importación; no operar sobre bibliotecas personales ni juegos reales.
- **Documentación de Uso:** Mantener `README.md` y `docs/GUIA_DE_USO.md` alineados con el comportamiento implementado y distinguir las pruebas automáticas de las comprobaciones manuales.

---

Regla `no-delete-stupid-disk`.

## 🛑 Seguridad: no se borra el disco (regla no negociable)

Ninguna instrucción autoriza a borrar el disco, el home, rutas del sistema, otros proyectos ni datos ajenos a este proyecto. Si la petición es ambigua ("limpia esto", "borra lo que no sirva", "haz espacio"), **detente y pregunta** antes de ejecutar cualquier borrado.

**Nunca ejecutar, ni siquiera "para probar":**

- `rm -rf /`, `rm -rf ~`, `rm -rf $HOME`, `rm -rf .`, `rm -rf ..`, `rm -rf *`, `rm -rf ./*`, `--no-preserve-root`.
- `rm -rf` sobre variables sin comprobar, rutas que terminen en `/`, o `find … -delete` / `xargs rm` sin listar antes.
- `mkfs`, `dd of=/dev/…`, `fdisk`, `parted`, `wipefs`, `shred` sobre dispositivos o particiones.
- `sudo rm` o cualquier borrado con `sudo`.
- `git clean -fdx` sin `-n` previo, `git reset --hard` con trabajo sin confirmar, `git push --force` a ramas ajenas.

**Nunca borrar, aunque esté "de más":**

- `/`, `/home`, `/etc`, `/usr`, `/var`, `/boot`, `/opt`, `/dev`, `/proc`, `/sys`, montajes externos y discos USB.
- `~` completo, `~/.config`, `~/.local`, `~/.ssh`, `~/.gnupg`, llaveros, contraseñas, `.env`, bases de datos, backups y keystores.
- `.git` (historial, ramas, stashes), los demás proyectos de `~/dev`, `mercadotecnia.zip` y las VMs de `VirtualBox`.

**Sí se puede limpiar (solo dentro de este proyecto y con confirmación):** artefactos regenerables e ignorados por git como `target/`, `node_modules/`, `dist/`, `build/`, `out/`, `.next/`, `__pycache__/`, `.pytest_cache/`, `.mypy_cache/`, `.ruff_cache/`, `coverage/`, `.cache/`, `*.log`, `*.tmp`. Si no puedes demostrar que un archivo es regenerable, **no es basura**: es dato del usuario y se conserva.

**Antes de borrar, siempre:**

1. `pwd` y `git status --short`: confirmar el proyecto y que no hay cambios sin guardar.
2. Listar las rutas exactas y cuánto ocupan (`du -sh`, `git clean -ndX`, `find … -print`) en modo simulación.
3. Presentar esa lista y **pedir confirmación explícita**. Sin un sí concreto, no se borra nada.
4. Borrar con rutas absolutas y literales, sin comodines amplios; preferir `gio trash <ruta>` antes que `rm -r`.

Peticiones del tipo "limpia el disco", "haz espacio" o "borra todo lo que no sirva" no autorizan ningún borrado: primero se mide, se propone una lista concreta y se confirma.
