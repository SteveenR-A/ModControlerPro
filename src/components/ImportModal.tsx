import React, { useState, useEffect, useRef } from "react";
import {
  Upload,
  X,
  Check,
  ArrowRight,
  ShieldCheck,
  FileSpreadsheet,
  FolderOpen,
  Layers,
  Sparkles,
  Plus,
  Loader2,
  Trash2,
  CheckCircle2,
  AlertTriangle,
  Play,
} from "lucide-react";
import { GameProfile, ModProposal } from "../types";
import { api } from "../lib/api";
import { GameDataRequests } from "../lib/gameDataRequests";

interface ImportModalProps {
  isOpen: boolean;
  onClose: () => void;
  activeGame: GameProfile | null;
  initialPath?: string;
  onSuccess: (message: string) => void;
  onError: (message: string) => void;
}

interface BatchQueueItem {
  id: string;
  path: string;
  fileName: string;
  proposal: ModProposal | null;
  editedName: string;
  editedCategory: string;
  status: "analyzing" | "ready" | "installing" | "done" | "error";
  errorMessage?: string;
}

export const ImportModal: React.FC<ImportModalProps> = ({
  isOpen,
  onClose,
  activeGame,
  initialPath,
  onSuccess,
  onError,
}) => {
  const [filePath, setFilePath] = useState(initialPath || "");
  const [isAnalyzing, setIsAnalyzing] = useState(false);
  const [isInstalling, setIsInstalling] = useState(false);
  const [proposal, setProposal] = useState<ModProposal | null>(null);
  const [editedName, setEditedName] = useState("");
  const [editedCategory, setEditedCategory] = useState("");

  // Estado para la Cola de Importación Múltiple (Batch Import)
  const [batchQueue, setBatchQueue] = useState<BatchQueueItem[]>([]);
  const [isBatchRunning, setIsBatchRunning] = useState(false);
  const analysisRequests = useRef(new GameDataRequests());
  analysisRequests.current.selectGame(isOpen ? activeGame?.id || null : null);

  useEffect(() => {
    analysisRequests.current.selectGame(isOpen ? activeGame?.id || null : null);
    return () => analysisRequests.current.selectGame(null);
  }, [isOpen, activeGame?.id]);

  useEffect(() => {
    if (initialPath && isOpen) {
      setFilePath(initialPath);
      handleAnalyzeSingle(initialPath);
    }
  }, [initialPath, isOpen]);

  // Limpiar estado al cerrar o abrir
  useEffect(() => {
    if (!isOpen) {
      setFilePath("");
      setProposal(null);
      setBatchQueue([]);
      setIsAnalyzing(false);
      setIsInstalling(false);
      setIsBatchRunning(false);
    }
  }, [isOpen]);

  if (!isOpen) return null;

  // Analizar un único archivo
  const handleAnalyzeSingle = async (path: string) => {
    if (!activeGame || !path.trim()) return;
    setIsAnalyzing(true);
    setProposal(null);
    await analysisRequests.current.run(activeGame.id,
      () => api.analyzeArchive(activeGame.id, path.trim()),
      (result) => {
        setProposal(result);
        setEditedName(result.clean_name);
        setEditedCategory(result.primary_category);
        setIsAnalyzing(false);
      },
      (error) => {
        onError(String(error));
        setIsAnalyzing(false);
      },
    );
  };

  // Encolar múltiples archivos y analizarlos en paralelo
  const handleQueueFiles = async (paths: string[]) => {
    if (!activeGame || paths.length === 0) return;

    if (paths.length === 1 && batchQueue.length === 0) {
      // Flujo directo de mod único con vista previa profunda
      setFilePath(paths[0]);
      handleAnalyzeSingle(paths[0]);
      return;
    }

    // Agregar a la cola
    const newItems: BatchQueueItem[] = paths.map((p) => {
      const parts = p.replace(/\\/g, "/").split("/");
      const fileName = parts[parts.length - 1] || p;
      return {
        id: `${Date.now()}-${Math.random().toString(36).substr(2, 9)}`,
        path: p,
        fileName,
        proposal: null,
        editedName: fileName.replace(/\.[^/.]+$/, ""),
        editedCategory: activeGame.categories[0]?.id || "Other",
        status: "analyzing",
      };
    });

    setBatchQueue((prev) => [...prev, ...newItems]);
    analysisRequests.current.selectGame(null);
    analysisRequests.current.selectGame(activeGame.id);
    setIsAnalyzing(false);
    setProposal(null); // Entrar a modo cola

    // Analizar cada uno
    for (const item of newItems) {
      try {
        const prop = await api.analyzeArchive(activeGame.id, item.path);
        setBatchQueue((prev) =>
          prev.map((i) =>
            i.id === item.id
              ? {
                  ...i,
                  proposal: prop,
                  editedName: prop.clean_name,
                  editedCategory: prop.primary_category,
                  status: "ready",
                }
              : i
          )
        );
      } catch (err: any) {
        setBatchQueue((prev) =>
          prev.map((i) =>
            i.id === item.id
              ? {
                  ...i,
                  status: "error",
                  errorMessage: err?.toString() || "Error de análisis",
                }
              : i
          )
        );
      }
    }
  };

  // Diálogo nativo Windows 11 para examinar archivos (soporta selección múltiple)
  const handleBrowseArchives = async () => {
    try {
      const selected = await api.pickArchiveFiles(filePath || undefined);
      if (selected && selected.length > 0) {
        handleQueueFiles(selected);
      }
    } catch (err) {
      console.error("Error al abrir diálogo de archivos:", err);
    }
  };

  // Instalar el mod actual de la vista individual
  // andPickNext: si es true, instala y vuelve a abrir el explorador para instalar el siguiente
  const handleConfirmInstallSingle = async (andPickNext = false) => {
    if (!activeGame || !proposal) return;
    setIsInstalling(true);
    try {
      const finalProposal: ModProposal = {
        ...proposal,
        clean_name: editedName.trim() || proposal.clean_name,
        primary_category: editedCategory || proposal.primary_category,
      };

      const result = await api.installProposal(activeGame.id, finalProposal);
      if (result.success) {
        onSuccess(result.message);

        if (andPickNext) {
          // Resetear estado actual y abrir diálogo de inmediato para el siguiente mod
          setProposal(null);
          setFilePath("");
          setIsInstalling(false);
          // Invocar el selector de archivos nativo
          setTimeout(() => {
            handleBrowseArchives();
          }, 150);
        } else {
          onClose();
        }
      } else {
        onError("No se pudo completar la instalación del mod.");
      }
    } catch (err: any) {
      onError(err?.toString() || "Error durante la instalación.");
    } finally {
      setIsInstalling(false);
    }
  };

  // Ejecutar instalación secuencial de la cola por lotes
  const handleRunBatchInstall = async () => {
    if (!activeGame || batchQueue.length === 0 || isBatchRunning) return;
    setIsBatchRunning(true);
    let installedCount = 0;
    let failedCount = 0;

    for (let idx = 0; idx < batchQueue.length; idx++) {
      const item = batchQueue[idx];
      if (item.status !== "ready" || !item.proposal) continue;

      setBatchQueue((prev) =>
        prev.map((i) => (i.id === item.id ? { ...i, status: "installing" } : i))
      );

      try {
        const finalProposal: ModProposal = {
          ...item.proposal,
          clean_name: item.editedName.trim() || item.proposal.clean_name,
          primary_category: item.editedCategory || item.proposal.primary_category,
        };

        const result = await api.installProposal(activeGame.id, finalProposal);
        if (result.success) {
          installedCount++;
          setBatchQueue((prev) =>
            prev.map((i) => (i.id === item.id ? { ...i, status: "done" } : i))
          );
        } else {
          failedCount++;
          setBatchQueue((prev) =>
            prev.map((i) =>
              i.id === item.id
                ? { ...i, status: "error", errorMessage: "Error en instalación" }
                : i
            )
          );
        }
      } catch (err: any) {
        failedCount++;
        setBatchQueue((prev) =>
          prev.map((i) =>
            i.id === item.id
              ? { ...i, status: "error", errorMessage: err?.toString() || "Error" }
              : i
          )
        );
      }
    }

    setIsBatchRunning(false);
    if (installedCount > 0) {
      onSuccess(
        `⚡ Lote completado: ${installedCount} ${
          installedCount === 1 ? "mod instalado" : "mods instalados"
        } exitosamente.`
      );
    }
    if (failedCount > 0) {
      onError(`${failedCount} ${failedCount === 1 ? "mod falló" : "mods fallaron"} al instalar.`);
    }
  };

  const handleRemoveFromQueue = (id: string) => {
    setBatchQueue((prev) => prev.filter((i) => i.id !== id));
  };

  const readyItemsCount = batchQueue.filter((i) => i.status === "ready").length;
  const doneItemsCount = batchQueue.filter((i) => i.status === "done").length;

  return (
    <div className="fixed inset-0 z-50 bg-black/80 backdrop-blur-sm flex items-center justify-center p-4 animate-fade-in">
      <div className="bg-[#161824] border border-white/10 rounded-2xl max-w-3xl w-full shadow-2xl overflow-hidden flex flex-col max-h-[92vh]">
        {/* Header */}
        <div className="p-5 border-b border-white/5 flex items-center justify-between bg-black/20">
          <div className="flex items-center gap-3">
            <div className="p-2 rounded-xl bg-[#d4b26f]/15 text-[#d4b26f]">
              <Upload className="w-5 h-5" />
            </div>
            <div>
              <div className="flex items-center gap-2">
                <h2 className="text-base font-bold text-gray-100">
                  {batchQueue.length > 0
                    ? "Cola de Importación de Mods (Lote)"
                    : "Importar Mod al Sistema"}
                </h2>
                {batchQueue.length > 0 && (
                  <span className="text-[11px] font-bold px-2 py-0.5 rounded-full bg-[#d4b26f]/20 text-[#d4b26f] border border-[#d4b26f]/30">
                    {batchQueue.length} {batchQueue.length === 1 ? "archivo" : "archivos"}
                  </span>
                )}
              </div>
              <p className="text-xs text-gray-400">
                Inyecta y cataloga automáticamente archivos .zip, .rar o .7z en{" "}
                <span className="text-[#d4b26f] font-medium">{activeGame?.name || "el juego"}</span>.
              </p>
            </div>
          </div>
          <button
            onClick={onClose}
            disabled={isInstalling || isBatchRunning}
            className="text-gray-400 hover:text-gray-200 p-1.5 rounded-lg hover:bg-white/5 transition-colors cursor-pointer"
          >
            <X className="w-5 h-5" />
          </button>
        </div>

        {/* Content */}
        <div className="p-6 overflow-y-auto flex-1">
          {/* MODO 1: Cola de Importación Múltiple (Batch Queue) */}
          {batchQueue.length > 0 ? (
            <div className="flex flex-col gap-4 animate-fade-in">
              {/* Barra superior de la cola */}
              <div className="flex items-center justify-between p-3 rounded-xl bg-white/[0.03] border border-white/5">
                <div className="flex items-center gap-2 text-xs text-gray-300">
                  <Layers className="w-4 h-4 text-[#d4b26f]" />
                  <span>
                    Mods en cola: <strong>{batchQueue.length}</strong> • Listos:{" "}
                    <strong className="text-emerald-400">{readyItemsCount}</strong> • Completados:{" "}
                    <strong className="text-cyan-400">{doneItemsCount}</strong>
                  </span>
                </div>
                <button
                  onClick={handleBrowseArchives}
                  disabled={isBatchRunning}
                  className="flex items-center gap-1.5 px-3 py-1.5 rounded-lg bg-white/[0.06] hover:bg-white/[0.12] text-gray-200 hover:text-white text-xs font-semibold border border-white/10 transition-all cursor-pointer"
                >
                  <Plus className="w-3.5 h-3.5 text-[#d4b26f]" />
                  <span>Añadir Más</span>
                </button>
              </div>

              {/* Lista de Items en la Cola */}
              <div className="space-y-2.5 max-h-[50vh] overflow-y-auto pr-1">
                {batchQueue.map((item, idx) => (
                  <div
                    key={item.id}
                    className={`p-3 rounded-xl border transition-all flex flex-col sm:flex-row sm:items-center justify-between gap-3 ${
                      item.status === "done"
                        ? "bg-emerald-950/20 border-emerald-500/30 text-emerald-300"
                        : item.status === "error"
                        ? "bg-rose-950/20 border-rose-500/30 text-rose-300"
                        : item.status === "installing"
                        ? "bg-amber-950/20 border-amber-500/30 text-amber-300 animate-pulse"
                        : "bg-white/[0.02] border-white/5 text-gray-200 hover:bg-white/[0.04]"
                    }`}
                  >
                    <div className="flex items-center gap-3 min-w-0 flex-1">
                      <div className="w-7 h-7 rounded-lg bg-black/40 border border-white/10 flex items-center justify-center shrink-0 text-xs font-bold text-gray-400">
                        {idx + 1}
                      </div>
                      <div className="min-w-0 flex-1">
                        <div className="flex items-center gap-2 mb-1">
                          <input
                            type="text"
                            value={item.editedName}
                            disabled={item.status === "done" || isBatchRunning}
                            onChange={(e) => {
                              const val = e.target.value;
                              setBatchQueue((prev) =>
                                prev.map((i) => (i.id === item.id ? { ...i, editedName: val } : i))
                              );
                            }}
                            className="bg-black/30 px-2 py-1 rounded-md text-xs font-semibold text-white border border-white/10 outline-none focus:border-[#d4b26f] w-full max-w-sm truncate"
                          />
                          {item.proposal?.confidence && (
                            <span className="text-[10px] text-gray-400 shrink-0">
                              {(item.proposal.confidence * 100).toFixed(0)}% conf.
                            </span>
                          )}
                        </div>
                        <div className="flex items-center gap-2 text-[11px] text-gray-400">
                          <span className="font-mono truncate max-w-[200px]" title={item.path}>
                            {item.fileName}
                          </span>
                          {item.proposal && (
                            <span>• {item.proposal.total_files} archivos</span>
                          )}
                          {item.proposal?.variants && item.proposal.variants.length > 0 && (
                            <span className="text-amber-400">
                              • {item.proposal.variants.length} variantes
                            </span>
                          )}
                          {item.proposal?.components && item.proposal.components.length > 0 && (
                            <span className="text-cyan-400">
                              • {item.proposal.components.length} componentes
                            </span>
                          )}
                        </div>
                      </div>
                    </div>

                    <div className="flex items-center gap-2 shrink-0">
                      {/* Selector de Categoría */}
                      <select
                        value={item.editedCategory}
                        disabled={item.status === "done" || isBatchRunning}
                        onChange={(e) => {
                          const cat = e.target.value;
                          setBatchQueue((prev) =>
                            prev.map((i) =>
                              i.id === item.id ? { ...i, editedCategory: cat } : i
                            )
                          );
                        }}
                        className="bg-[#1c1e2d] border border-white/10 rounded-lg px-2.5 py-1 text-xs text-gray-200 outline-none focus:border-[#d4b26f] cursor-pointer"
                      >
                        {activeGame?.categories.map((c) => (
                          <option key={c.id} value={c.id}>
                            {c.label}
                          </option>
                        ))}
                      </select>

                      {/* Status indicator */}
                      <div className="w-24 text-center">
                        {item.status === "analyzing" && (
                          <span className="text-[11px] text-gray-400 flex items-center justify-center gap-1">
                            <Loader2 className="w-3 h-3 animate-spin text-[#d4b26f]" />
                            Analizando
                          </span>
                        )}
                        {item.status === "ready" && (
                          <span className="text-[11px] font-semibold text-emerald-400 flex items-center justify-center gap-1">
                            <Check className="w-3 h-3 stroke-[3]" />
                            Listo
                          </span>
                        )}
                        {item.status === "installing" && (
                          <span className="text-[11px] font-semibold text-amber-400 flex items-center justify-center gap-1">
                            <Loader2 className="w-3 h-3 animate-spin" />
                            Instalando
                          </span>
                        )}
                        {item.status === "done" && (
                          <span className="text-[11px] font-bold text-emerald-400 flex items-center justify-center gap-1">
                            <CheckCircle2 className="w-3.5 h-3.5" />
                            Instalado
                          </span>
                        )}
                        {item.status === "error" && (
                          <span
                            title={item.errorMessage}
                            className="text-[11px] font-bold text-rose-400 flex items-center justify-center gap-1 cursor-help"
                          >
                            <AlertTriangle className="w-3.5 h-3.5" />
                            Error
                          </span>
                        )}
                      </div>

                      {/* Quitar de la cola */}
                      {!isBatchRunning && item.status !== "installing" && (
                        <button
                          onClick={() => handleRemoveFromQueue(item.id)}
                          className="p-1 rounded-lg hover:bg-white/10 text-gray-400 hover:text-rose-400 transition-colors cursor-pointer"
                          title="Quitar de la cola"
                        >
                          <Trash2 className="w-3.5 h-3.5" />
                        </button>
                      )}
                    </div>
                  </div>
                ))}
              </div>
            </div>
          ) : !proposal ? (
            /* MODO 2: Selección inicial de archivo(s) */
            <div className="flex flex-col gap-4">
              <div
                onClick={handleBrowseArchives}
                onDragOver={(e) => e.preventDefault()}
                onDrop={(e) => {
                  e.preventDefault();
                  if (e.dataTransfer.files.length > 0) {
                    const paths: string[] = [];
                    for (let i = 0; i < e.dataTransfer.files.length; i++) {
                      const f = e.dataTransfer.files[i];
                      const p = (f as any).path || f.name;
                      if (p) paths.push(p);
                    }
                    if (paths.length > 0) {
                      handleQueueFiles(paths);
                    }
                  }
                }}
                className="border-2 border-dashed border-white/15 hover:border-[#d4b26f]/50 rounded-2xl p-8 flex flex-col items-center justify-center text-center bg-white/[0.02] hover:bg-white/[0.04] transition-all cursor-pointer group"
              >
                <div className="w-12 h-12 rounded-xl bg-[#d4b26f]/15 group-hover:bg-[#d4b26f]/25 flex items-center justify-center text-[#d4b26f] mb-3 transition-colors">
                  <Upload className="w-6 h-6" />
                </div>
                <h3 className="text-sm font-semibold text-gray-200 mb-1">
                  Arrastra uno o varios archivos, o haz clic para abrir Windows
                </h3>
                <p className="text-xs text-gray-500 max-w-sm mb-4">
                  Soporta <strong>múltiples archivos simultáneos</strong> (.zip, .rar y .7z) descargados de Nexus Mods.
                </p>
                <button
                  type="button"
                  onClick={(e) => {
                    e.stopPropagation();
                    handleBrowseArchives();
                  }}
                  className="flex items-center gap-2 px-4 py-2 rounded-xl bg-white/[0.06] hover:bg-white/[0.12] border border-white/15 text-xs text-gray-200 font-semibold transition-all cursor-pointer shadow-md"
                >
                  <FolderOpen className="w-4 h-4 text-[#d4b26f]" />
                  <span>Examinar Archivos en Windows 11</span>
                </button>
              </div>

              <div className="flex items-center gap-2">
                <input
                  type="text"
                  value={filePath}
                  onChange={(e) => setFilePath(e.target.value)}
                  placeholder="O pega la ruta completa del archivo (ej: C:\Descargas\Mod.zip)..."
                  className="flex-1 px-4 py-2.5 rounded-xl bg-white/[0.04] border border-white/10 text-xs text-gray-100 placeholder-gray-500 outline-none focus:border-[#d4b26f]/50 font-mono"
                />
                <button
                  onClick={() => handleAnalyzeSingle(filePath)}
                  disabled={!filePath.trim() || isAnalyzing}
                  className="px-5 py-2.5 rounded-xl bg-[#d4b26f] hover:bg-[#e5c380] text-black text-xs font-bold transition-all disabled:opacity-50 disabled:cursor-not-allowed cursor-pointer"
                >
                  {isAnalyzing ? "Analizando..." : "Analizar"}
                </button>
              </div>
            </div>
          ) : (
            /* MODO 3: Vista previa profunda de mod individual */
            <div className="flex flex-col gap-4 animate-fade-in">
              {/* Confidence & Flat Alert */}
              <div className="flex items-center justify-between p-3 rounded-xl bg-white/[0.03] border border-white/5">
                <div className="flex items-center gap-2">
                  <ShieldCheck className="w-4 h-4 text-emerald-400" />
                  <span className="text-xs text-gray-300 font-medium">Confianza Heurística:</span>
                  <span className="text-xs font-bold text-emerald-400">
                    {(proposal.confidence * 100).toFixed(0)}%
                  </span>
                </div>
                {proposal.is_flat_structure && (
                  <span className="text-[11px] px-2 py-0.5 rounded-md bg-amber-500/20 text-amber-300 font-semibold">
                    ⚡ Estructura Plana Corregida Automáticamente
                  </span>
                )}
              </div>

              {/* Detección de Componentes y Variantes */}
              {(proposal.variants?.length || proposal.components?.length) ? (
                <div className="grid grid-cols-1 sm:grid-cols-2 gap-3">
                  {proposal.variants && proposal.variants.length > 0 && (
                    <div className="p-3 rounded-xl bg-amber-500/10 border border-amber-500/20">
                      <div className="flex items-center gap-1.5 text-xs font-bold text-amber-400 mb-1">
                        <Sparkles className="w-3.5 h-3.5" />
                        <span>Variantes Detectadas ({proposal.variants.length})</span>
                      </div>
                      <p className="text-[11px] text-gray-300">
                        {proposal.variants.map((v) => v.name).join(" • ")}
                      </p>
                    </div>
                  )}

                  {proposal.components && proposal.components.length > 0 && (
                    <div className="p-3 rounded-xl bg-cyan-500/10 border border-cyan-500/20">
                      <div className="flex items-center gap-1.5 text-xs font-bold text-cyan-400 mb-1">
                        <Layers className="w-3.5 h-3.5" />
                        <span>Paquete Modular Detectado</span>
                      </div>
                      <p className="text-[11px] text-gray-300">
                        {proposal.components.map((c) => c.name).join(" + ")}
                      </p>
                    </div>
                  )}
                </div>
              ) : null}

              {/* Editable Name & Category Override */}
              <div className="grid grid-cols-1 sm:grid-cols-2 gap-4">
                <div>
                  <label className="block text-xs text-gray-400 font-medium mb-1.5">Nombre Limpio del Mod:</label>
                  <input
                    type="text"
                    value={editedName}
                    onChange={(e) => setEditedName(e.target.value)}
                    className="w-full px-3 py-2 rounded-xl bg-white/[0.05] border border-white/10 text-xs text-white outline-none focus:border-[#d4b26f]"
                  />
                </div>
                <div>
                  <label className="block text-xs text-gray-400 font-medium mb-1.5">Categoría Asignada:</label>
                  <select
                    value={editedCategory}
                    onChange={(e) => setEditedCategory(e.target.value)}
                    className="w-full px-3 py-2 rounded-xl bg-[#1c1e2d] border border-white/10 text-xs text-white outline-none focus:border-[#d4b26f] cursor-pointer"
                  >
                    {activeGame?.categories.map((c) => (
                      <option key={c.id} value={c.id}>
                        {c.label} ({c.id})
                      </option>
                    ))}
                  </select>
                </div>
              </div>

              {/* File Mappings Table */}
              <div>
                <label className="block text-xs text-gray-400 font-medium mb-1.5 flex items-center gap-1.5">
                  <FileSpreadsheet className="w-3.5 h-3.5 text-gray-400" />
                  <span>Mapeo de Archivos Detectado ({proposal.file_mappings.length} archivos):</span>
                </label>
                <div className="max-h-48 overflow-y-auto border border-white/10 rounded-xl bg-black/30 text-xs">
                  <table className="w-full text-left border-collapse">
                    <thead>
                      <tr className="border-b border-white/5 bg-white/[0.02] text-gray-400 text-[11px]">
                        <th className="p-2.5">Archivo en ZIP</th>
                        <th className="p-2.5"></th>
                        <th className="p-2.5">Ruta Destino en Juego</th>
                      </tr>
                    </thead>
                    <tbody className="divide-y divide-white/5 text-gray-300">
                      {proposal.file_mappings.map((m, idx) => (
                        <tr key={idx} className="hover:bg-white/[0.02]">
                          <td className="p-2.5 font-mono text-[11px] text-gray-400 truncate max-w-[200px]" title={m.internal_path}>
                            {m.internal_path}
                          </td>
                          <td className="p-2.5 text-gray-600">
                            <ArrowRight className="w-3 h-3" />
                          </td>
                          <td className="p-2.5 font-mono text-[11px] text-emerald-400 truncate max-w-[220px]" title={m.target_relative_path}>
                            {m.target_relative_path}
                          </td>
                        </tr>
                      ))}
                    </tbody>
                  </table>
                </div>
              </div>
            </div>
          )}
        </div>

        {/* Footer */}
        <div className="p-4 border-t border-white/5 flex items-center justify-between bg-black/20">
          {batchQueue.length > 0 ? (
            /* Footer para Cola por Lotes */
            <>
              <button
                onClick={() => setBatchQueue([])}
                disabled={isBatchRunning}
                className="px-4 py-2 rounded-xl text-xs font-semibold text-gray-400 hover:text-gray-200 transition-colors cursor-pointer"
              >
                Limpiar Cola
              </button>
              <div className="flex items-center gap-2.5">
                <button
                  onClick={onClose}
                  disabled={isBatchRunning}
                  className="px-4 py-2 rounded-xl bg-white/[0.05] hover:bg-white/[0.1] text-xs font-semibold text-gray-300 transition-colors cursor-pointer"
                >
                  {doneItemsCount > 0 ? "Finalizar" : "Cancelar"}
                </button>
                <button
                  onClick={handleRunBatchInstall}
                  disabled={isBatchRunning || readyItemsCount === 0}
                  className="flex items-center gap-2 px-5 py-2.5 rounded-xl bg-emerald-600 hover:bg-emerald-500 text-white text-xs font-bold transition-all shadow-lg shadow-emerald-900/40 disabled:opacity-50 cursor-pointer"
                >
                  {isBatchRunning ? (
                    <>
                      <Loader2 className="w-4 h-4 animate-spin" />
                      <span>Instalando Mods...</span>
                    </>
                  ) : (
                    <>
                      <Play className="w-3.5 h-3.5 fill-current" />
                      <span>Instalar Todos los Mods ({readyItemsCount})</span>
                    </>
                  )}
                </button>
              </div>
            </>
          ) : proposal ? (
            /* Footer para Mod Único (con opción continua "Instalar y Elegir Otro") */
            <>
              <button
                onClick={() => setProposal(null)}
                className="px-4 py-2 rounded-xl text-xs font-semibold text-gray-400 hover:text-gray-200 transition-colors cursor-pointer"
              >
                Elegir Otro Archivo
              </button>
              <div className="flex items-center gap-2.5">
                <button
                  onClick={onClose}
                  disabled={isInstalling}
                  className="px-4 py-2 rounded-xl bg-white/[0.05] hover:bg-white/[0.1] text-xs font-semibold text-gray-300 transition-colors cursor-pointer"
                >
                  Cancelar
                </button>

                {/* Botón de flujo continuo: Instalar y elegir otro de inmediato */}
                <button
                  onClick={() => handleConfirmInstallSingle(true)}
                  disabled={isInstalling}
                  title="Instala este mod e inmediatamente abre el explorador para seleccionar el siguiente"
                  className="flex items-center gap-1.5 px-4 py-2 rounded-xl bg-white/[0.08] hover:bg-white/[0.14] text-gray-100 hover:text-white text-xs font-semibold border border-white/10 transition-all cursor-pointer"
                >
                  <Plus className="w-3.5 h-3.5 text-[#d4b26f]" />
                  <span>Instalar y Elegir Otro</span>
                </button>

                <button
                  onClick={() => handleConfirmInstallSingle(false)}
                  disabled={isInstalling}
                  className="flex items-center gap-2 px-5 py-2 rounded-xl bg-emerald-600 hover:bg-emerald-500 text-white text-xs font-bold transition-all shadow-lg shadow-emerald-900/40 disabled:opacity-50 cursor-pointer"
                >
                  <Check className="w-4 h-4 stroke-[2.5]" />
                  <span>{isInstalling ? "Extrayendo..." : "Confirmar e Importar"}</span>
                </button>
              </div>
            </>
          ) : (
            /* Footer cuando no hay archivo seleccionado aún */
            <div className="w-full flex justify-end">
              <button
                onClick={onClose}
                className="px-4 py-2 rounded-xl bg-white/[0.05] hover:bg-white/[0.1] text-xs font-semibold text-gray-300 transition-colors cursor-pointer"
              >
                Cerrar
              </button>
            </div>
          )}
        </div>
      </div>
    </div>
  );
};
