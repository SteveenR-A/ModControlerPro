use gpui_kit::component::{Theme, ThemeColor, ThemeMode};
use gpui_kit::{rgb, rgba, App, Hsla, Rgba};
use mcp_core::engine::profiles::GameCategory;

#[derive(Debug, Clone, Copy)]
pub struct ThemeDef {
    pub id: &'static str,
    pub name: &'static str,
    pub badge: &'static str,
    pub desc: &'static str,
    pub is_light: bool,
    pub dots: [u32; 3],
    pub bg_primary: u32,
    pub bg_secondary: u32,
    pub bg_card: u32,
    pub bg_card_hover: u32,
    pub accent: u32,
    pub accent_hover: u32,
    pub accent_fg: u32,
    pub emerald_active: u32,
    pub text_main: u32,
    pub text_muted: u32,
    pub border_rgba: u32,
    pub border_active_rgba: u32,
}

pub const THEMES: &[ThemeDef] = &[
    ThemeDef {
        id: "yorha",
        name: "YoRHa (Por Defecto)",
        badge: "Oficial NieR",
        desc: "Estética original de NieR: Automata. Negro mate con acentos dorados y verde esmeralda.",
        is_light: false,
        dots: [0x121214, 0xe0bd75, 0x34d399],
        bg_primary: 0x0f1015,
        bg_secondary: 0x161822,
        bg_card: 0x1c1e2d,
        bg_card_hover: 0x24273a,
        accent: 0xe0bd75,
        accent_hover: 0xeecf8a,
        accent_fg: 0x0f1015,
        emerald_active: 0x34d399,
        text_main: 0xf7f8fa,
        text_muted: 0xb8c0cc,
        border_rgba: 0xffffff24,
        border_active_rgba: 0x34d39990,
    },
    ThemeDef {
        id: "mellow",
        name: "Mellow",
        badge: "Underrated",
        desc: "Pastel oscuro con verdes sage y lilas apagados. Calmado y minimalista.",
        is_light: false,
        dots: [0x161617, 0xc5a8e6, 0x86d993],
        bg_primary: 0x161617,
        bg_secondary: 0x1f1f22,
        bg_card: 0x27272b,
        bg_card_hover: 0x323238,
        accent: 0xc5a8e6,
        accent_hover: 0xd5bdf0,
        accent_fg: 0x161617,
        emerald_active: 0x86d993,
        text_main: 0xf2f2f5,
        text_muted: 0xb6b6c2,
        border_rgba: 0xffffff24,
        border_active_rgba: 0x86d99390,
    },
    ThemeDef {
        id: "catppuccin",
        name: "Catppuccin Mocha",
        badge: "Favorito Ricing",
        desc: "Paleta pastel cálida con acentos mauve y flamingo sobre fondo azulado oscuro.",
        is_light: false,
        dots: [0x181825, 0xcba6f7, 0xf5c2e7],
        bg_primary: 0x181825,
        bg_secondary: 0x1e1e2e,
        bg_card: 0x2a2b3d,
        bg_card_hover: 0x383a52,
        accent: 0xcba6f7,
        accent_hover: 0xf5c2e7,
        accent_fg: 0x181825,
        emerald_active: 0xa6e3a1,
        text_main: 0xe6ecff,
        text_muted: 0xbac2de,
        border_rgba: 0xffffff24,
        border_active_rgba: 0xa6e3a190,
    },
    ThemeDef {
        id: "catppuccin_latte",
        name: "Catppuccin Latte (Claro)",
        badge: "Modo Día",
        desc: "Tema claro diurno con contraste WCAG AA, superficies suaves y acento azul zafiro.",
        is_light: true,
        dots: [0xeff1f5, 0x1e66f5, 0x20883c],
        bg_primary: 0xeff1f5,
        bg_secondary: 0xe4e8f0,
        bg_card: 0xffffff,
        bg_card_hover: 0xdce0e8,
        accent: 0x1e66f5,
        accent_hover: 0x1753cc,
        accent_fg: 0xffffff,
        emerald_active: 0x20883c,
        text_main: 0x1e2030,
        text_muted: 0x4c4f69,
        border_rgba: 0x00000024,
        border_active_rgba: 0x20883c90,
    },
    ThemeDef {
        id: "cyberpunk",
        name: "Cyberpunk 2077",
        badge: "Alta Energía",
        desc: "Alto contraste futurista con amarillo radioactivo, cian neón y negro absoluto.",
        is_light: false,
        dots: [0x0a0b0e, 0xfcee0a, 0x00f0ff],
        bg_primary: 0x0a0b0e,
        bg_secondary: 0x12141a,
        bg_card: 0x1a1d26,
        bg_card_hover: 0x242834,
        accent: 0xfcee0a,
        accent_hover: 0xfff033,
        accent_fg: 0x0a0b0e,
        emerald_active: 0x00f0ff,
        text_main: 0xffffff,
        text_muted: 0xbcc4d0,
        border_rgba: 0xffffff24,
        border_active_rgba: 0x00f0ff99,
    },
    ThemeDef {
        id: "tokyo_night",
        name: "Tokyo Night",
        badge: "Inspirado Tokio",
        desc: "Ambiente nocturno inspirado en los carteles de neón bajo la lluvia en Tokio.",
        is_light: false,
        dots: [0x15161e, 0x7aa2f7, 0xbb9af7],
        bg_primary: 0x15161e,
        bg_secondary: 0x1a1b26,
        bg_card: 0x24283b,
        bg_card_hover: 0x2f354f,
        accent: 0x7aa2f7,
        accent_hover: 0x89b4fa,
        accent_fg: 0x15161e,
        emerald_active: 0x73daca,
        text_main: 0xe2e8ff,
        text_muted: 0xb4bfe0,
        border_rgba: 0xffffff24,
        border_active_rgba: 0x73daca90,
    },
    ThemeDef {
        id: "dracula",
        name: "Dracula",
        badge: "Clásico Gótico",
        desc: "Tema oscuro con púrpuras, rosas vibrantes y acentos verde vampiro.",
        is_light: false,
        dots: [0x1f202a, 0xbd93f9, 0xff79c6],
        bg_primary: 0x1f202a,
        bg_secondary: 0x282a36,
        bg_card: 0x323546,
        bg_card_hover: 0x44475a,
        accent: 0xbd93f9,
        accent_hover: 0xff79c6,
        accent_fg: 0x1f202a,
        emerald_active: 0x50fa7b,
        text_main: 0xfafaf5,
        text_muted: 0xbcc6e6,
        border_rgba: 0xffffff24,
        border_active_rgba: 0x50fa7b90,
    },
    ThemeDef {
        id: "rose_pine",
        name: "Rosé Pine",
        badge: "Popular Hyprland",
        desc: "Púrpura profundo con acentos durazno, oro suave y lavanda. Elegante y minimalista.",
        is_light: false,
        dots: [0x15131f, 0xf27a9c, 0xf6c177],
        bg_primary: 0x15131f,
        bg_secondary: 0x1c1a2a,
        bg_card: 0x26233a,
        bg_card_hover: 0x332f4d,
        accent: 0xf27a9c,
        accent_hover: 0xf6c177,
        accent_fg: 0x15131f,
        emerald_active: 0x56d3c8,
        text_main: 0xf4f2ff,
        text_muted: 0xc2bddc,
        border_rgba: 0xffffff24,
        border_active_rgba: 0x56d3c890,
    },
    ThemeDef {
        id: "gruvbox",
        name: "Gruvbox Dark",
        badge: "Clásico Ricing",
        desc: "Tonos cálidos terrosos. Diseñado para descansar la vista en sesiones prolongadas.",
        is_light: false,
        dots: [0x1d2021, 0xfabd2f, 0xfe8019],
        bg_primary: 0x1d2021,
        bg_secondary: 0x262626,
        bg_card: 0x353230,
        bg_card_hover: 0x4a4441,
        accent: 0xfabd2f,
        accent_hover: 0xfe8019,
        accent_fg: 0x1d2021,
        emerald_active: 0xb8bb26,
        text_main: 0xf5ead0,
        text_muted: 0xd0c2a8,
        border_rgba: 0xffffff24,
        border_active_rgba: 0xb8bb2690,
    },
    ThemeDef {
        id: "everforest",
        name: "Everforest",
        badge: "Naturaleza",
        desc: "Verde bosque orgánico con toques cálidos. Máxima relajación visual.",
        is_light: false,
        dots: [0x232a2e, 0xa7c080, 0xdbbc7f],
        bg_primary: 0x232a2e,
        bg_secondary: 0x2b3339,
        bg_card: 0x343f44,
        bg_card_hover: 0x414e54,
        accent: 0xa7c080,
        accent_hover: 0xdbbc7f,
        accent_fg: 0x232a2e,
        emerald_active: 0x83c092,
        text_main: 0xebe2cc,
        text_muted: 0xbecbbf,
        border_rgba: 0xffffff24,
        border_active_rgba: 0x83c09290,
    },
    ThemeDef {
        id: "oxocarbon",
        name: "Oxocarbon",
        badge: "Ideal para OLED",
        desc: "Negro casi puro con acentos IBM blue y magenta neón. Alto contraste.",
        is_light: false,
        dots: [0x161616, 0x33b1ff, 0xee5396],
        bg_primary: 0x161616,
        bg_secondary: 0x121212,
        bg_card: 0x262626,
        bg_card_hover: 0x333333,
        accent: 0x33b1ff,
        accent_hover: 0xee5396,
        accent_fg: 0x121212,
        emerald_active: 0x42be65,
        text_main: 0xffffff,
        text_muted: 0xc0c0c8,
        border_rgba: 0xffffff26,
        border_active_rgba: 0x33b1ff99,
    },
    ThemeDef {
        id: "nord",
        name: "Nord (Ártico)",
        badge: "Estilo Nórdico",
        desc: "Diseño glacial con tonos azul escarcha, cian ártico y grises fríos.",
        is_light: false,
        dots: [0x242933, 0x88c0d0, 0x81a1c1],
        bg_primary: 0x242933,
        bg_secondary: 0x2e3440,
        bg_card: 0x3b4252,
        bg_card_hover: 0x434c5e,
        accent: 0x88c0d0,
        accent_hover: 0x81a1c1,
        accent_fg: 0x242933,
        emerald_active: 0xa3be8c,
        text_main: 0xf4f6fa,
        text_muted: 0xd8dee9,
        border_rgba: 0xffffff24,
        border_active_rgba: 0xa3be8c90,
    },
    ThemeDef {
        id: "kanagawa",
        name: "Kanagawa",
        badge: "Estética Japonesa",
        desc: "Inspirado en la pintura 'La Gran Ola'. Azules índigo y rojos otoñales suaves.",
        is_light: false,
        dots: [0x16161d, 0x7e9cd8, 0xe46876],
        bg_primary: 0x16161d,
        bg_secondary: 0x1f1f28,
        bg_card: 0x2a2a37,
        bg_card_hover: 0x363646,
        accent: 0x7e9cd8,
        accent_hover: 0xe46876,
        accent_fg: 0x16161d,
        emerald_active: 0x98bb6c,
        text_main: 0xeee9d2,
        text_muted: 0xbebca8,
        border_rgba: 0xffffff24,
        border_active_rgba: 0x98bb6c90,
    },
];

