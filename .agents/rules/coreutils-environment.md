# Entorno de Terminal y Utilidades Linux en Windows 11 (uutils-coreutils)

En este entorno de desarrollo sobre Windows 11 (PowerShell), están disponibles las utilidades nativas de GNU/Linux provistas por el paquete `uutils.coreutils`:

## 1. Comandos Disponibles
Se pueden utilizar en scripts y comandos de consola los siguientes binarios directamente:
- **Gestión de archivos y directorios:** `ls`, `cp`, `mv`, `rm`, `mkdir`, `rmdir`, `touch`, `pwd`, `basename`, `dirname`, `realpath`, `readlink`.
- **Lectura y procesamiento de texto:** `cat`, `head`, `tail`, `wc`, `sort`, `uniq`, `cut`, `paste`, `tr`, `tee`, `split`, `fold`, `nl`.
- **Criptografía y hashes:** `md5sum`, `sha1sum`, `sha256sum`, `sha512sum`, `base64`, `b2sum`.
- **Sistema y utilidades:** `uname`, `whoami`, `uptime`, `sleep`, `date`, `du`, `df`, `env`, `printenv`, `seq`, `shuf`, `truncate`.

## 2. ⚠️ Invariante Crítico: Conflicto con `link.exe`
- El ejecutable `link.exe` en el PATH corresponde a `uutils link` (creación de hardlinks estilo Unix: `link FILE1 FILE2`), **NO** al enlazador de Microsoft C/C++ (MSVC Linker).
- Al compilar proyectos en Rust/C++, no asumir que `link.exe` en el PATH es el linker de Visual Studio.
