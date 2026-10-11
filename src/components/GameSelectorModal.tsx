import React, { useState, useEffect } from "react";
import {
  X,
  Check,
  Sword,
  Flame,
  Shield,
  Gamepad2,
  Trash2,
  Plus,
  Compass,
  HardDrive,
  RefreshCw,
  Eye,
  EyeOff,
  Bug,
  FolderOpen,
  BookOpen,
  Sparkles,
  Download,
} from "lucide-react";
import { GameProfile, SteamGameDetected, NewCustomGamePayload } from "../types";
import { api } from "../lib/api";

const GameThumbnail: React.FC<{
  src?: string;
  appId?: number;
  alt: string;
  fallbackIcon: React.ReactNode;
  className?: string;
}> = ({ src, appId, alt, fallbackIcon, className = "w-18 h-10" }) => {
  const [imgUrl, setImgUrl] = useState<string | null>(null);
  const [hasError, setHasError] = useState(false);

  useEffect(() => {
    let isMounted = true;
    setHasError(false);

    if (src) {
      if (src.startsWith("http://") || src.startsWith("https://") || src.startsWith("data:")) {
        setImgUrl(src);
      } else {
        api
          .getModImageDataUrl(src)
          .then((url) => {
            if (isMounted) setImgUrl(url);
          })
          .catch(() => {
            if (appId && isMounted) {
              setImgUrl(
                `https://cdn.cloudflare.steamstatic.com/steam/apps/${appId}/header.jpg`
              );
            } else if (isMounted) {
              setHasError(true);
            }
          });
      }
    } else if (appId) {
      setImgUrl(
        `https://cdn.cloudflare.steamstatic.com/steam/apps/${appId}/header.jpg`
      );
    } else {
      setImgUrl(null);
    }

    return () => {
      isMounted = false;
    };
  }, [src, appId]);

  if (hasError || !imgUrl) {
    return (
      <div
        className={`${className} rounded-lg bg-black/40 border border-white/10 flex items-center justify-center shrink-0 overflow-hidden`}
      >
        {fallbackIcon}
      </div>
    );
  }

  return (
    <div
      className={`${className} rounded-lg border border-white/10 shrink-0 overflow-hidden bg-black/60 relative group-hover:border-white/30 transition-all shadow-md`}
    >
      <img
        src={imgUrl}
        alt={alt}
        onError={() => setHasError(true)}
        className="w-full h-full object-cover object-center"
      />
    </div>
  );
};

interface GameSelectorModalProps {
  isOpen: boolean;
  onClose: () => void;
  games: GameProfile[];
  activeGameId: string;
  onSelectGame: (gameId: string) => void;
  onRefreshGames: () => void;
  onToast: (type: "success" | "error" | "info", msg: string) => void;
}