pub fn find_theme(id: &str) -> &'static ThemeDef {
    THEMES
        .iter()
        .find(|t| t.id == id)
        .unwrap_or(&THEMES[0])
}

#[derive(Debug, Clone, Copy)]
pub struct Palette {
    pub def: &'static ThemeDef,
    pub bg_primary: Hsla,
    pub bg_secondary: Hsla,
    pub bg_card: Hsla,
    pub bg_card_hover: Hsla,
    pub accent: Hsla,
    pub accent_hover: Hsla,
    pub accent_fg: Hsla,
    pub emerald: Hsla,
    pub text_main: Hsla,
    pub text_muted: Hsla,
    pub border: Hsla,
    pub border_strong: Hsla,
    pub border_active: Hsla,
    pub switch_off: Hsla,
    pub switch_thumb: Hsla,
    pub danger: Hsla,
    pub warning: Hsla,
}

impl Palette {
    pub fn from_id(id: &str) -> Self {
        let def = find_theme(id);
        let bg_primary: Hsla = rgb(def.bg_primary).into();
        let bg_secondary: Hsla = rgb(def.bg_secondary).into();
        let bg_card: Hsla = rgb(def.bg_card).into();
        let text_main: Hsla = rgb(def.text_main).into();
        let switch_thumb: Hsla = rgb(0xffffff).into();

        let border_strong = derive_control_surface(
            def.bg_card,
            def.bg_primary,
            def.text_main,
            3.05,
            None,
        );
        let switch_target = if def.is_light { def.text_main } else { 0xffffff };
        let switch_off = derive_control_surface(
            def.bg_card,
            def.bg_primary,
            switch_target,
            3.05,
            Some((switch_thumb, 3.05)),
        );

        Self {
            def,
            bg_primary,
            bg_secondary,
            bg_card,
            bg_card_hover: rgb(def.bg_card_hover).into(),
            accent: rgb(def.accent).into(),
            accent_hover: rgb(def.accent_hover).into(),
            accent_fg: rgb(def.accent_fg).into(),
            emerald: rgb(def.emerald_active).into(),
            text_main,
            text_muted: rgb(def.text_muted).into(),
            border: rgba(def.border_rgba).into(),
            border_strong,
            border_active: rgba(def.border_active_rgba).into(),
            switch_off,
            switch_thumb,
            danger: rgb(0xef4444).into(),
            warning: rgb(0xf59e0b).into(),
        }
    }
}

