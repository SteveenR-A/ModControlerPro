export interface ThemeDefinition {
  id: string;
  name: string;
  badge: string;
  dots: [string, string, string];
  desc: string;
}

export const themes: ThemeDefinition[] = [
  {
    id: "yorha",
    name: "YoRHa (Por Defecto)",
    badge: "Oficial NieR",
    dots: ["#121214", "#d4b26f", "#2ecc71"],
    desc: "Estética original de NieR: Automata. Negro mate con acentos dorados y verde esmeralda.",
  },
  {
    id: "mellow",
    name: "Mellow",
    badge: "Underrated",
    dots: ["#161617", "#bca0dc", "#a8c5a0"],
    desc: "Pastel oscuro con verdes sage y lilas apagados. Calmado y diferente a todos los actuales.",
  },
  {
    id: "catppuccin",
    name: "Catppuccin Mocha",
    badge: "Favorito Ricing",
    dots: ["#1e1e2e", "#cba6f7", "#f5c2e7"],
    desc: "Paleta pastel cálida con acentos mauve y flamingo sobre fondo azulado oscuro.",
  },
  {
    id: "cyberpunk",
    name: "Cyberpunk 2077",
    badge: "Alta Energía",
    dots: ["#0a0b0e", "#fcee0a", "#00f0ff"],
    desc: "Alto contraste futurista con amarillo radioactivo, cian neón y negro absoluto.",
  },
  {
    id: "tokyo_night",
    name: "Tokyo Night",
    badge: "Inspirado Tokio",
    dots: ["#1a1b26", "#7aa2f7", "#bb9af7"],
    desc: "Ambiente nocturno inspirado en los carteles de neón bajo la lluvia en Tokio.",
  },
  {
    id: "dracula",
    name: "Dracula",
    badge: "Clásico Gótico",
    dots: ["#282a36", "#bd93f9", "#ff79c6"],
    desc: "El legendario tema oscuro con púrpuras, rosas vibrantes y acentos verde vampiro.",
  },
  {
    id: "rose_pine",
    name: "Rosé Pine",
    badge: "Popular Hyprland",
    dots: ["#191724", "#eb6f92", "#f6c177"],
    desc: "Púrpura profundo con acentos durazno, oro suave y lavanda. Elegante y minimalista.",
  },
  {
    id: "gruvbox",
    name: "Gruvbox Dark",
    badge: "Clásico Ricing",
    dots: ["#282828", "#fabd2f", "#fe8019"],
    desc: "Tonos cálidos terrosos. Diseñado para descansar la vista en sesiones prolongadas.",
  },
  {
    id: "everforest",
    name: "Everforest",
    badge: "Naturaleza",
    dots: ["#2d353b", "#a7c080", "#dbbc7f"],
    desc: "Verde bosque orgánico con toques cálidos. Máxima relajación visual.",
  },
  {
    id: "oxocarbon",
    name: "Oxocarbon",
    badge: "Ideal para OLED",
    dots: ["#161616", "#33b1ff", "#ee5396"],
    desc: "Negro casi puro con acentos IBM blue y magenta neón. Alto contraste.",
  },
  {
    id: "nord",
    name: "Nord (Ártico)",
    badge: "Estilo Nórdico",
    dots: ["#2e3440", "#88c0d0", "#81a1c1"],
    desc: "Diseño glacial con tonos azul escarcha, cian ártico y grises fríos.",
  },
  {
    id: "kanagawa",
    name: "Kanagawa",
    badge: "Estética Japonesa",
    dots: ["#1f1f28", "#7e9cd8", "#e46876"],
    desc: "Inspirado en la pintura 'La Gran Ola'. Azules índigo y rojos otoñales suaves.",
  },
];
