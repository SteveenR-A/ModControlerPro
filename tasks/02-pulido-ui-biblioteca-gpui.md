# Tarea 02 — Pulido visual de la Biblioteca y la estructura GPUI

- **Estado:** Implementado (pendiente comprobación visual manual en Wayland/Hyprland)
- **Origen:** Revisión visual de la captura de la Biblioteca (NieR: Automata, Proton, tema Tokyo Night, Hyprland)
- **Alcance:** `crates/mcp-gpui` (vistas) y, solo si hace falta, `crates/mcp-core/src/engine/images.rs` y `steam_detector.rs`

---

## Prompt

> Actúa como diseñador de producto e ingeniero Rust/GPUI senior en **Mod Controler Pro**. Pule la vista **Biblioteca** y el armazón de la app (barra de título, barra lateral, barra de estado) para que se vean limpios, con buen contraste y sin información repetida, sin romper los invariantes de `AGENTS.md` (aislamiento por juego, reset vainilla seguro, 12 temas por variables, `ui_scale`). Resuelve cada punto de abajo, mantén `cargo build -p mcp-gpui` sin advertencias y `cargo test --workspace` al 100%, y amplía `crates/mcp-gpui/tests/ui_smoke.rs` cuando el cambio se pueda probar sin ventana.

---

## Bloque A — Identidad del juego (miniaturas y repeticiones)

- [x] **Miniatura del juego pixelada o recortada:** en la barra de título, la tarjeta de la barra lateral y la cabecera de la biblioteca se ve un recorte borroso del `header.jpg` horizontal (aparece el texto «R:Autom…»). Para miniaturas cuadradas, usa primero `icon.*`; si no hay, recorta al centro `library_600x900.*` o `header.*` (con `object-fit: cover` en lugar de estirar). Si la imagen mide menos de 64 px, usa el monograma + `banner_color`.
- [x] **Juego repetido tres veces:** «NieR: Automata» aparece en la barra de título, en la tarjeta de la barra lateral y en la cabecera de la biblioteca. Deja la barra de título como selector compacto (miniatura + nombre + ▾), convierte la tarjeta de la barra lateral en un selector solo cuando el rail está colapsado, y en la cabecera de la biblioteca usa un banner con el `header.*` difuminado de fondo, el nombre, la insignia Proton y los contadores.
- [x] **Iconos redundantes en la píldora del juego:** la píldora muestra miniatura + icono de capas. Quita el icono de capas.
- [x] **Píldora «Listo» en la barra de título:** repite el estado de la barra de estado. Muéstrala solo durante una operación (desplegando, importando, escaneando) con un spinner y el texto de la acción.

## Bloque B — Tarjetas de mod

- [x] **Casillas de selección siempre visibles:** los cuadros oscuros tapan la esquina de cada portada. Muéstralos solo al pasar el ratón, cuando la tarjeta está seleccionada o cuando el modo de selección múltiple está activo (≥1 seleccionado), con fondo semitransparente y borde de `--accent`.
- [x] **Interruptores apagados casi invisibles:** el toggle inactivo es oscuro sobre oscuro. Dale al riel apagado un borde/fondo con contraste ≥ 3:1 (`--border-strong` / `--muted`) en los 12 temas y agranda el área clicable (≥ 32×20 px).
- [x] **«Activo» dicho dos veces:** la insignia «Activo», el borde verde y el toggle encendido dicen lo mismo. Conserva el toggle y un borde/acento lateral más visible. Pasa la insignia a un punto de color pequeño o elimínala, y reserva las insignias para estados de excepción (`Incompleto`, `Conflicto`, `Modificado externamente`).
- [x] **Tarjetas sin portada vacías:** el hueco gris con «Pegar · Elegir» domina la cuadrícula. Sustitúyelo por un placeholder con degradado del color de la categoría, el icono de la categoría y las iniciales del mod. Muestra las acciones «Pegar / Elegir / Soltar imagen» solo al pasar el ratón o con foco de teclado.
- [x] **Títulos truncados sin forma de leerlos:** «10H (pl000d) and 127-Type s…», «Gayle (pl010d) - No prosthetic…». Permite 2 líneas con `line-clamp`, añade un tooltip con el nombre completo y separa el sufijo técnico (`pl000d`, `pl010d`) en una etiqueta monoespaciada pequeña.
- [x] **Metadatos ambiguos:** «2B • 96.2 MB» frente a «Plugins • 307 KB» frente a «Texture • 806.5 MB» mezclan personaje, categoría y tipo con el mismo estilo. Usa un chip de categoría con su color de punto (igual que en la barra lateral) y el tamaño alineado a la derecha en texto atenuado.
- [x] **Estados de interacción:** añade `hover` (elevación o borde con `--accent` al 40 %), `focus-visible` para teclado y un estado `pressed`. Doble clic: abrir el inspector. Menú contextual (clic derecho): Activar, Cambiar portada, Abrir carpeta, Eliminar.

