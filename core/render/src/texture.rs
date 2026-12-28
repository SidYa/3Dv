// Texture images for the loaders: decoding, finding the file a model refers
// to, and scaling it down to what the thumbnail can show.
//
// A 256-pixel thumbnail never samples a 4096-pixel texture at its full
// size, so images are reduced right at decode time: JPEGs through the
// decoder's DCT scaling (an 8x smaller decode is ~20x faster), everything
// else by resampling. Each file is decoded once per model, and all of a
// model's images are decoded in parallel once the loader is done.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use crate::scene::{Image, Scene};

/// What happens to a texture that cannot be shown: the map is dropped and
/// the material shows its own colour. (three's TextureLoader would hand out
/// a texture that never receives an image, which WebGL samples as black: a
/// model whose texture files are missing became a black silhouette. The
/// viewer drops such maps too, see dropFailedTextures in loaders.ts.)
/// GLTFLoader is the one loader with a KTX2 (Basis Universal) decoder, so
/// `Skip` sources may be KTX2 and `Drop` ones may not.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Missing {
    Drop,
    Skip,
}

enum Source {
    File(PathBuf),
    Bytes(Vec<u8>),
}

/// An image slot handed out to a loader, decoded later by `finish`.
struct Pending {
    image: usize,
    source: Source,
    tga: bool,
    missing: Missing,
}

pub struct Textures {
    /// Model directory, the base of relative texture paths.
    base: PathBuf,
    max_size: u32,
    by_path: HashMap<(PathBuf, bool, bool), Option<usize>>,
    by_key: HashMap<String, Option<usize>>,
    pending: Vec<Pending>,
    /// Record references instead of decoding (Textures::references).
    references: bool,
}

impl Textures {
    pub fn new(model: &Path, max_size: u32) -> Textures {
        Textures {
            base: model.parent().map(Path::to_path_buf).unwrap_or_default(),
            max_size: max_size.max(16),
            by_path: HashMap::new(),
            by_key: HashMap::new(),
            pending: Vec::new(),
            references: false,
        }
    }

    /// For the viewer: textures are not decoded; each one becomes a
    /// placeholder image whose reference lands in Scene::image_references,
    /// and three.js loads it at full size the way it always does.
    pub fn references(model: &Path) -> Textures {
        Textures { references: true, ..Textures::new(model, 16) }
    }

    /// A texture referenced from the model by a path relative to it, loaded
    /// the way three's TextureLoader would: only formats a browser decodes
    /// (plus TGA where the loader brings TGALoader, `tga`); none when that
    /// fails.
    pub fn load(&mut self, scene: &mut Scene, reference: &str, tga: bool) -> Option<usize> {
        self.load_with(scene, reference, tga, Missing::Drop)
    }

    pub fn load_with(&mut self, scene: &mut Scene, reference: &str, tga: bool, missing: Missing) -> Option<usize> {
        if self.references {
            let key = format!("ref:{reference}");
            if let Some(cached) = self.by_key.get(&key) {
                return *cached;
            }
            let image = scene.add_image(Image { width: 1, height: 1, rgba: vec![0, 0, 0, 255] });
            scene.image_references.insert(image, reference.to_string());
            self.by_key.insert(key, Some(image));
            return Some(image);
        }
        // No file: no map (see Missing).
        let Some(path) = self.resolve(reference) else { return None };
        let key = (path.clone(), tga, missing == Missing::Drop);
        if let Some(cached) = self.by_path.get(&key) {
            return *cached;
        }
        let image = self.defer(scene, Source::File(path), tga, missing);
        self.by_path.insert(key, Some(image));
        Some(image)
    }

    /// A texture whose bytes live inside the model (glTF buffer views, FBX
    /// embedded content). `key` identifies it for the cache.
    pub fn load_bytes(&mut self, scene: &mut Scene, key: &str, bytes: &[u8], missing: Missing) -> Option<usize> {
        if let Some(cached) = self.by_key.get(key) {
            return *cached;
        }
        let image = self.defer(scene, Source::Bytes(bytes.to_vec()), false, missing);
        self.by_key.insert(key.to_string(), Some(image));
        Some(image)
    }

