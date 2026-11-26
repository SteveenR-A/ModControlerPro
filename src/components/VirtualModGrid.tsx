import React, { useState, useEffect, useMemo, useRef, useCallback } from "react";
import { useVirtualizer } from "@tanstack/react-virtual";
import { PackageOpen, Sparkles } from "lucide-react";
import { GameCategory, ModItem, ModReference, ModSet } from "../types";
import { api } from "../lib/api";
import { filterLibrary, modKey, type LibraryFilter, type LibrarySort } from "../lib/libraryView";
import { ModCard } from "./ModCard";

interface VirtualModGridProps {
  gameId: string;
  loading: boolean;
  loadError: string;
  loadFailed: boolean;
  onClearSearch: () => void;
  imageRevision: number;
  filter: LibraryFilter;
  onFilterChange: (filter: LibraryFilter) => void;
  onRefresh: () => Promise<void>;
  onOpenSettings: () => void;
  onBatch: (targets: ModReference[], activate: boolean) => Promise<void>;
  categories: GameCategory[];
  mods: ModItem[];
  activeSlots: Record<string, string>;
  searchQuery: string;
  onToggleActive: (category: string, modName: string) => void;
  onDelete: (category: string, modName: string) => void;
  onRename: (category: string, oldName: string, newName: string) => void;
  onOpenImport: () => void;
  onRepairMod?: (category: string, modName: string) => void;
  onModUpdated?: () => void;
  onError: (message: string) => void;
}

