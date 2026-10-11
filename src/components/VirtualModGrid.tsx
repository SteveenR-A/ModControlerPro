import React, { useState, useEffect, useMemo, useRef, useCallback } from "react";
import { useVirtualizer } from "@tanstack/react-virtual";
import { PackageOpen, Sparkles } from "lucide-react";
import { GameCategory, ModItem } from "../types";
import { api } from "../lib/api";
import { ModCard } from "./ModCard";

interface VirtualModGridProps {
  gameId: string;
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
  gameId,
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
  const filteredMods = useMemo(() => mods
    .filter((mod) => {
      // Visibilidad en ambas pestañas: visible en su categoría primaria y en cualquier categoría donde tenga componentes
      const matchesCategory =
        selectedCategory === "ALL" ||
        mod.category === selectedCategory ||
        Boolean(mod.components && mod.components.some((c) => c.category === selectedCategory));

      const matchesSearch =
        !searchQuery.trim() ||
        mod.name.toLowerCase().includes(searchQuery.toLowerCase()) ||
        mod.category.toLowerCase().includes(searchQuery.toLowerCase()) ||
        mod.files.some((f) => f.toLowerCase().includes(searchQuery.toLowerCase())) ||
        (mod.components && mod.components.some((c) => c.name.toLowerCase().includes(searchQuery.toLowerCase())));

      return matchesCategory && matchesSearch;
    })
    .sort((a, b) => {
      const aActive = checkIsActive(a);
      const bActive = checkIsActive(b);

      // 1. Priorizar mods activos: los activos siempre se muestran primero arriba
      if (aActive && !bActive) return -1;
      if (!aActive && bActive) return 1;

      // 2. Orden alfabético A - Z natural
      return a.name.localeCompare(b.name, undefined, {
        numeric: true,
        sensitivity: "base",
      });
    }), [mods, selectedCategory, searchQuery, checkIsActive]);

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
  }, [gameId, selectedCategory, searchQuery]);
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

      {/* Mods Grid */}
      <div ref={scrollRef} className="min-w-0 min-h-0 flex-1 overflow-y-auto pr-1" style={{ scrollbarGutter: "stable" }}>
        {filteredMods.length === 0 ? (
          <div className="h-full flex flex-col items-center justify-center text-center p-8 text-gray-500">
            <div className="w-16 h-16 rounded-2xl bg-white/[0.02] border border-white/5 flex items-center justify-center text-gray-400 mb-4">
              <PackageOpen className="w-8 h-8 stroke-[1.5]" />
            </div>
            <h3 className="text-base font-semibold text-gray-300 mb-1">No se encontraron mods</h3>
            <p className="text-xs text-gray-500 max-w-sm mb-6">
              {searchQuery
                ? "No hay mods que coincidan con tu búsqueda."
                : "No hay mods instalados en esta categoría todavía."}
            </p>
            <button
              onClick={onOpenImport}
              className="flex items-center gap-2 px-4 py-2 rounded-xl bg-white/[0.06] hover:bg-white/[0.1] text-xs font-semibold text-gray-200 transition-colors border border-white/10 cursor-pointer"
            >
              <Sparkles className="w-4 h-4 text-[#d4b26f]" />
              <span>Importar un Mod Ahora</span>
            </button>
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