## Bloque C — Barra de herramientas, búsqueda y filtros

- [x] **Escala tipográfica incoherente:** los chips «Todos / Activos / Incompletos / Sin portada», «Activos + Nombre» y «Visibles (12)» quedan mucho más pequeños que el resto. Súbelos a la escala de contenido secundario (≈ 14 px × `ui_scale`) con altura mínima de 32 px.
- [x] **Distribución de la barra:** el buscador tiene ancho fijo y los filtros quedan aislados a la derecha. Usa una sola fila: buscador flexible (con icono 🔍, atajo `/` y botón ✕ para limpiar) → filtros segmentados → orden → vista cuadrícula/lista → refrescar.
- [x] **Iconos sin etiqueta:** añade tooltips con atajo a los iconos de lista y refrescar, y marca la vista activa (cuadrícula/lista).
- [x] **«Visibles (12)»:** el texto no deja claro que selecciona todo. Cámbialo por «Seleccionar visibles (12)» y, cuando haya selección, muestra una barra de acciones masivas fija (Activar · Desactivar · Mover de categoría · Eliminar · Cancelar) en lugar de la fila de filtros.
- [x] **Pluralización:** «3 activo(s) de 12 mod(s)» debe decir «3 de 12 mods activos» (o «1 mod activo»). Centraliza un helper `plural()`.

## Bloque D — Barra lateral

- [x] **Categorías vacías:** «9S Outfits 0» y «Armas 0» compiten con las demás. Atenúalas (opacidad 0.55) y añade la opción «Ocultar categorías vacías».
- [x] **Truncado «Plugins (WAX / LodMod…»:** añade un tooltip con el nombre completo o permite un ajuste en 2 líneas con sangría.
- [x] **Puntos de categoría:** asigna a cada categoría un color estable derivado del tema (paleta de 8 tonos) y reutilízalo en el chip de la tarjeta.
- [x] **Pie de la barra lateral redundante:** «3 activos · Tokyo Night» repite la barra de estado. Sustitúyelo por un selector rápido de tema (punto de color + nombre, clic → menú) o elimina el contador.
- [x] **Separación de secciones:** iguala el espaciado entre «NAVEGACIÓN» y «CATEGORÍAS», y reduce el peso del borde del elemento activo (fondo `--accent` al 15 % + barra lateral de 3 px en vez de recuadro completo).

## Bloque E — Barra de título y barra de estado

- [x] **Jerarquía de acciones:** «Jugar» (blanco sólido) destaca, pero «Reset Vainilla» tiene el mismo peso que «Importar». Pon «Jugar» con el color `--accent` del tema, «Importar» como secundario y «Reset Vainilla» como botón *ghost* con confirmación y color de advertencia al pasar el ratón.
- [x] **Toasts:** «Mod eliminado del catálogo.» aparece incrustado en el centro de la barra de estado. Muévelo a un toast flotante abajo a la derecha, con icono de estado, botón **Deshacer** cuando la acción lo permita, cierre automático a los 5 s y una cola de varios mensajes.
- [x] **Barra de estado:** organízala como izquierda = estado del monitor FS (punto verde/rojo), centro = vacío, derecha = atajos. No repitas el juego ni el contador de activos.

## Bloque F — Diseño general y accesibilidad

- [x] **Cuadrícula adaptable:** calcula las columnas por ancho mínimo de tarjeta (≈ 220 px × `ui_scale`), usa la misma relación de aspecto de portada (16:9) en todas y un `gap` uniforme de 16 px. Muestra un estado vacío ilustrado cuando el filtro no devuelve resultados.
- [x] **Contraste:** verifica que texto secundario, toggles apagados y bordes de tarjeta cumplan WCAG AA en los 12 temas (añade una prueba en `ui_smoke.rs` que calcule el contraste de los tokens de cada tema).
- [x] **Navegación por teclado:** flechas para moverse por la cuadrícula, `Espacio` para activar/desactivar, `Enter` para el inspector, `Supr` para eliminar con confirmación y `Ctrl+A` para seleccionar visibles.
- [x] **Animaciones sutiles:** transiciones de 120–160 ms en hover/toggle y aparición del inspector, respetando una opción «Reducir movimiento» en Configuración → Apariencia.

---

## Criterios de validación

- [x] `cargo build -p mcp-gpui` sin advertencias ni errores.
- [x] `cargo test --workspace` al 100%, con nuevas pruebas en `ui_smoke.rs` para pluralización, contraste de tokens por tema y visibilidad condicional de las casillas de selección.
- [ ] Comprobación manual en Wayland/Hyprland con `ui_scale` 0.95 y 1.30 en al menos 3 temas (uno claro, uno oscuro y uno de alto contraste), con y sin portadas.