export const VirtualModGrid: React.FC<VirtualModGridProps> = ({
  gameId, loading, loadError, loadFailed, onClearSearch, imageRevision, filter, onFilterChange, onRefresh, onOpenSettings, onBatch,
  categories,
  mods,
  activeSlots,
  searchQuery,
  onToggleActive,
  onDelete,
  onRename,
  onOpenImport,
  onRepairMod,
  onModUpdated,
  onError,
}) => {
  const [selectedCategory, setSelectedCategory] = useState<string>("ALL");
  const scrollRef = useRef<HTMLDivElement>(null);
  const [columns, setColumns] = useState(3);

  const [sort, setSort] = useState<LibrarySort>("name");
  const [selection, setSelection] = useState<Set<string>>(new Set());
  const [sets, setSets] = useState<ModSet[]>([]);
  const [setName, setSetName] = useState("");
  const [selectedSet, setSelectedSet] = useState("");
  const [busy, setBusy] = useState(false);
  const [setsOpen, setSetsOpen] = useState(false);
  const selectedMods = useMemo(() => mods.filter(mod => selection.has(modKey(mod))), [mods, selection]);
  useEffect(() => { if (selectedMods.length) setSetsOpen(true); }, [selectedMods.length]);
  useEffect(() => {
    let disposed = false;
    if (gameId) api.listModSets(gameId).then(sets => { if (!disposed) setSets(sets); }).catch(error => { if (!disposed) onError(`No se pudieron cargar los conjuntos: ${error}`); });
    return () => { disposed = true; };
  }, [gameId]);
  const runSelection = async (activate: boolean) => {
    setBusy(true);
    try { await onBatch(selectedMods.map(({ category, name }) => ({ category, name })), activate); }
    catch (error) { onError(String(error)); }
    finally { setBusy(false); }
  };

  useEffect(() => {
    const element = scrollRef.current;
    if (!element) return;
    const observer = new ResizeObserver(([entry]) => {
      setColumns(Math.max(1, Math.min(4, Math.floor((entry.contentRect.width + 16) / 256))));
    });
    observer.observe(element);
    return () => observer.disconnect();
  }, []);

  // Solo resetear a "ALL" cuando cambia el juego activo (gameId)
  useEffect(() => {
    setSelectedCategory("ALL");
  }, [gameId]);

  // Verifica si un mod está actualmente activo en el juego
  const checkIsActive = useCallback((mod: ModItem): boolean => {
    // Si estamos filtrando por una categoría secundaria (ej: "Weapon") y el mod contiene piezas de esa categoría
    if (selectedCategory !== "ALL" && selectedCategory !== mod.category) {
      const comp = mod.components?.find((c) => c.category === selectedCategory);
      if (comp) {
        const activeModInCat = activeSlots[selectedCategory];
        if (!activeModInCat) return Boolean(comp.is_active);
        const list = activeModInCat.split(", ").map((s) => s.trim());
        return Boolean(
          comp.is_active ||
          list.includes(mod.name) ||
          list.includes(comp.name)
        );
      }
    }

    const activeModName = activeSlots[mod.category];
    if (!activeModName) return Boolean(mod.is_active);
    const list = activeModName.split(", ").map((s) => s.trim());
    return Boolean(
      mod.is_active ||
      list.includes(mod.name)
    );
  }, [selectedCategory, activeSlots]);

  // Filtrado por categoría y búsqueda, con priorización de activos arriba y orden alfabético A-Z
  const filteredMods = useMemo(() => filterLibrary(mods, selectedCategory, searchQuery, filter, sort, checkIsActive),
    [mods, selectedCategory, searchQuery, filter, sort, checkIsActive]);

  // Optimización de rendimiento: Precomputar conteos y estados activos de mods por categoría
  const categoryStats = useMemo(() => {
    const counts: Record<string, number> = {};
    const hasActiveMod: Record<string, boolean> = {};

    // Inicializar mapas
    for (let i = 0; i < categories.length; i++) {
      counts[categories[i].id] = 0;
      hasActiveMod[categories[i].id] = false;
    }

    // Acumular conteos y estados en una sola pasada (O(N))
    for (let i = 0; i < mods.length; i++) {
      const mod = mods[i];

      // 1. Contar en su categoría principal
      if (counts[mod.category] !== undefined) {
        counts[mod.category]++;

        if (!hasActiveMod[mod.category]) {
          const activeModInCat = activeSlots[mod.category];
          const list = activeModInCat ? activeModInCat.split(", ").map((s) => s.trim()) : [];
          if (
            mod.is_active ||
            list.includes(mod.name)
          ) {
            hasActiveMod[mod.category] = true;
          }
        }
      }

      // 2. Contar en categorías secundarias de sus componentes vinculados (ej: armas en pack de 2B)
      if (mod.components && mod.components.length > 0) {
        for (const comp of mod.components) {
          if (comp.category && comp.category !== mod.category && counts[comp.category] !== undefined) {
            counts[comp.category]++;

            if (!hasActiveMod[comp.category]) {
              const activeModInCat = activeSlots[comp.category];
              const list = activeModInCat ? activeModInCat.split(", ").map((s) => s.trim()) : [];
              if (
                comp.is_active ||
                list.includes(mod.name) ||
                list.includes(comp.name)
              ) {
                hasActiveMod[comp.category] = true;
              }
            }
          }
        }
      }
    }
    return { counts, hasActiveMod };
  }, [mods, activeSlots, categories]);

  const rows = useMemo(() => {
    const result: ModItem[][] = [];
    for (let index = 0; index < filteredMods.length; index += columns) {
      result.push(filteredMods.slice(index, index + columns));
    }
    return result;
  }, [filteredMods, columns]);
  const getRowKey = useCallback((index: number) =>
    rows[index].map(m => `${m.category}:${m.name}`).join("|"), [rows]);

  const rowVirtualizer = useVirtualizer({
    count: rows.length,
    useFlushSync: false,
    useAnimationFrameWithResizeObserver: true,
    getScrollElement: () => scrollRef.current,
    estimateSize: () => 350,
    overscan: 3,
    getItemKey: getRowKey,
  });
  useEffect(() => {
    rowVirtualizer.scrollToOffset(0);
  }, [gameId, selectedCategory, searchQuery, filter, sort]);
  useEffect(() => { rowVirtualizer.measure(); }, [columns]);

  return (
    <div className="min-w-0 min-h-0 flex-1 flex flex-col h-full overflow-hidden p-4 lg:p-6">
      {/* Category Pills Bar */}
      <div className="flex items-center gap-2 overflow-x-auto pb-4 mb-2 shrink-0 select-none">
        <button
          onClick={() => setSelectedCategory("ALL")}
          className={`px-3.5 py-1.5 rounded-full text-xs font-semibold transition-all cursor-pointer ${
            selectedCategory === "ALL"
              ? "bg-[#d4b26f] text-black shadow-md shadow-[#d4b26f]/20 font-bold"
              : "bg-white/[0.04] text-gray-400 hover:text-gray-200 hover:bg-white/[0.08]"
          }`}
        >
          Todos ({mods.length})
        </button>

        {categories.map((cat) => {
          const count = categoryStats.counts[cat.id] || 0;
          const isSelected = selectedCategory === cat.id;
          const activeModInCat = activeSlots[cat.id];
          const hasActive =
            categoryStats.hasActiveMod[cat.id] ||
            (activeModInCat &&
              activeModInCat !== "Vanilla (Original del Juego)" &&
              !activeModInCat.includes("Vanilla"));

          return (
            <button
              key={cat.id}
              onClick={() => setSelectedCategory(cat.id)}
              className={`px-3.5 py-1.5 rounded-full text-xs font-semibold transition-all flex items-center gap-1.5 cursor-pointer ${
                isSelected
                  ? "bg-[#d4b26f] text-black shadow-md shadow-[#d4b26f]/20 font-bold"
                  : "bg-white/[0.04] text-gray-400 hover:text-gray-200 hover:bg-white/[0.08]"
              }`}
            >
              <span>{cat.label}</span>
              <span
                className={`text-[10px] px-1.5 py-0.2 rounded-full ${
                  hasActive
                    ? "bg-emerald-500/25 text-emerald-400 font-bold"
                    : isSelected
                    ? "bg-black/20 text-black font-mono"
                    : "bg-white/10 text-gray-400 font-mono"
                }`}
              >
                {count}
              </span>
            </button>
          );
        })}
      </div>

      <div className="shrink-0 max-h-[45%] overflow-y-auto">
      <div className="flex flex-wrap items-center gap-2 text-xs mb-3 shrink-0">
        <label className="flex items-center gap-2">Mostrar
          <select aria-label="Filtrar mods" value={filter} onChange={event => onFilterChange(event.target.value as LibraryFilter)} className="bg-[var(--bg-secondary)] border border-white/15 rounded-lg p-2">
            <option value="all">Todos</option><option value="active">Activos</option><option value="incomplete">Incompletos</option><option value="no-cover">Sin portada</option>
          </select>
        </label>
        <label className="flex items-center gap-2">Orden
          <select aria-label="Ordenar mods" value={sort} onChange={event => setSort(event.target.value as LibrarySort)} className="bg-[var(--bg-secondary)] border border-white/15 rounded-lg p-2">
            <option value="name">Activos y nombre</option><option value="date">Más recientes</option><option value="size">Mayor tamaño</option>
          </select>
        </label>
        <button disabled={!filteredMods.length || busy || loading} onClick={() => setSelection(previous => {
          const next = new Set(previous); const allSelected = filteredMods.every(mod => next.has(modKey(mod)));
          filteredMods.forEach(mod => { if (allSelected) next.delete(modKey(mod)); else next.add(modKey(mod)); }); return next;
        })} className="p-2 rounded-lg bg-white/5 disabled:opacity-40">Seleccionar visibles</button>
        <button aria-expanded={setsOpen} onClick={() => setSetsOpen(open => !open)} className="p-2 rounded-lg bg-white/5">Conjuntos guardados ({sets.length})</button>
        {selectedMods.length > 0 && <>
          <span>{selectedMods.length} seleccionados</span>
          <button disabled={busy || loading || loadFailed} onClick={() => void runSelection(true)} className="p-2 rounded-lg bg-emerald-500/15 disabled:opacity-40">Activar selección</button>
          <button disabled={busy || loading || loadFailed} onClick={() => void runSelection(false)} className="p-2 rounded-lg bg-white/10 disabled:opacity-40">Desactivar selección</button>
          <button disabled={busy} onClick={() => setSelection(new Set())} className="p-2 underline">Limpiar selección</button>
        </>}
      </div>
      {gameId && setsOpen && <div className="flex flex-wrap items-center gap-2 text-xs mb-4 shrink-0">
        <label htmlFor="mod-set">Conjuntos</label>
        <select id="mod-set" disabled={busy} value={selectedSet} onChange={event => {
          const name = event.target.value; setSelectedSet(name);
          const set = sets.find(set => set.name === name);
          if (set) { setSelection(new Set(set.mods.map(modKey))); setSetName(name); }
        }} className="bg-[var(--bg-secondary)] border border-white/15 rounded-lg p-2 max-w-48">
          <option value="">Cargar una selección…</option>{sets.map(set => <option key={set.name} value={set.name}>{set.name}</option>)}
        </select>
        <input aria-label="Nombre del conjunto" maxLength={80} value={setName} onChange={event => setSetName(event.target.value)} placeholder="Nombre del conjunto" className="bg-white/5 border border-white/10 p-2 rounded-lg max-w-44" />
        <button disabled={busy || !selectedMods.length || !setName.trim()} onClick={async () => {
          setBusy(true);
          try {
            await api.saveModSet(gameId, { name: setName.trim(), mods: selectedMods.map(({ category, name }) => ({ category, name })) });
            setSets(await api.listModSets(gameId)); setSelectedSet(setName.trim());
            void api.recordActivity(gameId, "success", `Conjunto guardado: ${setName.trim()} (${selectedMods.length} mods).`).catch(console.warn);
          } catch (error) { onError(`No se pudo guardar el conjunto: ${error}`); }
          finally { setBusy(false); }
        }} className="p-2 rounded-lg bg-white/10 disabled:opacity-40">Guardar selección</button>
        {selectedSet && <button disabled={busy} onClick={async () => {
          setBusy(true);
          try { await api.deleteModSet(gameId, selectedSet); setSets(await api.listModSets(gameId)); setSelectedSet(""); }
          catch (error) { onError(String(error)); }
          finally { setBusy(false); }
        }} className="p-2 text-red-300 disabled:opacity-40">Eliminar conjunto</button>}
        <span className="text-gray-500">Cargar un conjunto selecciona sus mods; actívalos con «Activar selección».</span>
      </div>}
      </div>
      {loading && <p role="status" className="mb-3 text-sm text-gray-300">Cargando biblioteca…</p>}
      {loadError && <div role="alert" className="mb-3 p-3 rounded-lg bg-amber-500/10 text-amber-200 text-xs whitespace-pre-wrap">
        {loadError} <button onClick={() => void onRefresh()} className="underline ml-2">Reintentar</button>
      </div>}

      {/* Mods Grid */}
      <div ref={scrollRef} className="min-w-0 min-h-0 flex-1 overflow-y-auto pr-1" style={{ scrollbarGutter: "stable" }}>
        {filteredMods.length === 0 && (loading || loadFailed) ? <div className="h-full flex items-center justify-center text-gray-400 text-sm">
          {loading ? "Comprobando el catálogo del juego…" : "No se puede mostrar la biblioteca hasta completar la lectura."}
        </div> : filteredMods.length === 0 ? (
          <div className="h-full flex flex-col items-center justify-center text-center p-8 text-gray-500">
            <div className="w-16 h-16 rounded-2xl bg-white/[0.02] border border-white/5 flex items-center justify-center text-gray-400 mb-4">
              <PackageOpen className="w-8 h-8 stroke-[1.5]" />
            </div>
            <h3 className="text-base font-semibold text-gray-300 mb-1">{!gameId ? "Selecciona un juego" : mods.length ? "No hay coincidencias" : "Tu biblioteca está lista para empezar"}</h3>
            <p className="text-xs text-gray-500 max-w-sm mb-6">
              {mods.length ? "Cambia la búsqueda, la categoría o el filtro para ver tus mods." : "Importa un archivo, busca mods externos o revisa la ruta del juego."}
            </p>
            <button
              onClick={onOpenImport}
              disabled={!gameId}
              className="disabled:opacity-40 flex items-center gap-2 px-4 py-2 rounded-xl bg-white/[0.06] hover:bg-white/[0.1] text-xs font-semibold text-gray-200 transition-colors border border-white/10 cursor-pointer"
            >
              <Sparkles className="w-4 h-4 text-[#d4b26f]" />
              <span>Importar un Mod Ahora</span>
            </button>
            <div className="flex flex-wrap justify-center gap-4 mt-4 text-xs">
              <button disabled={!gameId} onClick={() => void onRefresh()} className="underline disabled:opacity-40">Buscar mods existentes</button>
              <button onClick={onOpenSettings} className="underline">Revisar configuración</button>
              {mods.length > 0 && <button onClick={() => { onFilterChange("all"); setSelectedCategory("ALL"); onClearSearch(); }} className="underline">Restablecer filtros</button>}
            </div>
          </div>
        ) : (
          <div style={{ height: rowVirtualizer.getTotalSize(), position: "relative", width: "100%" }}>
            {rowVirtualizer.getVirtualItems().map((row) => (
              <div key={row.key} data-index={row.index} ref={rowVirtualizer.measureElement}
                className="grid gap-4 pb-4"
                style={{ position: "absolute", top: row.start, width: "100%", gridTemplateColumns: `repeat(${columns}, minmax(0, 1fr))` }}>
            {rows[row.index].map((mod) => {
              const isModActive = checkIsActive(mod);

              return (
                <ModCard
                  key={`${mod.category}-${mod.name}-${selectedCategory}`}
                  gameId={gameId}
                  imageRevision={imageRevision}
                  selected={selection.has(modKey(mod))}
                  onSelect={() => setSelection(previous => {
                    const next = new Set(previous); const key = modKey(mod);
                    if (next.has(key)) next.delete(key); else next.add(key); return next;
                  })}
                  mod={mod}
                  isActive={isModActive}
                  currentCategory={selectedCategory}
                  onToggleActive={() => {
                    // Si estamos en una categoría secundaria (ej: Armas) y el mod tiene componente para dicha categoría
                    if (selectedCategory !== "ALL" && selectedCategory !== mod.category) {
                      const comp = mod.components?.find((c) => c.category === selectedCategory);
                      if (comp) {
                        api.toggleModComponent(gameId, mod.category, mod.name, comp.id).then(() => {
                          if (onModUpdated) onModUpdated();
                        }).catch((error) => onError(`No se pudo alternar el componente: ${error}`));
                        return;
                      }
                    }
                    onToggleActive(mod.category, mod.name);
                  }}
                  onDelete={() => onDelete(mod.category, mod.name)}
                  onRename={(newName) => onRename(mod.category, mod.name, newName)}
                  onRepair={() => onRepairMod?.(mod.category, mod.name)}
                  onModUpdated={onModUpdated}
                  onError={onError}
                />
              );
            })}
              </div>
            ))}
          </div>
        )}
      </div>
    </div>
  );
};

