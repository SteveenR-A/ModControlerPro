use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::Arc;

use gpui_kit::RenderImage;
use image::imageops::FilterType;
use image::RgbaImage;
use smallvec::smallvec;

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

#[derive(Default)]
pub struct GpuImageCache {
    pub entries: HashMap<ImageCacheKey, ImageEntry>,
    pub in_flight: HashSet<ImageCacheKey>,
}

impl GpuImageCache {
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

    pub fn invalidate_path(&mut self, path: &str) {
        self.entries.retain(|k, _| k.path != path);
        self.in_flight.retain(|k| k.path != path);
    }

    pub fn retry(&mut self, path: &str, revision: u64) {
        let key = ImageCacheKey {
            path: path.to_string(),
            revision,
            blurred: false,
        };
        self.entries.remove(&key);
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
