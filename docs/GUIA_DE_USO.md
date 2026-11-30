# Guía de uso y recuperación de bibliotecas

Esta guía describe el comportamiento de Mod Controler Pro (interfaz nativa en Rust + GPUI estilo Zed). Para instalar o compilar la aplicación, consulta el [README](../README.md).

## Atajos y flujo rápido estilo Zed

- **`Ctrl + K`:** Abre la paleta global de comandos para cambiar de juego, importar mods, alternar entre los 12 temas o abrir Diagnóstico, Copias de seguridad e Historial.
- **`Ctrl + V`:** Con un mod abierto en el panel Inspector derecho (sin otro campo de texto enfocado), pega directamente una captura del portapapeles como `preview.png`.
- **`Esc`:** Cierra la paleta de comandos, el modal activo o el panel Inspector lateral derecho.
- **Vistas de biblioteca (`Cuadrícula` / `Lista densa`):** Alterna entre tarjetas visuales y tabla compacta estilo editor desde la barra superior de la biblioteca.

## Seleccionar y configurar un juego

1. Abre el selector de juegos desde la barra lateral.
2. Selecciona un perfil existente o utiliza la vista Steam para detectar instalaciones. Si Steam está en otro disco, selecciona su biblioteca con el selector de carpetas.
3. Abre **Configuración** y comprueba la ruta del juego. Puedes cambiarla con **Abrir Explorador de Windows 11** en Windows o **Abrir selector de carpetas** en Linux.
4. Para usar el puente Vortex, configura **Descargas de Vortex** para ese juego.

Cada juego mantiene su propio catálogo. Al cambiar de juego se reinician los paneles de biblioteca, Vortex, ReShade y configuración. Una respuesta antigua del catálogo o del análisis individual de un archivo no sustituye la respuesta más reciente. Si el nuevo juego no admite Vortex o ReShade, la navegación vuelve a la biblioteca cuando corresponde.

Los temas se cambian desde **Configuración** y se conservan al reiniciar la aplicación.

## Importar y activar mods

1. Selecciona el juego de destino antes de abrir **Importar**.
2. Selecciona uno o varios archivos comprimidos con el diálogo de archivos.
3. Revisa el nombre, la categoría y la propuesta de archivos antes de confirmar.
4. Activa el mod desde su tarjeta. En categorías que admiten varios mods, desactivar uno conserva los demás. En categorías de ranura única, activar otro sustituye la selección anterior.

Los formatos `.zip` y `.7z` se leen con el backend incluido. Para `.rar` hace falta que el backend detecte un ejecutable externo de 7-Zip. La búsqueda actual contempla ubicaciones de Windows y el comando `where`; no presupongas que instalar 7-Zip en Linux habilita ese formato.

Los packs pueden incluir componentes y variantes. Los fallos al alternar un componente o seleccionar una variante se muestran en la interfaz. Las herramientas de motor y los mods que requieren reemplazar archivos base protegidos necesitan una herramienta externa compatible.

## Navegar e instalar desde Nexus Mods

