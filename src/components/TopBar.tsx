import React, { useState } from "react";
import { Search, FolderDown, RotateCcw, ShieldCheck, RefreshCw, ExternalLink } from "lucide-react";
import { GameProfile, GameStateResponse } from "../types";
import { api } from "../lib/api";

interface TopBarProps {
  activeGame: GameProfile | null;
  gameState: GameStateResponse | null;
  searchQuery: string;
  onSearchChange: (q: string) => void;
  onOpenImport: () => void;
  onRefresh: () => void;
  onSafeReset: () => void;
}

export const TopBar: React.FC<TopBarProps> = ({
  activeGame,
  gameState,
  searchQuery,
  onSearchChange,
  onOpenImport,
  onRefresh,
  onSafeReset,
}) => {
  const [showConfirmReset, setShowConfirmReset] = useState(false);

  return (
    <header className="min-h-16 border-b border-white/5 bg-[var(--bg-secondary)]/80 backdrop-blur-md px-4 py-3 flex flex-wrap items-center justify-between gap-3 z-20 shrink-0">
      {/* Search Bar */}
      <div className="relative min-w-0 flex-1 basis-48 max-w-md">
        <Search className="w-4 h-4 text-gray-400 absolute left-3.5 top-1/2 -translate-y-1/2 pointer-events-none" />
        <input
          type="text"
          value={searchQuery}
          onChange={(e) => onSearchChange(e.target.value)}
          placeholder={`Buscar mod o archivo en ${activeGame?.name || "biblioteca"}...`}
          className="w-full pl-10 pr-4 py-2 rounded-xl bg-white/[0.04] border border-white/10 focus:border-[#d4b26f]/60 text-xs text-gray-100 placeholder-gray-500 outline-none transition-all"
        />
      </div>

      {/* Action Buttons */}
      <div className="flex flex-wrap items-center gap-2">
        {/* Game Status Pill */}
        {gameState?.is_game_running && (
          <div className="px-3 py-1.5 rounded-full bg-emerald-500/15 border border-emerald-500/30 text-emerald-400 text-xs font-semibold flex items-center gap-2">
            <span className="w-2 h-2 rounded-full bg-emerald-400 animate-ping"></span>
            <span>Juego en Ejecución</span>
          </div>
        )}

        {/* Refresh Button */}
        <button
          onClick={onRefresh}
          title="Refrescar estado en disco"
          className="p-2.5 rounded-xl bg-white/[0.04] hover:bg-white/[0.08] border border-white/10 text-gray-300 hover:text-white transition-all cursor-pointer"
        >
          <RefreshCw className="w-4 h-4" />
        </button>

        {/* Nexus Mods Button */}
        <button
          onClick={() => {
            const url = api.getNexusModsUrl(activeGame?.id, activeGame?.name);
            api.openExternalUrl(url);
          }}
          title={`Abrir página de Nexus Mods de ${activeGame?.name || "este juego"}`}
          className="flex items-center gap-2 px-3.5 py-2 rounded-xl bg-[#da8129]/15 hover:bg-[#da8129]/25 border border-[#da8129]/30 hover:border-[#da8129]/50 text-[#f59e0b] hover:text-[#fbbf24] text-xs font-semibold transition-all shadow-sm cursor-pointer group"
        >
          <ExternalLink className="w-3.5 h-3.5 text-[#da8129] group-hover:scale-110 transition-transform" />
          <span className="hidden sm:inline">Nexus Mods</span>
        </button>

        {/* Import Mod Button */}
        <button
          onClick={onOpenImport}
          disabled={!activeGame}
          className="flex items-center gap-2 px-3.5 py-2 rounded-xl bg-[#d4b26f] hover:bg-[#e5c380] text-black text-xs font-bold transition-all shadow-md shadow-[#d4b26f]/20 cursor-pointer"
        >
          <FolderDown className="w-4 h-4 stroke-[2.2]" />
          <span>Importar Mod</span>
        </button>

        {/* Safe Vanilla Reset Button */}
        <button
          onClick={() => setShowConfirmReset(true)}
          disabled={!activeGame || gameState?.is_game_running}
          title="Retira los mods inyectados y restaura el juego a su estado limpio oficial"
          className="group flex items-center gap-2 px-3.5 py-2 rounded-xl bg-white/[0.04] hover:bg-white/[0.08] border border-white/10 hover:border-emerald-500/30 text-gray-300 hover:text-gray-100 text-xs font-medium transition-all cursor-pointer"
        >
          <RotateCcw className="w-3.5 h-3.5 text-gray-400 group-hover:text-emerald-400 transition-colors" />
          <span className="hidden sm:inline">Restaurar Vanilla</span>
        </button>
      </div>

      {/* Confirmation Modal for Safe Vanilla Reset */}
      {showConfirmReset && (
        <div className="fixed inset-0 z-50 bg-black/70 backdrop-blur-sm flex items-center justify-center p-4">
          <div className="bg-[#181a24] border border-white/10 rounded-2xl p-6 max-w-md w-full shadow-2xl animate-fade-in">
            <div className="flex items-center gap-3 text-emerald-400 mb-3">
              <ShieldCheck className="w-6 h-6 shrink-0" />
              <h3 className="text-base font-bold text-gray-100">¿Restaurar Estado Vanilla?</h3>
            </div>
            <p className="text-xs text-gray-300 leading-relaxed mb-4">
              Esta acción retirará los trajes, armas y mods inyectados en las carpetas temporales de{" "}
              <strong className="text-white">{activeGame?.name}</strong>, dejando el juego limpio.
              <br /><br />
              <span className="text-emerald-400 font-semibold">100% Seguro:</span> Tus archivos oficiales del juego (.cpk / .pak) y las utilidades gestionadas por Vortex quedarán completamente intactas.
            </p>
            <div className="flex items-center justify-end gap-3">
              <button
                onClick={() => setShowConfirmReset(false)}
                className="px-4 py-2 rounded-xl bg-white/[0.05] hover:bg-white/[0.1] text-xs font-semibold text-gray-300 transition-colors cursor-pointer"
              >
                Cancelar
              </button>
              <button
                onClick={() => {
                  setShowConfirmReset(false);
                  onSafeReset();
                }}
                className="px-4 py-2 rounded-xl bg-emerald-600 hover:bg-emerald-500 text-black text-xs font-bold transition-all shadow-lg shadow-emerald-950/40 cursor-pointer"
              >
                Sí, Restaurar Vanilla
              </button>
            </div>
          </div>
        </div>
      )}
    </header>
  );
};
