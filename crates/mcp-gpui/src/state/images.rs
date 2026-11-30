use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::Arc;

use gpui_kit::RenderImage;
use image::imageops::FilterType;
use image::RgbaImage;
use smallvec::smallvec;

pub const MAX_CACHED_IMAGES: usize = 160;
pub const MAX_NEXUS_CACHED_IMAGES: usize = 120;

#[derive(Debug, Clone, Copy, Hash, PartialEq, Eq, Default)]
pub enum ImageCacheBucket {
    Game,
    #[default]
    Library,
    Nexus,
}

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
    pinned: HashSet<ImageCacheKey>,
    buckets: HashMap<ImageCacheKey, ImageCacheBucket>,
    access_counter: u64,
    last_used: HashMap<ImageCacheKey, u64>,
    max_entries: usize,
    max_nexus_entries: usize,
}

impl Default for GpuImageCache {
    fn default() -> Self {
        Self {
            entries: HashMap::new(),
            in_flight: HashSet::new(),
            pinned: HashSet::new(),
            buckets: HashMap::new(),
            access_counter: 0,
            last_used: HashMap::new(),
            max_entries: MAX_CACHED_IMAGES,
            max_nexus_entries: MAX_NEXUS_CACHED_IMAGES,
        }
    }
}

impl GpuImageCache {
    pub fn with_capacity(max_entries: usize) -> Self {
        let cap = max_entries.max(1);
        Self {
            entries: HashMap::new(),
            in_flight: HashSet::new(),
            pinned: HashSet::new(),
            buckets: HashMap::new(),
            access_counter: 0,
            last_used: HashMap::new(),
            max_entries: cap,
            max_nexus_entries: cap,
        }
    }

    pub fn pin(&mut self, key: ImageCacheKey) {
        self.pinned.insert(key.clone());
        self.buckets.insert(key, ImageCacheBucket::Game);
    }

    pub fn set_bucket(&mut self, key: ImageCacheKey, bucket: ImageCacheBucket) {
        if bucket == ImageCacheBucket::Game {
            self.pinned.insert(key.clone());
        }
        self.buckets.insert(key, bucket);
    }

    fn bucket_of(&self, key: &ImageCacheKey) -> ImageCacheBucket {
        self.buckets
            .get(key)
            .copied()
            .unwrap_or(ImageCacheBucket::Library)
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

        let target_bucket = self.bucket_of(&key);
        if target_bucket == ImageCacheBucket::Game || self.pinned.contains(&key) {
            return Vec::new();
        }
        let limit = match target_bucket {
            ImageCacheBucket::Game => return Vec::new(),
            ImageCacheBucket::Library => self.max_entries,
            ImageCacheBucket::Nexus => self.max_nexus_entries,
        };

        let mut evicted = Vec::new();
        loop {
            let ready_count = self
                .entries
                .iter()
                .filter(|(k, entry)| {
                    !self.pinned.contains(*k)
                        && self.bucket_of(k) == target_bucket
                        && matches!(entry, ImageEntry::Ready(_))
                })
                .count();
            if ready_count <= limit {
                break;
            }
            let oldest_key = self
                .entries
                .iter()
                .filter(|(k, v)| {
                    *k != &key
                        && !self.pinned.contains(*k)
                        && self.bucket_of(k) == target_bucket
                        && matches!(v, ImageEntry::Ready(_))
                })
                .min_by_key(|(k, _)| self.last_used.get(*k).copied().unwrap_or(0))
                .map(|(k, _)| k.clone());
            let Some(victim) = oldest_key else {
                break;
            };
            self.last_used.remove(&victim);
            self.buckets.remove(&victim);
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
            self.buckets.remove(&key);
            if let Some(ImageEntry::Ready(img)) = self.entries.remove(&key) {
                removed.push(img);
            }
        }
        self.in_flight.retain(|k| k.path != path);
        self.pinned.retain(|k| k.path != path);
        self.buckets.retain(|k, _| k.path != path);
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
        self.buckets.remove(&key);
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
    let mut dyn_img = mcp_core::engine::images::decode_file(path).map_err(|e| e.to_string())?;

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

    #[test]
    fn gpu_image_cache_never_evicts_pinned_entries() {
        let mut cache = GpuImageCache::with_capacity(2);
        let k1 = ImageCacheKey { path: "cover.png".into(), revision: 0, blurred: false };
        let k2 = ImageCacheKey { path: "b.png".into(), revision: 0, blurred: false };
        let k3 = ImageCacheKey { path: "c.png".into(), revision: 0, blurred: false };
        let k4 = ImageCacheKey { path: "d.png".into(), revision: 0, blurred: false };

        cache.pin(k1.clone());
        assert!(cache.insert_ready(k1.clone(), make_render_image(1)).is_empty());
        assert!(cache.insert_ready(k2.clone(), make_render_image(2)).is_empty());
        assert!(cache.insert_ready(k3.clone(), make_render_image(3)).is_empty());

        let evicted = cache.insert_ready(k4.clone(), make_render_image(4));
        assert_eq!(evicted.len(), 1);
        assert!(cache.get("cover.png", 0).is_some());
        assert!(cache.get("b.png", 0).is_none());
        assert!(cache.get("c.png", 0).is_some());
        assert!(cache.get("d.png", 0).is_some());
    }

    #[test]
    fn gpu_image_cache_isolates_nexus_eviction_from_library_and_games() {
        let mut cache = GpuImageCache::with_capacity(2);
        let game = ImageCacheKey { path: "game_cover.png".into(), revision: 0, blurred: false };
        let lib1 = ImageCacheKey { path: "mod1.png".into(), revision: 0, blurred: false };
        let lib2 = ImageCacheKey { path: "mod2.png".into(), revision: 0, blurred: false };
        let nx1 = ImageCacheKey { path: "nx1.jpg".into(), revision: 0, blurred: false };
        let nx2 = ImageCacheKey { path: "nx2.jpg".into(), revision: 0, blurred: false };
        let nx3 = ImageCacheKey { path: "nx3.jpg".into(), revision: 0, blurred: false };

        cache.set_bucket(game.clone(), ImageCacheBucket::Game);
        cache.set_bucket(lib1.clone(), ImageCacheBucket::Library);
        cache.set_bucket(lib2.clone(), ImageCacheBucket::Library);
        cache.set_bucket(nx1.clone(), ImageCacheBucket::Nexus);
        cache.set_bucket(nx2.clone(), ImageCacheBucket::Nexus);
        cache.set_bucket(nx3.clone(), ImageCacheBucket::Nexus);

        assert!(cache.insert_ready(game.clone(), make_render_image(1)).is_empty());
        assert!(cache.insert_ready(lib1.clone(), make_render_image(2)).is_empty());
        assert!(cache.insert_ready(lib2.clone(), make_render_image(3)).is_empty());
        assert!(cache.insert_ready(nx1.clone(), make_render_image(4)).is_empty());
        assert!(cache.insert_ready(nx2.clone(), make_render_image(5)).is_empty());

        let evicted = cache.insert_ready(nx3.clone(), make_render_image(6));
        assert_eq!(evicted.len(), 1);
        assert!(cache.get("nx1.jpg", 0).is_none());
        assert!(cache.get("nx2.jpg", 0).is_some());
        assert!(cache.get("nx3.jpg", 0).is_some());
        assert!(cache.get("game_cover.png", 0).is_some());
        assert!(cache.get("mod1.png", 0).is_some());
        assert!(cache.get("mod2.png", 0).is_some());
    }
}
