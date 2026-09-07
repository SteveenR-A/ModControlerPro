import React, { useState, useEffect } from "react";
import {
  Check,
  Power,
  MoreVertical,
  Trash2,
  Edit3,
  AlertCircle,
  FileText,
  Shield,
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
} from "lucide-react";
import { ModItem } from "../types";
import { api } from "../lib/api";

interface ModCardProps {
  gameId: string;
  mod: ModItem;
  isActive: boolean;
  onToggleActive: () => void;
  onDelete: () => void;
  onRename: (newName: string) => void;
  onRepair?: () => void;
  onModUpdated?: () => void;
}

export const ModCard: React.FC<ModCardProps> = ({
  gameId,
  mod,
  isActive,
  onToggleActive,
  onDelete,
  onRename,
  onRepair,
  onModUpdated,
}) => {
  const [showMenu, setShowMenu] = useState(false);
  const [isEditing, setIsEditing] = useState(false);
  const [editName, setEditName] = useState(mod.name);
  const [imageDataUrl, setImageDataUrl] = useState<string | null>(null);
  const [isLoadingImage, setIsLoadingImage] = useState(false);
  const [copied, setCopied] = useState(false);

  const handleCopyName = (e?: React.MouseEvent) => {
    if (e) e.stopPropagation();
    navigator.clipboard.writeText(mod.name);
    setCopied(true);
    setTimeout(() => setCopied(false), 2000);
  };

  // Cargar imagen de vista previa si existe
  useEffect(() => {
    let isMounted = true;
    if (mod.preview_image) {
      setIsLoadingImage(true);
      api
        .getModImageDataUrl(mod.preview_image)
        .then((url) => {
          if (isMounted) {
            setImageDataUrl(url);
            setIsLoadingImage(false);
          }
        })
        .catch(() => {
          if (isMounted) {
            setImageDataUrl(null);
            setIsLoadingImage(false);
          }
        });
    } else {
      setImageDataUrl(null);
      setIsLoadingImage(false);
    }
    return () => {
      isMounted = false;
    };
  }, [mod.preview_image]);

  const handleSaveRename = (e: React.FormEvent) => {
    e.preventDefault();
    if (editName.trim() && editName !== mod.name) {
      onRename(editName.trim());
    }
    setIsEditing(false);
  };

  const handlePickCoverImage = async () => {
    setShowMenu(false);
    try {
      const selectedFile = await api.pickImageFile();
      if (selectedFile) {
        await api.setModPreviewImage(gameId, mod.category, mod.name, selectedFile);
        const url = await api.getModImageDataUrl(selectedFile);
        if (url) setImageDataUrl(url);
        if (onModUpdated) onModUpdated();
      }
    } catch (err) {
      console.error("Error al asignar imagen de portada:", err);
    }
  };

  const handlePasteImageFromClipboard = async (e?: React.MouseEvent) => {
    if (e) e.stopPropagation();
    setShowMenu(false);
    try {
      const clipboardItems = await navigator.clipboard.read();
      for (const item of clipboardItems) {
        const imageType = item.types.find((t) => t.startsWith("image/"));
        if (imageType) {
          const blob = await item.getType(imageType);
          const reader = new FileReader();
          reader.onload = async () => {
            const base64 = reader.result as string;
            setImageDataUrl(base64);
            await api.saveModPreviewBase64(gameId, mod.category, mod.name, base64);
            if (onModUpdated) onModUpdated();
          };
          reader.readAsDataURL(blob);
          return;
        }
      }
      alert("No se encontró ninguna imagen en el portapapeles. Copia una imagen o toma una captura con Win+Shift+S y vuelve a intentar.");
    } catch (err) {
      console.error("Error leyendo imagen del portapapeles:", err);
    }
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
          const reader = new FileReader();
          reader.onload = async () => {
            const base64 = reader.result as string;
            setImageDataUrl(base64);
            await api.saveModPreviewBase64(gameId, mod.category, mod.name, base64);
            if (onModUpdated) onModUpdated();
          };
          reader.readAsDataURL(blob);
          return;
        }
      }
    }
  };

  const handleRemoveCoverImage = async () => {
    setShowMenu(false);
    try {
      await api.removeModPreviewImage(gameId, mod.category, mod.name);
      setImageDataUrl(null);
      if (onModUpdated) onModUpdated();
    } catch (err) {
      console.error("Error al remover imagen:", err);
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
        {isLoadingImage ? (
          <div className="w-full h-full bg-white/[0.03] animate-pulse flex items-center justify-center">
            <span className="text-[10px] text-gray-500">Cargando imagen...</span>
          </div>
        ) : imageDataUrl ? (
          <img
            src={imageDataUrl}
            alt={mod.name}
            className="w-full h-full object-cover group-hover:scale-105 transition-transform duration-300"
          />
        ) : (
          <div className="flex flex-col items-center justify-center gap-1.5 p-4 text-center select-none">
            <div className="w-12 h-12 rounded-xl bg-white/[0.04] border border-white/10 flex items-center justify-center shadow-inner">
              {renderCategoryBadge()}
            </div>
            <span className="text-[10px] text-gray-500 font-medium">
              Mod de {mod.category}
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

        {/* Category Pill Overlaid at top-left of image */}
        <span className="absolute top-2.5 left-2.5 text-[10px] font-bold px-2 py-0.5 rounded-md bg-black/75 backdrop-blur-md text-[#d4b26f] uppercase tracking-wider border border-white/10 shadow-sm">
          {mod.category}
        </span>

        {/* Status badges overlaid top-right */}
        <div className="absolute top-2.5 right-2.5 flex items-center gap-1.5">
          {isActive && (
            <span className="text-[10px] font-bold px-2 py-0.5 rounded-full bg-emerald-500/90 text-black flex items-center gap-1 shadow-md">
              <Check className="w-3 h-3 stroke-[3]" />
              ACTIVO
            </span>
          )}

          {mod.is_adopted && (
            <span
              title="Mod adoptado de archivos preexistentes en el juego"
              className="text-[10px] font-bold px-2 py-0.5 rounded-full bg-amber-500/80 text-black flex items-center gap-1 shadow-md"
            >
              <Shield className="w-3 h-3" />
              ADOPTADO
            </span>
          )}

          {mod.is_orphaned && (
            <span
              title="Los archivos en disco no fueron encontrados"
              className="text-[10px] font-bold px-2 py-0.5 rounded-full bg-red-500/90 text-white flex items-center gap-1 shadow-md"
            >
              <AlertCircle className="w-3 h-3" />
              HUÉRFANO
            </span>
          )}

          <div className="relative">
            <button
              onClick={() => setShowMenu(!showMenu)}
              className="p-1 rounded-lg bg-black/70 hover:bg-black/90 text-gray-300 hover:text-white border border-white/10 backdrop-blur-md transition-colors cursor-pointer"
            >
              <MoreVertical className="w-3.5 h-3.5" />
            </button>

            {showMenu && (
              <div
                onMouseLeave={() => setShowMenu(false)}
                className="absolute right-0 top-full mt-1 w-52 bg-[#1c1e2d] border border-white/10 rounded-xl shadow-2xl py-1 z-30 animate-fade-in"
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
                  onClick={() => {
                    setShowMenu(false);
                    setIsEditing(true);
                  }}
                  className="w-full text-left px-3 py-1.5 text-xs text-gray-300 hover:bg-white/[0.06] flex items-center gap-2 cursor-pointer"
                >
                  <Edit3 className="w-3.5 h-3.5" />
                  <span>Renombrar</span>
                </button>

                <button
                  onClick={() => {
                    setShowMenu(false);
                    onDelete();
                  }}
                  className="w-full text-left px-3 py-1.5 text-xs text-red-400 hover:bg-red-500/10 flex items-center gap-2 cursor-pointer"
                >
                  <Trash2 className="w-3.5 h-3.5" />
                  <span>Eliminar</span>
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
            <form onSubmit={handleSaveRename} className="flex gap-2">
              <input
                type="text"
                autoFocus
                value={editName}
                onChange={(e) => setEditName(e.target.value)}
                onBlur={handleSaveRename}
                className="w-full px-2 py-1 text-xs bg-black/40 border border-[#d4b26f] rounded text-white outline-none"
              />
            </form>
          ) : (
            <div className="flex items-center justify-between gap-1.5 group/title">
              <h3
                className="text-sm font-bold text-gray-100 line-clamp-1 group-hover:text-white transition-colors select-text cursor-text flex-1"
                title={mod.name}
              >
                {mod.name}
              </h3>
              <button
                onClick={handleCopyName}
                title={copied ? "¡Nombre copiado!" : "Copiar nombre del mod"}
                className={`p-1 rounded-md transition-all cursor-pointer shrink-0 ${
                  copied
                    ? "bg-emerald-500/20 text-emerald-400 opacity-100"
                    : "opacity-0 group-hover/title:opacity-100 hover:bg-white/[0.08] text-gray-400 hover:text-gray-200"
                }`}
              >
                {copied ? <Check className="w-3.5 h-3.5 stroke-[2.5]" /> : <Copy className="w-3.5 h-3.5" />}
              </button>
            </div>
          )}

          <div className="flex items-center gap-3 mt-1.5 text-[11px] text-gray-400">
            <span className="flex items-center gap-1">
              <FileText className="w-3 h-3 text-gray-500" />
              {mod.files.length} {mod.files.length === 1 ? "archivo" : "archivos"}
            </span>
            {mod.size_bytes > 0 && <span>• {sizeMb} MB</span>}
          </div>
        </div>

        {/* Action Button */}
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
            <span>{isActive ? "Desactivar" : "Activar"}</span>
          </button>
        )}
      </div>
    </div>
  );
};
