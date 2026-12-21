//! 二维码解码：基于纯 Rust 的 rqrr，按原版 ZXing 的思路做多轮预处理
//! （原图 / Otsu 硬二值化 / 小图最近邻放大 / 反色 / 补白边），尽量提高糊图、
//! 小图、反色码的识别率。

use image::{GrayImage, Luma};
use rqrr::PreparedImage;

/// 解码前允许的最长边：只缩小大图，不放大。
const MAX_SIDE: u32 = 2000;
/// 小于这个边长才尝试最近邻放大重试。
const SMALL_SIDE: u32 = 400;

/// 从图片文件字节解码二维码。
pub fn decode_bytes(bytes: &[u8]) -> Result<String, String> {
    let img = image::load_from_memory(bytes).map_err(|_| "图片无法读取".to_string())?;
    let rgba = img.to_rgba8();
    decode_rgba(rgba.width(), rgba.height(), rgba.as_raw())
}

/// 从 RGBA 像素解码二维码（剪贴板位图使用）。
pub fn decode_rgba(width: u32, height: u32, rgba: &[u8]) -> Result<String, String> {
    if width == 0 || height == 0 || rgba.len() < (width as usize * height as usize * 4) {
        return Err("图片为空".to_string());
    }
    let base = flatten_on_white(width, height, rgba);
    let base = limit_side(&base, MAX_SIDE);

    // 快路径：原图直接尝试。
    if let Some(text) = try_decode_gray(&base) {
        return Ok(text);
    }

    // 补白边：有些截图把二维码紧贴边缘裁掉了静区，补一圈白边后常能恢复定位。
    let padded = pad_white(&base, 24);
    if let Some(text) = try_decode_gray(&padded) {
        return Ok(text);
    }

    // 较慢的预处理候选：Otsu 硬二值化、小图最近邻放大、反色。
    for candidate in extra_candidates(&base) {
        if let Some(text) = try_decode_gray(&candidate) {
            return Ok(text);
        }
    }
    // 反色 + 补白边组合
    if let Some(text) = try_decode_gray(&pad_white(&invert(&base), 24)) {
        return Ok(text);
    }

    Err("未在图片中识别到二维码，请确认图片清晰、未被裁切或遮挡".to_string())
}

/// 透明背景先铺白，再按与 Java 版相同的整数亮度公式转灰度。
fn flatten_on_white(width: u32, height: u32, rgba: &[u8]) -> GrayImage {
    let mut out = Vec::with_capacity((width * height) as usize);
    for px in rgba.chunks_exact(4) {
        let a = px[3] as u32;
        let blend = |c: u8| -> u32 { (c as u32 * a + 255 * (255 - a)) / 255 };
        let r = blend(px[0]);
        let g = blend(px[1]);
        let b = blend(px[2]);
        let lum = ((r * 299 + g * 587 + b * 114) / 1000).min(255) as u8;
        out.push(lum);
    }
    GrayImage::from_raw(width, height, out).unwrap_or_else(|| GrayImage::new(width, height))
}

fn limit_side(src: &GrayImage, max_side: u32) -> GrayImage {
    let (w, h) = src.dimensions();
    let side = w.max(h);
    if side <= max_side {
        return src.clone();
    }
    let factor = max_side as f32 / side as f32;
    let nw = ((w as f32 * factor).round() as u32).max(1);
    let nh = ((h as f32 * factor).round() as u32).max(1);
    image::imageops::resize(src, nw, nh, image::imageops::FilterType::Triangle)
}

fn try_decode_gray(gray: &GrayImage) -> Option<String> {
    let (w, h) = gray.dimensions();
    if w == 0 || h == 0 {
        return None;
    }
    let mut prepared = PreparedImage::prepare_from_greyscale(w as usize, h as usize, |x, y| {
        gray.get_pixel(x as u32, y as u32)[0]
    });
    let grids = prepared.detect_grids();
    for grid in grids {
        if let Ok((_meta, text)) = grid.decode() {
            if !text.trim().is_empty() {
                return Some(text);
            }
        }
    }
    None
}

fn extra_candidates(base: &GrayImage) -> Vec<GrayImage> {
    let mut list = Vec::new();
    // 1. Otsu 硬二值化：抹掉插值灰边。
    list.push(binarize(base, otsu(base)));
    // 2. 很小的码用最近邻放大，让模块重新变成多个像素（不插值）。
    let side = base.width().max(base.height());
    if side < SMALL_SIDE {
        for factor in 2..=3u32 {
            if side.saturating_mul(factor) <= MAX_SIDE {
                let (w, h) = base.dimensions();
                list.push(image::imageops::resize(base, w * factor, h * factor, image::imageops::FilterType::Nearest));
            }
        }
    }
    // 3. 反色（浅色码深色底）。
    list.push(invert(base));
    list
}