fn srgb_channel_luminance(c: f32) -> f32 {
    if c <= 0.03928 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

pub fn relative_luminance_rgba(c: Rgba) -> f32 {
    0.2126 * srgb_channel_luminance(c.r)
        + 0.7152 * srgb_channel_luminance(c.g)
        + 0.0722 * srgb_channel_luminance(c.b)
}

pub fn contrast_ratio_hsla(a: Hsla, b: Hsla) -> f32 {
    let la = relative_luminance_rgba(Rgba::from(a));
    let lb = relative_luminance_rgba(Rgba::from(b));
    let (hi, lo) = if la >= lb { (la, lb) } else { (lb, la) };
    (hi + 0.05) / (lo + 0.05)
}

fn lerp_rgb_u32(from_hex: u32, to_hex: u32, t: f32) -> Hsla {
    let fr = ((from_hex >> 16) & 0xff) as f32;
    let fg = ((from_hex >> 8) & 0xff) as f32;
    let fb = (from_hex & 0xff) as f32;
    let tr = ((to_hex >> 16) & 0xff) as f32;
    let tg = ((to_hex >> 8) & 0xff) as f32;
    let tb = (to_hex & 0xff) as f32;
    let r = (fr + (tr - fr) * t).round().clamp(0.0, 255.0) as u32;
    let g = (fg + (tg - fg) * t).round().clamp(0.0, 255.0) as u32;
    let b = (fb + (tb - fb) * t).round().clamp(0.0, 255.0) as u32;
    rgb((r << 16) | (g << 8) | b).into()
}

/// Deriva un color opaco de control/borde que mantiene contraste suficiente sobre
/// `bg_card` y `bg_primary` (y opcionalmente frente a un pulgar/etiqueta interior).
fn derive_control_surface(
    bg_card_hex: u32,
    bg_primary_hex: u32,
    target_hex: u32,
    min_bg_ratio: f32,
    inner_check: Option<(Hsla, f32)>,
) -> Hsla {
    let bg_card: Hsla = rgb(bg_card_hex).into();
    let bg_primary: Hsla = rgb(bg_primary_hex).into();
    for step in 12..=88 {
        let t = step as f32 / 100.0;
        let candidate = lerp_rgb_u32(bg_card_hex, target_hex, t);
        if contrast_ratio_hsla(candidate, bg_card) >= min_bg_ratio
            && contrast_ratio_hsla(candidate, bg_primary) >= min_bg_ratio
        {
            if let Some((inner, min_inner_ratio)) = inner_check {
                if contrast_ratio_hsla(inner, candidate) < min_inner_ratio {
                    continue;
                }
            }
            return candidate;
        }
    }
    lerp_rgb_u32(bg_card_hex, target_hex, 0.42)
}

/// Paleta de 8 acentos semánticos armonizados para distinguir categorías en sidebar y tarjetas.
pub fn category_palette(palette: &Palette) -> [Hsla; 8] {
    [
        palette.accent,
        palette.emerald,
        rgb(0x60a5fa).into(), // Azul claro legible
        rgb(0xf472b6).into(), // Rosa suave
        rgb(0xfbbf24).into(), // Ámbar cálido
        rgb(0x2dd4bf).into(), // Turquesa
        rgb(0xa78bfa).into(), // Lavanda
        rgb(0xfb7185).into(), // Coral
    ]
}

pub fn category_color(cat_id: &str, categories: &[GameCategory], palette: &Palette) -> Hsla {
    let colors = category_palette(palette);
    if let Some(pos) = categories.iter().position(|c| c.id == cat_id) {
        colors[pos % colors.len()]
    } else {
        let hash = cat_id
            .bytes()
            .fold(0usize, |acc, b| acc.wrapping_mul(31).wrapping_add(b as usize));
        colors[hash % colors.len()]
    }
}

pub const BASE_FONT_SIZE: f32 = 15.0;

pub const UI_SCALE_PRESETS: &[(f32, &str)] = &[
    (0.95, "Compacta (95%)"),
    (1.0, "Estándar (100%)"),
    (1.15, "Cómoda (115%)"),
    (1.30, "Grande (130%)"),
];

pub fn effective_font_size(ui_scale: f32) -> f32 {
    BASE_FONT_SIZE * mcp_core::services::sanitize_ui_scale(ui_scale)
}

pub fn apply_theme(theme_id: &str, cx: &mut App) -> Palette {
    apply_theme_with_scale(theme_id, 1.0, cx)
}

pub fn apply_theme_with_scale(theme_id: &str, ui_scale: f32, cx: &mut App) -> Palette {
    let palette = Palette::from_id(theme_id);
    let (mode, base_colors) = if palette.def.is_light {
        (ThemeMode::Light, (*ThemeColor::light()).clone())
    } else {
        (ThemeMode::Dark, (*ThemeColor::dark()).clone())
    };
    Theme::change(mode, None, cx);
    let mut colors = base_colors;

    colors.background = palette.bg_primary;
    colors.foreground = palette.text_main;
    colors.muted = palette.bg_card;
    colors.muted_foreground = palette.text_muted;
    colors.border = palette.border;
    colors.input = palette.border_strong;
    colors.ring = palette.accent;
    colors.caret = palette.accent;
    colors.selection = palette.accent.opacity(0.25);

    colors.title_bar = palette.bg_secondary;
    colors.title_bar_border = palette.border;
    colors.status_bar = palette.bg_secondary;
    colors.status_bar_border = palette.border;

    colors.sidebar = palette.bg_secondary;
    colors.sidebar_border = palette.border;
    colors.sidebar_foreground = palette.text_main;
    colors.sidebar_accent = palette.bg_card;
    colors.sidebar_accent_foreground = palette.accent;
    colors.sidebar_primary = palette.accent;
    colors.sidebar_primary_foreground = palette.accent_fg;

    colors.popover = palette.bg_secondary;
    colors.popover_foreground = palette.text_main;
    colors.group_box = palette.bg_card;
    colors.group_box_foreground = palette.text_main;

    colors.primary = palette.accent;
    colors.primary_hover = palette.accent_hover;
    colors.primary_active = palette.accent_hover;
    colors.primary_foreground = palette.accent_fg;

    colors.secondary = palette.bg_card;
    colors.secondary_hover = palette.bg_card_hover;
    colors.secondary_active = palette.bg_card_hover;
    colors.secondary_foreground = palette.text_main;

    colors.accent = palette.bg_card_hover;
    colors.accent_foreground = palette.text_main;

    colors.button = palette.bg_card;
    colors.button_hover = palette.bg_card_hover;
    colors.button_active = palette.bg_card_hover;
    colors.button_foreground = palette.text_main;
    colors.button_primary = palette.accent;
    colors.button_primary_hover = palette.accent_hover;
    colors.button_primary_active = palette.accent_hover;
    colors.button_primary_foreground = palette.accent_fg;

    colors.success = palette.emerald;
    colors.success_hover = palette.emerald;
    colors.success_active = palette.emerald;
    colors.success_foreground = palette.bg_primary;

    colors.warning = palette.warning;
    colors.warning_hover = palette.warning;
    colors.warning_active = palette.warning;
    colors.warning_foreground = palette.bg_primary;

    colors.danger = palette.danger;
    colors.danger_hover = palette.danger;
    colors.danger_active = palette.danger;
    colors.danger_foreground = rgb(0xffffff).into();

    colors.list = palette.bg_primary;
    colors.list_even = palette.bg_secondary;
    colors.list_hover = palette.bg_card_hover;
    colors.list_active = palette.bg_card;
    colors.list_active_border = palette.accent;
    colors.list_head = palette.bg_secondary;

    colors.table = palette.bg_primary;
    colors.table_even = palette.bg_secondary;
    colors.table_hover = palette.bg_card_hover;
    colors.table_active = palette.bg_card;
    colors.table_active_border = palette.accent;
    colors.table_head = palette.bg_secondary;
    colors.table_head_foreground = palette.text_muted;
    colors.table_row_border = palette.border;

    colors.switch = palette.switch_off;
    colors.switch_thumb = palette.switch_thumb;

    colors.tab_bar = palette.bg_secondary;
    colors.tab_bar_segmented = palette.bg_card;
    colors.tab = palette.bg_secondary;
    colors.tab_active = palette.bg_card;
    colors.tab_foreground = palette.text_muted;
    colors.tab_active_foreground = palette.text_main;

    colors.window_border = palette.border;

    let base_font = effective_font_size(ui_scale);
    Theme::update(cx, |theme| {
        theme.colors = colors;
        theme.radius = gpui_kit::px(6.0);
        theme.radius_lg = gpui_kit::px(8.0);
        theme.font_size = gpui_kit::px(base_font);
        theme.mono_font_size = gpui_kit::px(base_font * 0.9);
    });
    Theme::sync_scrollbar_appearance(cx);

    palette
}
