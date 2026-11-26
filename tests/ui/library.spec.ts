import { test, expect, type Page } from "@playwright/test";

type Mode = "normal" | "empty" | "empty-scan-error" | "loading" | "error" | "broken-cover" | "scan-error" | "watcher-error";

// Only the test runner installs this transport. The production app always uses Rust commands.
async function openFixture(page: Page, mode: Mode = "normal") {
  const errors: string[] = [];
  page.on("pageerror", error => errors.push(error.message));
  await page.addInitScript(({ mode }) => {
    const win = window as any;
    const profile = { id: "test-game", name: "Un juego de prueba con nombre largo", icon: "gamepad", banner_color: "#d4b26f", process_names: [], game_path: "/tmp/test-game", library_path: "/tmp/test-library", categories: [{ id: "Skin", label: "Trajes", target_dir: "mods", file_patterns: ["*.pak"], primary_file: "", slot_based: false }], safe_reset_targets: [], supports_reshade: false, supports_vortex_bridge: false, is_installed: true };
    const mod = { name: "Traje de prueba", category: "Skin", files: ["skin.pak"], path: "/tmp/test-library/Skin/Traje", is_active: false, is_orphaned: false, size_bytes: 2048, imported_at: 1700000000, preview_image: mode === "broken-cover" ? "/tmp/test-library/Skin/Traje/preview.png" : undefined };
    const catalog = { categories: { Skin: mode.startsWith("empty") ? {} : { [mod.name]: mod } } };
    const sets: any[] = [];
    const activity: any[] = [];
    win.fixture = { mode, calls: [] as any[], resolve: undefined, image: "data:image/png;base64,aW52YWxpZA==", catalog };
    win.__fixtureInvoke = async (command: string, args: any = {}) => {
      win.fixture.calls.push({ command, args });
      switch (command) {
        case "get_games": return [profile];
        case "get_catalog":
          if (win.fixture.mode === "error") throw new Error("Catálogo dañado de prueba");
          if (win.fixture.mode === "loading") return new Promise(resolve => { win.fixture.resolve = () => { win.fixture.mode = "normal"; resolve(catalog); }; });
          return catalog;
        case "get_game_state": return { is_game_running: false, active_slots: {}, active_mods: [], active_weapons_count: 0 };
        case "scan_untracked_mods": if (mode === "scan-error" || mode === "empty-scan-error") throw new Error("Escáner no disponible"); else return [];
        case "get_graphics_mode": return "normal";
        case "get_platform": return "linux";
        case "get_app_data_dir_path": return "/tmp/test-library";
        case "get_watcher_status": return { active_paths: 1, requested_paths: 1, error: mode === "watcher-error" ? "Fallo de vigilancia simulado" : null };
        case "get_mod_image_data_url": return win.fixture.image;
        case "pick_image_file": return "/tmp/replacement.jpg";
        case "set_mod_preview_image": case "paste_mod_preview": case "save_mod_preview_base64":
          // SVG data URL keeps this transport independent of the Rust image codecs tested separately.
          win.fixture.image = 'data:image/svg+xml,' + encodeURIComponent('<svg xmlns="http://www.w3.org/2000/svg" width="2" height="2"><rect width="2" height="2" fill="green"/></svg>');
          mod.preview_image = "/tmp/test-library/Skin/Traje/preview.png";
          return mod;
        case "record_activity": activity.unshift({ timestamp: 1700000000, game_id: args.gameId, level: args.level, message: args.message }); return;
        case "get_activity": return activity;
        case "list_mod_sets": return sets;
        case "save_mod_set": sets.push(args.set); return;
        case "delete_mod_set": sets.splice(sets.findIndex(set => set.name === args.name), 1); return;
        case "preview_activation": return { blocked: !!win.fixture.blocked, files: [{ path: "mods/skin.pak", action: win.fixture.blocked ? "blocked" : "create", detail: win.fixture.blocked ? "Archivo externo; se conservará." : "Se creará el archivo del mod." }] };
        case "activate_mod": mod.is_active = true; return { success: true, message: "Mod activado", files_affected: 1, is_vortex_link_overwritten: false };
        case "deactivate_mod": mod.is_active = false; return { success: true, message: "Mod desactivado", files_affected: 1, is_vortex_link_overwritten: false };
        case "diagnose_game": return { game_id: profile.id, checks: [{ status: "warning", title: "Portadas", detail: "Traje de prueba: imagen dañada", action: "covers" }] };
        case "list_backups": return [{ name: "000000000001700000000000000000.json", size_bytes: 128 }];
        case "restore_backup": return;
        default: throw new Error(`Comando no cubierto por la prueba: ${command}`);
      }
    };
  }, { mode });
  await page.route(/\/src\/main\.tsx(?:\?.*)?$/, async route => {
    const response = await route.fetch();
    await route.fulfill({ response, body: `import {mockIPC} from '/node_modules/@tauri-apps/api/mocks.js';\nmockIPC(window.__fixtureInvoke, {shouldMockEvents: true});\n${await response.text()}` });
  });
  await page.goto("/");
  return errors;
}

