import { useEffect, useState } from "react";
import { api } from "./api";

export function useGameImage(source?: string, appId?: number) {
  const key = JSON.stringify([source, appId]);
  const fallback = appId ? `https://cdn.cloudflare.steamstatic.com/steam/apps/${appId}/header.jpg` : null;
  const [image, setImage] = useState<{ key: string; url: string | null }>({ key, url: null });
  useEffect(() => {
    let disposed = false;
    setImage({ key, url: null });
    const load = async () => {
      try {
        const url = source
          ? /^(https?:|data:)/.test(source) ? source : await api.getModImageDataUrl(source)
          : fallback;
        if (!disposed) setImage({ key, url });
      } catch {
        if (!disposed) setImage({ key, url: fallback });
      }
    };
    void load();
    return () => { disposed = true; };
  }, [key, source, fallback]);
  return {
    url: image.key === key ? image.url : null,
    onError: () => setImage(previous => previous.key === key
      ? { key, url: previous.url === fallback ? null : fallback } : previous),
  };
}
