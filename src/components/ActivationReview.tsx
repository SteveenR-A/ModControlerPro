import { useEffect, useRef, useState } from "react";
import type { ActivationPreview, GameCategory, ModReference } from "../types";
import { api } from "../lib/api";

interface Props {
  gameId: string;
  targets: ModReference[];
  categories: GameCategory[];
  onConfirm: () => Promise<void>;
  onClose: () => void;
}

export function ActivationReview({ gameId, targets, categories, onConfirm, onClose }: Props) {
  const [reviews, setReviews] = useState<{ target: ModReference; preview: ActivationPreview }[]>([]);
  const [error, setError] = useState("");
  const [loading, setLoading] = useState(true);
  const [busy, setBusy] = useState(false);
  const dialogRef = useRef<HTMLElement>(null);
  const previousFocus = useRef(document.activeElement as HTMLElement | null);
  useEffect(() => {
    return () => { previousFocus.current?.focus(); };
  }, []);
  useEffect(() => {
    let disposed = false;
    const load = async () => {
      try {
        const previews = await Promise.all(targets.map(async target => ({ target, preview: await api.previewActivation(gameId, target.category, target.name) })));
        if (disposed) return;
        const paths = new Set<string>();
        const slots = new Set<string>();
        for (const { target, preview } of previews) {
          if (categories.some(c => c.id === target.category && c.slot_based)) {
            if (slots.has(target.category)) throw new Error(`Selecciona un solo mod para la ranura ${target.category}.`);
            slots.add(target.category);
          }
          for (const file of preview.files.filter(f => f.action !== "remove")) {
            const path = file.path.toLowerCase();
            if (paths.has(path)) throw new Error(`Los mods seleccionados comparten el destino ${file.path}. Actívalos por separado y revisa su compatibilidad.`);
            paths.add(path);
          }
        }
        setReviews(previews);
      } catch (error) { if (!disposed) setError(String(error)); }
      finally { if (!disposed) setLoading(false); }
    };
    void load();
    return () => { disposed = true; };
  }, [gameId, targets, categories]);
  useEffect(() => {
    const escape = (event: KeyboardEvent) => { if (event.key === "Escape" && !busy) onClose(); };
    window.addEventListener("keydown", escape);
    return () => window.removeEventListener("keydown", escape);
  }, [busy, onClose]);
  const blocked = reviews.some(review => review.preview.blocked);
  return <div className="fixed inset-0 z-50 bg-black/75 flex items-center justify-center p-4">
    <section ref={dialogRef} role="dialog" aria-modal="true" aria-labelledby="activation-title" onKeyDown={event => {
      if (event.key !== "Tab") return;
      const controls = dialogRef.current?.querySelectorAll<HTMLButtonElement>("button:not(:disabled)");
      if (!controls?.length) { event.preventDefault(); return; }
      const first = controls[0], last = controls[controls.length - 1];
      if (event.shiftKey && document.activeElement === first) { event.preventDefault(); last.focus(); }
      else if (!event.shiftKey && document.activeElement === last) { event.preventDefault(); first.focus(); }
    }} className="bg-[var(--bg-secondary)] border border-white/15 rounded-2xl p-6 w-full max-w-2xl flex flex-col gap-4 max-h-[85dvh]">
      <h2 id="activation-title" className="text-lg font-semibold">Revisar activación</h2>
      <p className="text-xs text-gray-400">Revisa los destinos antes de activar. El motor vuelve a comprobarlos al aplicar los cambios. Las acciones por selección se detienen ante el primer fallo.</p>
      {loading && <p role="status">Comprobando archivos y conflictos…</p>}
      {error && <p role="alert" className="text-red-300 whitespace-pre-wrap">{error}</p>}
      <div className="overflow-y-auto min-h-0 flex flex-col gap-4">
        {reviews.map(({ target, preview }) => <div key={`${target.category}:${target.name}`}>
          <h3 className="font-semibold text-sm mb-2">{target.name} · {target.category}</h3>
          <ul className="flex flex-col gap-2">{preview.files.map(file => <li key={file.path} className={`p-3 rounded-lg text-xs ${file.action === "blocked" ? "bg-red-500/10 text-red-200" : "bg-white/5 text-gray-300"}`}>
            <span className="font-mono break-all">{file.path}</span><p className="mt-1">{file.detail}</p>
          </li>)}</ul>
        </div>)}
      </div>
      {blocked && <p role="alert" className="text-sm text-amber-300">Resuelve los conflictos indicados antes de activar.</p>}
      <div className="flex justify-end gap-3">
        <button autoFocus disabled={busy} onClick={onClose} className="px-4 py-2 rounded-lg bg-white/10 disabled:opacity-50">Cancelar</button>
        <button disabled={loading || busy || blocked || !!error || !reviews.length} onClick={async () => {
          setBusy(true);
          try { await onConfirm(); onClose(); }
          catch (error) { setError(String(error)); }
          finally { setBusy(false); }
        }} className="px-4 py-2 rounded-lg bg-[#d4b26f] text-black disabled:opacity-40">{busy ? "Aplicando…" : "Confirmar activación"}</button>
      </div>
    </section>
  </div>;
}
