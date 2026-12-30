use base64::{Engine, engine::general_purpose::STANDARD};
use image::{
    AnimationDecoder, DynamicImage, GrayImage, ImageDecoder, ImageFormat, ImageReader,
    Limits, RgbaImage, codecs::{gif::GifDecoder, png::PngDecoder, webp::WebPDecoder},
    imageops::{self, FilterType},
};
use std::{
    io::{self, BufReader, Cursor},
    path::Path,
    sync::{Arc, OnceLock},
};
use tokio::sync::Semaphore;

pub(crate) const REJECT_REASON: &str = "检测到二维码，本站禁止上传含二维码的文件";
const DECODE_LIMIT: &str = "qr_image_decode_limit";
const INVALID_IMAGE: &str = "qr_image_decode_failed";
const MAX_EDGE: u32 = 8192;
const MAX_PIXELS: u64 = 24_000_000;
const MAX_ENCODED_BYTES: u64 = 64 * 1024 * 1024;
const MAX_ANIMATED_PIXELS: u64 = 48_000_000;
const MAX_FRAMES: usize = 256;
static WORKERS: OnceLock<Arc<Semaphore>> = OnceLock::new();

async fn run<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, &'static str> + Send + 'static,
) -> Result<T, &'static str> {
    let permit = WORKERS.get_or_init(|| Arc::new(Semaphore::new(2))).clone()
        .acquire_owned().await.map_err(|_| "qr_worker_unavailable")?;
    tokio::task::spawn_blocking(move || {
        let _permit = permit;
        work()
    }).await.map_err(|_| "qr_worker_unavailable")?
}

/// Inspect original pixels before a thumbnail can erase small modules.
/// None means the format is handled by the moderation renderer instead.
pub(super) async fn original_image(path: &Path) -> Result<Option<bool>, &'static str> {
    let path = path.to_owned();
    run(move || inspect_original(&path)).await
}

fn inspect_original(path: &Path) -> Result<Option<bool>, &'static str> {
    let input = ImageReader::open(path).map_err(|_| INVALID_IMAGE)?
        .with_guessed_format().map_err(|_| INVALID_IMAGE)?;
    let Some(format @ (ImageFormat::Png | ImageFormat::Jpeg | ImageFormat::WebP |
        ImageFormat::Gif | ImageFormat::Bmp | ImageFormat::Ico)) = input.format() else {
        return Ok(None);
    };
    let reader = input.into_inner();
    if reader.get_ref().metadata().map_err(|_| INVALID_IMAGE)?.len() > MAX_ENCODED_BYTES {
        return Err(DECODE_LIMIT);
    }
    scan_raster(reader, format).map(Some)
}

fn limits() -> Limits {
    let mut limits = Limits::default();
    limits.max_image_width = Some(MAX_EDGE);
    limits.max_image_height = Some(MAX_EDGE);
    limits.max_alloc = Some(128 * 1024 * 1024);
    limits
}

fn decode_error(error: image::ImageError) -> &'static str {
    if matches!(error, image::ImageError::Limits(_)) { DECODE_LIMIT } else { INVALID_IMAGE }
}

fn check_dimensions((width, height): (u32, u32)) -> Result<u64, &'static str> {
    let pixels = u64::from(width) * u64::from(height);
    if pixels == 0 || pixels > MAX_PIXELS || width.max(height) > MAX_EDGE {
        return Err(DECODE_LIMIT);
    }
    Ok(pixels)
}

fn scan_raster<R: io::BufRead + io::Seek>(reader: R, format: ImageFormat) -> Result<bool, &'static str> {
    let mut reader = ImageReader::with_format(reader, format);
    reader.limits(limits());
    match format {
        ImageFormat::Png => {
            let decoder = PngDecoder::with_limits(reader.into_inner(), limits()).map_err(decode_error)?;
            check_dimensions(decoder.dimensions())?;
            if decoder.is_apng().map_err(decode_error)? {
                return scan_animation(decoder.apng().map_err(decode_error)?.into_frames());
            }
            scan_still(decoder)
        }
        ImageFormat::WebP => {
            let mut decoder = WebPDecoder::new(reader.into_inner()).map_err(decode_error)?;
            decoder.set_limits(limits()).map_err(decode_error)?;
            check_dimensions(decoder.dimensions())?;
            if decoder.has_animation() {
                return scan_animation(decoder.into_frames());
            }
            scan_still(decoder)
        }
        ImageFormat::Gif => {
            let mut decoder = GifDecoder::new(reader.into_inner()).map_err(decode_error)?;
            decoder.set_limits(limits()).map_err(decode_error)?;
            check_dimensions(decoder.dimensions())?;
            scan_animation(decoder.into_frames())
        }
        _ => {
            let decoder = reader.into_decoder().map_err(decode_error)?;
            check_dimensions(decoder.dimensions())?;
            scan_still(decoder)
        }
    }
}

fn scan_still(decoder: impl ImageDecoder) -> Result<bool, &'static str> {
    let decoded = DynamicImage::from_decoder(decoder).map_err(decode_error)?;
    Ok(contains_qr(&decoded.into_rgba8()))
}

