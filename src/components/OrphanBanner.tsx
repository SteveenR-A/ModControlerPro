import React, { useState } from "react";
import { ShieldAlert, ChevronDown, ChevronUp, CheckCheck, FolderSync } from "lucide-react";
import { UntrackedModGroup } from "../types";

interface OrphanBannerProps {
  untrackedGroups: UntrackedModGroup[];
  onAdoptAll: () => void;
  onAdoptSingle: (groupId: string) => void;
  isAdopting: boolean;
}

export const OrphanBanner: React.FC<OrphanBannerProps> = ({
  untrackedGroups,
  onAdoptAll,
  onAdoptSingle,
  isAdopting,
}) => {
  const [isExpanded, setIsExpanded] = useState(false);

  if (!untrackedGroups || untrackedGroups.length === 0) return null;

  const totalFiles = untrackedGroups.reduce((acc, g) => acc + g.files.length, 0);

  return (
    <div className="mx-6 mt-4 p-4 rounded-2xl bg-gradient-to-r from-amber-950/40 via-yellow-950/20 to-[#141722] border border-amber-500/30 shadow-lg shadow-amber-950/20 animate-fade-in">
      <div className="flex items-center justify-between gap-4">
        <div className="flex items-center gap-3">
          <div className="p-2.5 rounded-xl bg-amber-500/20 text-amber-400 shrink-0">
            <ShieldAlert className="w-5 h-5" />
          </div>
          <div>
            <div className="flex items-center gap-2">
              <h3 className="text-xs font-bold text-gray-100 flex items-center gap-2">
                <span>Archivos Externos Detectados en el Juego</span>
                <span className="text-[10px] px-2 py-0.5 rounded-full bg-amber-500/25 text-amber-300 font-mono font-bold">
                  {untrackedGroups.length} {untrackedGroups.length === 1 ? "Mod Suelto" : "Mods Sueltos"} ({totalFiles} archivos)
                </span>
              </h3>
            </div>
            <p className="text-[11px] text-gray-400 mt-0.5">
              Se encontraron mods en las carpetas del juego que no están registrados en el gestor. Puedes adoptarlos para desactivarlos o gestionarlos con seguridad.
            </p>
          </div>
        </div>

        <div className="flex items-center gap-2 shrink-0">
          <button
            onClick={() => setIsExpanded(!isExpanded)}
            className="p-2 rounded-xl bg-white/[0.04] hover:bg-white/[0.08] text-gray-300 text-xs font-medium flex items-center gap-1 transition-colors cursor-pointer"
          >
            <span>Detalles</span>
            {isExpanded ? <ChevronUp className="w-4 h-4" /> : <ChevronDown className="w-4 h-4" />}
          </button>

          <button
            onClick={onAdoptAll}
            disabled={isAdopting}
            className="flex items-center gap-2 px-4 py-2 rounded-xl bg-amber-500 hover:bg-amber-400 text-black text-xs font-bold transition-all shadow-md shadow-amber-500/20 disabled:opacity-50 cursor-pointer"
          >
            <FolderSync className={`w-4 h-4 ${isAdopting ? "animate-spin" : ""}`} />
            <span>{isAdopting ? "Adoptando..." : "Adoptar Todo"}</span>
          </button>
        </div>
      </div>

      {/* Expanded Details */}
      {isExpanded && (
        <div className="mt-4 pt-3 border-t border-white/5 flex flex-col gap-2 animate-fade-in">
          {untrackedGroups.map((group) => (
            <div
              key={group.group_id}
              className="flex items-center justify-between p-2.5 rounded-xl bg-black/30 border border-white/5 text-xs"
            >
              <div className="flex items-center gap-3">
                <span className="text-[10px] font-bold px-2 py-0.5 rounded bg-amber-500/20 text-amber-300">
                  {group.suggested_category}
                </span>
                <div>
                  <h4 className="font-semibold text-gray-200">{group.suggested_name}</h4>
                  <p className="text-[10px] text-gray-500 font-mono">
                    {group.files.map((f) => f.file_name).join(", ")}
                  </p>
                </div>
              </div>

              <button
                onClick={() => onAdoptSingle(group.group_id)}
                disabled={isAdopting}
                className="flex items-center gap-1 px-3 py-1.5 rounded-lg bg-white/[0.06] hover:bg-white/[0.1] text-gray-200 text-xs font-semibold transition-colors cursor-pointer"
              >
                <CheckCheck className="w-3.5 h-3.5 text-emerald-400" />
                <span>Adoptar</span>
              </button>
            </div>
          ))}
        </div>
      )}
    </div>
  );
};