test("loading and catalog errors never masquerade as an empty library", async ({ page }) => {
  const errors = await openFixture(page, "loading");
  await expect(page.getByText("Cargando biblioteca…")).toBeVisible();
  await expect(page.getByText("Tu biblioteca está lista para empezar")).toHaveCount(0);
  await page.evaluate(() => (window as any).fixture.resolve());
  await expect(page.getByRole("checkbox", { name: "Seleccionar Traje de prueba" })).toBeVisible();
  await page.evaluate(() => { (window as any).fixture.mode = "error"; });
  await page.getByTitle("Refrescar estado en disco").click();
  await expect(page.getByText(/No se pudo leer la biblioteca/).first()).toBeVisible();
  await expect(page.getByRole("checkbox", { name: "Seleccionar Traje de prueba" })).toBeVisible();
  expect(errors).toEqual([]);
});

test("empty library offers import, external scan and configuration", async ({ page }) => {
  await openFixture(page, "empty");
  await expect(page.getByText("Tu biblioteca está lista para empezar")).toBeVisible();
  await expect(page.getByRole("button", { name: "Importar un Mod Ahora" })).toBeVisible();
  await expect(page.getByRole("button", { name: "Buscar mods existentes" })).toBeVisible();
  await page.getByRole("button", { name: "Revisar configuración" }).click();
  await expect(page.getByRole("button", { name: "Diagnosticar juego" })).toBeVisible();
});

test("a decode error offers recovery and replacing the same path displays the saved image", async ({ page }) => {
  const errors = await openFixture(page, "broken-cover");
  await expect(page.getByRole("button", { name: "Cambiar portada", exact: true })).toBeVisible();
  await page.getByRole("button", { name: "Cambiar portada", exact: true }).click();
  await expect(page.getByRole("img", { name: "Traje de prueba", exact: true })).toBeVisible();
  await expect(page.getByText("Portada no disponible")).toHaveCount(0);
  await expect.poll(() => page.getByRole("img", { name: "Traje de prueba", exact: true }).evaluate((img: HTMLImageElement) => img.naturalWidth)).toBeGreaterThan(0);
  expect(errors).toEqual([]);
});

test("failed ancillary scans and watcher warnings keep the catalog usable", async ({ page }) => {
  await openFixture(page, "scan-error");
  await expect(page.getByRole("checkbox", { name: "Seleccionar Traje de prueba" })).toBeVisible();
  await expect(page.getByText(/Búsqueda de mods externos:.*Escáner/)).toBeVisible();
});

test("watcher failure is visible with a manual refresh action", async ({ page }) => {
  await openFixture(page, "watcher-error");
  await expect(page.getByText(/Actualización automática no disponible/)).toBeVisible();
  await page.getByRole("button", { name: "Actualizar manualmente" }).click();
  await expect(page.getByRole("checkbox", { name: "Seleccionar Traje de prueba" })).toBeVisible();
});

