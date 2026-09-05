import React, { useState, useEffect } from "react";
import { X, Palette, Folder, FolderOpen, Save } from "lucide-react";
import { GameProfile } from "../types";
import { api } from "../lib/api";

interface SettingsModalProps {
  isOpen: boolean;
  onClose: () => void;
  activeGame: GameProfile | null;
  currentTheme: string;
  onChangeTheme: (theme: string) => void;
  onSaveGamePath: (newPath: string) => void;
}

interface ThemeDefinition {
  id: string;
  name: string;
  badge: string;
  dots: [string, string, string];
  desc: string;
}

export const SettingsModal: React.FC<SettingsModalProps> = ({
  isOpen,
  onClose,
  activeGame,
  currentTheme,
  onChangeTheme,
  onSaveGamePath,
}) => {
  const [gamePath, setGamePath] = useState(activeGame?.game_path || "");
  const [isBrowsing, setIsBrowsing] = useState(false);

  useEffect(() => {
    setGamePath(activeGame?.game_path || "");
  }, [activeGame?.id, activeGame?.game_path]);

  const handleBrowseWithExplorer = async () => {
    try {
      setIsBrowsing(true);
      const selected = await api.pickFolder(gamePath || undefined);
      if (selected) {
        setGamePath(selected);
        onSaveGamePath(selected);
      }
    } catch (err) {
      console.error(err);
    } finally {
      setIsBrowsing(false);
    }
  };

  if (!isOpen) return null;

  const themes: ThemeDefinition[] = [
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

  return (
    <div className="fixed inset-0 z-50 bg-black/80 backdrop-blur-md flex items-center justify-center p-4">
      <div className="bg-[#141622] border border-white/10 rounded-2xl max-w-5xl w-full shadow-2xl overflow-hidden flex flex-col max-h-[90vh] animate-fade-in">
        {/* Header */}
        <div className="p-5 border-b border-white/5 flex items-center justify-between">
          <div className="flex items-center gap-2.5">
            <Palette className="w-5 h-5 text-[#d4b26f]" />
            <h2 className="text-base font-bold text-gray-100">Configuración & Temas de Interfaz</h2>
          </div>
          <button onClick={onClose} className="text-gray-400 hover:text-gray-200 p-1 cursor-pointer">
            <X className="w-5 h-5" />
          </button>
        </div>

        {/* Content */}
        <div className="p-6 flex flex-col gap-6 overflow-y-auto">
          {/* Theme Selector (12 Themes Grid) */}
          <div>
            <div className="mb-4">
              <h3 className="text-xs font-bold uppercase tracking-wider text-gray-400">
                Selecciona tu Paleta de Colores
              </h3>
              <p className="text-xs text-gray-500 mt-0.5">
                Elige entre las 12 paletas prémium diseñadas para sesiones largas de ricing y juego.
              </p>
            </div>

            <div className="grid grid-cols-1 sm:grid-cols-2 lg:grid-cols-3 gap-3.5">
              {themes.map((t) => {
                const isSelected = currentTheme === t.id;
                return (
                  <div
                    key={t.id}
                    onClick={() => onChangeTheme(t.id)}
                    className={`p-4 rounded-xl border transition-all cursor-pointer flex flex-col justify-between select-none ${
                      isSelected
                        ? "bg-white/[0.08] border-sky-400/80 shadow-[0_0_15px_rgba(56,189,248,0.2)] ring-1 ring-sky-400/40"
                        : "bg-[#161824]/60 hover:bg-[#1a1d2c] border-white/5 hover:border-white/15"
                    }`}
                  >
                    <div>
                      {/* Card Header: Name + Badge */}
                      <div className="flex items-start justify-between gap-2 mb-2.5">
                        <h4 className="text-xs font-bold text-gray-100 tracking-wide">
                          {t.name}
                        </h4>
                        <span
                          className={`text-[10px] px-2 py-0.5 rounded font-medium shrink-0 ${
                            isSelected
                              ? "bg-emerald-500/20 text-emerald-400 border border-emerald-500/30 font-bold"
                              : "bg-white/[0.04] text-gray-400 border border-white/5"
                          }`}
                        >
                          {isSelected ? "Activo" : t.badge}
                        </span>
                      </div>

                      {/* Color dots */}
                      <div className="flex items-center gap-1.5 mb-3">
                        {t.dots.map((dot, idx) => (
                          <div
                            key={idx}
                            className="w-3.5 h-3.5 rounded-full border border-white/20 shadow-sm"
                            style={{ backgroundColor: dot }}
                          />
                        ))}
                      </div>

                      {/* Description */}
                      <p className="text-[11px] text-gray-400 leading-relaxed">
                        {t.desc}
                      </p>
                    </div>
                  </div>
                );
              })}
            </div>
          </div>

          {/* Game Path Section */}
          <div className="pt-4 border-t border-white/5 flex flex-col gap-3">
            <div className="flex items-center justify-between">
              <label className="text-xs font-bold uppercase tracking-wider text-gray-300 flex items-center gap-2">
                <Folder className="w-4 h-4 text-[#d4b26f]" />
                <span>Ruta de Instalación</span>
                {activeGame && (
                  <span className="text-[10px] px-2 py-0.5 rounded-full bg-[#d4b26f]/15 text-[#d4b26f] font-normal normal-case border border-[#d4b26f]/30">
                    {activeGame.name}
                  </span>
                )}
              </label>
            </div>

            <div className="flex flex-col sm:flex-row items-stretch sm:items-center gap-2.5">
              <button
                onClick={handleBrowseWithExplorer}
                disabled={isBrowsing}
                className="flex items-center justify-center gap-2 px-4 py-2.5 rounded-xl bg-gradient-to-r from-[#d4b26f] to-[#e5c380] hover:from-[#e0be7b] hover:to-[#f0ce8c] text-black text-xs font-bold transition-all shadow-md shadow-[#d4b26f]/20 cursor-pointer shrink-0 disabled:opacity-50"
              >
                <FolderOpen className="w-4 h-4 text-black stroke-[2.2]" />
                <span>{isBrowsing ? "Abriendo..." : "Abrir Explorador Windows 11"}</span>
              </button>

              <input
                type="text"
                value={gamePath}
                onChange={(e) => setGamePath(e.target.value)}
                placeholder="Ruta de la carpeta del juego..."
                className="flex-1 px-3.5 py-2.5 rounded-xl bg-black/40 border border-white/10 text-xs text-gray-100 outline-none focus:border-[#d4b26f] font-mono"
              />

              <button
                onClick={() => onSaveGamePath(gamePath)}
                className="flex items-center justify-center gap-1.5 px-4 py-2.5 rounded-xl bg-white/[0.08] hover:bg-white/[0.12] border border-white/10 text-gray-200 text-xs font-bold transition-all cursor-pointer shrink-0"
              >
                <Save className="w-3.5 h-3.5 text-[#d4b26f]" />
                <span>Guardar</span>
              </button>
            </div>
          </div>
        </div>
      </div>
    </div>
  );
};
