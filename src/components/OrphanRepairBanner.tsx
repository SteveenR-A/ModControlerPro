import React, { useState } from "react";
import { Wrench, ChevronDown, ChevronUp, AlertCircle, RefreshCw } from "lucide-react";
import { ModItem } from "../types";

interface OrphanRepairBannerProps {
  orphanedMods: ModItem[];
  onRepairAll: () => void;
  onRepairSingle: (category: string, modName: string) => void;
  isRepairing: boolean;
  activeGameName?: string;
}

export const OrphanRepairBanner: React.FC<OrphanRepairBannerProps> = ({
  orphanedMods,
  onRepairAll,
  onRepairSingle,
  isRepairing,
  activeGameName,
}) => {
  const [isExpanded, setIsExpanded] = useState(false);

  if (!orphanedMods || orphanedMods.length === 0) return null;

  return (
    <div className="mx-6 mt-4 p-4 rounded-2xl bg-gradient-to-r from-red-950/40 via-rose-950/20 to-[#141722] border border-red-500/30 shadow-lg shadow-red-950/20 animate-fade-in">
      <div className="flex items-center justify-between gap-4">
        <div className="flex items-center gap-3">
          <div className="p-2.5 rounded-xl bg-red-500/20 text-red-400 shrink-0">
            <AlertCircle className="w-5 h-5" />
          </div>
          <div>
            <div className="flex items-center gap-2">
              <h3 className="text-xs font-bold text-gray-100 flex items-center gap-2">
                <span>Mods Huérfanos Detectados en {activeGameName || "el juego"}</span>
                <span className="text-[10px] px-2 py-0.5 rounded-full bg-red-500/25 text-red-300 font-mono font-bold">
                  {orphanedMods.length} {orphanedMods.length === 1 ? "Mod Afectado" : "Mods Afectados"}
                </span>
              </h3>
            </div>
            <p className="text-[11px] text-gray-400 mt-0.5">
              Los archivos en disco no fueron encontrados (limpieza de temporales por PC Manager, ruta movida o disco reasignado). Puedes auto-repararlos restaurándolos desde sus archivos originales de Vortex o copias locales.
            </p>
          </div>
        </div>

        <div className="flex items-center gap-2 shrink-0">
          <button
            onClick={() => setIsExpanded(!isExpanded)}
            className="p-2 rounded-xl bg-white/[0.04] hover:bg-white/[0.08] text-gray-300 text-xs font-medium flex items-center gap-1 transition-colors cursor-pointer"
          >
            <span>Ver Mods</span>
            {isExpanded ? <ChevronUp className="w-4 h-4" /> : <ChevronDown className="w-4 h-4" />}
          </button>

          <button
            onClick={onRepairAll}
            disabled={isRepairing}
            className="flex items-center gap-2 px-4 py-2 rounded-xl bg-gradient-to-r from-rose-600 to-red-600 hover:from-rose-500 hover:to-red-500 text-white text-xs font-bold transition-all shadow-md shadow-red-600/30 disabled:opacity-50 cursor-pointer"
          >
            <Wrench className={`w-4 h-4 ${isRepairing ? "animate-spin" : ""}`} />
            <span>{isRepairing ? "Auto-Reparando..." : `Auto-Reparar Todo (${orphanedMods.length})`}</span>
          </button>
        </div>
      </div>

      {/* Expanded Details */}
      {isExpanded && (
        <div className="mt-4 pt-3 border-t border-white/5 flex flex-col gap-2 animate-fade-in max-h-60 overflow-y-auto pr-1">
          {orphanedMods.map((mod) => (
            <div
              key={`${mod.category}-${mod.name}`}
              className="flex items-center justify-between p-2.5 rounded-xl bg-black/40 border border-white/5 text-xs"
            >
              <div className="flex items-center gap-3 min-w-0">
                <span className="text-[10px] font-bold px-2 py-0.5 rounded bg-red-500/20 text-red-300 shrink-0">
                  {mod.category}
                </span>
                <div className="truncate">
                  <h4 className="font-semibold text-gray-200 truncate">{mod.name}</h4>
                  <p className="text-[10px] text-gray-500 truncate font-mono">
                    {mod.source_archive ? (
                      <span className="text-emerald-400/80">Archivo fuente disponible para re-extracción</span>
                    ) : (
                      <span className="text-amber-400/80">Se buscará rescate desde juego o biblioteca</span>
                    )}
                  </p>
                </div>
              </div>

              <button
                onClick={() => onRepairSingle(mod.category, mod.name)}
                disabled={isRepairing}
                className="flex items-center gap-1.5 px-3 py-1.5 rounded-lg bg-white/[0.06] hover:bg-white/[0.12] text-gray-200 hover:text-white text-xs font-semibold transition-colors cursor-pointer shrink-0"
              >
                <RefreshCw className="w-3 h-3 text-rose-400" />
                <span>Reparar</span>
              </button>
            </div>
          ))}
        </div>
      )}
    </div>
  );
};