fn scan_animation(frames: image::Frames<'_>) -> Result<bool, &'static str> {
    let mut work = 0;
    for (index, frame) in frames.enumerate() {
        let frame = frame.map_err(decode_error)?;
        work += check_dimensions(frame.buffer().dimensions())?;
        if index >= MAX_FRAMES || work > MAX_ANIMATED_PIXELS { return Err(DECODE_LIMIT); }
        if contains_qr(frame.buffer()) { return Ok(true); }
    }
    if work == 0 { return Err(INVALID_IMAGE); }
    Ok(false)
}

pub(super) async fn derivatives(images: &[String]) -> Result<bool, &'static str> {
    if images.is_empty() { return Ok(false); }
    let images = images.to_owned();
    run(move || {
        for uri in images {
            let (header, payload) = uri.split_once(',').ok_or(INVALID_IMAGE)?;
            let format = match header {
                "data:image/jpeg;base64" => ImageFormat::Jpeg,
                "data:image/png;base64" => ImageFormat::Png,
                _ => return Err(INVALID_IMAGE),
            };
            let bytes = STANDARD.decode(payload).map_err(|_| INVALID_IMAGE)?;
            if scan_raster(BufReader::new(Cursor::new(bytes)), format)? { return Ok(true); }
        }
        Ok(false)
    }).await
}

pub(super) fn contains_qr(image: &RgbaImage) -> bool {
    let gray = GrayImage::from_fn(image.width(), image.height(), |x, y| {
        let [r, g, b, a] = image.get_pixel(x, y).0.map(u32::from);
        let luminance = (299 * r + 587 * g + 114 * b) / 1000;
        image::Luma([((luminance * a + 255 * (255 - a)) / 255) as u8])
    });
    let (width, height) = gray.dimensions();
    const TILE: u32 = 1600;
    if width.max(height) <= TILE {
        return detect(&gray);
    }
    if detect(&imageops::thumbnail(&gray, TILE, TILE)) { return true; }
    // Overlap adjoining tiles so a small QR across a boundary is still visible.
    for y in (0..height).step_by(1200) {
        for x in (0..width).step_by(1200) {
            let tile = imageops::crop_imm(&gray, x, y, TILE.min(width - x), TILE.min(height - y)).to_image();
            if detect(&tile) { return true; }
        }
    }
    false
}

fn detect(gray: &GrayImage) -> bool {
    if gray.width().min(gray.height()) < 21 { return false; }
    let upscaled;
    let gray = if gray.width().max(gray.height()) < 180 {
        upscaled = imageops::resize(gray, gray.width() * 3, gray.height() * 3, FilterType::Nearest);
        &upscaled
    } else { gray };
    const BORDER: usize = 8;
    let width = gray.width() as usize;
    let height = gray.height() as usize;
    [false, true].into_iter().any(|invert| {
        let mut prepared = rqrr::PreparedImage::prepare_from_greyscale(
            width + 2 * BORDER, height + 2 * BORDER, |x, y| {
                if !(BORDER..width + BORDER).contains(&x) || !(BORDER..height + BORDER).contains(&y) {
                    return 255;
                }
                let luma = gray.get_pixel((x - BORDER) as u32, (y - BORDER) as u32).0[0];
                if invert { 255 - luma } else { luma }
            },
        );
        // Validate the QR data and error correction, then discard all payload bytes.
        prepared.detect_grids().iter().any(|grid| grid.decode_to(io::sink()).is_ok())
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{Frame, Rgba, codecs::gif::GifEncoder};

    // Harmless fixture generated with qrencode from "rustpan moderation test".
    const QR: [&str; 25] = [
        "1111111001001111001111111",
        "1000001010011111001000001",
        "1011101011111001001011101",
        "1011101001110000001011101",
        "1011101010000111101011101",
        "1000001011010111101000001",
        "1111111010101010101111111",
        "0000000011001001100000000",
        "1101001100100111101110110",
        "1001000110110110111001001",
        "1110011001100100010011111",
        "1000010010000111111000010",
        "0001111100001100011001011",
        "0110110000111000011100101",
        "1010011101101010001000101",
        "0111110111001111010100011",
        "1101111001010000111111101",
        "0000000011000101100011011",
        "1111111010100111101010111",
        "1000001000010010100010101",
        "1011101000011110111110001",
        "1011101010011111100111000",
        "1011101001111100000111001",
        "1000001010011110110100000",
        "1111111011011011111100011",
    ];

    fn fixture() -> RgbaImage {
        RgbaImage::from_fn(33, 33, |x, y| {
            let dark = (4..29).contains(&x) && (4..29).contains(&y)
                && QR[(y - 4) as usize].as_bytes()[(x - 4) as usize] == b'1';
            if dark { Rgba([0, 0, 0, 255]) } else { Rgba([255; 4]) }
        })
    }

    #[test]
    fn verifies_qr_symbol_and_checks_non_initial_animation_frame() {
        let qr = fixture();
        let blank = RgbaImage::from_pixel(33, 33, Rgba([255; 4]));
        assert!(contains_qr(&qr));
        assert!(contains_qr(&imageops::crop_imm(&qr, 4, 4, 25, 25).to_image()));
        assert!(!contains_qr(&blank));
        let inverted = RgbaImage::from_fn(33, 33, |x, y| {
            let gray = 255 - qr.get_pixel(x, y).0[0];
            Rgba([gray, gray, gray, 255])
        });
        assert!(contains_qr(&inverted));
        let mut gif = Vec::new();
        GifEncoder::new(&mut gif).encode_frames([Frame::new(blank), Frame::new(qr)]).unwrap();
        assert!(scan_raster(Cursor::new(gif), ImageFormat::Gif).unwrap());
    }
}
