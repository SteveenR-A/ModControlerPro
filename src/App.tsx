import React, { useEffect, useState, useCallback, useMemo, useRef } from "react";
import { GameProfile, GameCatalog, GameStateResponse, ModItem, UntrackedModGroup, ModReference } from "./types";
import { api } from "./lib/api";
import { loadLibraryData } from "./lib/libraryData";
import { ActivationReview } from "./components/ActivationReview";
import { GameDataRequests } from "./lib/gameDataRequests";
import { Sidebar } from "./components/Sidebar";
import { TopBar } from "./components/TopBar";
import { VirtualModGrid } from "./components/VirtualModGrid";
import { VortexBridgeTab } from "./components/VortexBridgeTab";
import { ReShadeStudio } from "./components/ReShadeStudio";
import { ImportModal } from "./components/ImportModal";
import { GameSelectorModal } from "./components/GameSelectorModal";
import { themes } from "./lib/themes";
import { SettingsView } from "./components/SettingsView";
import { ToastContainer, ToastMessage } from "./components/Toast";
import { OrphanBanner } from "./components/OrphanBanner";
import { OrphanRepairBanner } from "./components/OrphanRepairBanner";
import "./App.css";

export const App: React.FC = () => {
  const [games, setGames] = useState<GameProfile[]>([]);
  const [activeGame, setActiveGame] = useState<GameProfile | null>(null);
  const [catalog, setCatalog] = useState<GameCatalog>({ categories: {} });
  const [gameState, setGameState] = useState<GameStateResponse | null>(null);
  const [currentTab, setCurrentTab] = useState<string>("library");
  const [searchQuery, setSearchQuery] = useState<string>("");
  const [theme, setTheme] = useState<string>(() => {
    const saved = localStorage.getItem("mcp_theme");
    return themes.some((theme) => theme.id === saved) ? saved! : "yorha";
  });
  const [untrackedGroups, setUntrackedGroups] = useState<UntrackedModGroup[]>([]);
  const [isAdopting, setIsAdopting] = useState<boolean>(false);
  const [isRepairing, setIsRepairing] = useState<boolean>(false);
  const [dataStatus, setDataStatus] = useState<{ gameId: string | null; status: "loading" | "ready" | "error"; error: string }>({ gameId: null, status: "loading", error: "" });
  const [profilesError, setProfilesError] = useState("");
  const [profilesLoading, setProfilesLoading] = useState(true);
  const [watcherError, setWatcherError] = useState("");
  const [imageRevision, setImageRevision] = useState(0);
  const [activation, setActivation] = useState<{ gameId: string; targets: ModReference[] } | null>(null);
  const [libraryFilter, setLibraryFilter] = useState<"all" | "active" | "incomplete" | "no-cover">("all");

  const gameDataRequests = useRef(new GameDataRequests());
  const pendingActions = useRef(new Set<string>());
  gameDataRequests.current.selectGame(activeGame?.id || null);

  // Modals
  const [isImportOpen, setIsImportOpen] = useState<boolean>(false);
  const [importInitialPath, setImportInitialPath] = useState<string>("");
  const [isGameSelectorOpen, setIsGameSelectorOpen] = useState<boolean>(false);

  // Toasts
  const [toasts, setToasts] = useState<ToastMessage[]>([]);

  const addToast = useCallback((type: "success" | "error" | "info", text: string) => {
    const id = Date.now().toString() + Math.random().toString();
    setToasts((prev) => [...prev.slice(-4), { id, type, text }]);
    void api.recordActivity(activeGame?.id || null, type, text).catch(error => console.warn("No se pudo guardar el historial", error));
  }, [activeGame?.id]);

  const dismissToast = useCallback((id: string) => {
    setToasts((prev) => prev.filter((t) => t.id !== id));
  }, []);

  // Cargar juegos disponibles
  const loadGames = async () => {
    setProfilesLoading(true);
    try {
      const list = await api.getGames();
      setGames(list);
      setProfilesError("");
      const savedGameId = localStorage.getItem("mcp_last_active_game_id");
      const normalizedSavedId = savedGameId?.startsWith("alice_madness_returns") ? "alice_madness_returns" : savedGameId;
      const next = list.find((g) => g.id === gameDataRequests.current.gameId)
        || list.find((g) => g.id === normalizedSavedId)
        || list.find((g) => g.id === "nier_automata") || list[0] || null;
      if (gameDataRequests.current.gameId !== next?.id) {
        setCatalog({ categories: {} }); setGameState(null); setUntrackedGroups([]);
      }
      gameDataRequests.current.selectGame(next?.id || null);
      setActiveGame(next);
    } catch (err: any) {
      setProfilesError(`No se pudieron cargar los juegos: ${String(err)}`);
      addToast("error", "Error cargando perfiles de juego.");
    } finally { setProfilesLoading(false); }
  };

  useEffect(() => { setActivation(null); setLibraryFilter("all"); }, [activeGame?.id]);

  // Persistir último juego seleccionado al cambiar
  useEffect(() => {
    if (activeGame?.id) {
      localStorage.setItem("mcp_last_active_game_id", activeGame.id);
    }
  }, [activeGame?.id]);

  useEffect(() => {
    if ((currentTab === "vortex" && !activeGame?.supports_vortex_bridge)
      || (currentTab === "reshade" && !activeGame?.supports_reshade)) {
      setCurrentTab("library");
    }
  }, [activeGame?.id, activeGame?.supports_vortex_bridge, activeGame?.supports_reshade, currentTab]);

  // Cargar catálogo y estado del juego activo
  const refreshGameData = useCallback(async () => {
    if (!activeGame) return;
    const gameId = activeGame.id;
    if (gameDataRequests.current.gameId !== gameId) return;
    setDataStatus({ gameId, status: "loading", error: "" });
    await gameDataRequests.current.run(gameId,
      () => loadLibraryData(() => api.getCatalog(gameId), () => api.getGameState(gameId), () => api.scanUntrackedMods(gameId)),
      ({ catalog, state, untracked, warnings }) => {
        setCatalog(catalog);
        setGameState(state);
        setUntrackedGroups(untracked || []);
        setImageRevision(revision => revision + 1);
        setDataStatus({ gameId, status: "ready", error: warnings.join("\n") });
      },
      (err) => {
        const error = `No se pudo leer la biblioteca: ${String(err)}`;
        setDataStatus({ gameId, status: "error", error });
        addToast("error", error);
      },
    );
  }, [activeGame, addToast]);

  useEffect(() => {
    loadGames();
  }, []);

  useEffect(() => {
    if (activeGame) {
      refreshGameData();
    }
  }, [activeGame?.id, refreshGameData]);

  // File watcher en tiempo real (0% CPU polling)
  useEffect(() => {
    let unlisten: (() => void) | null = null;
    let disposed = false;
    api.onGameStateChanged(() => {
      refreshGameData();
    }).then((unsub) => {
      if (disposed) unsub(); else unlisten = unsub;
    }).catch(error => { if (!disposed) setWatcherError(`No se pudo escuchar los cambios: ${String(error)}`); });

    return () => {
      disposed = true;
      if (unlisten) unlisten();
    };
  }, [refreshGameData]);

  useEffect(() => {
    api.getGraphicsMode().then(mode => {
      document.body.dataset.graphics = mode;
    }).catch(err => console.warn("No se pudo obtener el modo gráfico", err));
  }, []);

  useEffect(() => {
    let disposed = false;
    let unlisten: (() => void) | undefined;
    api.onWatcherStatus(status => { if (!disposed) setWatcherError(status.error || ""); })
      .then(async unsubscribe => {
        if (disposed) { unsubscribe(); return; }
        unlisten = unsubscribe;
        const status = await api.getWatcherStatus();
        if (!disposed) setWatcherError(status.error || "");
      }).catch(error => { if (!disposed) setWatcherError(String(error)); });
    return () => { disposed = true; unlisten?.(); };
  }, []);

  // Manejador de tema visual
  useEffect(() => {
    document.body.setAttribute("data-theme", theme);
    localStorage.setItem("mcp_theme", theme);
  }, [theme]);

  // Acciones de mods con actualización optimista inmediata
  const executeToggleActive = async (category: string, modName: string) => {
    if (!activeGame) return;
    const actionKey = `${activeGame.id}:${category}`;
    if (pendingActions.current.has(actionKey)) return;
    pendingActions.current.add(actionKey);
    const catMods = catalog.categories[category] || {};
    const modItem = catMods[modName];
    const isCurrentlyActive =
      Boolean(modItem?.is_active) ||
      gameState?.active_slots[category] === modName ||
      Boolean(gameState?.active_slots[category]?.split(", ").includes(modName)) ||
      Boolean(gameState?.active_mods?.includes(modName));

    const willBeActive = !isCurrentlyActive;
    const isSlotBased = activeGame.categories.find((c) => c.id === category)?.slot_based ?? true;

    // 1. Actualización optimista inmediata en UI (0 latencia percibida)
    setCatalog((prev) => {
      const nextCats = { ...prev.categories };
      const currentMods = { ...(nextCats[category] || {}) };
      if (isSlotBased) {
        for (const k of Object.keys(currentMods)) {
          currentMods[k] = {
            ...currentMods[k],
            is_active: willBeActive && k === modName,
          };
        }
      } else if (currentMods[modName]) {
        currentMods[modName] = {
          ...currentMods[modName],
          is_active: willBeActive,
        };
      }
      nextCats[category] = currentMods;
      return { ...prev, categories: nextCats };
    });

    setGameState((prev) => {
      if (!prev) return null;
      const nextSlots = { ...prev.active_slots };
      const previousNames = (prev.active_slots[category] || "").split(", ").filter(Boolean);
      const nextNames = isSlotBased
        ? (willBeActive ? [modName] : [])
        : [...previousNames.filter((name) => name !== modName), ...(willBeActive ? [modName] : [])];
      if (nextNames.length) {
        nextSlots[category] = nextNames.join(", ");
      } else {
        delete nextSlots[category];
      }
      const removedNames = new Set(isSlotBased ? previousNames : [modName]);
      const remainingMods = (prev.active_mods || []).filter((name) => !removedNames.has(name));
      return {
        ...prev,
        active_slots: nextSlots,
        active_mods: willBeActive
          ? Array.from(new Set([...remainingMods, modName]))
          : remainingMods,
        reshade_active_preset:
          category === "ReShade"
            ? willBeActive
              ? modName
              : undefined
            : prev.reshade_active_preset,
      };
    });

    try {
      if (isCurrentlyActive) {
        const res = await api.deactivateMod(activeGame.id, category, modName);
        addToast("info", res.message);
      } else {
        const res = await api.activateMod(activeGame.id, category, modName);
        addToast(res.is_vortex_link_overwritten ? "info" : "success", res.message);
      }
      await refreshGameData();
    } catch (err: any) {
      addToast("error", err?.toString() || "Error al modificar mod.");
      await refreshGameData();
    } finally {
      pendingActions.current.delete(actionKey);
    }
  };

  const handleToggleActive = (category: string, modName: string) => {
    if (!activeGame) return;
    const item = catalog.categories[category]?.[modName];
    if (item?.is_active) void executeToggleActive(category, modName);
    else setActivation({ gameId: activeGame.id, targets: [{ category, name: modName }] });
  };

  const handleBatch = async (targets: ModReference[], activate: boolean) => {
    if (!activeGame || !targets.length) return;
    if (activate) { setActivation({ gameId: activeGame.id, targets }); return; }
    const gameId = activeGame.id;
    let completed = 0;
    try {
      for (const target of targets) {
        await api.deactivateMod(gameId, target.category, target.name);
        completed++;
      }
      addToast("success", `${completed} mods desactivados.`);
    } catch (error) { addToast("error", `${completed} mods desactivados antes de detenerse: ${String(error)}`); }
    await refreshGameData();
  };

  const handleDeleteMod = async (category: string, modName: string) => {
    if (!activeGame) return;
    try {
      const success = await api.deleteMod(activeGame.id, category, modName);
      if (success) {
        addToast("info", `Mod '${modName}' eliminado.`);
        refreshGameData();
      }
    } catch (err: any) {
      addToast("error", err?.toString() || "Error eliminando mod.");
    }
  };

  const handleRenameMod = async (category: string, oldName: string, newName: string) => {
    if (!activeGame) return;
    try {
      const success = await api.renameMod(activeGame.id, category, oldName, newName);
      if (success) {
        addToast("success", `Mod renombrado a '${newName}'.`);
        refreshGameData();
      }
    } catch (err: any) {
      addToast("error", err?.toString() || "Error renombrando mod.");
    }
  };

  const handleSafeReset = async () => {
    if (!activeGame) return;
    // Optimistic UI reset
    setCatalog((prev) => {
      const nextCats = { ...prev.categories };
      for (const cat of Object.keys(nextCats)) {
        const mods = { ...nextCats[cat] };
        for (const k of Object.keys(mods)) {
          mods[k] = { ...mods[k], is_active: false };
        }
        nextCats[cat] = mods;
      }
      return { ...prev, categories: nextCats };
    });
    setGameState((prev) =>
      prev
        ? {
            ...prev,
            active_slots: {},
            active_mods: [],
            reshade_active_preset: undefined,
          }
        : null
    );
    try {
      const res = await api.safeVanillaReset(activeGame.id);
      addToast("success", res.message);
      refreshGameData();
    } catch (err: any) {
      addToast("error", err?.toString() || "Error al restaurar Vanilla.");
      refreshGameData();
    }
  };

  const handleLaunchGame = async () => {
    if (!activeGame) return;
    try {
      const msg = await api.launchGame(activeGame.id);
      addToast("success", msg);
    } catch (err: any) {
      addToast("error", err?.toString() || "Error al iniciar el juego.");
    }
  };

  const handleAdoptAll = async () => {
    if (!activeGame || untrackedGroups.length === 0) return;
    setIsAdopting(true);
    try {
      const adopted = await api.adoptUntrackedMods(activeGame.id, []);
      addToast("success", `¡Se adoptaron con éxito ${adopted.length} mod(s) externos al catálogo!`);
      refreshGameData();
    } catch (err: any) {
      addToast("error", err?.toString() || "Error al adoptar mods externos.");
    } finally {
      setIsAdopting(false);
    }
  };

  const handleAdoptSingle = async (groupId: string) => {
    if (!activeGame) return;
    setIsAdopting(true);
    try {
      await api.adoptUntrackedMods(activeGame.id, [groupId]);
      addToast("success", "Mod externo adoptado con éxito.");
      refreshGameData();
    } catch (err: any) {
      addToast("error", `Error adoptando mod: ${err?.message || err}`);
    } finally {
      setIsAdopting(false);
    }
  };

  // Auto-reparación de mods huérfanos
  const handleRepairAllOrphans = async () => {
    if (!activeGame) return;
    setIsRepairing(true);
    try {
      const summary = await api.repairOrphanedMods(activeGame.id);
      if (summary.repaired_count > 0) {
        addToast(
          "success",
          `¡Auto-reparación completada! Se restauraron ${summary.repaired_count} mods exitosamente.`
        );
      } else if (summary.total_orphans === 0) {
        addToast("info", "No hay mods huérfanos que requieran reparación.");
      } else {
        addToast(
          "error",
          `No se pudieron reparar ${summary.failed_count} mods. Comprueba los archivos fuente.`
        );
      }
      await refreshGameData();
    } catch (err: any) {
      addToast("error", `Error al auto-reparar mods: ${err?.message || err}`);
    } finally {
      setIsRepairing(false);
    }
  };

  const handleRepairSingleMod = async (category: string, modName: string) => {
    if (!activeGame) return;
    setIsRepairing(true);
    try {
      const res = await api.repairSingleMod(activeGame.id, category, modName);
      if (res.success) {
        addToast("success", `Mod '${modName}' reparado exitosamente (${res.recovered_from}).`);
      } else {
        addToast("error", `No se pudo reparar '${modName}': ${res.message}`);
      }
      await refreshGameData();
    } catch (err: any) {
      addToast("error", `Error al reparar mod: ${err?.message || err}`);
    } finally {
      setIsRepairing(false);
    }
  };

  // Convertir catálogo en lista de mods filtrando estrictamente por las categorías del juego activo (excluyendo ReShade de la biblioteca de trajes/armas ya que tiene ReShade Studio dedicado)
  const validCategories = useMemo(() => {
    return activeGame?.categories?.filter((c) => c.id !== "ReShade") || [];
  }, [activeGame?.id, activeGame?.categories]);

  const allMods = useMemo(() => {
    const validCategoryIds = new Set(validCategories.map((c) => c.id));
    const list: ModItem[] = [];
    if (catalog?.categories && validCategoryIds.size > 0) {
      for (const [catId, catMods] of Object.entries(catalog.categories)) {
        if (validCategoryIds.has(catId)) {
          for (const item of Object.values(catMods)) {
            list.push(item);
          }
        }
      }
    }
    return list;
  }, [catalog, validCategories]);

  // Mods huérfanos que necesitan reparación de archivos
  const orphanedMods = useMemo(() => {
    return allMods.filter((m) => m.is_orphaned);
  }, [allMods]);

  // Contar mods activos en juego
  let activeModsCount = 0;
  if (gameState?.active_mods && gameState.active_mods.length > 0) {
    activeModsCount = gameState.active_mods.length;
  } else if (gameState?.active_slots) {
    for (const val of Object.values(gameState.active_slots)) {
      if (val && !val.includes("Vanilla")) {
        activeModsCount++;
      }
    }
  }

  // Presets de ReShade
  const reshadePresets = catalog.categories["ReShade"]
    ? Object.values(catalog.categories["ReShade"])
    : [];

  return (
    <div className="flex h-dvh w-full bg-[var(--bg-primary)] text-[var(--text-main)] overflow-hidden font-sans">
      <ToastContainer toasts={toasts} onDismiss={dismissToast} />

      {/* Sidebar */}
      <Sidebar
        currentTab={currentTab}
        onSelectTab={setCurrentTab}
        games={games}
        activeGame={activeGame}
        onOpenGameSelector={() => setIsGameSelectorOpen(true)}
        onLaunchGame={handleLaunchGame}
        activeModsCount={activeModsCount}
      />

      {/* Main Layout Area */}
      <div className="min-w-0 min-h-0 flex-1 flex flex-col h-full overflow-hidden">
        <TopBar
          activeGame={activeGame}
          gameState={gameState}
          searchQuery={searchQuery}
          onSearchChange={setSearchQuery}
          onOpenImport={() => setIsImportOpen(true)}
          onRefresh={refreshGameData}
          onSafeReset={handleSafeReset}
        />

        {watcherError && <div role="alert" className="px-5 py-3 bg-amber-500/10 text-amber-200 text-xs whitespace-pre-wrap">
          Actualización automática no disponible: {watcherError}
          <button onClick={() => void refreshGameData()} className="underline ml-3">Actualizar manualmente</button>
        </div>}
        {profilesError && <div role="alert" className="p-4 text-red-300">{profilesError} <button onClick={() => void loadGames()} className="underline">Reintentar</button></div>}

        {/* Banner de Adopción de Mods Huérfanos / Externos */}
        <OrphanBanner
          untrackedGroups={untrackedGroups}
          onAdoptAll={handleAdoptAll}
          onAdoptSingle={handleAdoptSingle}
          isAdopting={isAdopting}
        />

        {/* Banner de Auto-Reparación de Mods Huérfanos en Biblioteca */}
        <OrphanRepairBanner
          orphanedMods={orphanedMods}
          onRepairAll={handleRepairAllOrphans}
          onRepairSingle={handleRepairSingleMod}
          isRepairing={isRepairing}
          activeGameName={activeGame?.name}
        />

        {/* Tab Content */}
        <main className="min-w-0 min-h-0 flex-1 overflow-hidden">
          {currentTab === "library" && (
            <VirtualModGrid
              key={activeGame?.id}
              gameId={activeGame?.id || ""}
              loading={profilesLoading || (!!activeGame && !profilesError && (dataStatus.gameId !== activeGame.id || dataStatus.status === "loading"))}
              loadFailed={dataStatus.gameId === activeGame?.id && dataStatus.status === "error"}
              onClearSearch={() => setSearchQuery("")}
              loadError={dataStatus.gameId === activeGame?.id ? dataStatus.error : ""}
              imageRevision={imageRevision}
              filter={libraryFilter}
              onFilterChange={setLibraryFilter}
              onRefresh={refreshGameData}
              onOpenSettings={() => setCurrentTab("settings")}
              onBatch={handleBatch}
              categories={validCategories}
              mods={allMods}
              activeSlots={gameState?.active_slots || {}}
              searchQuery={searchQuery}
              onToggleActive={handleToggleActive}
              onDelete={handleDeleteMod}
              onRename={handleRenameMod}
              onOpenImport={() => setIsImportOpen(true)}
              onRepairMod={handleRepairSingleMod}
              onModUpdated={refreshGameData}
              onError={(message) => addToast("error", message)}
            />
          )}

          {currentTab === "vortex" && (
            <VortexBridgeTab
              key={activeGame?.id}
              activeGame={activeGame}
              onImportArchive={(arcPath) => {
                setImportInitialPath(arcPath);
                setIsImportOpen(true);
              }}
              onSuccess={(msg) => addToast("success", msg)}
              onError={(msg) => addToast("error", msg)}
            />
          )}

          {currentTab === "reshade" && (
            <ReShadeStudio
              key={activeGame?.id}
              activeGame={activeGame}
              activePresetName={gameState?.reshade_active_preset}
              presets={reshadePresets}
              onApplyPreset={(presetName) => handleToggleActive("ReShade", presetName)}
              onSuccess={(msg) => addToast("success", msg)}
              onError={(msg) => addToast("error", msg)}
            />
          )}

          {currentTab === "settings" && (
            <SettingsView
              key={activeGame?.id}
              activeGame={activeGame}
              currentTheme={theme}
              onChangeTheme={setTheme}
              onRefresh={async () => { await loadGames(); await refreshGameData(); }}
              onOpenLibrary={(filter) => { setLibraryFilter(filter || "all"); setCurrentTab("library"); }}
              onRepair={handleRepairAllOrphans}
              onSaveGamePath={async (p) => {
                if (activeGame) {
                  await api.saveGamePath(activeGame.id, p);
                  addToast("success", "Ruta del juego actualizada.");
                  loadGames();
                }
              }}
              onToast={addToast}
            />
          )}
        </main>
      </div>

      {activation && activation.gameId === activeGame?.id && <ActivationReview
        key={activation.gameId} gameId={activation.gameId} targets={activation.targets} categories={activeGame.categories}
        onClose={() => setActivation(null)} onConfirm={async () => {
          let completed = 0;
          try {
            for (const target of activation.targets) {
              const result = await api.activateMod(activation.gameId, target.category, target.name);
              if (!result.success) throw new Error(result.message);
              completed++;
            }
            addToast("success", `${completed} mods activados.`);
          } catch (error) {
            addToast("error", `${completed} mods activados antes de detenerse: ${String(error)}`);
            throw error;
          } finally { await refreshGameData(); }
        }} />}

      {/* Modals */}
      <ImportModal
        key={`${activeGame?.id}:${isImportOpen}`}
        isOpen={isImportOpen}
        initialPath={importInitialPath}
        onClose={() => {
          setIsImportOpen(false);
          setImportInitialPath("");
          refreshGameData();
        }}
        activeGame={activeGame}
        onSuccess={(msg) => {
          addToast("success", msg);
          refreshGameData();
        }}
        onError={(msg) => addToast("error", msg)}
      />

      <GameSelectorModal
        isOpen={isGameSelectorOpen}
        onClose={() => setIsGameSelectorOpen(false)}
        games={games}
        activeGameId={activeGame?.id || ""}
        onSelectGame={(gId) => {
          const found = games.find((g) => g.id === gId);
          if (found && found.id !== activeGame?.id) {
            localStorage.setItem("mcp_last_active_game_id", found.id);
            gameDataRequests.current.selectGame(found.id);
            setCatalog({ categories: {} });
            setGameState(null);
            setUntrackedGroups([]);
            setActiveGame(found);
          }
        }}
        onRefreshGames={loadGames}
        onToast={addToast}
      />

    </div>
  );
};

export default App;