export const GameSelectorModal: React.FC<GameSelectorModalProps> = ({
  isOpen,
  onClose,
  games,
  activeGameId,
  onSelectGame,
  onRefreshGames,
  onToast,
}) => {
  const [activeTab, setActiveTab] = useState<"catalog" | "steam" | "custom">("catalog");
  const [hideUninstalled, setHideUninstalled] = useState<boolean>(true);

  // Steam scanner state
  const [steamGames, setSteamGames] = useState<SteamGameDetected[]>([]);
  const [isScanningSteam, setIsScanningSteam] = useState<boolean>(false);

  // Custom game form state
  const [customName, setCustomName] = useState("");
  const [customPath, setCustomPath] = useState("");
  const [customExe, setCustomExe] = useState("");
  const [customModFolder, setCustomModFolder] = useState("Mods");
  const [isCreating, setIsCreating] = useState(false);

  useEffect(() => {
    if (isOpen && activeTab === "steam" && steamGames.length === 0) {
      handleScanSteam();
    }
  }, [isOpen, activeTab]);

  if (!isOpen) return null;

  const handleScanSteam = async (steamPath?: string) => {
    setIsScanningSteam(true);
    try {
      const list = await api.detectSteamGames(steamPath);
      // Deduplicación estricta por app_id y ruta normalizada
      const seenAppIds = new Set<number>();
      const seenPaths = new Set<string>();
      const uniqueList: SteamGameDetected[] = [];

      for (const game of list) {
        const normPath = (game.path || "").trim().toLowerCase();
        if (!seenAppIds.has(game.app_id) && (!normPath || !seenPaths.has(normPath))) {
          seenAppIds.add(game.app_id);
          if (normPath) seenPaths.add(normPath);
          uniqueList.push(game);
        }
      }

      setSteamGames(uniqueList);
      if (uniqueList.length > 0) {
        onToast("success", `¡Se detectaron ${uniqueList.length} juegos en tus bibliotecas de Steam!`);
      } else {
        onToast("info", "No se detectaron bibliotecas activas de Steam.");
      }
    } catch (err: any) {
      onToast("error", err?.toString() || "Error al escanear Steam.");
    } finally {
      setIsScanningSteam(false);
    }
  };

  const handleExportGameImage = async (e: React.MouseEvent, gameId: string, gameName: string) => {
    e.stopPropagation();
    try {
      const savedPath = await api.exportGameImage(gameId);
      if (savedPath) {
        onToast("success", `¡Portada de '${gameName}' exportada en: ${savedPath}`);
      }
    } catch (err: any) {
      onToast("error", err?.toString() || "Error al exportar la imagen.");
    }
  };

  const handleExportSteamImage = async (e: React.MouseEvent, appId: number, gameName: string) => {
    e.stopPropagation();
    try {
      const savedPath = await api.exportSteamGameImage(appId, gameName);
      if (savedPath) {
        onToast("success", `¡Portada oficial de '${gameName}' exportada en: ${savedPath}`);
      }
    } catch (err: any) {
      onToast("error", err?.toString() || "Error al exportar la portada de Steam.");
    }
  };

  const handleDeleteGame = async (e: React.MouseEvent, gameId: string, gameName: string) => {
    e.stopPropagation();
    if (games.length <= 1) {
      onToast("error", "Debes mantener al menos un juego en la biblioteca.");
      return;
    }
    try {
      await api.removeGameProfile(gameId);
      onToast("info", `Juego '${gameName}' quitado de la lista.`);
      onRefreshGames();
    } catch (err: any) {
      onToast("error", err?.toString() || "Error al quitar juego.");
    }
  };

  const handleAddCustomGame = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!customName.trim() || !customPath.trim()) {
      onToast("error", "Por favor ingresa al menos el nombre y la carpeta del juego.");
      return;
    }

    setIsCreating(true);
    try {
      const payload: NewCustomGamePayload = {
        name: customName.trim(),
        game_path: customPath.trim(),
        exe_name: customExe.trim(),
        mod_folder: customModFolder.trim() || "Mods",
        icon: "Gamepad2",
        banner_color: "#3498db",
      };

      const newProfile = await api.addCustomGame(payload);
      onToast("success", `¡Juego '${newProfile.name}' agregado con éxito!`);
      onRefreshGames();
      onSelectGame(newProfile.id);
      setActiveTab("catalog");
      setCustomName("");
      setCustomPath("");
      setCustomExe("");
      onClose();
    } catch (err: any) {
      onToast("error", err?.toString() || "Error creando el perfil de juego.");
    } finally {
      setIsCreating(false);
    }
  };

  const handleBrowseCustomPath = async () => {
    try {
      const selected = await api.pickFolder(customPath || undefined);
      if (selected) {
        setCustomPath(selected);
      }
    } catch (err) {
      console.error(err);
    }
  };

  const handleAddFromSteam = async (sg: SteamGameDetected) => {
    try {
      // Si ya tiene perfil nativo emparejado, vincular su ruta y extraer imagen oficial
      if (sg.matched_profile_id) {
        await api.saveGamePath(sg.matched_profile_id, sg.path);
        onToast("success", `¡Ruta y portada de ${sg.name} vinculadas con éxito!`);
        onRefreshGames();
        onSelectGame(sg.matched_profile_id);
        onClose();
        return;
      }

      // De lo contrario, crear perfil custom para este juego de Steam con su app_id
      const payload: NewCustomGamePayload = {
        name: sg.name,
        game_path: sg.path,
        exe_name: `${sg.install_dir}.exe`,
        mod_folder: "Mods",
        icon: "Gamepad2",
        banner_color: "#2980b9",
        steam_app_id: Number(sg.app_id),
      };

      const created = await api.addCustomGame(payload);
      onToast("success", `¡${sg.name} agregado al catálogo con su portada de Steam!`);
      onRefreshGames();
      onSelectGame(created.id);
      onClose();
    } catch (err: any) {
      onToast("error", err?.toString() || "Error al añadir juego de Steam.");
    }
  };

  const getGameIcon = (iconName: string) => {
    switch (iconName?.toLowerCase()) {
      case "sword":
        return <Sword className="w-5 h-5 text-[#d4b26f]" />;
      case "bookopen":
      case "book":
        return <BookOpen className="w-5 h-5 text-[#7e9a9a]" />;
      case "flame":
        return <Flame className="w-5 h-5 text-amber-500" />;
      case "shield":
        return <Shield className="w-5 h-5 text-yellow-500" />;
      case "bug":
        return <Bug className="w-5 h-5 text-rose-400" />;
      case "sparkles":
        return <Sparkles className="w-5 h-5 text-[#e74c3c]" />;
      default:
        return <Gamepad2 className="w-5 h-5 text-blue-400" />;
    }
  };

  const displayedGames = hideUninstalled
    ? games.filter((g) => g.is_installed || g.id === activeGameId)
    : games;

  return (
    <div className="fixed inset-0 z-50 bg-black/80 backdrop-blur-md flex items-center justify-center p-4">
      <div className="bg-[#141622] border border-white/10 rounded-2xl max-w-2xl w-full shadow-2xl overflow-hidden flex flex-col max-h-[85vh] animate-fade-in">
        {/* Header */}
        <div className="p-5 border-b border-white/5 flex items-center justify-between">
          <div>
            <h2 className="text-base font-bold text-gray-100 flex items-center gap-2">
              <Compass className="w-5 h-5 text-[#d4b26f]" />
              <span>Gestión de Juegos y Perfiles</span>
            </h2>
            <p className="text-xs text-gray-400">Selecciona, añade o detecta juegos en tu PC</p>
          </div>
          <button onClick={onClose} className="text-gray-400 hover:text-gray-200 p-1 cursor-pointer">
            <X className="w-5 h-5" />
          </button>
        </div>

        {/* Tab Navigation */}
        <div className="flex border-b border-white/5 bg-black/20 px-6 pt-2 gap-2">
          <button
            onClick={() => setActiveTab("catalog")}
            className={`px-4 py-2.5 text-xs font-bold transition-all border-b-2 cursor-pointer flex items-center gap-2 ${
              activeTab === "catalog"
                ? "border-[#d4b26f] text-[#d4b26f]"
                : "border-transparent text-gray-400 hover:text-gray-200"
            }`}
          >
            <Gamepad2 className="w-4 h-4" />
            <span>Mis Juegos ({games.length})</span>
          </button>

          <button
            onClick={() => setActiveTab("steam")}
            className={`px-4 py-2.5 text-xs font-bold transition-all border-b-2 cursor-pointer flex items-center gap-2 ${
              activeTab === "steam"
                ? "border-sky-400 text-sky-400"
                : "border-transparent text-gray-400 hover:text-gray-200"
            }`}
          >
            <HardDrive className="w-4 h-4" />
            <span>Detectar en Steam</span>
          </button>

          <button
            onClick={() => setActiveTab("custom")}
            className={`px-4 py-2.5 text-xs font-bold transition-all border-b-2 cursor-pointer flex items-center gap-2 ${
              activeTab === "custom"
                ? "border-emerald-400 text-emerald-400"
                : "border-transparent text-gray-400 hover:text-gray-200"
            }`}
          >
            <Plus className="w-4 h-4" />
            <span>+ Agregar Juego</span>
          </button>
        </div>

        {/* TAB CONTENT */}
        <div className="p-6 flex-1 overflow-y-auto">
          {/* 1. CATALOG TAB */}
          {activeTab === "catalog" && (
            <div className="space-y-4">
              <div className="flex items-center justify-between pb-1">
                <span className="text-xs text-gray-400">
                  Mostrando {displayedGames.length} de {games.length} juegos configurados
                </span>

                <button
                  onClick={() => setHideUninstalled(!hideUninstalled)}
                  className="flex items-center gap-1.5 text-xs font-semibold px-2.5 py-1 rounded-lg bg-white/[0.04] hover:bg-white/[0.08] text-gray-300 transition-colors cursor-pointer"
                >
                  {hideUninstalled ? <EyeOff className="w-3.5 h-3.5 text-amber-400" /> : <Eye className="w-3.5 h-3.5" />}
                  <span>{hideUninstalled ? "Ocultando no instalados" : "Mostrar todos"}</span>
                </button>
              </div>

              <div className="flex flex-col gap-2.5">
                {displayedGames.map((game) => {
                  const isSelected = game.id === activeGameId;
                  const isInstalled = game.is_installed;

                  return (
                    <div
                      key={game.id}
                      onClick={() => {
                        onSelectGame(game.id);
                        onClose();
                      }}
                      className={`p-3.5 rounded-xl border transition-all flex items-center justify-between cursor-pointer group ${
                        isSelected
                          ? "bg-white/[0.08] border-[#d4b26f]/60 shadow-[0_0_20px_rgba(212,178,111,0.15)]"
                          : "bg-[#161824]/60 hover:bg-[#1a1d2c] border-white/5 hover:border-white/15"
                      }`}
                    >
                      <div className="flex items-center gap-3.5 min-w-0">
                        <GameThumbnail
                          src={game.banner_image}
                          appId={game.steam_app_id}
                          alt={game.name}
                          fallbackIcon={getGameIcon(game.icon)}
                          className="w-18 h-10"
                        />
                        <div className="min-w-0">
                          <div className="flex items-center gap-2">
                            <h3 className="text-sm font-bold text-gray-100 truncate">{game.name}</h3>
                            {isSelected && (
                              <span className="text-[10px] font-bold px-2 py-0.5 rounded-full bg-emerald-500/20 text-emerald-400 flex items-center gap-1 shrink-0">
                                <Check className="w-3 h-3 stroke-[3]" /> ACTIVO
                              </span>
                            )}
                            {isInstalled ? (
                              <span className="text-[10px] font-semibold px-2 py-0.5 rounded bg-emerald-950/40 text-emerald-400 border border-emerald-500/30 shrink-0">
                                ✓ INSTALADO
                              </span>
                            ) : (
                              <span className="text-[10px] font-semibold px-2 py-0.5 rounded bg-white/[0.03] text-gray-500 border border-white/5 shrink-0">
                                NO DETECTADO
                              </span>
                            )}
                          </div>
                          <p className="text-[11px] text-gray-400 mt-0.5 truncate font-mono">
                            {game.game_path}
                          </p>
                        </div>
                      </div>

                      <div className="flex items-center gap-2 shrink-0">
                        <button
                          type="button"
                          onClick={(e) => handleExportGameImage(e, game.id, game.name)}
                          title="Exportar imagen de portada del juego a tu PC"
                          className="p-2 rounded-lg bg-white/[0.04] hover:bg-white/[0.09] text-gray-400 hover:text-[#d4b26f] border border-white/5 transition-all cursor-pointer flex items-center gap-1.5"
                        >
                          <Download className="w-3.5 h-3.5" />
                          <span className="text-[10px] font-semibold hidden md:inline">Exportar Portada</span>
                        </button>

                        <button
                          type="button"
                          onClick={(e) => handleDeleteGame(e, game.id, game.name)}
                          title="Quitar este juego de la lista"
                          className="opacity-0 group-hover:opacity-100 p-2 rounded-lg bg-red-500/10 hover:bg-red-500/20 text-red-400 transition-all cursor-pointer"
                        >
                          <Trash2 className="w-4 h-4" />
                        </button>

                        <div className="text-xs font-semibold text-[#d4b26f] px-3 py-1.5 rounded-lg bg-white/[0.04]">
                          {isSelected ? "En Uso" : "Seleccionar"}
                        </div>
                      </div>
                    </div>
                  );
                })}
              </div>
            </div>
          )}

          {/* 2. STEAM TAB */}
          {activeTab === "steam" && (
            <div className="space-y-4">
              <div className="flex items-center justify-between pb-2 border-b border-white/5">
                <div>
                  <h3 className="text-xs font-bold text-gray-200">Bibliotecas de Steam Detectadas</h3>
                  <p className="text-[11px] text-gray-400">Escanea automáticamente tus juegos instalados en Steam</p>
                </div>

                <button
                  onClick={() => handleScanSteam()}
                  disabled={isScanningSteam}
                  className="flex items-center gap-2 px-3 py-1.5 rounded-xl bg-sky-500/20 hover:bg-sky-500/30 border border-sky-500/40 text-sky-300 text-xs font-bold transition-all cursor-pointer"
                >
                  <RefreshCw className={`w-3.5 h-3.5 ${isScanningSteam ? "animate-spin" : ""}`} />
                  <span>{isScanningSteam ? "Escaneando..." : "Volver a Escanear"}</span>
                </button>
              </div>

              <button disabled={isScanningSteam} onClick={async () => {
                try {
                  const path = await api.pickFolder();
                  if (path) await handleScanSteam(path);
                } catch (err) { onToast("error", String(err)); }
              }} className="flex items-center gap-2 px-3 py-2 rounded-lg bg-white/5 text-xs text-gray-200 disabled:opacity-50">
                <FolderOpen className="w-4 h-4" /> Seleccionar biblioteca Steam en otro disco
              </button>

              {steamGames.length === 0 ? (
                <div className="p-8 rounded-xl bg-white/[0.02] border border-white/5 text-center text-gray-400 text-xs">
                  {isScanningSteam ? "Escaneando discos y archivos .acf..." : "Haz clic en 'Volver a Escanear' para buscar juegos en Steam."}
                </div>
              ) : (
                <div className="flex flex-col gap-2">
                  {steamGames.map((sg) => (
                    <div
                      key={sg.app_id}
                      className="p-3.5 rounded-xl bg-black/30 border border-white/5 flex items-center justify-between text-xs hover:border-white/15 transition-colors group"
                    >
                      <div className="flex items-center gap-3 min-w-0 pr-3">
                        <GameThumbnail
                          src={sg.image_url}
                          appId={sg.app_id}
                          alt={sg.name}
                          fallbackIcon={<Gamepad2 className="w-5 h-5 text-sky-400" />}
                          className="w-18 h-10"
                        />
                        <div className="min-w-0">
                          <div className="flex items-center gap-2">
                            <h4 className="font-bold text-gray-100 truncate">{sg.name}</h4>
                            <span className="text-[10px] px-1.5 py-0.2 rounded bg-sky-500/20 text-sky-300 font-mono shrink-0">
                              AppID: {sg.app_id}
                            </span>
                            {sg.matched_profile_id && (
                              <span className="text-[10px] px-1.5 py-0.2 rounded bg-emerald-500/20 text-emerald-300 font-bold shrink-0">
                                Soporte Nativo
                              </span>
                            )}
                          </div>
                          <p className="text-[11px] text-gray-400 font-mono truncate mt-0.5">{sg.path}</p>
                        </div>
                      </div>

                      <div className="flex items-center gap-2 shrink-0">
                        <button
                          type="button"
                          onClick={(e) => handleExportSteamImage(e, sg.app_id, sg.name)}
                          title="Exportar imagen oficial de Steam a tu PC"
                          className="p-2 rounded-lg bg-white/[0.04] hover:bg-white/[0.09] text-gray-400 hover:text-sky-300 border border-white/5 transition-all cursor-pointer flex items-center gap-1.5"
                        >
                          <Download className="w-3.5 h-3.5" />
                          <span className="text-[10px] font-semibold hidden md:inline">Exportar Portada</span>
                        </button>

                        <button
                          type="button"
                          onClick={() => handleAddFromSteam(sg)}
                          className="px-3 py-1.5 rounded-lg bg-sky-500 hover:bg-sky-400 text-black font-bold text-xs shrink-0 transition-all cursor-pointer shadow-sm shadow-sky-500/20"
                        >
                          {sg.matched_profile_id ? "Vincular y Usar" : "+ Añadir Perfil"}
                        </button>
                      </div>
                    </div>
                  ))}
                </div>
              )}
            </div>
          )}

          {/* 3. CUSTOM GAME TAB */}
          {activeTab === "custom" && (
            <form onSubmit={handleAddCustomGame} className="space-y-4">
              <div>
                <label className="block text-xs font-bold text-gray-300 mb-1.5">
                  Nombre del Juego *
                </label>
                <input
                  type="text"
                  value={customName}
                  onChange={(e) => setCustomName(e.target.value)}
                  placeholder="Ej: Hollow Knight, The Witcher 3, Cyberpunk 2077..."
                  className="w-full px-3.5 py-2.5 rounded-xl bg-black/40 border border-white/10 text-xs text-gray-100 focus:border-[#d4b26f]/60 outline-none"
                  required
                />
              </div>

              <div>
                <label className="block text-xs font-bold text-gray-300 mb-1.5">
                  Ruta de la Carpeta del Juego *
                </label>
                <div className="flex gap-2">
                  <input
                    type="text"
                    value={customPath}
                    onChange={(e) => setCustomPath(e.target.value)}
                    placeholder="C:\Program Files (x86)\Steam\steamapps\common\NombreJuego"
                    className="flex-1 px-3.5 py-2.5 rounded-xl bg-black/40 border border-white/10 text-xs text-gray-100 focus:border-[#d4b26f]/60 outline-none font-mono"
                    required
                  />
                  <button
                    type="button"
                    onClick={handleBrowseCustomPath}
                    className="flex items-center gap-1.5 px-3.5 py-2.5 rounded-xl bg-white/[0.08] hover:bg-white/[0.14] border border-white/15 text-xs text-gray-200 font-semibold cursor-pointer shrink-0 transition-all"
                  >
                    <FolderOpen className="w-4 h-4 text-[#d4b26f]" />
                    <span>Examinar</span>
                  </button>
                </div>
              </div>

              <div className="grid grid-cols-2 gap-4">
                <div>
                  <label className="block text-xs font-bold text-gray-300 mb-1.5">
                    Ejecutable (.exe)
                  </label>
                  <input
                    type="text"
                    value={customExe}
                    onChange={(e) => setCustomExe(e.target.value)}
                    placeholder="Ej: juego.exe"
                    className="w-full px-3.5 py-2.5 rounded-xl bg-black/40 border border-white/10 text-xs text-gray-100 focus:border-[#d4b26f]/60 outline-none font-mono"
                  />
                </div>

                <div>
                  <label className="block text-xs font-bold text-gray-300 mb-1.5">
                    Carpeta de Mods
                  </label>
                  <input
                    type="text"
                    value={customModFolder}
                    onChange={(e) => setCustomModFolder(e.target.value)}
                    placeholder="Ej: Mods o ~mods o data"
                    className="w-full px-3.5 py-2.5 rounded-xl bg-black/40 border border-white/10 text-xs text-gray-100 focus:border-[#d4b26f]/60 outline-none font-mono"
                  />
                </div>
              </div>

              <div className="pt-2">
                <button
                  type="submit"
                  disabled={isCreating}
                  className="w-full py-3 rounded-xl bg-emerald-500 hover:bg-emerald-400 text-black font-bold text-xs transition-all shadow-md shadow-emerald-500/20 cursor-pointer disabled:opacity-50"
                >
                  {isCreating ? "Guardando..." : "Guardar y Usar Juego"}
                </button>
              </div>
            </form>
          )}
        </div>
      </div>
    </div>
  );
};
