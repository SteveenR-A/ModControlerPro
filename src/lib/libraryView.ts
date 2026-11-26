import type { ModItem, ModReference } from "../types/index.ts";

export type LibraryFilter = "all" | "active" | "incomplete" | "no-cover";
export type LibrarySort = "name" | "date" | "size";
export const modKey = (mod: ModReference) => JSON.stringify([mod.category, mod.name]);

export function filterLibrary(mods: ModItem[], category: string, query: string, filter: LibraryFilter, sort: LibrarySort, isActive: (mod: ModItem) => boolean) {
  const search = query.trim().toLowerCase();
  return mods.filter(mod => {
    const matchesCategory = category === "ALL" || mod.category === category || mod.components?.some(c => c.category === category);
    const matchesSearch = !search || [mod.name, mod.category, ...mod.files, ...(mod.components?.map(c => c.name) || [])].some(value => value.toLowerCase().includes(search));
    const matchesFilter = filter === "all" || (filter === "active" && isActive(mod)) || (filter === "incomplete" && mod.is_orphaned) || (filter === "no-cover" && (!mod.preview_image || mod.preview_hidden));
    return matchesCategory && matchesSearch && matchesFilter;
  }).sort((a, b) => {
    if (sort === "date") return (b.imported_at || 0) - (a.imported_at || 0) || a.name.localeCompare(b.name);
    if (sort === "size") return b.size_bytes - a.size_bytes || a.name.localeCompare(b.name);
    return Number(isActive(b)) - Number(isActive(a)) || a.name.localeCompare(b.name, undefined, { numeric: true, sensitivity: "base" });
  });
}
