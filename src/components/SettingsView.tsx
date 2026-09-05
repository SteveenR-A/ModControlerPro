import React, { useState, useEffect } from "react";
import { Palette, Folder, FolderOpen, Save, CheckCircle2, AlertCircle } from "lucide-react";
import { GameProfile } from "../types";
import { api } from "../lib/api";

interface SettingsViewProps {
  activeGame: GameProfile | null;
  currentTheme: string;
  onChangeTheme: (theme: string) => void;
  onSaveGamePath: (newPath: string) => void;
  onToast?: (type: "success" | "error" | "info", msg: string) => void;
}

interface ThemeDefinition {
  id: string;
  name: string;
  badge: string;
  dots: [string, string, string];
  desc: string;
}

export const SettingsView: React.FC<SettingsViewProps> = ({
  activeGame,
  currentTheme,
  onChangeTheme,
  onSaveGamePath,
  onToast,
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
        if (onToast) {
          onToast("success", `Ruta vinculada mediante el Explorador de Windows.`);
        }
      }
    } catch (err: any) {
      if (onToast) {
        onToast("error", `Error al abrir el explorador: ${err}`);
      }
    } finally {
      setIsBrowsing(false);
    }
  };

  const handleManualSave = () => {
    if (!gamePath.trim()) {
      if (onToast) onToast("error", "Por favor ingresa una ruta válida.");
      return;
    }
    onSaveGamePath(gamePath.trim());
    if (onToast) {
      onToast("success", "Ruta de instalación guardada correctamente.");
    }
  };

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
    <div className="h-full overflow-y-auto p-8 max-w-6xl w-full mx-auto animate-fade-in flex flex-col gap-8">
      {/* Header */}
      <div className="flex flex-col gap-1 border-b border-white/5 pb-5 shrink-0">
        <div className="flex items-center gap-2.5">
          <Palette className="w-5 h-5 text-[#d4b26f]" />
          <h2 className="text-xl font-bold text-gray-100 tracking-wide">Configuración General</h2>
        </div>
        <p className="text-xs text-gray-400">
          Personaliza la estética del sistema de mods y administra la ubicación de tus juegos en Windows.
        </p>
      </div>

      {/* SECTION 1: Theme Selector (12 Themes Grid) */}
      <div className="flex flex-col gap-4">
        <div>
          <h3 className="text-xs font-bold uppercase tracking-wider text-gray-300">
            Paleta de Colores & Tema de Interfaz
          </h3>
          <p className="text-xs text-gray-500 mt-0.5">
            Selecciona entre las 12 paletas prémium con aplicación instantánea en toda la interfaz.
          </p>
        </div>

        <div className="grid grid-cols-1 sm:grid-cols-2 lg:grid-cols-3 xl:grid-cols-4 gap-3.5">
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

                  <div className="flex items-center gap-1.5 mb-3">
                    {t.dots.map((dot, idx) => (
                      <div
                        key={idx}
                        className="w-3.5 h-3.5 rounded-full border border-white/20 shadow-sm"
                        style={{ backgroundColor: dot }}
                      />
                    ))}
                  </div>

                  <p className="text-[11px] text-gray-400 leading-relaxed">
                    {t.desc}
                  </p>
                </div>
              </div>
            );
          })}
        </div>
      </div>

      {/* SECTION 2: Dynamic Game Path Section (Windows 11 Explorer Integration) */}
      <div className="pt-6 border-t border-white/5 flex flex-col gap-4">
        <div className="flex items-center justify-between">
          <div>
            <h3 className="text-xs font-bold uppercase tracking-wider text-gray-300 flex items-center gap-2">
              <Folder className="w-4 h-4 text-[#d4b26f]" />
              <span>Ruta de la Carpeta del Juego</span>
              {activeGame && (
                <span className="text-[10px] px-2 py-0.5 rounded-full bg-[#d4b26f]/15 text-[#d4b26f] font-normal normal-case border border-[#d4b26f]/30">
                  {activeGame.name}
                </span>
              )}
            </h3>
            <p className="text-xs text-gray-500 mt-0.5">
              Selecciona o cambia la carpeta raíz donde se encuentra instalado el juego seleccionado.
            </p>
          </div>

          {gamePath ? (
            <div className="flex items-center gap-1.5 text-xs text-emerald-400 bg-emerald-500/10 border border-emerald-500/20 px-3 py-1 rounded-full font-medium">
              <CheckCircle2 className="w-3.5 h-3.5" />
              <span>Ruta Vinculada</span>
            </div>
          ) : (
            <div className="flex items-center gap-1.5 text-xs text-amber-400 bg-amber-500/10 border border-amber-500/20 px-3 py-1 rounded-full font-medium">
              <AlertCircle className="w-3.5 h-3.5" />
              <span>Pendiente de Configurar</span>
            </div>
          )}
        </div>

        {/* Action Container: Native Windows Explorer Button + Input Card */}
        <div className="bg-[#141620]/80 border border-white/10 rounded-2xl p-5 flex flex-col gap-4 shadow-lg">
          <div className="flex flex-col sm:flex-row items-stretch sm:items-center gap-3">
            {/* Primary Action Button: Windows 11 Explorer */}
            <button
              onClick={handleBrowseWithExplorer}
              disabled={isBrowsing}
              className="flex items-center justify-center gap-2 px-5 py-3 rounded-xl bg-gradient-to-r from-[#d4b26f] to-[#e5c380] hover:from-[#e0be7b] hover:to-[#f0ce8c] text-black text-xs font-bold transition-all shadow-md shadow-[#d4b26f]/25 active:scale-[0.99] cursor-pointer shrink-0 disabled:opacity-50"
            >
              <FolderOpen className="w-4 h-4 text-black stroke-[2.2]" />
              <span>{isBrowsing ? "Abriendo Explorador..." : "Abrir Explorador de Windows 11"}</span>
            </button>

            {/* Path Display & Input */}
            <div className="flex-1 relative">
              <input
                type="text"
                value={gamePath}
                onChange={(e) => setGamePath(e.target.value)}
                placeholder="Selecciona la carpeta con el botón o pega la ruta aquí..."
                className="w-full px-4 py-3 rounded-xl bg-black/50 border border-white/10 focus:border-[#d4b26f]/60 text-xs text-gray-100 font-mono outline-none transition-all placeholder-gray-500"
              />
            </div>

            {/* Save Button (for manual edits) */}
            <button
              onClick={handleManualSave}
              className="flex items-center justify-center gap-2 px-4 py-3 rounded-xl bg-white/[0.06] hover:bg-white/[0.1] border border-white/10 text-gray-200 text-xs font-semibold transition-all cursor-pointer shrink-0"
              title="Guardar cambios manuales"
            >
              <Save className="w-4 h-4 text-[#d4b26f]" />
              <span>Guardar</span>
            </button>
          </div>

          <div className="flex items-center gap-2 text-[11px] text-gray-400">
            <span className="text-gray-500 font-mono">Tip:</span> Al pulsar{" "}
            <strong className="text-gray-300">"Abrir Explorador de Windows 11"</strong>, puedes navegar directamente por tus carpetas y seleccionar el directorio del juego sin tener que escribir la ruta a mano.
          </div>
        </div>
      </div>

      {/* Storage & App Data Location (Windows Standard AppData) */}
      <div className="flex flex-col gap-4">
        <div>
          <h2 className="text-base font-bold text-gray-100 flex items-center gap-2">
            <Folder className="w-4 h-4 text-[#d4b26f]" />
            <span>Almacenamiento de Datos y Biblioteca (AppData)</span>
          </h2>
          <p className="text-xs text-gray-400 mt-1">
            Mod Controler Pro sigue el estándar oficial de Windows almacenando tus catálogos, capturas y perfiles en el directorio seguro de usuario (<code className="text-[#d4b26f] bg-black/40 px-1 py-0.5 rounded font-mono">%APPDATA%\ModControlerPro</code>).
          </p>
        </div>

        <div className="bg-[#141620]/80 border border-white/10 rounded-2xl p-5 flex flex-col sm:flex-row items-start sm:items-center justify-between gap-4 shadow-lg">
          <div className="flex flex-col gap-1">
            <span className="text-xs font-bold text-gray-200">Carpeta de Datos de la Aplicación</span>
            <span className="text-[11px] text-gray-400 font-mono select-text">
              %APPDATA%\ModControlerPro (o carpeta local en desarrollo)
            </span>
          </div>

          <button
            onClick={async () => {
              try {
                await api.openAppDataDir();
                if (onToast) onToast("success", "Carpeta de datos abierta en el Explorador de Windows.");
              } catch (err: any) {
                if (onToast) onToast("error", `Error al abrir carpeta: ${err}`);
              }
            }}
            className="flex items-center justify-center gap-2 px-4 py-2.5 rounded-xl bg-white/[0.06] hover:bg-white/[0.1] border border-white/10 text-gray-200 text-xs font-semibold transition-all cursor-pointer shrink-0"
          >
            <FolderOpen className="w-4 h-4 text-[#d4b26f]" />
            <span>Abrir Carpeta en Windows</span>
          </button>
        </div>
      </div>

      {/* App Version Info Footer */}
      <div className="pt-4 border-t border-white/5 flex flex-col sm:flex-row items-center justify-between gap-2 text-xs text-gray-500">
        <span>Mod Controler Pro — Universal Game Mod Manager</span>
        <span className="px-2.5 py-0.5 rounded-full bg-white/[0.04] border border-white/5 text-[#d4b26f] font-mono font-bold">
          Versión 1.0.0 (Release)
        </span>
      </div>
    </div>
  );
};
