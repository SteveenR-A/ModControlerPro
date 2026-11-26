export interface GameCategory {
  id: string;
  label: string;
  target_dir: string;
  file_patterns: string[];
  primary_file: string;
  slot_based: boolean;
}

export interface GameProfile {
  id: string;
  name: string;
  icon: string;
  banner_color: string;
  steam_app_id?: number;
  process_names: string[];
  game_path: string;
  direct_executable?: string;
  vortex_downloads?: string;
  library_path: string;
  categories: GameCategory[];
  safe_reset_targets: string[];
  supports_reshade: boolean;
  supports_vortex_bridge: boolean;
  is_installed?: boolean;
  banner_image?: string;
}

export interface SteamGameDetected {
  app_id: number;
  name: string;
  install_dir: string;
  path: string;
  is_installed: boolean;
  matched_profile_id?: string;
  image_url?: string;
}

export interface ReshadeBlackScreenStatus {
  is_disabled: boolean;
  has_reshade: boolean;
  active_preset?: string;
  status_text: string;
}

export interface NewCustomGamePayload {
  name: string;
  game_path: string;
  exe_name: string;
  mod_folder: string;
  icon?: string;
  banner_color?: string;
  steam_app_id?: number;
}

export interface ModComponent {
  id: string;
  name: string;
  category: string;
  files: string[];
  is_active: boolean;
}

export interface ModVariant {
  id: string;
  name: string;
  files: string[];
}

export interface ModItem {
  imported_at?: number;
  preview_hidden?: boolean;
  preview_revision?: number;
  name: string;
  category: string;
  files: string[];
  source_archive?: string;
  path: string;
  is_active: boolean;
  is_orphaned: boolean;
  size_bytes: number;
  is_adopted?: boolean;
  quarantine_path?: string;
  preview_image?: string;
  components?: ModComponent[];
  variants?: ModVariant[];
  active_variant_id?: string;
}

export interface UntrackedFile {
  file_name: string;
  full_path: string;
  size_bytes: number;
  relative_game_path: string;
}

export interface UntrackedModGroup {
  group_id: string;
  suggested_name: string;
  suggested_category: string;
  files: UntrackedFile[];
  total_size_bytes: number;
}

export interface GameCatalog {
  categories: Record<string, Record<string, ModItem>>;
}

export interface GameStateResponse {
  is_game_running: boolean;
  active_slots: Record<string, string>;
  active_weapons_count: number;
  active_mods?: string[];
  reshade_active_preset?: string;
}

export interface FileMapping {
  internal_path: string;
  target_relative_path: string;
  file_name: string;
}

export interface ModProposal {
  archive_path: string;
  clean_name: string;
  primary_category: string;
  confidence: number;
  file_mappings: FileMapping[];
  total_files: number;
  is_flat_structure: boolean;
  components?: ModComponent[];
  variants?: ModVariant[];
}

export interface InstallResult {
  success: boolean;
  message: string;
  files_affected: number;
  is_vortex_link_overwritten: boolean;
}

export interface VortexDownloadItem {
  filename: string;
  path: string;
  clean_name: string;
  size_mb: number;
  is_imported: boolean;
  is_system_mod: boolean;
  suggested_category: string;
}

export interface MigrationReport {
  success: boolean;
  message: string;
  total_mods_imported: number;
  orphaned_count: number;
  categories_imported: string[];
}

export interface ModRepairResult {
  mod_name: string;
  category: string;
  success: boolean;
  message: string;
  recovered_from: "relocated" | "source_archive" | "game_dir" | "none" | string;
}

export interface GameRepairSummary {
  game_id: string;
  total_orphans: number;
  repaired_count: number;
  failed_count: number;
  results: ModRepairResult[];
}


export interface DiagnosticCheck { status: "ok" | "warning" | "error"; title: string; detail: string; action: string }
export interface DiagnosticReport { game_id: string; checks: DiagnosticCheck[] }
export interface WatcherStatus { active_paths: number; requested_paths: number; error?: string }
export interface BackupEntry { name: string; size_bytes: number }
export interface ActivityEntry { timestamp: number; game_id?: string; level: "success" | "info" | "error"; message: string }
export interface ModReference { category: string; name: string }
export interface ModSet { name: string; mods: ModReference[] }
export interface ActivationFile { path: string; action: "create" | "replace" | "remove" | "blocked" | "adopt" | "backup"; detail: string }
export interface ActivationPreview { files: ActivationFile[]; blocked: boolean }
