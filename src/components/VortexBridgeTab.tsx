import React, { useEffect, useState, useMemo } from "react";
import { Share2, Download, Check, RefreshCw, Sparkles, FolderOpen } from "lucide-react";
import { GameProfile, VortexDownloadItem } from "../types";
import { api } from "../lib/api";

interface VortexBridgeTabProps {
  activeGame: GameProfile | null;
  onImportArchive: (archivePath: string) => void;
  onSuccess: (msg: string) => void;
  onError: (msg: string) => void;
}

export const VortexBridgeTab: React.FC<VortexBridgeTabProps> = ({
  activeGame,
  onImportArchive,
  onSuccess,
  onError,
}) => {
  const [items, setItems] = useState<VortexDownloadItem[]>([]);
  const [loading, setLoading] = useState(false);
  const [filter, setFilter] = useState<"ALL" | "AESTHETIC" | "SYSTEM">("ALL");

  const [isBatchImporting, setIsBatchImporting] = useState(false);

  const loadDownloads = async () => {
    if (!activeGame) return;
    setLoading(true);
    try {
      const data = await api.scanVortex(activeGame.id);
      setItems(data);
      if (data.length > 0) {
        onSuccess(`Escaneadas ${data.length} descargas de Vortex.`);
      }
    } catch (err: any) {
      onError("Error escaneando descargas de Vortex.");
    } finally {
      setLoading(false);
    }
  };

  const handleBatchImport = async () => {
    if (!activeGame) return;
    setIsBatchImporting(true);
    try {
      const res = await api.batchImportVortex(activeGame.id);
      if (res.success) {
        onSuccess(res.message);
        loadDownloads();
      } else {
        onError(res.message);
      }
    } catch (err: any) {
      onError(err?.toString() || "Error al importar lote desde Vortex.");
    } finally {
      setIsBatchImporting(false);
    }
  };

  useEffect(() => {
    loadDownloads();
  }, [activeGame?.id]);

  const filteredItems = useMemo(() => items.filter((item) => {
    if (filter === "AESTHETIC") return !item.is_system_mod;
    if (filter === "SYSTEM") return item.is_system_mod;
    return true;
  }), [items, filter]);

  const aestheticCount = useMemo(() => items.filter((i) => !i.is_system_mod && !i.is_imported).length, [items]);
  const totalAestheticCount = useMemo(() => items.filter((i) => !i.is_system_mod).length, [items]);
  const systemCount = useMemo(() => items.filter((i) => i.is_system_mod).length, [items]);

  return (
    <div className="flex-1 flex flex-col h-full overflow-hidden p-6">
      {/* Header Banner */}
      <div className="p-5 rounded-2xl bg-gradient-to-r from-cyan-950/40 via-blue-950/20 to-transparent border border-cyan-500/20 mb-6 shrink-0">
        <div className="flex items-center justify-between gap-4">
          <div className="flex items-center gap-3">
            <div className="p-2.5 rounded-xl bg-cyan-500/15 text-cyan-400">
              <Share2 className="w-6 h-6" />
            </div>
            <div>
              <h2 className="text-base font-bold text-gray-100 flex items-center gap-2">
                Puente de Coexistencia con Vortex
                <span className="text-[10px] px-2 py-0.5 rounded-full bg-cyan-500/20 text-cyan-300 font-mono">
                  No Destructivo
                </span>
              </h2>
              <p className="text-xs text-gray-400 mt-0.5">
                Vortex administra parches y motor (Limit Break, WAX). Esta herramienta detecta trajes, armas y texturas en tus descargas y los importa de forma segura.
              </p>
            </div>
          </div>

          <div className="flex items-center gap-2">
            <button
              onClick={loadDownloads}
              disabled={loading || isBatchImporting}
              title="Volver a escanear descargas de Vortex"
              className="p-2 rounded-xl bg-white/[0.05] hover:bg-white/[0.1] text-gray-300 transition-colors cursor-pointer"
            >
              <RefreshCw className={`w-4 h-4 ${loading ? "animate-spin" : ""}`} />
            </button>

            {aestheticCount > 0 && (
              <button
                onClick={handleBatchImport}
                disabled={isBatchImporting}
                className="flex items-center gap-2 px-4 py-2 rounded-xl bg-gradient-to-r from-cyan-500 to-blue-500 hover:from-cyan-400 hover:to-blue-400 text-black text-xs font-bold transition-all shadow-md shadow-cyan-500/20 cursor-pointer disabled:opacity-50"
              >
                <Sparkles className="w-4 h-4" />
                <span>{isBatchImporting ? "Importando Lote..." : `Importar ${aestheticCount} Mods Estéticos`}</span>
              </button>
            )}
          </div>
        </div>
      </div>

      {/* Filter Tabs */}
      <div className="flex items-center gap-2 mb-4 shrink-0">
        <button
          onClick={() => setFilter("ALL")}
          className={`px-3 py-1.5 rounded-full text-xs font-semibold transition-all cursor-pointer ${
            filter === "ALL"
              ? "bg-white/15 text-white font-bold"
              : "bg-white/[0.03] text-gray-400 hover:text-gray-200"
          }`}
        >
          Todos ({items.length})
        </button>
        <button
          onClick={() => setFilter("AESTHETIC")}
          className={`px-3 py-1.5 rounded-full text-xs font-semibold transition-all flex items-center gap-1.5 cursor-pointer ${
            filter === "AESTHETIC"
              ? "bg-cyan-500/20 text-cyan-300 border border-cyan-500/40 font-bold"
              : "bg-white/[0.03] text-gray-400 hover:text-gray-200"
          }`}
        >
          <span>Estéticos (Trajes / Armas)</span>
          <span className="text-[10px] px-1.5 py-0.2 rounded-full bg-cyan-500/30 text-cyan-200 font-mono">
            {totalAestheticCount}
          </span>
        </button>
        <button
          onClick={() => setFilter("SYSTEM")}
          className={`px-3 py-1.5 rounded-full text-xs font-semibold transition-all cursor-pointer ${
            filter === "SYSTEM"
              ? "bg-white/15 text-white font-bold"
              : "bg-white/[0.03] text-gray-400 hover:text-gray-200"
          }`}
        >
          Motor / Vortex ({systemCount})
        </button>
      </div>

      {/* Downloads List */}
      <div className="flex-1 overflow-y-auto pr-1">
        {filteredItems.length === 0 ? (
          <div className="h-64 flex flex-col items-center justify-center text-center text-gray-500">
            <FolderOpen className="w-10 h-10 stroke-[1.5] mb-2 text-gray-600" />
            <p className="text-xs">No se encontraron archivos en la carpeta de descargas de Vortex.</p>
          </div>
        ) : (
          <div className="flex flex-col gap-2.5 pb-8">
            {filteredItems.map((item) => (
              <div
                key={item.path}
                className="flex items-center justify-between p-3.5 rounded-xl bg-[#161822]/70 hover:bg-[#1a1d2a] border border-white/5 transition-all"
              >
                <div className="flex items-center gap-3 min-w-0">
                  <div className="truncate">
                    <div className="flex items-center gap-2">
                      <h4 className="text-xs font-bold text-gray-200 truncate" title={item.filename}>
                        {item.clean_name}
                      </h4>
                      {item.is_system_mod ? (
                        <span className="text-[10px] font-bold px-2 py-0.5 rounded bg-purple-500/20 text-purple-300">
                          MOTOR (VORTEX)
                        </span>
                      ) : (
                        <span className="text-[10px] font-bold px-2 py-0.5 rounded bg-cyan-500/20 text-cyan-300">
                          {item.suggested_category}
                        </span>
                      )}
                    </div>
                    <p className="text-[11px] text-gray-500 truncate mt-0.5" title={item.filename}>
                      {item.filename} • {item.size_mb} MB
                    </p>
                  </div>
                </div>

                <div className="flex items-center gap-2 shrink-0">
                  {item.is_imported ? (
                    <span className="flex items-center gap-1 text-xs text-emerald-400 font-semibold px-3 py-1.5 rounded-xl bg-emerald-500/10 border border-emerald-500/20">
                      <Check className="w-3.5 h-3.5 stroke-[3]" />
                      Importado
                    </span>
                  ) : item.is_system_mod ? (
                    <span className="text-xs text-gray-500 italic px-3 py-1.5">
                      Gestionado por Vortex
                    </span>
                  ) : (
                    <button
                      onClick={() => onImportArchive(item.path)}
                      className="flex items-center gap-1.5 px-3 py-1.5 rounded-xl bg-cyan-500/15 hover:bg-cyan-500/25 border border-cyan-500/30 text-cyan-300 text-xs font-semibold transition-all cursor-pointer"
                    >
                      <Download className="w-3.5 h-3.5" />
                      <span>Normalizar e Importar</span>
                    </button>
                  )}
                </div>
              </div>
            ))}
          </div>
        )}
      </div>
    </div>
  );
};