test("selection sets and conflict preview require an explicit activation", async ({ page }) => {
  const errors = await openFixture(page);
  await page.getByRole("checkbox", { name: "Seleccionar Traje de prueba" }).check();
  await page.getByRole("textbox", { name: "Nombre del conjunto" }).fill("Diario");
  await page.getByRole("button", { name: "Guardar selección" }).click();
  await expect(page.locator("#mod-set")).toHaveValue("Diario");
  await page.getByRole("button", { name: "Limpiar selección" }).click();
  await page.locator("#mod-set").selectOption("");
  await page.locator("#mod-set").selectOption("Diario");
  await expect(page.getByRole("checkbox", { name: "Seleccionar Traje de prueba" })).toBeChecked();
  await page.getByRole("button", { name: "Activar selección", exact: true }).click();
  await expect(page.getByRole("dialog", { name: "Revisar activación" })).toBeVisible();
  expect(await page.evaluate(() => (window as any).fixture.calls.filter((call: any) => call.command === "activate_mod").length)).toBe(0);
  await page.getByRole("button", { name: "Confirmar activación" }).click();
  await expect(page.getByRole("dialog")).toHaveCount(0);
  await page.getByLabel("Filtrar mods").selectOption("active");
  await expect(page.getByRole("checkbox", { name: "Seleccionar Traje de prueba" })).toBeVisible();
  expect(errors).toEqual([]);
});

test("a blocked preview cannot activate a mod", async ({ page }) => {
  await openFixture(page);
  await page.evaluate(() => { (window as any).fixture.blocked = true; });
  await page.getByRole("checkbox", { name: "Seleccionar Traje de prueba" }).check();
  await page.getByRole("button", { name: "Activar selección", exact: true }).click();
  await expect(page.getByText("Resuelve los conflictos indicados antes de activar.")).toBeVisible();
  await expect(page.getByRole("button", { name: "Confirmar activación" })).toBeDisabled();
  expect(await page.evaluate(() => (window as any).fixture.calls.filter((call: any) => call.command === "activate_mod").length)).toBe(0);
});

test("diagnostics and backup recovery are available directly in settings", async ({ page }) => {
  const errors = await openFixture(page);
  await page.getByRole("button", { name: "Configuración", exact: true }).click();
  await page.getByRole("button", { name: "Diagnosticar juego" }).click();
  await expect(page.getByText("Traje de prueba: imagen dañada")).toBeVisible();
  await page.getByLabel("Versión de copia").selectOption({ index: 1 });
  await page.getByRole("button", { name: "Restaurar versión…" }).click();
  expect(await page.evaluate(() => (window as any).fixture.calls.filter((call: any) => call.command === "restore_backup").length)).toBe(0);
  await page.getByRole("button", { name: "Confirmar restauración" }).click();
  await expect(page.getByRole("status").getByText("Versión recuperada.", { exact: false })).toBeVisible();
  expect(errors).toEqual([]);
});

test("native paste uses the Rust command and displays only the saved image", async ({ page }) => {
  await openFixture(page);
  await page.getByTitle("Pegar imagen del portapapeles (Ctrl+V)").click();
  await expect(page.getByRole("img", { name: "Traje de prueba", exact: true })).toBeVisible();
  expect(await page.evaluate(() => (window as any).fixture.calls.some((call: any) => call.command === "paste_mod_preview"))).toBe(true);
});

test("library controls remain reachable at the Linux minimum window size", async ({ page }) => {
  await page.setViewportSize({ width: 520, height: 360 });
  const errors = await openFixture(page);
  await expect(page.getByLabel("Filtrar mods")).toBeVisible();
  await expect(page.getByRole("checkbox", { name: "Seleccionar Traje de prueba" })).toBeVisible();
  expect(await page.evaluate(() => document.documentElement.scrollWidth <= window.innerWidth)).toBe(true);
  await page.screenshot({ path: "test-results/library-small.png" });
  await page.setViewportSize({ width: 1280, height: 820 });
  await page.getByRole("checkbox", { name: "Seleccionar Traje de prueba" }).check();
  await page.screenshot({ path: "test-results/library-desktop.png" });
  expect(errors).toEqual([]);
});

test("an ancillary warning does not hide onboarding for a genuinely empty catalog", async ({ page }) => {
  await openFixture(page, "empty-scan-error");
  await expect(page.getByText(/Búsqueda de mods externos:.*Escáner/)).toBeVisible();
  await expect(page.getByText("Tu biblioteca está lista para empezar")).toBeVisible();
  await expect(page.getByRole("button", { name: "Importar un Mod Ahora" })).toBeEnabled();
});
