# Guía de uso y recuperación de bibliotecas

Esta guía describe el comportamiento de Mod Controler Pro 1.3.1. Para instalar o compilar la aplicación, consulta el [README](../README.md).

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

Las imágenes asignadas se guardan en la carpeta del mod. La tarjeta confirma el pegado después de que el backend guarde la imagen; los errores de lectura o guardado se muestran en la interfaz. Al copiar el nombre, la confirmación verde aparece después de completar la escritura al portapapeles.

Quitar una portada también retira su referencia de la lista de archivos extraídos si pertenecía al comprimido original, para que esa eliminación no marque el resto del mod como incompleto. Una portada `preview.*` ausente es opcional para la validación de archivos del mod.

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

Para revisar una instalación concreta, comprueba la selección de carpetas, la importación de un mod de prueba, el cambio entre juegos, el pegado de una portada y la persistencia del tema al reiniciar. Comprueba también la activación y desactivación con el juego cerrado y el inicio del juego desde la aplicación.

La revisión del 10 de octubre de 2026 validó las pruebas automáticas en Linux y la compilación del frontend. Los diálogos nativos, el portapapeles y el funcionamiento con juegos reales en Windows siguen requiriendo una comprobación manual.
