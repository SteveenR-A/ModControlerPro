# Reglas de Seguridad del Motor (Engine Safety Rules)

Estas reglas deben ser aplicadas rigurosamente al modificar código en `src-tauri/src/engine/`:

1. **Operaciones Asíncronas de Disco:**
   Cualquier lectura, hash o escritura en disco que involucre carpetas de juegos debe envolverse en `tokio::task::spawn_blocking`. Nunca bloquear el hilo de renderizado ni los canales de Tauri.

2. **Caché de Hashes (`hash_cache.rs`):**
   Utilizar la caché de hashes MD5 (`.hash_cache.json`) para verificar el estado de los archivos en disco sin recalcular hashes innecesariamente cuando los timestamps de modificación coincidan.

3. **Restauración Vainilla (`installer.rs`):**
   Antes de eliminar un archivo en `safe_vanilla_reset`, verificar que la ruta relativa pertenezca estrictamente a las carpetas temporales permitidas en `profile.safe_reset_targets`. Nunca emitir un borrado recursivo sobre la raíz del juego.

4. **Escáner de Steam (`steam_detector.rs`):**
   Al leer `libraryfolders.vdf` o archivos `.acf`, manejar errores de codificación o archivos corruptos de forma resiliente con fallback seguro sin abortar el proceso.
