import React, { useState } from "react";
import { Upload, X, Check, ArrowRight, ShieldCheck, FileSpreadsheet, FolderOpen } from "lucide-react";
import { GameProfile, ModProposal } from "../types";
import { api } from "../lib/api";

interface ImportModalProps {
  isOpen: boolean;
  onClose: () => void;
  activeGame: GameProfile | null;
  initialPath?: string;
  onSuccess: (message: string) => void;
  onError: (message: string) => void;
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

  React.useEffect(() => {
    if (initialPath && isOpen) {
      setFilePath(initialPath);
      handleAnalyze(initialPath);
    }
  }, [initialPath, isOpen]);

  if (!isOpen) return null;

  const handleAnalyze = async (path: string) => {
    if (!activeGame || !path.trim()) return;
    setIsAnalyzing(true);
    try {
      const result = await api.analyzeArchive(activeGame.id, path.trim());
      setProposal(result);
      setEditedName(result.clean_name);
      setEditedCategory(result.primary_category);
    } catch (err: any) {
      onError(err?.toString() || "Error al inspeccionar archivo.");
    } finally {
      setIsAnalyzing(false);
    }
  };

  const handleBrowseArchive = async () => {
    try {
      const selected = await api.pickArchiveFile(filePath || undefined);
      if (selected) {
        setFilePath(selected);
        handleAnalyze(selected);
      }
    } catch (err) {
      console.error(err);
    }
  };

  const handleConfirmInstall = async () => {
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
        onClose();
      } else {
        onError("No se pudo completar la instalación del mod.");
      }
    } catch (err: any) {
      onError(err?.toString() || "Error durante la instalación.");
    } finally {
      setIsInstalling(false);
    }
  };

  return (
    <div className="fixed inset-0 z-50 bg-black/75 backdrop-blur-sm flex items-center justify-center p-4">
      <div className="bg-[#161824] border border-white/10 rounded-2xl max-w-2xl w-full shadow-2xl overflow-hidden flex flex-col max-h-[90vh] animate-fade-in">
        {/* Header */}
        <div className="p-5 border-b border-white/5 flex items-center justify-between">
          <div className="flex items-center gap-3">
            <div className="p-2 rounded-xl bg-[#d4b26f]/15 text-[#d4b26f]">
              <Upload className="w-5 h-5" />
            </div>
            <div>
              <h2 className="text-base font-bold text-gray-100">Importar Mod al Sistema</h2>
              <p className="text-xs text-gray-400">
                Inyecta y cataloga automáticamente archivos .zip, .rar o .7z en {activeGame?.name || "el juego"}.
              </p>
            </div>
          </div>
          <button onClick={onClose} className="text-gray-400 hover:text-gray-200 p-1">
            <X className="w-5 h-5" />
          </button>
        </div>

        {/* Content */}
        <div className="p-6 overflow-y-auto flex-1">
          {!proposal ? (
            /* Step 1: Input / File Selection */
            <div className="flex flex-col gap-4">
              <div
                onClick={handleBrowseArchive}
                onDragOver={(e) => e.preventDefault()}
                onDrop={(e) => {
                  e.preventDefault();
                  if (e.dataTransfer.files.length > 0) {
                    const f = e.dataTransfer.files[0];
                    const p = (f as any).path || f.name;
                    setFilePath(p);
                    handleAnalyze(p);
                  }
                }}
                className="border-2 border-dashed border-white/15 hover:border-[#d4b26f]/50 rounded-2xl p-8 flex flex-col items-center justify-center text-center bg-white/[0.02] hover:bg-white/[0.04] transition-all cursor-pointer group"
              >
                <div className="w-12 h-12 rounded-xl bg-[#d4b26f]/15 group-hover:bg-[#d4b26f]/25 flex items-center justify-center text-[#d4b26f] mb-3 transition-colors">
                  <Upload className="w-6 h-6" />
                </div>
                <h3 className="text-sm font-semibold text-gray-200 mb-1">
                  Arrastra un archivo o haz clic para abrir el Explorador de Windows
                </h3>
                <p className="text-xs text-gray-500 max-w-sm mb-4">
                  Soporta archivos <strong>.zip, .rar y .7z</strong> descargados de Nexus Mods.
                </p>
                <button
                  type="button"
                  onClick={(e) => {
                    e.stopPropagation();
                    handleBrowseArchive();
                  }}
                  className="flex items-center gap-2 px-4 py-2 rounded-xl bg-white/[0.06] hover:bg-white/[0.12] border border-white/15 text-xs text-gray-200 font-semibold transition-all cursor-pointer"
                >
                  <FolderOpen className="w-4 h-4 text-[#d4b26f]" />
                  <span>Examinar Archivo en Windows</span>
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
                  onClick={() => handleAnalyze(filePath)}
                  disabled={!filePath.trim() || isAnalyzing}
                  className="px-5 py-2.5 rounded-xl bg-[#d4b26f] hover:bg-[#e5c380] text-black text-xs font-bold transition-all disabled:opacity-50 disabled:cursor-not-allowed cursor-pointer"
                >
                  {isAnalyzing ? "Analizando..." : "Analizar"}
                </button>
              </div>
            </div>
          ) : (
            /* Step 2: Human-in-the-Loop Interactive Preview */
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
                    className="w-full px-3 py-2 rounded-xl bg-[#1c1e2d] border border-white/10 text-xs text-white outline-none focus:border-[#d4b26f]"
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
                <div className="max-h-52 overflow-y-auto border border-white/10 rounded-xl bg-black/30 text-xs">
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
          {proposal ? (
            <>
              <button
                onClick={() => setProposal(null)}
                className="px-4 py-2 rounded-xl text-xs font-semibold text-gray-400 hover:text-gray-200 transition-colors cursor-pointer"
              >
                Elegir Otro Archivo
              </button>
              <div className="flex items-center gap-3">
                <button
                  onClick={onClose}
                  className="px-4 py-2 rounded-xl bg-white/[0.05] hover:bg-white/[0.1] text-xs font-semibold text-gray-300 transition-colors cursor-pointer"
                >
                  Cancelar
                </button>
                <button
                  onClick={handleConfirmInstall}
                  disabled={isInstalling}
                  className="flex items-center gap-2 px-5 py-2 rounded-xl bg-emerald-600 hover:bg-emerald-500 text-white text-xs font-bold transition-all shadow-lg shadow-emerald-900/40 disabled:opacity-50 cursor-pointer"
                >
                  <Check className="w-4 h-4 stroke-[2.5]" />
                  <span>{isInstalling ? "Extrayendo..." : "Confirmar e Importar"}</span>
                </button>
              </div>
            </>
          ) : (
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
