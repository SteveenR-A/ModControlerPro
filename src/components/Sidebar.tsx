import React from "react";
import {
  Package,
  Share2,
  Sliders,
  Settings,
  Play,
  Layers,
  Sword,
  Flame,
  Shield,
  Gamepad2,
  BookOpen,
  Bug,
  Sparkles,
} from "lucide-react";
import { GameProfile } from "../types";
import { useGameImage } from "../lib/useGameImage";

interface SidebarProps {
  currentTab: string;
  onSelectTab: (tab: string) => void;
  games: GameProfile[];
  activeGame: GameProfile | null;
  onOpenGameSelector: () => void;
  onLaunchGame: () => void;
  activeModsCount: number;
}

export const Sidebar: React.FC<SidebarProps> = ({
  currentTab,
  onSelectTab,
  activeGame,
  onOpenGameSelector,
  onLaunchGame,
  activeModsCount,
}) => {
  const { url: bannerUrl, onError: onBannerError } = useGameImage(activeGame?.banner_image, activeGame?.steam_app_id);

  const getGameIcon = (iconName?: string) => {
    switch (iconName?.toLowerCase()) {
      case "sword":
        return <Sword className="w-5 h-5 text-[#d4b26f]" />;
      case "bookopen":
      case "book":
        return <BookOpen className="w-5 h-5 text-[#7e9a9a]" />;
      case "flame":
        return <Flame className="w-5 h-5 text-amber-500" />;
      case "shield":
        return <Shield className="w-5 h-5 text-yellow-500" />;
      case "bug":
        return <Bug className="w-5 h-5 text-rose-400" />;
      case "sparkles":
        return <Sparkles className="w-5 h-5 text-[#e74c3c]" />;
      default:
        return <Gamepad2 className="w-5 h-5 text-blue-400" />;
    }
  };

  return (
    <aside className="w-16 sm:w-52 lg:w-64 h-full bg-[var(--bg-secondary)] border-r border-white/5 flex flex-col justify-between select-none shrink-0">
      <div>
        {/* Header / Brand */}
        <div className="p-3 sm:p-4 border-b border-white/5 flex items-center gap-3">
          <div className="relative w-10 h-10 shrink-0 rounded-xl bg-gradient-to-br from-blue-950/40 via-sky-950/20 to-black/40 border border-sky-400/30 p-1.5 flex items-center justify-center shadow-[0_0_15px_rgba(56,189,248,0.25)]">
            <img src="/icon.png" alt="ModControler Pro" className="w-7 h-7 object-contain filter drop-shadow-[0_0_6px_rgba(56,189,248,0.6)]" />
          </div>
          <div className="hidden sm:block">
            <h1 className="text-sm font-bold tracking-wider uppercase text-gray-100 flex items-center gap-1.5">
              ModControler <span className="text-[10px] px-1.5 py-0.5 rounded bg-[#d4b26f]/20 text-[#d4b26f] font-mono">PRO</span>
            </h1>
            <p className="text-[11px] text-gray-400">Universal Engine v2.0</p>
          </div>
        </div>

        {/* Current Game Selector Card */}
        <div className="p-2 sm:p-3">
          <button
            onClick={onOpenGameSelector}
            title={activeGame?.name || "Seleccionar juego"}
            className="w-full text-left p-1 sm:p-3 rounded-xl bg-white/[0.03] hover:bg-white/[0.07] border border-white/10 hover:border-white/20 transition-all flex items-center justify-between group cursor-pointer relative overflow-hidden"
          >
            {bannerUrl && (
              <div
                className="absolute inset-0 bg-cover bg-center opacity-15 group-hover:opacity-30 transition-opacity pointer-events-none filter blur-[1px]"
                style={{ backgroundImage: `url(${bannerUrl})` }}
              />
            )}
            <div className="flex items-center gap-3 min-w-0 relative z-10">
              {bannerUrl ? (
                <div className="w-8 h-8 sm:w-16 sm:h-10 rounded-lg overflow-hidden border border-white/15 shrink-0 bg-black/60 shadow">
                  <img
                    src={bannerUrl}
                    alt={activeGame?.name}
                    onError={onBannerError}
                    className="w-full h-full object-contain object-center"
                  />
                </div>
              ) : (
                <div className="p-2 rounded-lg bg-black/40 border border-white/10 group-hover:border-[#d4b26f]/50 transition-colors shrink-0">
                  {getGameIcon(activeGame?.icon)}
                </div>
              )}
              <div className="hidden sm:block min-w-0">
                <p className="text-xs font-semibold text-gray-200 line-clamp-2">{activeGame?.name || "Seleccionar Juego"}</p>
                <p className="text-[11px] text-emerald-400 font-medium flex items-center gap-1">
                  <span className="w-1.5 h-1.5 rounded-full bg-emerald-400 animate-pulse"></span>
                  {activeModsCount} {activeModsCount === 1 ? "Mod Activo" : "Mods Activos"}
                </p>
              </div>
            </div>
            <Layers className="hidden sm:block w-4 h-4 text-gray-400 group-hover:text-gray-200 shrink-0 relative z-10" />
          </button>
        </div>

        {/* Navigation Items */}
        <nav className="px-2 sm:px-3 py-2 flex flex-col gap-1">
          <button
            onClick={() => onSelectTab("library")}
            className={`w-full flex items-center gap-3 px-3 py-2.5 rounded-lg text-xs font-medium transition-all cursor-pointer ${
              currentTab === "library"
                ? "bg-[#d4b26f]/15 text-[#d4b26f] border border-[#d4b26f]/30 shadow-sm"
                : "text-gray-400 hover:text-gray-200 hover:bg-white/[0.03]"
            }`}
          >
            <Package className="w-4 h-4 shrink-0" />
            <span className="sr-only sm:not-sr-only">Biblioteca de Mods</span>
          </button>

          {activeGame?.supports_vortex_bridge && (
            <button
              onClick={() => onSelectTab("vortex")}
              className={`w-full flex items-center justify-between px-3 py-2.5 rounded-lg text-xs font-medium transition-all cursor-pointer ${
                currentTab === "vortex"
                  ? "bg-[#d4b26f]/15 text-[#d4b26f] border border-[#d4b26f]/30 shadow-sm"
                  : "text-gray-400 hover:text-gray-200 hover:bg-white/[0.03]"
              }`}
            >
              <div className="flex items-center gap-3">
                <Share2 className="w-4 h-4 shrink-0 text-cyan-400" />
                <span className="sr-only sm:not-sr-only">Puente Vortex</span>
              </div>
              <span className="hidden sm:inline text-[10px] px-1.5 py-0.5 rounded-full bg-cyan-500/20 text-cyan-300 font-mono">
                Smart
              </span>
            </button>
          )}

          {activeGame?.supports_reshade && (
            <button
              onClick={() => onSelectTab("reshade")}
              className={`w-full flex items-center gap-3 px-3 py-2.5 rounded-lg text-xs font-medium transition-all cursor-pointer ${
                currentTab === "reshade"
                  ? "bg-[#d4b26f]/15 text-[#d4b26f] border border-[#d4b26f]/30 shadow-sm"
                  : "text-gray-400 hover:text-gray-200 hover:bg-white/[0.03]"
              }`}
            >
              <Sliders className="w-4 h-4 shrink-0 text-purple-400" />
              <span className="sr-only sm:not-sr-only">ReShade Studio</span>
            </button>
          )}

          <button
            onClick={() => onSelectTab("settings")}
            className={`w-full flex items-center gap-3 px-3 py-2.5 rounded-lg text-xs font-medium transition-all cursor-pointer ${
              currentTab === "settings"
                ? "bg-[#d4b26f]/15 text-[#d4b26f] border border-[#d4b26f]/30 shadow-sm"
                : "text-gray-400 hover:text-gray-200 hover:bg-white/[0.03]"
            }`}
          >
            <Settings className="w-4 h-4 shrink-0" />
            <span className="sr-only sm:not-sr-only">Configuración</span>
          </button>
        </nav>
      </div>

      {/* Bottom Section */}
      <div className="p-2 sm:p-3 flex flex-col gap-2">

        <button
          onClick={onLaunchGame}
          title={`Iniciar ${activeGame?.name || "juego"}`}
          disabled={!activeGame}
          className="w-full flex items-center justify-center gap-2 p-3 rounded-xl bg-gradient-to-r from-emerald-600 to-teal-600 hover:from-emerald-500 hover:to-teal-500 text-white text-xs font-bold uppercase tracking-wider transition-all shadow-lg shadow-emerald-900/30 active:scale-[0.98] cursor-pointer"
        >
          <Play className="w-4 h-4 fill-white" />
          <span className="sr-only sm:not-sr-only">Iniciar {activeGame?.name.split(":")[0] || "Juego"}</span>
        </button>
      </div>
    </aside>
  );
};
