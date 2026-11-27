use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::Arc;

use gpui_kit::RenderImage;
use image::imageops::FilterType;
use image::RgbaImage;
use smallvec::smallvec;

pub const MAX_CACHED_IMAGES: usize = 160;

#[derive(Debug, Clone, Hash, PartialEq, Eq)]
pub struct ImageCacheKey {
    pub path: String,
    pub revision: u64,
    pub blurred: bool,
}

#[derive(Debug, Clone)]
pub enum ImageEntry {
    Loading,
    Ready(Arc<RenderImage>),
    Failed(String),
}

pub struct GpuImageCache {
    pub entries: HashMap<ImageCacheKey, ImageEntry>,
    pub in_flight: HashSet<ImageCacheKey>,
    access_counter: u64,
    last_used: HashMap<ImageCacheKey, u64>,
    max_entries: usize,
}

impl Default for GpuImageCache {
    fn default() -> Self {
        Self::with_capacity(MAX_CACHED_IMAGES)
    }
}

impl GpuImageCache {
    pub fn with_capacity(max_entries: usize) -> Self {
        Self {
            entries: HashMap::new(),
            in_flight: HashSet::new(),
            access_counter: 0,
            last_used: HashMap::new(),
            max_entries: max_entries.max(1),
        }
    }

    pub fn get(&self, path: &str, revision: u64) -> Option<&ImageEntry> {
        self.get_variant(path, revision, false)
    }

    pub fn get_blurred(&self, path: &str, revision: u64) -> Option<&ImageEntry> {
        self.get_variant(path, revision, true)
    }

    pub fn get_variant(&self, path: &str, revision: u64, blurred: bool) -> Option<&ImageEntry> {
        self.entries.get(&ImageCacheKey {
            path: path.to_string(),
            revision,
            blurred,
        })
    }

    pub fn touch(&mut self, key: &ImageCacheKey) {
        if self.entries.contains_key(key) {
            self.access_counter = self.access_counter.wrapping_add(1);
            self.last_used.insert(key.clone(), self.access_counter);
        }
    }

    pub fn insert_ready(
        &mut self,
        key: ImageCacheKey,
        img: Arc<RenderImage>,
    ) -> Vec<Arc<RenderImage>> {
        self.access_counter = self.access_counter.wrapping_add(1);
        let tick = self.access_counter;
        self.entries.insert(key.clone(), ImageEntry::Ready(img));
        self.last_used.insert(key.clone(), tick);

        let mut evicted = Vec::new();
        loop {
            let ready_count = self
                .entries
                .values()
                .filter(|entry| matches!(entry, ImageEntry::Ready(_)))
                .count();
            if ready_count <= self.max_entries {
                break;
            }
            let oldest_key = self
                .entries
                .iter()
                .filter(|(k, v)| *k != &key && matches!(v, ImageEntry::Ready(_)))
                .min_by_key(|(k, _)| self.last_used.get(*k).copied().unwrap_or(0))
                .map(|(k, _)| k.clone());
            let Some(victim) = oldest_key else {
                break;
            };
            self.last_used.remove(&victim);
            if let Some(ImageEntry::Ready(old_img)) = self.entries.remove(&victim) {
                evicted.push(old_img);
            }
        }
        evicted
    }

    pub fn invalidate_path(&mut self, path: &str) -> Vec<Arc<RenderImage>> {
        let keys: Vec<ImageCacheKey> = self
            .entries
            .keys()
            .filter(|k| k.path == path)
            .cloned()
            .collect();
        let mut removed = Vec::new();
        for key in keys {
            self.last_used.remove(&key);
            if let Some(ImageEntry::Ready(img)) = self.entries.remove(&key) {
                removed.push(img);
            }
        }
        self.in_flight.retain(|k| k.path != path);
        removed
    }

    pub fn retry(&mut self, path: &str, revision: u64) {
        let key = ImageCacheKey {
            path: path.to_string(),
            revision,
            blurred: false,
        };
        self.entries.remove(&key);
        self.last_used.remove(&key);
        self.in_flight.remove(&key);
    }
}

