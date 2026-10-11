import React, { useState, useEffect } from "react";
import { Sliders, Sparkles, Check, FileCode, ShieldCheck, AlertCircle, RefreshCw } from "lucide-react";
import { GameProfile, ModItem, ReshadeBlackScreenStatus } from "../types";
import { api } from "../lib/api";

interface ReShadeStudioProps {
  activeGame: GameProfile | null;
  activePresetName?: string;
  presets: ModItem[];
  onApplyPreset: (modName: string) => void;
  onSuccess: (msg: string) => void;
  onError: (msg: string) => void;
}

export const ReShadeStudio: React.FC<ReShadeStudioProps> = ({
  activeGame,
  activePresetName,
  presets,
  onApplyPreset,
  onSuccess,
  onError,
}) => {
  const [reshadeStatus, setReshadeStatus] = useState<ReshadeBlackScreenStatus>({
    is_disabled: false,
    has_reshade: false,
    status_text: "Cargando estado de ReShade...",
  });
  const [isLoading, setIsLoading] = useState(false);

  const fetchStatus = async () => {
    if (!activeGame) return;
    try {
      const st = await api.getReshadeStatus(activeGame.id);
      setReshadeStatus(st);
    } catch {
      // Ignorar suavemente si el juego no soporta ReShade
    }
  };

  useEffect(() => {
    fetchStatus();
  }, [activeGame?.id]);

  const handleToggleBlackScreen = async () => {
    if (!activeGame) return;
    setIsLoading(true);
    try {
      const res = await api.toggleReshadeBlackScreen(activeGame.id);
      setReshadeStatus(res);
      onSuccess(res.status_text);
    } catch (err: any) {
      onError(err?.toString() || "Error al alternar protección de ReShade.");
    } finally {
      setIsLoading(false);
    }
  };

  const isOfficialPresetActive =
    activePresetName?.toLowerCase().includes("nier fantasy") ||
    activePresetName?.toLowerCase().includes("cinematografico") ||
    activePresetName?.toLowerCase().includes("fantasy");

  const handleToggleOfficialPreset = () => {
    const target = presets.find(
      (p) =>
        p.name.toLowerCase().includes("nier fantasy") ||
        p.name.toLowerCase().includes("fantasy") ||
        p.name.toLowerCase().includes("oficial")
    );
    if (target) {
      onApplyPreset(target.name);
    } else if (presets.length > 0) {
      onApplyPreset(presets[0].name);
    } else {
      onApplyPreset("NieR Fantasy ReShade");
    }
  };

  return (
    <div className="flex-1 flex flex-col h-full overflow-y-auto p-6 space-y-6">
      {/* Header Banner */}
      <div className="flex items-center justify-between pb-2 border-b border-white/5">
        <div>
          <h2 className="text-lg font-bold text-gray-100 flex items-center gap-2.5">
            <Sliders className="w-5 h-5 text-indigo-400" />
            <span>ReShade Studio & Reparación Gráfica</span>
          </h2>
          <p className="text-xs text-gray-400 mt-0.5">
            Control de inyección de shaders, presets cinematográficos y resolución de conflictos con Vortex / WAX.
          </p>
        </div>

        <button
          onClick={fetchStatus}
          title="Refrescar estado de DLLs"
          className="p-2 rounded-xl bg-white/[0.04] hover:bg-white/[0.08] text-gray-400 hover:text-white border border-white/5 transition-colors cursor-pointer"
        >
          <RefreshCw className="w-4 h-4" />
        </button>
      </div>

      {/* CARD 1: NieR Fantasy ReShade (Preset Oficial Cinematográfico) */}
      <div className="p-6 rounded-2xl bg-[#151722]/90 border border-white/10 relative shadow-xl overflow-hidden animate-fade-in">
        <div className="flex items-start justify-between gap-4 mb-3">
          <div>
            <h3 className="text-sm font-bold text-gray-100 tracking-wide">
              NieR Fantasy ReShade (Preset Oficial Cinematográfico)
            </h3>
            <p className="text-xs text-gray-400 mt-1.5 leading-relaxed max-w-2xl">
              Mejora radicalmente la iluminación, sombras oclusivas (MXAO), corrección de color y nitidez (CAS).
              Mod Controler Pro altera limpiamente 'PresetPath' en ReShade.ini sin tocar dxgi.dll ni causar colisiones con Vortex.
            </p>
          </div>

          <div
            className={`px-3 py-1 rounded-lg text-xs font-semibold border shrink-0 ${
              isOfficialPresetActive
                ? "bg-emerald-500/20 text-emerald-300 border-emerald-500/30"
                : "bg-white/[0.04] text-gray-400 border-white/10"
            }`}
          >
            {isOfficialPresetActive ? "Activo" : "Desactivado"}
          </div>
        </div>

        <div className="mt-4">
          <button
            onClick={handleToggleOfficialPreset}
            disabled={!activeGame || presets.length === 0}
            className={`w-full py-3 rounded-xl font-bold text-xs transition-all shadow-md flex items-center justify-center gap-2 cursor-pointer ${
              isOfficialPresetActive
                ? "bg-purple-600 hover:bg-purple-500 text-white shadow-purple-900/30"
                : "bg-[#8ea4f8] hover:bg-[#a1b4fa] text-black shadow-blue-900/20 font-extrabold"
            }`}
          >
            <Sparkles className="w-4 h-4" />
            <span>
              {isOfficialPresetActive
                ? "Desactivar / Cambiar Preset"
                : "✦ Activar NieR Fantasy ReShade"}
            </span>
          </button>
        </div>
      </div>

      {/* CARD 2: Prevención y Reparación de Pantalla Negra (RTX / WAX Conflict Fix) */}
      <div className="p-6 rounded-2xl bg-[#151722]/90 border-l-4 border-l-emerald-500 border border-white/10 relative shadow-xl overflow-hidden animate-fade-in">
        <div className="flex items-start justify-between gap-4 mb-3">
          <div>
            <h3 className="text-sm font-bold text-gray-100 tracking-wide flex items-center gap-2">
              <span>Prevención y Reparación de Pantalla Negra (RTX / WAX Conflict Fix)</span>
            </h3>
            <p className="text-xs text-gray-400 mt-1.5 leading-relaxed max-w-2xl">
              Si el juego se inicia con pantalla negra o se congela en el arranque, la inyección de ReShade (dxgi.dll) entra en conflicto con 'wax.dll' y parches de framerate de Vortex. Este botón deshabilitará la DLL conflictiva limpiamente y sanitizará los parámetros en ReShade.ini para un arranque fluido.
            </p>
          </div>

          <div
            className={`px-3 py-1 rounded-lg text-xs font-semibold border shrink-0 ${
              reshadeStatus.is_disabled
                ? "bg-emerald-950/40 text-emerald-300 border-emerald-500/40 shadow-[0_0_10px_rgba(16,185,129,0.15)]"
                : "bg-amber-500/15 text-amber-300 border-amber-500/30"
            }`}
          >
            {reshadeStatus.is_disabled ? "Modo Seguro: DLL Deshabilitada" : "Inyección Normal: dxgi.dll Activa"}
          </div>
        </div>

        <div className="mt-4">
          <button
            onClick={handleToggleBlackScreen}
            disabled={isLoading || !activeGame || !reshadeStatus.has_reshade}
            className={`w-full py-3 rounded-xl font-bold text-xs transition-all flex items-center justify-center gap-2 cursor-pointer ${
              reshadeStatus.is_disabled
                ? "border border-emerald-500/60 bg-emerald-950/30 text-emerald-400 hover:bg-emerald-950/50 shadow-md shadow-emerald-950/40"
                : "border border-purple-500/40 bg-purple-950/30 text-purple-300 hover:bg-purple-950/50 shadow-md"
            }`}
          >
            {reshadeStatus.is_disabled ? (
              <>
                <Check className="w-4 h-4 text-emerald-400 stroke-[2.5]" />
                <span>Protección Activa (dxgi.dll deshabilitada — Cero Pantalla Negra)</span>
              </>
            ) : (
              <>
                <AlertCircle className="w-4 h-4 text-amber-400" />
                <span>Deshabilitar DLL Conflictiva / Reparar Pantalla Negra</span>
              </>
            )}
          </button>
        </div>
      </div>

      {/* Available Presets Section */}
      <div className="pt-2">
        <h3 className="text-xs font-bold uppercase tracking-wider text-gray-400 mb-3 flex items-center justify-between">
          <span>Otros Presets Registrados en la Biblioteca ({presets.length})</span>
          {activePresetName && (
            <span className="text-emerald-400 text-[11px] font-mono lowercase flex items-center gap-1">
              <ShieldCheck className="w-3.5 h-3.5" /> {activePresetName}
            </span>
          )}
        </h3>

        {presets.length === 0 ? (
          <div className="p-8 rounded-xl bg-white/[0.02] border border-white/5 flex flex-col items-center justify-center text-center text-gray-500">
            <FileCode className="w-7 h-7 stroke-[1.5] mb-2 text-gray-600" />
            <p className="text-xs">No hay presets adicionales de ReShade guardados en la biblioteca.</p>
          </div>
        ) : (
          <div className="grid grid-cols-1 sm:grid-cols-2 lg:grid-cols-3 gap-4 pb-4">
            {presets.map((preset) => {
              const isCurrent = activePresetName?.toLowerCase().includes(preset.name.toLowerCase());
              return (
                <div
                  key={preset.name}
                  className={`p-4 rounded-xl border transition-all ${
                    isCurrent
                      ? "bg-purple-950/30 border-purple-500/50 shadow-[0_0_20px_rgba(168,85,247,0.2)]"
                      : "bg-[#161822]/70 hover:bg-[#1a1d2a] border-white/5"
                  }`}
                >
                  <div className="flex items-center justify-between mb-2">
                    <span className="text-[10px] font-bold px-2 py-0.5 rounded bg-purple-500/20 text-purple-300">
                      PRESET
                    </span>
                    {isCurrent && (
                      <span className="text-[10px] font-bold px-2 py-0.5 rounded-full bg-emerald-500/20 text-emerald-400 flex items-center gap-1">
                        <Check className="w-3 h-3 stroke-[3]" /> ACTIVO
                      </span>
                    )}
                  </div>
                  <h4 className="text-xs font-bold text-gray-100 mb-3">{preset.name}</h4>
                  <button
                    onClick={() => onApplyPreset(preset.name)}
                    disabled={isCurrent}
                    className={`w-full py-2 rounded-xl text-xs font-bold transition-all cursor-pointer ${
                      isCurrent
                        ? "bg-purple-500/20 text-purple-300 border border-purple-500/40 cursor-default"
                        : "bg-white/[0.05] hover:bg-white/[0.1] text-gray-200 border border-white/10"
                    }`}
                  >
                    {isCurrent ? "Preset Activo" : "Aplicar Preset"}
                  </button>
                </div>
              );
            })}
          </div>
        )}
      </div>
    </div>
  );
};