    fn defer(&mut self, scene: &mut Scene, source: Source, tga: bool, missing: Missing) -> usize {
        let image = scene.add_image(Image { width: 1, height: 1, rgba: vec![0, 0, 0, 255] });
        self.pending.push(Pending { image, source, tga, missing });
        image
    }

    /// Decodes every image the loader asked for, on all cores. A failed
    /// image is removed from the materials that use it (see Missing).
    pub fn finish(&mut self, scene: &mut Scene) {
        let pending = std::mem::take(&mut self.pending);
        if pending.is_empty() {
            return;
        }
        let max_size = self.max_size;
        let threads = std::thread::available_parallelism().map_or(4, |n| n.get()).min(pending.len()).max(1);
        let next = std::sync::atomic::AtomicUsize::new(0);
        let results: Vec<(usize, Option<Image>)> = std::thread::scope(|scope| {
            let workers: Vec<_> = (0..threads)
                .map(|_| {
                    scope.spawn(|| {
                        let mut out = Vec::new();
                        loop {
                            let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                            let Some(p) = pending.get(i) else { break };
                            let decoded = std::panic::catch_unwind(|| match &p.source {
                                Source::File(path) => std::fs::read(path).ok().and_then(|bytes| decode_like_browser(&bytes, path, p.tga, p.missing == Missing::Skip, max_size)),
                                Source::Bytes(bytes) => decode_like_browser(bytes, Path::new(""), false, p.missing == Missing::Skip, max_size),
                            })
                            .ok()
                            .flatten();
                            out.push((i, decoded));
                        }
                        out
                    })
                })
                .collect();
            workers.into_iter().flat_map(|w| w.join().unwrap_or_default()).collect()
        });
        let mut dropped = Vec::new();
        for (i, decoded) in results {
            let p = &pending[i];
            match decoded {
                Some(img) => scene.images[p.image] = img,
                None => dropped.push(p.image),
            }
        }
        if !dropped.is_empty() {
            for m in scene.materials.iter_mut() {
                for slot in [&mut m.map, &mut m.emissive_map, &mut m.metal_rough_map, &mut m.normal_map, &mut m.bump_map, &mut m.ao_map, &mut m.alpha_map, &mut m.specular_map, &mut m.transmission_map, &mut m.thickness_map] {
                    if slot.is_some_and(|t| dropped.contains(&t.image)) {
                        *slot = None;
                    }
                }
            }
        }
    }

    /// The file three requests: `<model dir>/<reference>`. The WebView turns
    /// backslashes into slashes and the asset protocol percent-decodes the
    /// path, so both spellings are tried.
    pub fn resolve(&self, reference: &str) -> Option<PathBuf> {
        let reference = reference.trim();
        if reference.is_empty() {
            return None;
        }
        let normalized = reference.replace('\\', "/");
        let decoded = percent_decode(&normalized);
        let spellings = [normalized.as_str(), decoded.as_str()];
        let found = spellings
            .into_iter()
            .filter(|r| !r.starts_with("//") || self.on_base_share(r))
            .map(|r| self.base.join(r.trim_start_matches("./")))
            .find(|c| self.same_share(c) && c.is_file());
        if found.is_some() {
            return found;
        }
        // An absolute path that is refused or is not there (FBX files keep
        // the paths of the machine they were exported on): the file of that
        // name next to the model.
        let found = spellings
            .into_iter()
            .filter(|r| is_absolute_reference(r))
            .filter_map(|r| r.rsplit('/').next().filter(|name| !name.is_empty() && *name != "." && *name != ".." && !name.contains(':')))
            .map(|name| self.base.join(name))
            .find(|c| c.is_file());
        found
    }

    /// The same question for a reference spelled `//server/share/...`,
    /// answered on the text, whatever the platform makes of such a path.
    fn on_base_share(&self, reference: &str) -> bool {
        use std::path::Prefix;
        let mut parts = reference.trim_start_matches('/').split('/');
        let (Some(server), Some(share)) = (parts.next(), parts.next()) else { return false };
        match path_prefix(&self.base) {
            Some(Prefix::UNC(s, h)) | Some(Prefix::VerbatimUNC(s, h)) => s.eq_ignore_ascii_case(server) && h.eq_ignore_ascii_case(share),
            _ => false,
        }
    }