/// Comprueba que la imagen tenga al menos 64x64 px para usarse como miniatura nítida.
pub fn is_thumbnail_image_usable(img: &RenderImage) -> bool {
    let size = img.size(0);
    size.width.0 >= 64 && size.height.0 >= 64
}

/// Decodes a local image file (PNG/JPEG/WebP/GIF/BMP) via `mcp-core` validation and converts RGBA -> BGRA
/// for GPUI's `RenderImage` without base64/data-url overhead.
pub fn decode_local_image_blocking(path: &Path) -> Result<Arc<RenderImage>, String> {
    decode_image_variant_blocking(path, None)
}

/// Decodifica una cabecera local pre-desenfocada para fondos contextuales suaves.
pub fn decode_blurred_image_blocking(path: &Path, sigma: f32) -> Result<Arc<RenderImage>, String> {
    decode_image_variant_blocking(path, Some(sigma))
}

fn decode_image_variant_blocking(
    path: &Path,
    blur_sigma: Option<f32>,
) -> Result<Arc<RenderImage>, String> {
    let bytes = mcp_core::engine::images::read(path).map_err(|e| e.to_string())?;
    let mut dyn_img = image::load_from_memory(&bytes)
        .map_err(|e| format!("No se pudo decodificar la imagen: {e}"))?;

    if let Some(sigma) = blur_sigma {
        if dyn_img.width() > 640 {
            let target_h = ((dyn_img.height() as f32) * (640.0 / dyn_img.width() as f32))
                .round()
                .max(1.0) as u32;
            dyn_img = dyn_img.resize(640, target_h, FilterType::Triangle);
        }
        let blurred = image::imageops::blur(&dyn_img.to_rgba8(), sigma.max(1.0));
        dyn_img = image::DynamicImage::ImageRgba8(blurred);
    }

    let mut rgba: RgbaImage = dyn_img.into_rgba8();
    // GPUI expects BGRA premultiplied/straight pixel order in Frame::new
    for pixel in rgba.pixels_mut() {
        pixel.0.swap(0, 2);
    }
    let frame = image::Frame::new(rgba);
    Ok(Arc::new(RenderImage::new(smallvec![frame])))
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{ImageBuffer, Rgba};

    fn make_render_image(seed: u8) -> Arc<RenderImage> {
        let mut rgba: ImageBuffer<Rgba<u8>, Vec<u8>> =
            ImageBuffer::from_pixel(2, 2, Rgba([seed, 0, 0, 255]));
        for p in rgba.pixels_mut() {
            p.0.swap(0, 2);
        }
        Arc::new(RenderImage::new(smallvec![image::Frame::new(rgba)]))
    }

    #[test]
    fn gpu_image_cache_evicts_lru_and_returns_dropped_images() {
        let mut cache = GpuImageCache::with_capacity(2);
        let k1 = ImageCacheKey { path: "a.png".into(), revision: 0, blurred: false };
        let k2 = ImageCacheKey { path: "b.png".into(), revision: 0, blurred: false };
        let k3 = ImageCacheKey { path: "c.png".into(), revision: 0, blurred: false };

        assert!(cache.insert_ready(k1.clone(), make_render_image(1)).is_empty());
        assert!(cache.insert_ready(k2.clone(), make_render_image(2)).is_empty());
        // Touch k1 so k2 becomes least recently used
        cache.touch(&k1);

        let evicted = cache.insert_ready(k3.clone(), make_render_image(3));
        assert_eq!(evicted.len(), 1);
        assert!(cache.get("a.png", 0).is_some());
        assert!(cache.get("b.png", 0).is_none());
        assert!(cache.get("c.png", 0).is_some());

        let invalidated = cache.invalidate_path("a.png");
        assert_eq!(invalidated.len(), 1);
        assert!(cache.get("a.png", 0).is_none());
    }
}
