import React from "react";
import { Sidebar } from "./components/Sidebar";
import { TopBar } from "./components/TopBar";
import { VirtualModGrid } from "./components/VirtualModGrid";
import { VortexBridgeTab } from "./components/VortexBridgeTab";
import { ReShadeStudio } from "./components/ReShadeStudio";
import { ImportModal } from "./components/ImportModal";
import { GameSelectorModal } from "./components/GameSelectorModal";
import { SettingsModal } from "./components/SettingsModal";
import { SettingsView } from "./components/SettingsView";
import { ToastContainer } from "./components/Toast";
import { OrphanBanner } from "./components/OrphanBanner";
import { useAppLogic } from "./hooks/useAppLogic";
import { api } from "./lib/api";
import "./App.css";

export const App: React.FC = () => {
  const {
    games,
    activeGame,

    gameState,
    currentTab,
    setCurrentTab,
    searchQuery,
    setSearchQuery,
    theme,
    setTheme,
    untrackedGroups,
    isAdopting,
    isImportOpen,
    setIsImportOpen,
    importInitialPath,
    setImportInitialPath,
    isGameSelectorOpen,
    setIsGameSelectorOpen,
    isSettingsOpen,
    setIsSettingsOpen,
    toasts,
    addToast,
    dismissToast,
    loadGames,
    refreshGameData,
    handleToggleActive,
    handleDeleteMod,
    handleRenameMod,
    handleSafeReset,
    handleLaunchGame,
    handleAdoptAll,
    handleAdoptSingle,
    validCategories,
    allMods,
    activeModsCount,
    reshadePresets,
    setActiveGame,
    setCatalog,
    setGameState,
    setUntrackedGroups
  } = useAppLogic();

  return (
    <div className="flex h-screen w-screen bg-[var(--bg-primary)] text-[var(--text-main)] overflow-hidden font-sans">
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
      <div className="flex-1 flex flex-col h-screen overflow-hidden">
        <TopBar
          activeGame={activeGame}
          gameState={gameState}
          searchQuery={searchQuery}
          onSearchChange={setSearchQuery}
          onOpenImport={() => setIsImportOpen(true)}
          onRefresh={refreshGameData}
          onSafeReset={handleSafeReset}
        />

        {/* Banner de Adopción de Mods Huérfanos / Externos */}
        <OrphanBanner
          untrackedGroups={untrackedGroups}
          onAdoptAll={handleAdoptAll}
          onAdoptSingle={handleAdoptSingle}
          isAdopting={isAdopting}
        />

        {/* Tab Content */}
        <main className="flex-1 overflow-hidden">
          {currentTab === "library" && (
            <VirtualModGrid
              gameId={activeGame?.id || ""}
              categories={validCategories}
              mods={allMods}
              activeSlots={gameState?.active_slots || {}}
              searchQuery={searchQuery}
              onToggleActive={handleToggleActive}
              onDelete={handleDeleteMod}
              onRename={handleRenameMod}
              onOpenImport={() => setIsImportOpen(true)}
              onModUpdated={refreshGameData}
            />
          )}

          {currentTab === "vortex" && (
            <VortexBridgeTab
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
              activeGame={activeGame}
              currentTheme={theme}
              onChangeTheme={setTheme}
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

      {/* Modals */}
      <ImportModal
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
            setCatalog({ categories: {} });
            setGameState(null);
            setUntrackedGroups([]);
            setActiveGame(found);
          }
        }}
        onRefreshGames={loadGames}
        onToast={addToast}
      />

      <SettingsModal
        isOpen={isSettingsOpen}
        onClose={() => setIsSettingsOpen(false)}
        activeGame={activeGame}
        currentTheme={theme}
        onChangeTheme={setTheme}
        onSaveGamePath={async (p) => {
          if (activeGame) {
            await api.saveGamePath(activeGame.id, p);
            addToast("success", "Ruta del juego actualizada.");
            loadGames();
          }
        }}
      />
    </div>
  );
};

export default App;