fn otsu(src: &GrayImage) -> u8 {
    let mut hist = [0u64; 256];
    let mut sum = 0u64;
    let total = (src.width() * src.height()) as u64;
    for p in src.pixels() {
        let l = p[0] as usize;
        hist[l] += 1;
        sum += l as u64;
    }
    let mut background = 0u64;
    let mut background_sum = 0u64;
    let mut best_var = -1.0f64;
    let mut best_t = 128u8;
    for t in 0..256usize {
        background += hist[t];
        if background == 0 {
            continue;
        }
        let foreground = total - background;
        if foreground == 0 {
            break;
        }
        background_sum += t as u64 * hist[t];
        let mean_bg = background_sum as f64 / background as f64;
        let mean_fg = (sum - background_sum) as f64 / foreground as f64;
        let delta = mean_bg - mean_fg;
        let var = background as f64 * foreground as f64 * delta * delta;
        if var > best_var {
            best_var = var;
            best_t = t as u8;
        }
    }
    best_t
}

fn binarize(src: &GrayImage, threshold: u8) -> GrayImage {
    let (w, h) = src.dimensions();
    let data: Vec<u8> = src.pixels().map(|p| if p[0] < threshold { 0 } else { 255 }).collect();
    GrayImage::from_raw(w, h, data).unwrap_or_else(|| GrayImage::new(w, h))
}

fn invert(src: &GrayImage) -> GrayImage {
    let (w, h) = src.dimensions();
    let data: Vec<u8> = src.pixels().map(|p| 255 - p[0]).collect();
    GrayImage::from_raw(w, h, data).unwrap_or_else(|| GrayImage::new(w, h))
}

fn pad_white(src: &GrayImage, pad: u32) -> GrayImage {
    let (w, h) = src.dimensions();
    let mut out = GrayImage::from_pixel(w + pad * 2, h + pad * 2, Luma([255u8]));
    image::imageops::replace(&mut out, src, pad as i64, pad as i64);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{ImageFormat, Rgba, RgbaImage};
    use qrcode::{EcLevel, QrCode};

    fn make_qr_png(text: &str, module: u32, invert: bool) -> Vec<u8> {
        let code = QrCode::with_error_correction_level(text.as_bytes(), EcLevel::M).unwrap();
        let w = code.width() as u32;
        let quiet = 4u32;
        let total = (w + quiet * 2) * module;
        let (fg, bg) = if invert { (Rgba([255, 255, 255, 255]), Rgba([17, 18, 22, 255])) } else { (Rgba([17, 18, 22, 255]), Rgba([255, 255, 255, 255])) };
        let mut img = RgbaImage::from_pixel(total, total, bg);
        for y in 0..w {
            for x in 0..w {
                if code[(x as usize, y as usize)] == qrcode::Color::Dark {
                    for dy in 0..module {
                        for dx in 0..module {
                            img.put_pixel((x + quiet) * module + dx, (y + quiet) * module + dy, fg);
                        }
                    }
                }
            }
        }
        let mut out = std::io::Cursor::new(Vec::new());
        image::DynamicImage::ImageRgba8(img).write_to(&mut out, ImageFormat::Png).unwrap();
        out.into_inner()
    }

    #[test]
    fn decodes_generated_qr_png() {
        let png = make_qr_png("https://example.com/大力丸?x=1", 8, false);
        assert_eq!(decode_bytes(&png).unwrap(), "https://example.com/大力丸?x=1");
    }

    #[test]
    fn decodes_inverted_and_small_qr() {
        let png = make_qr_png("invert-test-123", 4, true);
        assert_eq!(decode_bytes(&png).unwrap(), "invert-test-123");
        let png2 = make_qr_png("tiny-qr-42", 2, false);
        assert_eq!(decode_bytes(&png2).unwrap(), "tiny-qr-42");
    }

    #[test]
    fn decodes_transparent_background_png() {
        let png = make_qr_png("transparent-ok", 6, false);
        let img = image::load_from_memory(&png).unwrap().to_rgba8();
        // 把白色背景改成完全透明，验证铺白底逻辑
        let mut changed = img.clone();
        for p in changed.pixels_mut() {
            if p[0] > 200 && p[1] > 200 && p[2] > 200 {
                p[3] = 0;
            }
        }
        let mut out = std::io::Cursor::new(Vec::new());
        image::DynamicImage::ImageRgba8(changed).write_to(&mut out, ImageFormat::Png).unwrap();
        assert_eq!(decode_bytes(out.get_ref()).unwrap(), "transparent-ok");
    }

    #[test]
    fn blank_image_reports_not_found(){
        let img = RgbaImage::from_pixel(64, 64, Rgba([255, 255, 255, 255]));
        let err = decode_rgba(64, 64, img.as_raw()).unwrap_err();
        assert!(err.contains("未在图片中识别到二维码"), "unexpected: {err}");
    }
}