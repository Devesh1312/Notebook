//! Image adapter implementing [`ImageProcessor`].
//!
//! Security:
//! * The format is decided by **magic bytes**, never by file name or MIME claims.
//! * Only raster formats we can decode are accepted (PNG, JPEG, GIF, WebP, BMP).
//!   SVG is rejected — it is a document that can carry script.
//! * Decoding runs under [`image::Limits`]: dimension and allocation caps stop
//!   decompression bombs. If a (huge) image exceeds them, the original is still
//!   stored ("images of any size") — only the rendition is skipped.
//! * Re-encoding renditions drops all metadata (EXIF/GPS) after applying the
//!   EXIF orientation.
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing))]

use image::{DynamicImage, ImageDecoder, ImageReader, Limits};
use notebook_app::services::{ImageMeta, ImageProcessor};
use std::io::Cursor;
use tracing::debug;

/// Largest side we will decode for renditions (~1.6 Gpx bombs are refused).
pub const MAX_DECODE_SIDE: u32 = 40_000;
/// Largest decode allocation (1 GiB).
pub const MAX_DECODE_ALLOC: u64 = 1024 * 1024 * 1024;

const SUPPORTED: &[&str] = &["image/png", "image/jpeg", "image/gif", "image/webp", "image/bmp"];

#[derive(Default)]
pub struct RasterImages;

fn limits() -> Limits {
    let mut l = Limits::default();
    l.max_image_width = Some(MAX_DECODE_SIDE);
    l.max_image_height = Some(MAX_DECODE_SIDE);
    l.max_alloc = Some(MAX_DECODE_ALLOC);
    l
}

/// Sniff the MIME type from magic bytes.
#[must_use]
pub fn sniff(bytes: &[u8]) -> Option<&'static str> {
    let kind = infer::get(bytes)?;
    SUPPORTED.iter().copied().find(|m| *m == kind.mime_type())
}

fn reader(bytes: &[u8]) -> Result<ImageReader<Cursor<&[u8]>>, String> {
    let mut r = ImageReader::new(Cursor::new(bytes)).with_guessed_format().map_err(|e| e.to_string())?;
    r.limits(limits());
    Ok(r)
}

impl ImageProcessor for RasterImages {
    fn inspect(&self, bytes: &[u8]) -> Result<ImageMeta, String> {
        let mime = sniff(bytes).ok_or("Unsupported image type. Paste PNG, JPEG, GIF, WebP or BMP images.")?;
        // Header only: cheap even for enormous images.
        let mut r = ImageReader::new(Cursor::new(bytes)).with_guessed_format().map_err(|e| e.to_string())?;
        r.no_limits(); // reading dimensions allocates nothing
        let mut decoder = r.into_decoder().map_err(|e| format!("The image is damaged: {e}"))?;
        let (w, h) = decoder.dimensions();
        if w == 0 || h == 0 {
            return Err("The image has no pixels.".into());
        }
        let rotated = decoder.orientation().is_ok_and(|o| {
            use image::metadata::Orientation::*;
            matches!(o, Rotate90 | Rotate270 | Rotate90FlipH | Rotate270FlipH)
        });
        let (width, height) = if rotated { (h, w) } else { (w, h) };
        Ok(ImageMeta { mime: mime.to_owned(), width, height })
    }

    fn downscale(&self, bytes: &[u8], meta: &ImageMeta, max_dim: u32) -> Result<Option<(String, Vec<u8>)>, String> {
        if meta.mime == "image/gif" || meta.width.max(meta.height) <= max_dim {
            return Ok(None); // animated GIFs must keep their frames; small images need no copy
        }
        let mut decoder = reader(bytes)?.into_decoder().map_err(|e| e.to_string())?;
        let orientation = decoder.orientation().map_err(|e| e.to_string())?;
        let mut img = DynamicImage::from_decoder(decoder).map_err(|e| e.to_string())?;
        img.apply_orientation(orientation);
        let small = img.resize(max_dim, max_dim, image::imageops::FilterType::CatmullRom);
        let mut out = Cursor::new(Vec::new());
        let mime = if small.color().has_alpha() {
            small.write_to(&mut out, image::ImageFormat::Png).map_err(|e| e.to_string())?;
            "image/png"
        } else {
            let rgb = DynamicImage::ImageRgb8(small.to_rgb8());
            let enc = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 85);
            rgb.write_with_encoder(enc).map_err(|e| e.to_string())?;
            "image/jpeg"
        };
        debug!(max_dim, w = small.width(), h = small.height(), bytes = out.get_ref().len(), "rendition encoded");
        Ok(Some((mime.to_owned(), out.into_inner())))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{ImageFormat, Rgb, RgbImage, Rgba, RgbaImage};

    fn encode(img: DynamicImage, fmt: ImageFormat) -> Vec<u8> {
        let mut c = Cursor::new(Vec::new());
        img.write_to(&mut c, fmt).unwrap();
        c.into_inner()
    }

