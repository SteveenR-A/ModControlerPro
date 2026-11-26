import { test } from "node:test";
import assert from "node:assert/strict";
import type { ModItem } from "../src/types/index.ts";
import { filterLibrary, modKey } from "../src/lib/libraryView.ts";

const mods: ModItem[] = [
  { name: "Skin 10", category: "Skin", path: "/tmp/a", files: ["character.dat"], is_active: true, is_orphaned: false, size_bytes: 5, preview_image: "/tmp/a/preview.png", imported_at: 20 },
  { name: "Skin 2", category: "Skin", path: "/tmp/b", files: ["other.dat"], is_active: false, is_orphaned: true, size_bytes: 100, imported_at: 10 },
  { name: "Pack", category: "Weapon", path: "/tmp/c", files: ["sword.dat"], is_active: false, is_orphaned: false, size_bytes: 10, components: [{ id: "skin", name: "Costume", category: "Skin", files: [], is_active: false }] },
];
const active = (mod: ModItem) => mod.is_active;

test("filters distinguish active, incomplete and unassigned covers", () => {
  assert.deepEqual(filterLibrary(mods, "ALL", "", "active", "name", active).map(m => m.name), ["Skin 10"]);
  assert.deepEqual(filterLibrary(mods, "ALL", "", "incomplete", "name", active).map(m => m.name), ["Skin 2"]);
  assert.equal(filterLibrary(mods, "ALL", "", "no-cover", "name", active).length, 2);
});
test("category and trimmed search include modular components and filenames", () => {
  assert.deepEqual(filterLibrary(mods, "Skin", "  COSTUME  ", "all", "name", active).map(m => m.name), ["Pack"]);
  assert.deepEqual(filterLibrary(mods, "Skin", "character.dat", "all", "name", active).map(m => m.name), ["Skin 10"]);
});
test("date and size order do not mutate the catalog array", () => {
  assert.deepEqual(filterLibrary(mods, "ALL", "", "all", "date", active).map(m => m.name), ["Skin 10", "Skin 2", "Pack"]);
  assert.deepEqual(filterLibrary(mods, "ALL", "", "all", "size", active).map(m => m.name), ["Skin 2", "Pack", "Skin 10"]);
  assert.equal(mods[0].name, "Skin 10");
});
test("selection keys cannot collide when names contain separators", () => {
  assert.notEqual(modKey({ category: "A:B", name: "C" }), modKey({ category: "A", name: "B:C" }));
});
