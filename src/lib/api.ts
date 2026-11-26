import { invoke } from "@tauri-apps/api/core";
import { listen, UnlistenFn } from "@tauri-apps/api/event";
import { openUrl } from "@tauri-apps/plugin-opener";
import {
  GameProfile,
  DiagnosticReport, WatcherStatus, BackupEntry, ActivityEntry, ModSet, ActivationPreview,
  GameCatalog,
  GameStateResponse,
  ModProposal,
  InstallResult,
  VortexDownloadItem,
  MigrationReport,
  ModItem,
  SteamGameDetected,
  ReshadeBlackScreenStatus,
  NewCustomGamePayload,
  ModRepairResult,
  GameRepairSummary,
  UntrackedModGroup,
} from "../types";

export const api = {
  pasteModPreview: (gameId: string, category: string, modName: string) => invoke<ModItem>("paste_mod_preview", { gameId, category, modName }),
  diagnoseGame: (gameId: string) => invoke<DiagnosticReport>("diagnose_game", { gameId }),
  previewActivation: (gameId: string, category: string, modName: string) => invoke<ActivationPreview>("preview_activation", { gameId, category, modName }),
  listModSets: (gameId: string) => invoke<ModSet[]>("list_mod_sets", { gameId }),
  saveModSet: (gameId: string, set: ModSet) => invoke<void>("save_mod_set", { gameId, set }),
  deleteModSet: (gameId: string, name: string) => invoke<void>("delete_mod_set", { gameId, name }),
  getWatcherStatus: () => invoke<WatcherStatus>("get_watcher_status"),
  onWatcherStatus: (callback: (status: WatcherStatus) => void) => listen<WatcherStatus>("watcher-status", event => callback(event.payload)),
  listBackups: (gameId: string, target: "catalog" | "profiles") => invoke<BackupEntry[]>("list_backups", { gameId, target }),
  restoreBackup: (gameId: string, target: "catalog" | "profiles", name: string) => invoke<void>("restore_backup", { gameId, target, name }),
  recordActivity: (gameId: string | null, level: string, message: string) => invoke<void>("record_activity", { gameId, level, message: message.slice(0, 4000) }),
  getActivity: (gameId: string) => invoke<ActivityEntry[]>("get_activity", { gameId }),
  getGraphicsMode: async (): Promise<string> => invoke("get_graphics_mode"),
  getPlatform: async (): Promise<string> => invoke("get_platform"),
  importWindowsLibrary: async (gameId: string, sourceDir: string): Promise<{ imported: number; skipped: number; missing: string[]; warnings: string[] }> => {
    return await invoke("import_windows_library", { gameId, sourceDir });
  },
  saveVortexPath: async (gameId: string, newPath: string | null): Promise<void> => {
    return await invoke("save_vortex_path", { gameId, newPath });
  },
  getGames: async (): Promise<GameProfile[]> => {
    return await invoke<GameProfile[]>("get_games");
  },

  getCatalog: async (gameId: string): Promise<GameCatalog> => {
    return await invoke<GameCatalog>("get_catalog", { gameId });
  },

  getGameState: async (gameId: string): Promise<GameStateResponse> => {
    return await invoke<GameStateResponse>("get_game_state", { gameId });
  },

  analyzeArchive: async (gameId: string, archivePath: string): Promise<ModProposal> => {
    return await invoke<ModProposal>("analyze_archive", { gameId, archivePath });
  },

  installProposal: async (gameId: string, proposal: ModProposal): Promise<InstallResult> => {
    return await invoke<InstallResult>("install_proposal", { gameId, proposal });
  },

  activateMod: async (gameId: string, category: string, modName: string): Promise<InstallResult> => {
    return await invoke<InstallResult>("activate_mod", { gameId, category, modName });
  },

  deactivateCategory: async (gameId: string, category: string): Promise<InstallResult> => {
    return await invoke<InstallResult>("deactivate_category", { gameId, category });
  },

  deactivateMod: async (
    gameId: string,
    category: string,
    modName: string
  ): Promise<InstallResult> => {
    return await invoke<InstallResult>("deactivate_mod", { gameId, category, modName });
  },

  safeVanillaReset: async (gameId: string): Promise<InstallResult> => {
    return await invoke<InstallResult>("safe_vanilla_reset", { gameId });
  },

  scanVortex: async (gameId: string): Promise<VortexDownloadItem[]> => {
    return await invoke<VortexDownloadItem[]>("scan_vortex", { gameId });
  },

  batchImportVortex: async (gameId: string): Promise<InstallResult> => {
    return await invoke<InstallResult>("batch_import_vortex", { gameId });
  },

  migratePython: async (gameId: string): Promise<MigrationReport> => {
    return await invoke<MigrationReport>("migrate_python", { gameId });
  },

  launchGame: async (gameId: string): Promise<string> => {
    return await invoke<string>("launch_game", { gameId });
  },

  deleteMod: async (gameId: string, category: string, modName: string): Promise<boolean> => {
    return await invoke<boolean>("delete_mod", { gameId, category, modName });
  },

  renameMod: async (
    gameId: string,
    category: string,
    oldName: string,
    newName: string
  ): Promise<boolean> => {
    return await invoke<boolean>("rename_mod", { gameId, category, oldName, newName });
  },

  toggleReshadeProxy: async (gameId: string): Promise<string> => {
    return await invoke<string>("toggle_reshade_proxy", { gameId });
  },

  saveGamePath: async (gameId: string, newPath: string): Promise<boolean> => {
    return await invoke<boolean>("save_game_path", { gameId, newPath });
  },

  scanUntrackedMods: async (gameId: string): Promise<UntrackedModGroup[]> => {
    return await invoke<UntrackedModGroup[]>("scan_untracked_mods", { gameId });
  },

  adoptUntrackedMods: async (gameId: string, groupIds: string[] = []): Promise<ModItem[]> => {
    return await invoke<ModItem[]>("adopt_untracked_mods", { gameId, groupIds });
  },

  getReshadeStatus: async (gameId: string): Promise<ReshadeBlackScreenStatus> => {
    return await invoke<ReshadeBlackScreenStatus>("get_reshade_status", { gameId });
  },

  toggleReshadeBlackScreen: async (gameId: string): Promise<ReshadeBlackScreenStatus> => {
    return await invoke<ReshadeBlackScreenStatus>("toggle_reshade_black_screen", { gameId });
  },

  detectSteamGames: async (steamPath?: string): Promise<SteamGameDetected[]> => {
    return await invoke<SteamGameDetected[]>("detect_steam_games", { steamPath: steamPath || null });
  },

  addCustomGame: async (payload: NewCustomGamePayload): Promise<GameProfile> => {
    return await invoke<GameProfile>("add_custom_game", { payload });
  },

  removeGameProfile: async (gameId: string): Promise<boolean> => {
    return await invoke<boolean>("remove_game_profile", { gameId });
  },

  pickFolder: async (defaultPath?: string): Promise<string | null> => {
    return await invoke<string | null>("pick_folder", { defaultPath: defaultPath || null });
  },

  pickArchiveFile: async (defaultPath?: string): Promise<string | null> => {
    return await invoke<string | null>("pick_archive_file", { defaultPath: defaultPath || null });
  },

  pickArchiveFiles: async (defaultPath?: string): Promise<string[]> => {
    return await invoke<string[]>("pick_archive_files", { defaultPath: defaultPath || null });
  },

  toggleModComponent: async (
    gameId: string,
    category: string,
    modName: string,
    componentId: string
  ): Promise<ModItem> => {
    return await invoke<ModItem>("toggle_mod_component", {
      gameId,
      category,
      modName,
      componentId,
    });
  },

  setModVariant: async (
    gameId: string,
    category: string,
    modName: string,
    variantId: string
  ): Promise<ModItem> => {
    return await invoke<ModItem>("set_mod_variant", {
      gameId,
      category,
      modName,
      variantId,
    });
  },

  pickImageFile: async (defaultPath?: string): Promise<string | null> => {
    return await invoke<string | null>("pick_image_file", { defaultPath: defaultPath || null });
  },

  setModPreviewImage: async (
    gameId: string,
    category: string,
    modName: string,
    sourceImagePath: string
  ): Promise<ModItem> => {
    return await invoke<ModItem>("set_mod_preview_image", {
      gameId,
      category,
      modName,
      sourceImagePath,
    });
  },

  removeModPreviewImage: async (
    gameId: string,
    category: string,
    modName: string
  ): Promise<ModItem> => {
    return await invoke<ModItem>("remove_mod_preview_image", {
      gameId,
      category,
      modName,
    });
  },

  getModImageDataUrl: async (filePath: string): Promise<string> => {
    return await invoke<string>("get_mod_image_data_url", { filePath });
  },

  saveModPreviewBase64: async (
    gameId: string,
    category: string,
    modName: string,
    imageBase64: string
  ): Promise<ModItem> => {
    return await invoke<ModItem>("save_mod_preview_base64", {
      gameId,
      category,
      modName,
      imageBase64,
    });
  },

  openAppDataDir: async (): Promise<string> => {
    return await invoke<string>("open_app_data_dir");
  },

  getAppDataDirPath: async (): Promise<string> => {
    return await invoke<string>("get_app_data_dir_path");
  },

  repairOrphanedMods: async (gameId: string): Promise<GameRepairSummary> => {
    return await invoke<GameRepairSummary>("repair_orphaned_mods", { gameId });
  },

  repairSingleMod: async (
    gameId: string,
    category: string,
    modName: string
  ): Promise<ModRepairResult> => {
    return await invoke<ModRepairResult>("repair_single_mod", {
      gameId,
      category,
      modName,
    });
  },

  openExternalUrl: async (url: string): Promise<void> => {
    try {
      await openUrl(url);
    } catch (err) {
      console.warn("Fallo al abrir con openUrl, fallback a window.open:", err);
      window.open(url, "_blank");
    }
  },

  getNexusModsUrl: (gameId?: string, gameName?: string, searchQuery?: string): string => {
    const gameSlugs: Record<string, string> = {
      nier_automata: "nierautomata",
      nier_replicant: "nierreplicant",
      silksong: "hollowknight",
      hollow_knight: "hollowknight",
      elden_ring: "eldenring",
      black_myth_wukong: "blackmythwukong",
      cyberpunk_2077: "cyberpunk2077",
      alice_madness_returns: "alicemadnessreturns",
    };

    const slug = gameId ? gameSlugs[gameId] : undefined;

    if (slug) {
      if (searchQuery && searchQuery.trim()) {
        return `https://www.nexusmods.com/${slug}/mods?keyword=${encodeURIComponent(searchQuery.trim())}`;
      }
      return `https://www.nexusmods.com/${slug}`;
    }

    const query = searchQuery ? `${gameName || ""} ${searchQuery}` : gameName || "";
    return `https://www.nexusmods.com/search/?gsearch=${encodeURIComponent(query.trim())}`;
  },

  exportGameImage: async (gameId: string): Promise<string | null> => {
    return await invoke<string | null>("export_game_image", { gameId });
  },

  exportSteamGameImage: async (appId: number, gameName: string): Promise<string | null> => {
    return await invoke<string | null>("export_steam_game_image", { appId, gameName });
  },

  onGameStateChanged: (callback: () => void): Promise<UnlistenFn> => {
    return listen("game-state-changed", () => {
      callback();
    });
  },
};