    /// May a model in `base` make this path be opened? A path on a network
    /// share or in a device namespace (`\\server\share`, `\\.\`, `\\?\`)
    /// only when the model's own directory is on that same share or device:
    /// merely looking at such a path makes Windows connect and authenticate
    /// to whatever server the model names. Local drives are not restricted.
    fn same_share(&self, path: &Path) -> bool {
        use std::path::Prefix;
        fn share(p: Prefix<'_>) -> Option<(std::ffi::OsString, std::ffi::OsString)> {
            match p {
                Prefix::UNC(server, share) | Prefix::VerbatimUNC(server, share) => Some((server.to_ascii_lowercase(), share.to_ascii_lowercase())),
                _ => None,
            }
        }
        match path_prefix(path) {
            None | Some(Prefix::Disk(_)) | Some(Prefix::VerbatimDisk(_)) => true,
            Some(p) => match path_prefix(&self.base) {
                Some(b) => match (share(p), share(b)) {
                    (Some(p), Some(b)) => p == b,
                    (None, None) => p == b,
                    _ => false,
                },
                None => false,
            },
        }
    }
}

fn path_prefix(path: &Path) -> Option<std::path::Prefix<'_>> {
    match path.components().next() {
        Some(std::path::Component::Prefix(p)) => Some(p.kind()),
        _ => None,
    }
}

/// `/...`, `//server/...` or `C:...` (backslashes already turned into
/// slashes).
fn is_absolute_reference(reference: &str) -> bool {
    let b = reference.as_bytes();
    reference.starts_with('/') || (b.len() >= 2 && b[0].is_ascii_alphabetic() && b[1] == b':')
}