    #[test]
    fn paste_png_jpeg_gif_bmp_are_recognised() {
        let rgb = DynamicImage::ImageRgb8(RgbImage::from_pixel(30, 20, Rgb([1, 2, 3])));
        for (fmt, mime) in [
            (ImageFormat::Png, "image/png"),
            (ImageFormat::Jpeg, "image/jpeg"),
            (ImageFormat::Gif, "image/gif"),
            (ImageFormat::Bmp, "image/bmp"),
        ] {
            let meta = RasterImages.inspect(&encode(rgb.clone(), fmt)).unwrap();
            assert_eq!(meta, ImageMeta { mime: mime.into(), width: 30, height: 20 }, "{fmt:?}");
        }
    }

    #[test]
    fn paste_large_image_gets_display_rendition_original_untouched() {
        let big =
            encode(DynamicImage::ImageRgb8(RgbImage::from_pixel(4000, 1000, Rgb([200, 10, 10]))), ImageFormat::Png);
        let meta = RasterImages.inspect(&big).unwrap();
        let (mime, data) = RasterImages.downscale(&big, &meta, 2048).unwrap().unwrap();
        assert_eq!(mime, "image/jpeg", "opaque images become JPEG");
        let r = image::load_from_memory(&data).unwrap();
        assert_eq!((r.width(), r.height()), (2048, 512));
    }

    #[test]
    fn paste_transparency_is_preserved_as_png() {
        let img = DynamicImage::ImageRgba8(RgbaImage::from_pixel(600, 300, Rgba([0, 0, 0, 0])));
        let bytes = encode(img, ImageFormat::Png);
        let meta = RasterImages.inspect(&bytes).unwrap();
        assert_eq!(RasterImages.downscale(&bytes, &meta, 256).unwrap().unwrap().0, "image/png");
    }

    #[test]
    fn paste_small_and_gif_images_need_no_rendition() {
        let small = encode(DynamicImage::ImageRgb8(RgbImage::new(10, 10)), ImageFormat::Png);
        let meta = RasterImages.inspect(&small).unwrap();
        assert_eq!(RasterImages.downscale(&small, &meta, 256).unwrap(), None);
        let gif = encode(DynamicImage::ImageRgb8(RgbImage::new(3000, 10)), ImageFormat::Gif);
        let meta = RasterImages.inspect(&gif).unwrap();
        assert_eq!(RasterImages.downscale(&gif, &meta, 256).unwrap(), None, "animation must survive");
    }

    #[test]
    fn sec_svg_and_non_images_are_rejected() {
        let svg = br#"<svg xmlns="http://www.w3.org/2000/svg"><script>alert(1)</script></svg>"#;
        assert!(RasterImages.inspect(svg).is_err());
        assert!(RasterImages.inspect(b"MZ\x90\x00 this is an exe").is_err());
        assert!(RasterImages.inspect(b"").is_err());
        // PNG magic followed by garbage: recognised type, but damaged.
        assert!(RasterImages.inspect(b"\x89PNG\r\n\x1a\ngarbage-garbage-garbage").is_err());
    }

    fn crc32(data: &[u8]) -> u32 {
        let mut crc = 0xFFFF_FFFFu32;
        for &b in data {
            crc ^= u32::from(b);
            for _ in 0..8 {
                crc = if crc & 1 == 1 { (crc >> 1) ^ 0xEDB8_8320 } else { crc >> 1 };
            }
        }
        !crc
    }

    /// A tiny PNG whose header claims 100 000 × 100 000 pixels (40 GB decoded).
    fn bomb() -> Vec<u8> {
        let mut png = b"\x89PNG\r\n\x1a\n".to_vec();
        let mut ihdr = b"IHDR".to_vec();
        ihdr.extend(100_000u32.to_be_bytes());
        ihdr.extend(100_000u32.to_be_bytes());
        ihdr.extend([8, 2, 0, 0, 0]);
        png.extend(13u32.to_be_bytes());
        png.extend(&ihdr);
        png.extend(crc32(&ihdr).to_be_bytes());
        // IDAT with an empty zlib stream, so the header parses like a real file.
        let idat: &[u8] = b"IDAT\x78\x9c\x03\x00\x00\x00\x00\x01";
        png.extend(8u32.to_be_bytes());
        png.extend(idat);
        png.extend(crc32(idat).to_be_bytes());
        png.extend(0u32.to_be_bytes());
        png.extend(b"IEND");
        png.extend(crc32(b"IEND").to_be_bytes());
        png
    }

    #[test]
    fn sec_decompression_bomb_is_refused_without_allocating() {
        let b = bomb();
        let meta = RasterImages.inspect(&b).unwrap(); // header is fine: original may be stored
        assert_eq!((meta.width, meta.height), (100_000, 100_000));
        assert!(RasterImages.downscale(&b, &meta, 2048).is_err(), "decode must be refused by limits");
    }
}