1. Abre **Explorar Nexus** en la barra superior o en la barra lateral.
2. Pega tu API Key personal de Nexus Mods y pulsa **Conectar**. La clave se valida en el acto y se guarda localmente en el directorio de datos (con permisos `0600` en Linux); puedes cerrar sesión desde la misma vista.
3. Busca por nombre o cambia el orden (populares, actualizados, etc.). El filtro de contenido adulto se aplica a la búsqueda.
4. Abre un mod para ver sus pestañas: **Descripción**, **Archivos**, **Imágenes**, **Logs** y **Stats**, con requisitos, mods que lo usan, estado de virus y enlaces a Posts/Bugs.
5. Con cuenta **Premium**, el botón **Instalar/Actualizar** de cada archivo lo descarga e instala directamente. Con cuenta **Free**, el botón **Descargar (nxm://)** abre el flujo del sitio y entrega el enlace a la aplicación.

La primera vez que uses `nxm://`, registra el manejador con **Registrar nxm://** (también disponible desde Configuración). La aplicación mantiene una sola instancia y reenvía los enlaces entrantes a la ventana ya abierta. Por defecto los distintos archivos descargados de un mismo mod se agrupan como partes activables dentro de una sola tarjeta (con subcarpetas aisladas `nx_<file_id>`); puedes cambiar este comportamiento, limpiar la caché de Nexus y controlar el borrado automático de archivos comprimidos tras instalar desde **Configuración → Nexus Mods**.

La ficha muestra la portada y las capturas incrustadas en la descripción del mod. Nexus no expone la galería completa del mod por API: los banners de donación y logotipos (Ko-fi, Buy Me a Coffee, Patreon, etc.) se descartan, se reutilizan miniaturas cacheadas (guardando la portada elegida y hasta 5 capturas de la descripción si está activado) y la galería completa se consulta con **Ver todas en Nexus**.

## Recuperar una biblioteca de Windows

1. Selecciona el juego que quieres recuperar.
2. Abre **Configuración → Recuperar biblioteca de Windows 11**.
3. Selecciona la carpeta `ModControlerPro` de `AppData/Roaming` de la instalación anterior, o una copia de esa carpeta. No selecciones la carpeta del juego ni solamente el directorio de un mod.
4. Revisa el resultado de la importación.

| Resultado | Significado |
| --- | --- |
| Importados | Se copiaron los archivos del mod y se creó su entrada en el catálogo de destino. |
| Omitidos | Ya existe una entrada o carpeta de destino, o la categoría/componentes no corresponden al perfil seleccionado. |
| Sin archivos | Falta la carpeta del mod o alguno de los archivos registrados en su catálogo. Ese mod no se importa. |

La importación conserva la estructura de archivos, las variantes y las portadas disponibles. Ajusta las rutas al destino y deja los mods sin activar. No traslada registros de despliegue, respaldos de la instalación anterior ni rutas a archivos fuente de Windows. Tampoco modifica la biblioteca de origen ni la instalación del juego.

Si un mod aparece como **sin archivos**, recupera una copia completa de su carpeta en la biblioteca anterior y vuelve a importar. Los mods que ya existen en el destino se omiten, por lo que repetir la operación no actualiza esos mods.

## Reparar mods incompletos

Un mod puede necesitar reparación aunque su carpeta exista: la validación comprueba los archivos registrados en `ModItem.files`, excluyendo las portadas cuyo nombre comienza por `preview.`. Las listas de componentes y variantes pueden contener nombres relativos a sus propias carpetas; no sustituyen la lista de archivos extraídos.

Desde el aviso de mods huérfanos puedes reparar un mod o iniciar la reparación del conjunto. El motor intenta, en este orden:

1. Encontrar una carpeta completa dentro de la biblioteca del juego.
2. Recuperar los archivos del comprimido fuente, conservando las rutas registradas y las carpetas de variantes. Si no puede identificar un archivo de forma inequívoca, esa estrategia falla.
3. Copiar los archivos desde el directorio activo del juego a la biblioteca. Para que el rescate se considere correcto deben estar todos los archivos necesarios; las subcarpetas se conservan.

Un comprimido que contiene únicamente `preview.*` no basta para reparar el mod. Si no hay una fuente completa, el mod permanece marcado para reparación y puedes volver a intentarlo después de recuperar los archivos. El resultado de cada mod indica si se recuperó desde una carpeta reubicada, un archivo fuente o el directorio del juego.

La adopción de mods externos es una operación diferente: sirve para catalogar los archivos que ya colocaste manualmente en la instalación y que la aplicación todavía no conoce.

## Portadas y portapapeles

Puedes asignar una imagen desde el menú de la tarjeta, pegar una imagen con el botón del portapapeles o usar `Ctrl + V` cuando la tarjeta tenga el foco. En Windows puedes preparar la captura con `Win + Shift + S`.

Las imágenes asignadas se validan y optimizan en Rust dentro de la carpeta del mod (JPEG calidad 88 para imágenes opacas o PNG cuando tienen transparencia, reduciendo portadas/galería hasta 1280 píxeles sin ampliar imágenes pequeñas; límite de entrada de 20 MiB y 8192 píxeles por lado). Un archivo inválido se rechaza antes de reemplazar la portada anterior. También puedes pegar o elegir portadas por paquete o variante, ajustar el encuadre (`Superior`, `Centrado`, `Ajustar completa`) y activar el difuminado de portadas `+18` desde **Opciones** o **Configuración → Nexus Mods**; las portadas personalizadas no se sobrescriben al actualizar desde Nexus.

El botón del portapapeles utiliza el acceso nativo desde Rust en Windows, X11 y Wayland. El atajo `Ctrl+V` puede entregar la imagen desde el escritorio y utiliza el mismo guardado validado en Rust. Si no hay una imagen compatible o el escritorio no permite leerla, se muestra el error.

Si una imagen falta, está dañada o falla al mostrarse, la tarjeta ofrece **Reintentar** y **Cambiar portada**. Las portadas de los juegos prueban una imagen alternativa de Steam cuando falla la fuente principal; si tampoco funciona, muestran su icono.

Las imágenes asignadas se guardan en la carpeta del mod. La tarjeta confirma el pegado después de que el backend guarde la imagen; los errores de lectura o guardado se muestran en la interfaz. Al copiar el nombre, la confirmación verde aparece después de completar la escritura al portapapeles.

Quitar una portada también retira su referencia de la lista de archivos extraídos si pertenecía al comprimido original, para que esa eliminación no marque el resto del mod como incompleto. Una portada `preview.*` ausente es opcional para la validación de archivos del mod. La eliminación se recuerda para evitar que otra captura del paquete vuelva a aparecer al recargar. La detección automática prefiere `preview.*` y nombres de portada reconocibles (`cover`, `thumbnail`, `screenshot`), en lugar de elegir cualquier textura.

Al exportar una portada oficial se genera un JPEG real. Se utiliza la copia local disponible; si hace falta descargarla desde Steam, el equipo debe tener `curl` y conexión. La descarga se valida antes de reemplazar el archivo de destino.

## Estados, filtros y selección de la biblioteca

La biblioteca distingue **cargando**, **error de lectura** y **biblioteca vacía**. Si falla una actualización, muestra el error y permite reintentar. Un fallo del estado del juego o del escaneo externo no descarta un catálogo leído correctamente; se muestra el aviso de la parte que falló.

Usa **Mostrar** para ver todos los mods, activos, incompletos o sin portada. Usa **Orden** para priorizar activos y nombre, fecha o tamaño. Para catálogos antiguos sin fecha registrada se utiliza la fecha disponible de su carpeta. Los filtros y la búsqueda se combinan.

Marca las casillas de las tarjetas o usa **Seleccionar visibles**. **Activar selección** abre la revisión de archivos y conflictos. **Desactivar selección** conserva los mods no seleccionados. Las operaciones se procesan en orden y se detienen ante el primer fallo; el mensaje indica cuántas se completaron. No constituyen una transacción global con reversión de todos los mods.

Para guardar un conjunto, selecciona los mods, introduce un nombre y pulsa **Guardar selección**. Guardar con un nombre existente actualiza ese conjunto. Cargarlo vuelve a seleccionar sus mods, sin activarlos automáticamente. Los conjuntos están aislados por juego y no cambian las variantes ni la configuración de componentes. Un mod eliminado de la biblioteca deja de estar disponible aunque figure en un conjunto antiguo.

La revisión previa muestra qué archivos se crearán, reemplazarán o retirarán y cuáles se conservarán por un conflicto. Desactiva el mod propietario o resuelve el conflicto antes de continuar. No puedes activar a la vez destinos repetidos ni dos mods para una misma ranura. En paquetes agrupados de Nexus (`nexus_mod_id`), dos ediciones principales (`MAIN` / `OLD_VERSION`) de la misma categoría se alternan automáticamente aunque sus `.pak` tengan nombres distintos (p. ej. CNS vs estándar); si ya existe el comprimido descargado en caché, la ficha muestra **En caché** + **Instalar local** (1 clic incluso en Nexus Free) y **Reintentar** lo reutiliza sin volver a descargar. El backend vuelve a comprobar el estado al aplicar, por lo que un cambio externo posterior a la revisión puede detener la activación.

## Diagnosticar, consultar errores y recuperar configuración

Abre **Configuración → Diagnóstico y recuperación → Diagnosticar juego**. El informe comprueba la instalación, permisos de lectura, escritura de la biblioteca, catálogo, integridad de archivos registrados, decodificación de portadas y mods externos. La escritura en la instalación se comprueba al desplegar; el diagnóstico no crea archivos en la carpeta del juego. Los botones de cada resultado llevan a la reparación, a la biblioteca o a las copias correspondientes. Puedes copiar el informe.

Al guardar cambios de `catalog.json` o `profiles.json`, la aplicación conserva hasta diez versiones anteriores en `history/<nombre-del-archivo>/`, junto al archivo. Desde **Copias de catálogos y perfiles**, selecciona el catálogo del juego o los perfiles de todos los juegos, elige una versión y confirma la restauración. Antes de recuperar una versión se respalda el archivo actual. Las rutas del catálogo restaurado deben pertenecer a la biblioteca del juego seleccionado.

Estas copias contienen configuración y metadatos. No recuperan archivos de mods eliminados ni revierten archivos del juego. Después de restaurar se vuelve a comprobar el estado real de la biblioteca y de la instalación. Para recuperar archivos de mods usa la reparación o una copia completa de la biblioteca.

**Historial del juego** muestra las notificaciones guardadas para ese juego, con fecha y copia de detalles. La retención es de 200 notificaciones en total para la aplicación. Si falla la vigilancia automática de carpetas, aparece un aviso y puedes **Actualizar manualmente**.

## ReShade y restauración del juego

ReShade Studio aparece en los perfiles compatibles. Para aplicar un preset debe existir al menos uno en la biblioteca. La alternancia de protección se habilita cuando se detecta ReShade y permite deshabilitar o rehabilitar el proxy `dxgi.dll`.

El reseteo seguro usa las rutas del perfil y los registros de despliegue para retirar mods o restaurar sus respaldos. Si un archivo desplegado cambió fuera de la aplicación, la operación informa del conflicto y lo conserva. Revisa ese conflicto antes de repetir el reseteo.

## Ubicación de los datos

| Plataforma | Directorio de datos |
| --- | --- |
| Windows | `%APPDATA%/ModControlerPro` |
| Linux con `XDG_DATA_HOME` absoluto | `$XDG_DATA_HOME/ModControlerPro` |
| Linux sin esa configuración | `~/.local/share/ModControlerPro` |

Dentro de esa raíz, `profiles.json` contiene los perfiles y `library/<game_id>/catalog.json` contiene el catálogo del juego. Las carpetas de mods, los registros `deployments/` y los respaldos `backups/` se guardan dentro de la biblioteca de cada juego. Usa **Configuración → Abrir carpeta de datos** para localizarla.

## Comprobación manual tras actualizar

Para revisar una instalación concreta, comprueba la selección de carpetas, la importación de un mod de prueba, el cambio entre juegos, el pegado de una portada y la persistencia del tema al reiniciar. Comprueba también la activación y desactivación con el juego cerrado y el inicio del juego desde la aplicación. En Nexus, verifica la conexión con tu API Key, una búsqueda, la apertura de la ficha y, si procede, la descarga/instalación de un archivo y el registro de `nxm://`.

Las pruebas automáticas de Rust (`cargo test --workspace`) cubren motor (`mcp-core`), decodificación real de imágenes a GPU, filtros/orden, aislamiento de respuestas asíncronas, los 12 temas dinámicos y navegación en ventana headless GPUI (`#[gpui_kit::test]`). En `mcp-core` también se validan el parseo GraphQL de Nexus (búsqueda, detalle, etiquetas `LegacyTag`, requisitos, archivos y galería) y el filtrado de banners de donación. Los diálogos nativos, el portapapeles real del sistema, la conexión real con Nexus y el lanzamiento con juegos reales en Windows y Linux siguen requiriendo comprobación manual. La validación en GitHub Actions se ejecuta al publicar los cambios.
