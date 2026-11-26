import React, { useState, useEffect, useRef } from "react";
import {
  Check,
  Power,
  MoreVertical,
  Trash2,
  Edit3,
  AlertCircle,
  FileText,
  Camera,
  Image as ImageIcon,
  Sparkles,
  User,
  Sword,
  Layers,
  Palette,
  Copy,
  ClipboardPaste,
  Wrench,
  X,
  ExternalLink,
  Maximize2,
} from "lucide-react";
import { ModItem } from "../types";
import { api } from "../lib/api";

interface ModCardProps {
  gameId: string;
  mod: ModItem;
  isActive: boolean;
  currentCategory?: string;
  onToggleActive: () => void;
  onDelete: () => void;
  onRename: (newName: string) => void;
  onRepair?: () => void;
  onModUpdated?: () => void;
  onError: (message: string) => void;
  imageRevision?: number;
  selected?: boolean;
  onSelect?: () => void;
}

export const ModCard: React.FC<ModCardProps> = ({
  gameId,
  mod,
  isActive,
  currentCategory,
  onToggleActive,
  onDelete,
  onRename,
  onRepair,
  onModUpdated,
  onError, imageRevision = 0, selected = false, onSelect,
}) => {
  const [showMenu, setShowMenu] = useState(false);
  const [isEditing, setIsEditing] = useState(false);
  const [editName, setEditName] = useState(mod.name);
  const [imageDataUrl, setImageDataUrl] = useState<string | null>(null);
  const [isLoadingImage, setIsLoadingImage] = useState(false);
  const [imageError, setImageError] = useState("");
  const [imageRetry, setImageRetry] = useState(0);
  const [isSavingImage, setIsSavingImage] = useState(false);
  const imageRequest = useRef(0);
  const [copied, setCopied] = useState(false);
  const [isLightboxOpen, setIsLightboxOpen] = useState(false);
  const [isUpdatingComponent, setIsUpdatingComponent] = useState<string | null>(null);
  const [isUpdatingVariant, setIsUpdatingVariant] = useState(false);
  const [showDeleteConfirm, setShowDeleteConfirm] = useState(false);
  const inputRef = useRef<HTMLInputElement>(null);

  // Escuchar tecla Esc para cerrar el Lightbox
  useEffect(() => {
    const handleKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape" && isLightboxOpen) {
        setIsLightboxOpen(false);
      }
    };
    if (isLightboxOpen) {
      window.addEventListener("keydown", handleKeyDown);
    }
    return () => window.removeEventListener("keydown", handleKeyDown);
  }, [isLightboxOpen]);

  useEffect(() => {
    setEditName(mod.name);
  }, [mod.name]);

  useEffect(() => {
    if (isEditing && inputRef.current) {
      inputRef.current.focus();
      inputRef.current.select();
    }
  }, [isEditing]);

  const handleCopyName = async (e?: React.MouseEvent) => {
    if (e) e.stopPropagation();
    try {
      await navigator.clipboard.writeText(mod.name);
      setCopied(true);
      setTimeout(() => setCopied(false), 2000);
    } catch (error) {
      onError(`No se pudo copiar el nombre: ${error}`);
    }
  };

  // A refresh invalidates earlier reads, including replacements at the same path.
  useEffect(() => {
    const request = ++imageRequest.current;
    setImageDataUrl(null);
    setImageError("");
    setIsLoadingImage(Boolean(mod.preview_image));
    if (mod.preview_image) {
      api.getModImageDataUrl(mod.preview_image).then(url => {
        if (imageRequest.current === request) setImageDataUrl(url);
      }).catch(error => {
        if (imageRequest.current === request) setImageError(String(error));
      }).finally(() => {
        if (imageRequest.current === request) setIsLoadingImage(false);
      });
    }
    return () => { imageRequest.current++; };
  }, [gameId, mod.path, mod.preview_image, mod.preview_revision, imageRevision, imageRetry]);

  const handleStartRename = (e?: React.MouseEvent) => {
    if (e) {
      e.stopPropagation();
      e.preventDefault();
    }
    setShowMenu(false);
    setEditName(mod.name);
    setIsEditing(true);
  };

  const handleSaveRename = (e?: React.FormEvent) => {
    if (e) e.preventDefault();
    const trimmed = editName.trim();
    if (trimmed && trimmed !== mod.name) {
      onRename(trimmed);
    }
    setIsEditing(false);
  };

  const handleCancelRename = (e?: React.MouseEvent) => {
    if (e) e.stopPropagation();
    setEditName(mod.name);
    setIsEditing(false);
  };

  const showSavedImage = async (updated: ModItem, request: number) => {
    const url = updated.preview_image ? await api.getModImageDataUrl(updated.preview_image) : null;
    if (imageRequest.current === request) {
      setImageDataUrl(url);
      setImageError("");
    }
    void api.recordActivity(gameId, "success", `Portada actualizada: ${mod.name}.`).catch(console.warn);
    onModUpdated?.();
  };

  const handlePickCoverImage = async () => {
    if (isSavingImage) return;
    setShowMenu(false);
    setIsSavingImage(true);
    const request = ++imageRequest.current;
    try {
      const selectedFile = await api.pickImageFile();
      if (selectedFile) {
        const updated = await api.setModPreviewImage(gameId, mod.category, mod.name, selectedFile);
        await showSavedImage(updated, request);
      }
    } catch (err) { if (imageRequest.current === request) onError(`No se pudo guardar la portada: ${err}`); }
    finally { setIsSavingImage(false); setIsLoadingImage(false); }
  };

  const savePreviewBlob = async (blob: Blob) => {
    if (isSavingImage) return;
    if (blob.size > 20 * 1024 * 1024) { onError("La imagen supera 20 MiB."); return; }
    setIsSavingImage(true);
    const request = ++imageRequest.current;
    try {
      const base64 = await new Promise<string>((resolve, reject) => {
        const reader = new FileReader();
        reader.onload = () => resolve(reader.result as string);
        reader.onerror = () => reject(reader.error || new Error("No se pudo leer la imagen"));
        reader.onabort = () => reject(new Error("Lectura de imagen cancelada"));
        reader.readAsDataURL(blob);
      });
      const updated = await api.saveModPreviewBase64(gameId, mod.category, mod.name, base64);
      await showSavedImage(updated, request);
    } catch (error) { if (imageRequest.current === request) onError(`No se pudo guardar la imagen del portapapeles: ${error}`); }
    finally { setIsSavingImage(false); setIsLoadingImage(false); }
  };

  const handlePasteImageFromClipboard = async (e?: React.MouseEvent) => {
    e?.stopPropagation();
    if (isSavingImage) return;
    setShowMenu(false); setIsSavingImage(true);
    const request = ++imageRequest.current;
    try {
      const updated = await api.pasteModPreview(gameId, mod.category, mod.name);
      await showSavedImage(updated, request);
    } catch (error) { if (imageRequest.current === request) onError(`No se pudo pegar la portada: ${error}`); }
    finally { setIsSavingImage(false); setIsLoadingImage(false); }
  };

  const handleCardPaste = (e: React.ClipboardEvent) => {
    if (isEditing) return;
    const items = e.clipboardData?.items;
    if (!items) return;
    for (let i = 0; i < items.length; i++) {
      if (items[i].type.indexOf("image") !== -1) {
        e.preventDefault();
        const blob = items[i].getAsFile();
        if (blob) {
          void savePreviewBlob(blob);
          return;
        }
      }
    }
  };

  const handleRemoveCoverImage = async () => {
    setShowMenu(false);
    try {
      ++imageRequest.current;
      await api.removeModPreviewImage(gameId, mod.category, mod.name);
      setImageDataUrl(null);
      setImageError("");
      setIsLoadingImage(false);
      void api.recordActivity(gameId, "success", `Portada eliminada: ${mod.name}.`).catch(console.warn);
      if (onModUpdated) onModUpdated();
    } catch (err) {
      onError(`No se pudo quitar la portada: ${err}`);
    }
  };

  const handleToggleComponent = async (componentId: string, e: React.MouseEvent) => {
    e.stopPropagation();
    setIsUpdatingComponent(componentId);
    try {
      await api.toggleModComponent(gameId, mod.category, mod.name, componentId);
      if (onModUpdated) onModUpdated();
    } catch (err) {
      onError(`No se pudo alternar el componente: ${err}`);
    } finally {
      setIsUpdatingComponent(null);
    }
  };

  const handleSelectVariant = async (variantId: string, e: React.MouseEvent) => {
    e.stopPropagation();
    if (variantId === mod.active_variant_id) return;
    setIsUpdatingVariant(true);
    try {
      await api.setModVariant(gameId, mod.category, mod.name, variantId);
      if (onModUpdated) onModUpdated();
    } catch (err) {
      onError(`No se pudo cambiar la variante: ${err}`);
    } finally {
      setIsUpdatingVariant(false);
    }
  };

  const sizeMb = (mod.size_bytes / (1024 * 1024)).toFixed(1);

  // Helper para icono de categoría cuando no hay imagen
  const renderCategoryBadge = () => {
    const cat = mod.category.toLowerCase();
    if (cat.includes("2b") || cat.includes("9s") || cat.includes("a2") || cat.includes("costume") || cat.includes("skin") || cat.includes("player")) {
      return <User className="w-8 h-8 text-[#d4b26f]/70" />;
    }
    if (cat.includes("weapon") || cat.includes("arma")) {
      return <Sword className="w-8 h-8 text-cyan-400/70" />;
    }
    if (cat.includes("texture") || cat.includes("textura")) {
      return <Layers className="w-8 h-8 text-emerald-400/70" />;
    }
    if (cat.includes("reshade")) {
      return <Palette className="w-8 h-8 text-purple-400/70" />;
    }
    return <Sparkles className="w-8 h-8 text-amber-400/70" />;
  };

  return (
    <div
      onPaste={handleCardPaste}
      tabIndex={0}
      className={`relative group rounded-2xl overflow-hidden transition-all duration-200 border flex flex-col justify-between outline-none focus:ring-1 focus:ring-[#d4b26f]/40 ${
        isActive
          ? "bg-[#141d1a]/80 border-emerald-500/50 shadow-[0_0_25px_-5px_rgba(46,204,113,0.3)] ring-1 ring-emerald-500/30"
          : "bg-[#161822]/70 hover:bg-[#1a1d2a]/90 border-white/5 hover:border-white/15"
      }`}
    >
      {/* Visual Cover / Preview Header */}
      <div className="relative w-full h-36 bg-black/40 border-b border-white/5 overflow-hidden flex items-center justify-center">
        {isLoadingImage || isSavingImage ? (
          <div className="w-full h-full bg-white/[0.03] animate-pulse flex items-center justify-center">
            <span className="text-[10px] text-gray-500">Cargando imagen...</span>
          </div>
        ) : imageDataUrl ? (
          <div
            onClick={() => setIsLightboxOpen(true)}
            className="w-full h-full cursor-zoom-in relative group/cover"
            title="Clic para ver en pantalla completa"
          >
            <img
              src={imageDataUrl}
              alt={mod.name}
              loading="lazy"
              decoding="async"
              onError={() => { setImageDataUrl(null); setImageError("No se pudo mostrar la portada. Cambia el archivo o vuelve a intentar."); }}
              className="w-full h-full object-cover group-hover:scale-105 transition-transform duration-300"
            />
            <div className="absolute inset-0 bg-black/25 opacity-0 group-hover/cover:opacity-100 transition-opacity flex items-center justify-center">
              <span className="p-1.5 px-2.5 rounded-lg bg-black/80 text-white/90 backdrop-blur-md border border-white/15 shadow-xl flex items-center gap-1.5 text-xs font-semibold">
                <Maximize2 className="w-3.5 h-3.5 text-[#d4b26f]" />
                Ver Completo
              </span>
            </div>
          </div>
        ) : (
          <div className="flex flex-col items-center justify-center gap-1.5 p-4 text-center select-none">
            <div className="w-12 h-12 rounded-xl bg-white/[0.04] border border-white/10 flex items-center justify-center shadow-inner">
              {renderCategoryBadge()}
            </div>
            <span className="text-[10px] text-gray-500 font-medium">
              {imageError ? "Portada no disponible" : `Mod de ${mod.category}`}
            </span>
          </div>
        )}

        {/* Floating Quick Action Buttons on Hover */}
        <div className="absolute bottom-2 right-2 flex items-center gap-1.5 opacity-0 group-hover:opacity-100 transition-opacity">
          <button
            onClick={handlePasteImageFromClipboard}
            title="Pegar imagen del portapapeles (Ctrl+V)"
            className="p-1.5 rounded-lg bg-black/75 hover:bg-black/95 text-gray-300 hover:text-emerald-400 border border-white/15 backdrop-blur-md transition-colors cursor-pointer shadow-lg"
          >
            <ClipboardPaste className="w-3.5 h-3.5" />
          </button>
          <button
            onClick={handlePickCoverImage}
            title={imageDataUrl ? "Cambiar foto desde archivo..." : "Asignar foto desde archivo..."}
            className="p-1.5 rounded-lg bg-black/75 hover:bg-black/95 text-gray-300 hover:text-[#d4b26f] border border-white/15 backdrop-blur-md transition-colors cursor-pointer shadow-lg"
          >
            <Camera className="w-3.5 h-3.5" />
          </button>
        </div>
      </div>
      {imageError && <div role="status" className="px-3 py-2 bg-amber-500/10 text-amber-200 text-xs">
        <p className="line-clamp-2" title={imageError}>{imageError}</p>
        <div className="flex flex-wrap gap-3 mt-2">
          <button disabled={isSavingImage} onClick={() => setImageRetry(value => value + 1)} className="underline">Reintentar</button>
          <button disabled={isSavingImage} onClick={() => void handlePickCoverImage()} className="underline">Cambiar portada</button>
        </div>
      </div>}


      {/* Top Header Bar Overlay: Positioned outside the overflow-hidden container so dropdown can float freely! */}
      <div className="absolute top-2.5 left-2.5 right-2.5 flex items-center justify-between gap-1.5 z-20 pointer-events-none">
        {/* Category Pill Overlaid at top-left */}
        <div className="min-w-0 pointer-events-auto flex items-center gap-1 flex-wrap">
      {onSelect && <label className="bg-black/80 rounded-lg p-1.5 flex items-center gap-2 text-xs cursor-pointer">
        <input type="checkbox" checked={selected} onChange={onSelect} aria-label={`Seleccionar ${mod.name}`} />
      </label>}

          <span className="text-[10px] font-bold px-2.5 py-0.5 rounded-md bg-black/80 backdrop-blur-md text-[#d4b26f] uppercase tracking-wider border border-white/10 shadow-sm whitespace-nowrap">
            {mod.category}
          </span>
          {mod.components && mod.components.some((c) => c.category !== mod.category) && (
            <span
              title={`Pack modular: contiene componentes de ${[mod.category, ...mod.components.map((c) => c.category).filter((c) => c !== mod.category)].join(", ")}`}
              className="text-[9px] font-bold px-2 py-0.5 rounded-md bg-purple-600/80 backdrop-blur-md text-white uppercase tracking-wider border border-purple-400/30 shadow-sm whitespace-nowrap flex items-center gap-1"
            >
              <Layers className="w-2.5 h-2.5" />
              {currentCategory && currentCategory !== "ALL" && currentCategory !== mod.category
                ? `VINCULADO (${mod.category})`
                : "PACK MODULAR"}
            </span>
          )}
        </div>

        {/* Status badges and action buttons top-right */}
        <div className="flex items-center gap-1.5 shrink-0 pointer-events-auto">
          {isActive && (
            <span className="text-[10px] font-bold px-2 py-0.5 rounded-full bg-emerald-500 text-black flex items-center gap-1 shadow-md">
              <Check className="w-3 h-3 stroke-[3]" />
              ACTIVO
            </span>
          )}

          {mod.is_orphaned && (
            <span
              title="Los archivos en disco no fueron encontrados"
              className="text-[10px] font-bold px-1.5 py-0.5 rounded-full bg-red-500 text-white flex items-center gap-0.5 shadow-md"
            >
              <AlertCircle className="w-3 h-3" />
              HUÉRFANO
            </span>
          )}

          {/* Botón directo de Eliminar en la tarjeta */}
          <button
            onClick={(e) => {
              e.stopPropagation();
              setShowDeleteConfirm(true);
            }}
            title="Eliminar mod de la biblioteca"
            className="p-1.5 rounded-lg bg-black/80 hover:bg-rose-950 text-gray-400 hover:text-rose-400 border border-white/10 hover:border-rose-500/40 backdrop-blur-md transition-colors cursor-pointer shadow-sm"
          >
            <Trash2 className="w-3.5 h-3.5" />
          </button>

          {/* Menú de 3 puntos */}
          <div className="relative">
            <button
              onClick={(e) => {
                e.stopPropagation();
                setShowMenu(!showMenu);
              }}
              className="p-1.5 rounded-lg bg-black/80 hover:bg-black text-gray-300 hover:text-white border border-white/10 backdrop-blur-md transition-colors cursor-pointer shadow-sm"
            >
              <MoreVertical className="w-3.5 h-3.5" />
            </button>

            {showMenu && (
              <div
                onMouseLeave={() => setShowMenu(false)}
                className="absolute right-0 top-full mt-1.5 w-52 bg-[#1c1e2d] border border-white/15 rounded-xl shadow-2xl py-1 z-50 animate-fade-in"
              >
                <button
                  onClick={handlePasteImageFromClipboard}
                  className="w-full text-left px-3 py-1.5 text-xs text-gray-200 hover:bg-white/[0.06] flex items-center gap-2 cursor-pointer"
                >
                  <ClipboardPaste className="w-3.5 h-3.5 text-emerald-400" />
                  <span>Pegar Portada (Portapapeles)</span>
                </button>

                <button
                  onClick={handlePickCoverImage}
                  className="w-full text-left px-3 py-1.5 text-xs text-gray-300 hover:bg-white/[0.06] flex items-center gap-2 cursor-pointer"
                >
                  <ImageIcon className="w-3.5 h-3.5 text-[#d4b26f]" />
                  <span>{imageDataUrl ? "Cambiar desde Archivo..." : "Elegir desde Archivo..."}</span>
                </button>

                {imageDataUrl && (
                  <button
                    onClick={handleRemoveCoverImage}
                    className="w-full text-left px-3 py-1.5 text-xs text-gray-400 hover:bg-white/[0.06] flex items-center gap-2 cursor-pointer"
                  >
                    <Trash2 className="w-3.5 h-3.5 text-gray-500" />
                    <span>Quitar Portada</span>
                  </button>
                )}

                <div className="my-1 border-t border-white/5" />

                {mod.is_orphaned && onRepair && (
                  <button
                    onClick={() => {
                      setShowMenu(false);
                      onRepair();
                    }}
                    className="w-full text-left px-3 py-1.5 text-xs text-rose-300 hover:bg-rose-500/10 flex items-center gap-2 cursor-pointer font-medium"
                  >
                    <Wrench className="w-3.5 h-3.5 text-rose-400" />
                    <span>Reparar Mod</span>
                  </button>
                )}

                <button
                  onClick={() => {
                    setShowMenu(false);
                    handleCopyName();
                  }}
                  className="w-full text-left px-3 py-1.5 text-xs text-gray-300 hover:bg-white/[0.06] flex items-center gap-2 cursor-pointer"
                >
                  {copied ? (
                    <>
                      <Check className="w-3.5 h-3.5 text-emerald-400" />
                      <span className="text-emerald-400 font-semibold">¡Nombre Copiado!</span>
                    </>
                  ) : (
                    <>
                      <Copy className="w-3.5 h-3.5 text-gray-400" />
                      <span>Copiar Nombre</span>
                    </>
                  )}
                </button>

                <button
                  onClick={handleStartRename}
                  className="w-full text-left px-3 py-1.5 text-xs text-gray-300 hover:bg-white/[0.06] flex items-center gap-2 cursor-pointer"
                >
                  <Edit3 className="w-3.5 h-3.5" />
                  <span>Renombrar</span>
                </button>

                <button
                  onClick={() => {
                    setShowMenu(false);
                    const url = api.getNexusModsUrl(gameId, undefined, mod.name);
                    api.openExternalUrl(url);
                  }}
                  className="w-full text-left px-3 py-1.5 text-xs text-gray-300 hover:bg-white/[0.06] flex items-center gap-2 cursor-pointer"
                >
                  <ExternalLink className="w-3.5 h-3.5 text-[#da8129]" />
                  <span>Buscar en Nexus Mods</span>
                </button>

                <div className="my-1 border-t border-white/5" />

                <button
                  onClick={() => {
                    setShowMenu(false);
                    setShowDeleteConfirm(true);
                  }}
                  className="w-full text-left px-3 py-1.5 text-xs text-rose-400 hover:bg-rose-500/15 flex items-center gap-2 cursor-pointer font-semibold"
                >
                  <Trash2 className="w-3.5 h-3.5" />
                  <span>Eliminar Mod</span>
                </button>
              </div>
            )}
          </div>
        </div>
      </div>

      {/* Body / Info */}
      <div className="p-4 flex-1 flex flex-col justify-between">
        {/* Mod Title */}
        <div className="mb-3">
          {isEditing ? (
            <form onSubmit={handleSaveRename} className="flex items-center gap-1.5" onClick={(e) => e.stopPropagation()}>
              <input
                ref={inputRef}
                type="text"
                value={editName}
                onChange={(e) => setEditName(e.target.value)}
                onKeyDown={(e) => {
                  if (e.key === "Escape") {
                    handleCancelRename();
                  }
                }}
                className="w-full px-2.5 py-1 text-xs bg-black/60 border border-[#d4b26f] rounded-lg text-white outline-none font-semibold focus:ring-1 focus:ring-[#d4b26f]"
              />
              <button
                type="submit"
                title="Guardar nombre (Enter)"
                className="p-1.5 rounded-lg bg-emerald-500 hover:bg-emerald-400 text-black transition-colors cursor-pointer shrink-0 shadow-sm"
              >
                <Check className="w-3.5 h-3.5 stroke-[2.5]" />
              </button>
              <button
                type="button"
                onClick={handleCancelRename}
                title="Cancelar (Esc)"
                className="p-1.5 rounded-lg bg-white/10 hover:bg-white/20 text-gray-300 transition-colors cursor-pointer shrink-0"
              >
                <X className="w-3.5 h-3.5" />
              </button>
            </form>
          ) : (
            <div className="flex items-start justify-between gap-1.5 group/title">
              <h3
                onDoubleClick={handleStartRename}
                className="text-sm font-bold text-gray-100 line-clamp-2 group-hover:text-white transition-colors select-text cursor-pointer flex-1 leading-snug"
                title={`${mod.name} (Doble clic para renombrar)`}
              >
                {mod.name}
              </h3>
              <div className="flex items-center gap-0.5 shrink-0 opacity-0 group-hover/title:opacity-100 transition-opacity">
                <button
                  onClick={handleStartRename}
                  title="Renombrar mod"
                  className="p-1 rounded-md hover:bg-white/[0.08] text-gray-400 hover:text-[#d4b26f] transition-all cursor-pointer"
                >
                  <Edit3 className="w-3.5 h-3.5" />
                </button>
                <button
                  onClick={handleCopyName}
                  title={copied ? "¡Nombre copiado!" : "Copiar nombre del mod"}
                  className={`p-1 rounded-md transition-all cursor-pointer ${
                    copied
                      ? "bg-emerald-500/20 text-emerald-400 !opacity-100"
                      : "hover:bg-white/[0.08] text-gray-400 hover:text-gray-200"
                  }`}
                >
                  {copied ? <Check className="w-3.5 h-3.5 stroke-[2.5]" /> : <Copy className="w-3.5 h-3.5" />}
                </button>
              </div>
            </div>
          )}

          <div className="flex items-center gap-2 mt-1.5 text-[11px] text-gray-400 flex-wrap">
            <span className="flex items-center gap-1">
              <FileText className="w-3 h-3 text-gray-500" />
              {mod.files.length} {mod.files.length === 1 ? "archivo" : "archivos"}
            </span>
            {mod.size_bytes > 0 && <span>• {sizeMb} MB</span>}
          </div>
        </div>

        {/* Selector de Variantes (FOMOD-Lite) si el mod incluye opciones como Con Falda / Sin Falda */}
        {mod.variants && mod.variants.length > 0 && (
          <div className="mb-3 p-2.5 rounded-xl bg-white/[0.03] border border-white/5">
            <div className="flex items-center justify-between text-[11px] font-semibold text-gray-400 mb-1.5">
              <span className="flex items-center gap-1 text-[#d4b26f]">
                <Sparkles className="w-3 h-3" /> Variante (FOMOD-Lite)
              </span>
              {isUpdatingVariant && (
                <span className="text-[10px] text-amber-400 animate-pulse font-normal">Aplicando...</span>
              )}
            </div>
            <div className="flex flex-wrap gap-1">
              {mod.variants.map((v) => {
                const isCurrent = (mod.active_variant_id || mod.variants?.[0]?.id) === v.id;
                return (
                  <button
                    key={v.id}
                    onClick={(e) => handleSelectVariant(v.id, e)}
                    disabled={isUpdatingVariant}
                    className={`px-2 py-1 rounded-lg text-[10px] font-medium transition-all cursor-pointer flex items-center gap-1 ${
                      isCurrent
                        ? "bg-[#d4b26f] text-black font-bold shadow-sm ring-1 ring-[#d4b26f]"
                        : "bg-white/[0.05] text-gray-300 hover:bg-white/[0.1] hover:text-white border border-white/5"
                    }`}
                  >
                    {isCurrent && <Check className="w-2.5 h-2.5 stroke-[3]" />}
                    {v.name}
                  </button>
                );
              })}
            </div>
          </div>
        )}

        {/* Sub-componentes Modulares (ej: Traje + Armas Temáticas) */}
        {mod.components && mod.components.length > 0 && (
          <div className="mb-3 space-y-1.5 p-2.5 rounded-xl bg-white/[0.03] border border-white/5">
            <div className="text-[11px] font-semibold text-gray-400 flex items-center justify-between mb-1">
              <span className="flex items-center gap-1 text-cyan-400">
                <Layers className="w-3 h-3" /> Componentes del Pack
              </span>
              <span className="text-[10px] text-gray-500 font-medium">
                {mod.components.filter((c) => c.is_active).length}/{mod.components.length} activos
              </span>
            </div>
            {mod.components.map((comp) => {
              const isCompLoading = isUpdatingComponent === comp.id;
              return (
                <button
                  key={comp.id}
                  onClick={(e) => handleToggleComponent(comp.id, e)}
                  disabled={isCompLoading}
                  className={`w-full px-2.5 py-1.5 rounded-lg text-xs flex items-center justify-between transition-all cursor-pointer border ${
                    comp.is_active
                      ? "bg-emerald-500/10 border-emerald-500/30 text-emerald-300 hover:bg-emerald-500/20"
                      : "bg-black/30 border-white/5 text-gray-400 hover:text-gray-200 hover:bg-white/[0.04]"
                  }`}
                >
                  <div className="flex items-center gap-1.5 min-w-0">
                    {comp.category.toLowerCase().includes("weapon") ? (
                      <Sword className="w-3.5 h-3.5 text-cyan-400 shrink-0" />
                    ) : (
                      <User className="w-3.5 h-3.5 text-[#d4b26f] shrink-0" />
                    )}
                    <span className="truncate font-medium">{comp.name}</span>
                  </div>
                  <div className="shrink-0 flex items-center ml-2">
                    {isCompLoading ? (
                      <span className="text-[10px] text-gray-500 animate-pulse">...</span>
                    ) : comp.is_active ? (
                      <span className="p-0.5 rounded bg-emerald-500 text-black">
                        <Check className="w-2.5 h-2.5 stroke-[3]" />
                      </span>
                    ) : (
                      <span className="w-3.5 h-3.5 rounded border border-gray-600 bg-black/40" />
                    )}
                  </div>
                </button>
              );
            })}
          </div>
        )}

        {/* Master Action Button */}
        {mod.is_orphaned ? (
          <button
            onClick={onRepair}
            className="w-full py-2 px-3 rounded-xl text-xs font-bold transition-all flex items-center justify-center gap-2 cursor-pointer bg-gradient-to-r from-rose-600 to-red-600 hover:from-rose-500 hover:to-red-500 text-white shadow-md shadow-red-950/40 border border-rose-500/30 active:scale-[0.98]"
          >
            <Wrench className="w-3.5 h-3.5" />
            <span>Reparar Mod</span>
          </button>
        ) : (
          <button
            onClick={onToggleActive}
            className={`w-full py-2 px-3 rounded-xl text-xs font-bold transition-all flex items-center justify-center gap-2 cursor-pointer ${
              isActive
                ? "bg-emerald-500 hover:bg-emerald-400 text-black shadow-md shadow-emerald-500/20"
                : "bg-white/[0.05] hover:bg-white/[0.1] text-gray-200 hover:text-white border border-white/10"
            }`}
          >
            <Power className={`w-3.5 h-3.5 ${isActive ? "stroke-[2.5]" : ""}`} />
            <span>
              {isActive
                ? currentCategory && currentCategory !== "ALL" && currentCategory !== mod.category
                  ? "Desactivar Pieza Vinculada"
                  : mod.components && mod.components.length > 0
                  ? "Desactivar Pack Completo"
                  : "Desactivar"
                : currentCategory && currentCategory !== "ALL" && currentCategory !== mod.category
                ? "Activar Pieza Vinculada"
                : mod.components && mod.components.length > 0
                ? "Activar Pack Completo"
                : "Activar"}
            </span>
          </button>
        )}
      </div>

      {/* Fullscreen Lightbox Modal */}
      {isLightboxOpen && imageDataUrl && (
        <div
          className="fixed inset-0 z-50 flex items-center justify-center bg-black/90 backdrop-blur-md p-4 animate-fade-in"
          onClick={() => setIsLightboxOpen(false)}
        >
          <div
            className="relative max-w-5xl max-h-[92vh] flex flex-col items-center bg-[#13151f] border border-white/10 rounded-2xl shadow-2xl p-4 overflow-hidden"
            onClick={(e) => e.stopPropagation()}
          >
            {/* Lightbox Header */}
            <div className="w-full flex items-center justify-between pb-3 border-b border-white/5 mb-3">
              <div className="flex items-center gap-2 min-w-0">
                <span className="text-[10px] font-bold px-2.5 py-1 rounded bg-[#d4b26f] text-black shrink-0">
                  {mod.category}
                </span>
                <h4 className="text-sm font-bold text-gray-100 truncate">{mod.name}</h4>
              </div>
              <button
                onClick={() => setIsLightboxOpen(false)}
                className="p-1.5 rounded-lg bg-white/5 hover:bg-white/10 text-gray-400 hover:text-white transition-colors cursor-pointer shrink-0 ml-4"
                title="Cerrar (Esc)"
              >
                <X className="w-5 h-5" />
              </button>
            </div>

            {/* High-res Image */}
            <div className="flex-1 flex items-center justify-center overflow-hidden max-h-[75vh]">
              <img
                src={imageDataUrl}
                alt={mod.name}
                className="max-h-[75vh] w-auto object-contain rounded-xl shadow-2xl border border-white/5"
              />
            </div>

            {/* Lightbox Footer */}
            <div className="w-full flex items-center justify-between pt-3 border-t border-white/5 mt-3 text-xs text-gray-400">
              <span>{mod.files.length} archivos • {sizeMb} MB</span>
              <span className="text-gray-500">
                Presiona <kbd className="px-1.5 py-0.5 rounded bg-white/10 text-gray-300 font-mono">Esc</kbd> para cerrar
              </span>
            </div>
          </div>
        </div>
      )}

      {/* Modal de Confirmación de Eliminación */}
      {showDeleteConfirm && (
        <div
          className="fixed inset-0 z-50 flex items-center justify-center bg-black/80 backdrop-blur-sm p-4 animate-fade-in"
          onClick={() => setShowDeleteConfirm(false)}
        >
          <div
            className="bg-[#161824] border border-white/15 rounded-2xl max-w-sm w-full p-5 shadow-2xl flex flex-col gap-3 animate-fade-in"
            onClick={(e) => e.stopPropagation()}
          >
            <div className="flex items-center gap-3">
              <div className="p-2.5 rounded-xl bg-rose-500/15 border border-rose-500/30 text-rose-400 shrink-0">
                <Trash2 className="w-5 h-5" />
              </div>
              <div>
                <h3 className="text-sm font-bold text-white">¿Eliminar Mod de la Biblioteca?</h3>
                <p className="text-[11px] text-gray-400">Esta acción retirará los archivos de tu catálogo.</p>
              </div>
            </div>

            <div className="p-3 rounded-xl bg-black/40 border border-white/5 text-xs text-gray-300">
              ¿Estás seguro de que deseas eliminar <strong className="text-white">"{mod.name}"</strong>?
            </div>

            <div className="flex items-center justify-end gap-2.5 mt-1">
              <button
                onClick={() => setShowDeleteConfirm(false)}
                className="px-4 py-2 rounded-xl bg-white/5 hover:bg-white/10 text-xs font-semibold text-gray-300 transition-colors cursor-pointer"
              >
                Cancelar
              </button>
              <button
                onClick={() => {
                  setShowDeleteConfirm(false);
                  onDelete();
                }}
                className="px-4 py-2 rounded-xl bg-rose-600 hover:bg-rose-500 text-xs font-bold text-white shadow-lg shadow-rose-950/40 transition-colors cursor-pointer"
              >
                Sí, Eliminar
              </button>
            </div>
          </div>
        </div>
      )}
    </div>
  );
};
