---
name: game-profile-extensibility
description: >-
  Guía para extender y añadir soporte para nuevos videojuegos en Mod Controler Pro.
  Explica cómo definir perfiles en Rust, configurar categorías, rutas de Steam y reglas de inyección.
---

# Guía de Extensibilidad de Perfiles de Juego

Esta habilidad guía la incorporación de nuevos videojuegos al motor universal de **Mod Controler Pro**.

## 1. Estructura de un Perfil de Juego

Los perfiles se definen en `src-tauri/src/engine/profiles.rs` y se serializan en `src-tauri/profiles.json`:

```rust
pub struct GameProfile {
    pub id: String,                  // Identificador único (ej: "elden_ring", "cyberpunk_2077")
    pub name: String,                // Nombre visible (ej: "Elden Ring")
    pub icon: String,                // Nombre del ícono de Lucide (ej: "Sword", "Flame", "Gamepad2")
    pub banner_color: String,        // Color de acento hexadecimal (ej: "#d4b26f")
    pub steam_app_id: Option<u32>,   // Steam App ID para autodetección (ej: 1245620)
    pub process_names: Vec<String>,  // Nombres de proceso para detectar ejecución (ej: ["eldenring.exe"])
    pub game_path: String,           // Ruta de instalación configurada
    pub library_path: String,        // Ruta local del catálogo (ej: "library/elden_ring")
    pub categories: Vec<GameCategory>, // Categorías de mods soportadas
    pub safe_reset_targets: Vec<String>, // Patrones de limpieza segura (ej: ["Mods/*.*"])
    pub supports_reshade: bool,      // Si soporta integración con ReShade
    pub supports_vortex_bridge: bool,// Si soporta el puente de descargas de Vortex
    pub is_installed: bool,          // Bandera de detección
}
```

## 2. Pasos para Agregar un Juego

1. **Definir Categorías:**
   Determinar la carpeta destino donde el motor inyecta los mods del juego (por ejemplo `~mods` para juegos Unreal Engine o `Mods` para juegos Unity).
2. **Configurar `safe_reset_targets`:**
   Añadir únicamente las carpetas relativas donde van los mods (ej: `["~mods/*.*"]`).
3. **Añadir Detección de Steam:**
   Establecer el `steam_app_id` correspondiente para que `steam_detector.rs` lo localice automáticamente en las bibliotecas de Steam del usuario.
4. **Verificar Aislamiento:**
   Asegurarse de crear la carpeta `src-tauri/library/<game_id>/` con un `catalog.json` vacío inicial `{ "categories": {} }`.
