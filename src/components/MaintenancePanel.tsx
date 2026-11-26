import { useEffect, useState } from "react";
import type { ActivityEntry, BackupEntry, DiagnosticReport } from "../types";
import type { LibraryFilter } from "../lib/libraryView";
import { api } from "../lib/api";

interface Props {
  gameId: string;
  onRefresh: () => Promise<void>;
  onOpenLibrary: (filter?: LibraryFilter) => void;
  onRepair: () => Promise<void>;
  onToast?: (type: "success" | "error" | "info", text: string) => void;
}

const backupDate = (name: string) => {
  const timestamp = Number(name.replace(/\.json$/, "")) / 1_000_000;
  return Number.isFinite(timestamp) ? new Date(timestamp).toLocaleString() : name;
};

export function MaintenancePanel({ gameId, onRefresh, onOpenLibrary, onRepair, onToast }: Props) {
  const [report, setReport] = useState<DiagnosticReport | null>(null);
  const [diagnosing, setDiagnosing] = useState(false);
  const [target, setTarget] = useState<"catalog" | "profiles">("catalog");
  const [backups, setBackups] = useState<BackupEntry[]>([]);
  const [backup, setBackup] = useState("");
  const [confirmRestore, setConfirmRestore] = useState(false);
  const [busy, setBusy] = useState(false);
  const [history, setHistory] = useState<ActivityEntry[]>([]);
  const [error, setError] = useState("");
  useEffect(() => {
    let disposed = false;
    setBackups([]); setBackup(""); setConfirmRestore(false); setError("");
    Promise.all([api.listBackups(gameId, target), api.getActivity(gameId)])
      .then(([backups, history]) => { if (!disposed) { setBackups(backups); setHistory(history); } })
      .catch(error => { if (!disposed) setError(String(error)); });
    return () => { disposed = true; };
  }, [gameId, target]);

  const diagnose = async () => {
    setDiagnosing(true); setError("");
    try { setReport(await api.diagnoseGame(gameId)); }
    catch (error) { setError(String(error)); }
    finally { setDiagnosing(false); }
  };
  const copy = async (text: string) => {
    try { await navigator.clipboard.writeText(text); onToast?.("success", "Detalles copiados."); }
    catch (error) { onToast?.("error", `No se pudieron copiar los detalles: ${error}`); }
  };
  return <section className="flex flex-col gap-5 pt-6 border-t border-white/10">
    <div className="flex flex-wrap items-center justify-between gap-3">
      <div><h3 className="font-semibold">Diagnóstico y recuperación</h3><p className="text-xs text-gray-400 mt-1">Comprueba el juego, los archivos de los mods y sus portadas.</p></div>
      <button disabled={diagnosing || busy} onClick={() => void diagnose()} className="px-4 py-2 rounded-lg bg-[#d4b26f] text-black text-sm disabled:opacity-40">{diagnosing ? "Comprobando…" : "Diagnosticar juego"}</button>
    </div>
    {error && <p role="alert" className="text-sm text-red-300 whitespace-pre-wrap">{error}</p>}
    {report && <div className="flex flex-col gap-2">
      {report.checks.map((check, index) => <div key={`${check.title}:${index}`} className="p-3 border border-white/10 rounded-xl bg-white/[0.03] text-xs">
        <p className={`font-semibold ${check.status === "ok" ? "text-emerald-300" : check.status === "error" ? "text-red-300" : "text-amber-200"}`}>{check.status === "ok" ? "✓" : "!"} {check.title}</p>
        <p className="mt-1 text-gray-300 whitespace-pre-wrap break-words max-h-48 overflow-auto">{check.detail}</p>
        {check.action === "repair" && <button disabled={busy} className="underline mt-2" onClick={async () => {
          setBusy(true); try { await onRepair(); await diagnose(); } finally { setBusy(false); }
        }}>Reparar mods incompletos</button>}
        {["covers", "library"].includes(check.action) && <button className="underline mt-2" onClick={() => onOpenLibrary()}>{check.action === "covers" ? "Revisar portadas en la biblioteca" : "Revisar mods externos"}</button>}
        {check.action === "path" && <a href="#game-path" className="underline block mt-2">Revisar ruta del juego</a>}
        {check.action === "backups" && <a href="#configuration-backups" className="underline block mt-2">Ver copias de seguridad</a>}
        {check.action === "storage" && <button className="underline mt-2" onClick={() => api.openAppDataDir().catch(error => onToast?.("error", String(error)))}>Abrir carpeta de datos</button>}
      </div>)}
      <button className="self-start text-xs underline" onClick={() => void copy(JSON.stringify(report, null, 2))}>Copiar diagnóstico</button>
    </div>}

    <div id="configuration-backups" className="flex flex-col gap-3">
      <h3 className="font-semibold text-sm">Copias de catálogos y perfiles</h3>
      <p className="text-xs text-gray-400">Se conservan hasta 10 versiones anteriores por archivo al guardar cambios. Restaurar recupera sus datos y respalda la versión actual. Los archivos del juego y de los mods no se restauran con estas copias.</p>
      <div className="flex flex-wrap gap-2 text-xs">
        <select aria-label="Tipo de copia" disabled={busy} value={target} onChange={event => setTarget(event.target.value as "catalog" | "profiles")} className="bg-[var(--bg-secondary)] border border-white/15 rounded-lg p-2">
          <option value="catalog">Catálogo de este juego</option><option value="profiles">Perfiles de todos los juegos</option>
        </select>
        <select aria-label="Versión de copia" value={backup} disabled={busy} onChange={event => { setBackup(event.target.value); setConfirmRestore(false); }} className="bg-[var(--bg-secondary)] border border-white/15 rounded-lg p-2">
          <option value="">{backups.length ? "Selecciona una versión…" : "Todavía no hay versiones anteriores"}</option>
          {backups.map(entry => <option key={entry.name} value={entry.name}>{backupDate(entry.name)} · {Math.ceil(entry.size_bytes / 1024)} KiB</option>)}
        </select>
        <button disabled={!backup || busy} onClick={() => setConfirmRestore(true)} className="p-2 rounded-lg bg-white/10 disabled:opacity-40">Restaurar versión…</button>
      </div>
      {confirmRestore && <div className="p-3 rounded-xl border border-amber-400/30 text-sm">
        <p>Se recuperará {target === "catalog" ? "el catálogo de este juego" : "la configuración de todos los perfiles"} guardado el {backupDate(backup)}. Se conservará una copia del archivo actual.</p>
        <div className="flex gap-3 mt-3">
          <button disabled={busy} onClick={async () => {
            setBusy(true); setError("");
            try {
              await api.restoreBackup(gameId, target, backup);
              onToast?.("success", "Versión recuperada. Se volverá a comprobar el estado real de los mods.");
              setConfirmRestore(false); setBackup(""); setReport(null);
              await onRefresh(); setBackups(await api.listBackups(gameId, target));
            } catch (error) { setError(String(error)); }
            finally { setBusy(false); }
          }} className="px-3 py-2 rounded-lg bg-amber-400 text-black disabled:opacity-40">{busy ? "Restaurando…" : "Confirmar restauración"}</button>
          <button disabled={busy} onClick={() => setConfirmRestore(false)} className="underline">Cancelar</button>
        </div>
      </div>}
    </div>

    <div className="flex flex-col gap-3">
      <div className="flex justify-between items-center gap-3">
        <h3 className="text-sm font-semibold">Historial del juego</h3>
        <button className="text-xs underline" onClick={async () => { try { setHistory(await api.getActivity(gameId)); } catch (error) { setError(String(error)); } }}>Actualizar historial</button>
      </div>
      <p className="text-xs text-gray-400">Se conservan las últimas 200 notificaciones de la aplicación; aquí aparecen las asociadas a este juego.</p>
      {!history.length && <p className="text-xs text-gray-500">Todavía no hay operaciones registradas para este juego.</p>}
      <ol className="flex flex-col gap-2 max-h-72 overflow-auto">{history.map((entry, index) => <li key={`${entry.timestamp}:${index}`} className="p-3 bg-white/5 rounded-lg text-xs">
        <time className="text-gray-500">{new Date(entry.timestamp * 1000).toLocaleString()}</time>
        <p className={`mt-1 whitespace-pre-wrap break-words ${entry.level === "error" ? "text-red-300" : "text-gray-300"}`}>{entry.message}</p>
        <button onClick={() => void copy(entry.message)} className="underline mt-2">Copiar detalles</button>
      </li>)}</ol>
    </div>
  </section>;
}