/// Decodes an image if a browser would: PNG, JPEG, GIF, BMP and WebP by
/// their signatures, TGA only when `tga` is set (by extension, it has no
/// signature), KTX2 only when `ktx2` is set (GLTFLoader's KTX2Loader).
fn decode_like_browser(bytes: &[u8], path: &Path, tga: bool, ktx2: bool, max_size: u32) -> Option<Image> {
    if ktx2 && bytes.starts_with(&KTX2_MAGIC) {
        return decode_ktx2(bytes, max_size);
    }
    let browser = bytes.starts_with(&[0x89, b'P', b'N', b'G'])
        || bytes.starts_with(&[0xFF, 0xD8, 0xFF])
        || bytes.starts_with(b"GIF8")
        || bytes.starts_with(b"BM")
        || (bytes.len() > 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP");
    if browser {
        return decode(bytes, max_size);
    }
    let is_tga = path.extension().and_then(|e| e.to_str()).is_some_and(|e| e.eq_ignore_ascii_case("tga"));
    if tga && is_tga {
        let img = load_image(bytes, Some(image::ImageFormat::Tga))?;
        return Some(scaled(img, max_size));
    }
    None
}

const KTX2_MAGIC: [u8; 12] = [0xAB, 0x4B, 0x54, 0x58, 0x20, 0x32, 0x30, 0xBB, 0x0D, 0x0A, 0x1A, 0x0A];

/// The largest image decoded at its full size before scaling: 8192 x 8192,
/// 256 MB as RGBA8.
const MAX_DECODED_PIXELS: u64 = 8192 * 8192;
/// The longest side of an image handed to the `image` decoders (what a GPU
/// takes as a texture), and the memory one decode may allocate.
const MAX_IMAGE_SIDE: u32 = 16384;
const MAX_IMAGE_ALLOC: u64 = 512 * 1024 * 1024;

/// `image::load_from_memory` with explicit limits; `format` None guesses it
/// from the signature.
fn load_image(bytes: &[u8], format: Option<image::ImageFormat>) -> Option<image::DynamicImage> {
    let mut reader = match format {
        Some(format) => image::ImageReader::with_format(std::io::Cursor::new(bytes), format),
        None => image::ImageReader::new(std::io::Cursor::new(bytes)).with_guessed_format().ok()?,
    };
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(MAX_IMAGE_SIDE);
    limits.max_image_height = Some(MAX_IMAGE_SIDE);
    limits.max_alloc = Some(MAX_IMAGE_ALLOC);
    reader.limits(limits);
    let img = reader.decode().ok()?;
    (img.width() > 0 && img.height() > 0).then_some(img)
}

/// KTX2 with Basis Universal (ETC1S or UASTC) content, transcoded to RGBA8
/// from the first mip level that fits `max_size`, so a 4K texture costs a
/// 512-pixel transcode.
fn decode_ktx2(bytes: &[u8], max_size: u32) -> Option<Image> {
    let transcoder = basisu::Transcoder::new(bytes).ok()?;
    let levels = transcoder.level_count();
    let mut level = 0;
    while level + 1 < levels {
        let info = transcoder.image_level_info(level).ok()?;
        if info.width.max(info.height) <= max_size {
            break;
        }
        level += 1;
    }
    let info = transcoder.image_level_info(level).ok()?;
    let (w, h) = (info.width, info.height);
    // The smallest level may still be far larger than `max_size` (a file
    // with a single level): beyond the budget it is not transcoded at all.
    let pixels = (w as u64).checked_mul(h as u64)?;
    if w == 0 || h == 0 || pixels > MAX_DECODED_PIXELS {
        return None;
    }
    let len = usize::try_from(pixels.checked_mul(4)?).ok()?;
    let rgba = transcoder.transcode(level, basisu::TargetFormat::Rgba32, basisu::DecodeFlags::NONE).ok()?;
    if rgba.len() < len {
        return None;
    }
    let buffer = image::RgbaImage::from_raw(w, h, rgba[..len].to_vec())?;
    Some(scaled(image::DynamicImage::ImageRgba8(buffer), max_size))
}

fn scaled(img: image::DynamicImage, max_size: u32) -> Image {
    let img = if img.width() > max_size || img.height() > max_size { img.resize(max_size, max_size, image::imageops::FilterType::Triangle) } else { img };
    let rgba = img.to_rgba8();
    let (width, height) = rgba.dimensions();
    Image { width, height, rgba: rgba.into_raw() }
}

fn percent_decode(s: &str) -> String {
    if !s.contains('%') {
        return s.to_string();
    }
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            // On bytes: the two characters after a '%' need not be ASCII,
            // and a string cannot be sliced inside a character. Anything
            // but two hex digits leaves the '%' as it is.
            let hex = |b: u8| (b as char).to_digit(16);
            if let (Some(high), Some(low)) = (hex(bytes[i + 1]), hex(bytes[i + 2])) {
                out.push((high * 16 + low) as u8);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Decodes any supported image and scales it so neither side exceeds
/// `max_size`.
pub fn decode(bytes: &[u8], max_size: u32) -> Option<Image> {
    let is_jpeg = bytes.len() > 3 && bytes[0] == 0xFF && bytes[1] == 0xD8 && bytes[2] == 0xFF;
    if is_jpeg {
        if let Some(img) = decode_jpeg(bytes, max_size) {
            return Some(img);
        }
    }
    let img = load_image(bytes, None)?;
    let img = if img.width() > max_size || img.height() > max_size {
        img.resize(max_size, max_size, image::imageops::FilterType::Triangle)
    } else {
        img
    };
    let rgba = img.to_rgba8();
    let (width, height) = rgba.dimensions();
    if width == 0 || height == 0 {
        return None;
    }
    Some(Image { width, height, rgba: rgba.into_raw() })
}

/// JPEG through DCT scaling: the decoder emits the smallest of 1/1, 1/2,
/// 1/4 or 1/8 that still covers the requested size.
fn decode_jpeg(bytes: &[u8], max_size: u32) -> Option<Image> {
    let mut decoder = jpeg_decoder::Decoder::new(bytes);
    decoder.read_info().ok()?;
    let info = decoder.info()?;
    let (w, h) = (info.width as u32, info.height as u32);
    if w == 0 || h == 0 {
        return None;
    }
    let scale = (max_size as f32 / w.max(h) as f32).min(1.0);
    let req_w = ((w as f32 * scale).ceil() as u16).max(1);
    let req_h = ((h as f32 * scale).ceil() as u16).max(1);
    let (out_w, out_h) = decoder.scale(req_w, req_h).ok()?;
    let pixels = decoder.decode().ok()?;
    let info = decoder.info()?;
    let (out_w, out_h) = (out_w as u32, out_h as u32);
    let count = (out_w * out_h) as usize;
    let mut rgba = Vec::with_capacity(count * 4);
    match info.pixel_format {
        jpeg_decoder::PixelFormat::RGB24 => {
            for px in pixels.chunks_exact(3).take(count) {
                rgba.extend_from_slice(&[px[0], px[1], px[2], 255]);
            }
        }
        jpeg_decoder::PixelFormat::L8 => {
            for &l in pixels.iter().take(count) {
                rgba.extend_from_slice(&[l, l, l, 255]);
            }
        }
        jpeg_decoder::PixelFormat::L16 => {
            for px in pixels.chunks_exact(2).take(count) {
                let l = px[0];
                rgba.extend_from_slice(&[l, l, l, 255]);
            }
        }
        jpeg_decoder::PixelFormat::CMYK32 => {
            for px in pixels.chunks_exact(4).take(count) {
                let k = 255 - px[3] as u32;
                let conv = |c: u8| ((255 - c as u32) * k / 255) as u8;
                rgba.extend_from_slice(&[conv(px[0]), conv(px[1]), conv(px[2]), 255]);
            }
        }
    }
    if rgba.len() != count * 4 {
        return None;
    }
    let img = Image { width: out_w, height: out_h, rgba };
    if out_w > max_size || out_h > max_size {
        let buffer = image::RgbaImage::from_raw(out_w, out_h, img.rgba)?;
        let resized = image::DynamicImage::ImageRgba8(buffer).resize(max_size, max_size, image::imageops::FilterType::Triangle);
        let rgba = resized.to_rgba8();
        let (width, height) = rgba.dimensions();
        return Some(Image { width, height, rgba: rgba.into_raw() });
    }
    Some(img)
}

/// The mip chain the GPU samples from, as WebGL's generateMipmap would
/// build it: 2x2 box filtering, in linear light for sRGB images.
pub fn mip_chain(image: &Image, srgb: bool) -> Vec<(u32, u32, Vec<u8>)> {
    let mut levels = vec![(image.width, image.height, image.rgba.clone())];
    if image.width == 0 || image.height == 0 {
        return levels;
    }
    let to_lin: Vec<f32> = (0..256).map(|i| crate::scene::srgb_to_linear(i as f32 / 255.0)).collect();
    loop {
        let (w, h, ref data) = *levels.last().unwrap();
        if w == 1 && h == 1 {
            break;
        }
        let (nw, nh) = ((w / 2).max(1), (h / 2).max(1));
        let mut out = vec![0u8; (nw * nh * 4) as usize];
        for y in 0..nh {
            for x in 0..nw {
                let mut acc = [0f32; 4];
                let mut n = 0.0;
                for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                    let sx = (x * 2 + dx).min(w - 1);
                    let sy = (y * 2 + dy).min(h - 1);
                    let i = ((sy * w + sx) * 4) as usize;
                    for c in 0..4 {
                        let v = data[i + c];
                        acc[c] += if srgb && c < 3 { to_lin[v as usize] } else { v as f32 / 255.0 };
                    }
                    n += 1.0;
                }
                let o = ((y * nw + x) * 4) as usize;
                for c in 0..4 {
                    let v = acc[c] / n;
                    let v = if srgb && c < 3 { linear_to_srgb(v) } else { v };
                    out[o + c] = (v * 255.0 + 0.5).clamp(0.0, 255.0) as u8;
                }
            }
        }
        levels.push((nw, nh, out));
    }
    levels
}

fn linear_to_srgb(c: f32) -> f32 {
    if c < 0.0031308 {
        c * 12.92
    } else {
        1.055 * c.powf(0.41666) - 0.055
    }
}
