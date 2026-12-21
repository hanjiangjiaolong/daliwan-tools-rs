//! 图片类转换：AVIF 解码、智能压缩图片。
//!
//! # 压缩策略
//! 先按 EXIF 方向摆正，再根据图像特征选择输出编码：
//! - 有透明通道 → 量化调色板 PNG；
//! - 文档扫描件（颜色少、白底多）→ 索引色 PNG，低档位进一步转 1 位黑白 PNG；
//! - 照片 / 彩色图 → JPEG（按档位设置质量与长边上限）。
//! 压缩后若体积没有变小，则删除临时输出并返回 `None`，由调用方提示「已跳过」。

use super::{Level, file_stem, parent_dir, unique_path};
use image::ImageEncoder;
use std::collections::HashMap;
use std::io::BufWriter;
use std::path::{Path, PathBuf};

pub fn avif_to_image(input: &Path, to_png: bool) -> Result<PathBuf, String> {
    let data = std::fs::read(input).map_err(|e| format!("读取 AVIF 失败：{}", e))?;
    let decoded = avif_decode::Decoder::from_avif(&data)
        .map_err(|e| format!("无法解码 AVIF：{}", e))?
        .to_image()
        .map_err(|e| format!("AVIF 解码失败：{}", e))?;
    let img = avif_to_dynamic(decoded);
    let dir = parent_dir(input);
    let stem = file_stem(input);
    if to_png {
        let out = unique_path(&dir, &format!("{}.png", stem));
        img.save(&out).map_err(|e| format!("写入 PNG 失败：{}", e))?;
        Ok(out)
    } else {
        let out = unique_path(&dir, &format!("{}.jpg", stem));
        let rgb = flatten_to_rgb(&img);
        let mut buf = Vec::new();
        let mut enc = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut buf, 92);
        enc.encode_image(&rgb).map_err(|e| format!("编码 JPG 失败：{}", e))?;
        std::fs::write(&out, buf).map_err(|e| format!("写入 JPG 失败：{}", e))?;
        Ok(out)
    }
}

fn avif_to_dynamic(img: avif_decode::Image) -> image::DynamicImage {
    use avif_decode::Image as A;
    use image::{DynamicImage, GrayImage, RgbImage, RgbaImage};
    match img {
        A::Rgb8(v) => {
            let (w, h) = (v.width() as u32, v.height() as u32);
            let bytes: Vec<u8> = v.buf().iter().flat_map(|p| [p.r, p.g, p.b]).collect();
            RgbImage::from_raw(w, h, bytes).map(DynamicImage::ImageRgb8).unwrap_or_else(|| DynamicImage::new_rgb8(w, h))
        }
        A::Rgba8(v) => {
            let (w, h) = (v.width() as u32, v.height() as u32);
            let bytes: Vec<u8> = v.buf().iter().flat_map(|p| [p.r, p.g, p.b, p.a]).collect();
            RgbaImage::from_raw(w, h, bytes).map(DynamicImage::ImageRgba8).unwrap_or_else(|| DynamicImage::new_rgba8(w, h))
        }
        A::Gray8(v) => {
            let (w, h) = (v.width() as u32, v.height() as u32);
            let bytes: Vec<u8> = v.buf().iter().map(|p| p.0).collect();
            GrayImage::from_raw(w, h, bytes).map(DynamicImage::ImageLuma8).unwrap_or_else(|| DynamicImage::new_luma8(w, h))
        }
        A::Rgb16(v) => {
            let (w, h) = (v.width() as u32, v.height() as u32);
            let bytes: Vec<u8> = v.buf().iter().flat_map(|p| [(p.r >> 8) as u8, (p.g >> 8) as u8, (p.b >> 8) as u8]).collect();
            RgbImage::from_raw(w, h, bytes).map(DynamicImage::ImageRgb8).unwrap_or_else(|| DynamicImage::new_rgb8(w, h))
        }
        A::Rgba16(v) => {
            let (w, h) = (v.width() as u32, v.height() as u32);
            let bytes: Vec<u8> = v
                .buf()
                .iter()
                .flat_map(|p| [(p.r >> 8) as u8, (p.g >> 8) as u8, (p.b >> 8) as u8, (p.a >> 8) as u8])
                .collect();
            RgbaImage::from_raw(w, h, bytes).map(DynamicImage::ImageRgba8).unwrap_or_else(|| DynamicImage::new_rgba8(w, h))
        }
        A::Gray16(v) => {
            let (w, h) = (v.width() as u32, v.height() as u32);
            let bytes: Vec<u8> = v.buf().iter().map(|p| (p.0 >> 8) as u8).collect();
            GrayImage::from_raw(w, h, bytes).map(DynamicImage::ImageLuma8).unwrap_or_else(|| DynamicImage::new_luma8(w, h))
        }
    }
}

fn flatten_to_rgb(img: &image::DynamicImage) -> image::RgbImage {
    if !img.color().has_alpha() {
        return img.to_rgb8();
    }
    let rgba = img.to_rgba8();
    let (w, h) = rgba.dimensions();
    let mut out = image::RgbImage::from_pixel(w, h, image::Rgb([255, 255, 255]));
    for (x, y, p) in rgba.enumerate_pixels() {
        let a = p[3] as u32;
        let inv = 255 - a;
        let blend = |c: u8| -> u8 { ((c as u32 * a + 255 * inv) / 255) as u8 };
        out.put_pixel(x, y, image::Rgb([blend(p[0]), blend(p[1]), blend(p[2])]));
    }
    out
}

// ---------------------------------------------------------------- 图片压缩

struct Analysis {
    transparent: bool,
    color_ratio: f64,
    white_ratio: f64,
}

pub fn compress_image_file(input: &Path, level: Level) -> Result<Option<(PathBuf, String)>, String> {
    let original_bytes = std::fs::metadata(input).map(|m| m.len()).unwrap_or(0);
    let reader = image::ImageReader::open(input)
        .map_err(|e| format!("打开图片失败：{}", e))?
        .with_guessed_format()
        .map_err(|e| format!("无法识别图片格式：{}", e))?;
    let mut img = reader.decode().map_err(|e| format!("无法读取这张图片（格式不支持或文件损坏）：{}", e))?;
    // 仅对 JPEG 读取 EXIF 方向并烘入像素，防止手机照片横躺
    if let Some(orientation) = jpeg_orientation(input) {
        img = apply_orientation(img, orientation);
    }
    let (doc_colors, jpeg_quality, max_side): (usize, u8, u32) = match level {
        Level::High => (256, 92, 4096),
        Level::Normal => (64, 82, 4096),
        Level::Small => (32, 62, 2560),
    };
    if img.width().max(img.height()) > max_side {
        img = img.resize(max_side, max_side, image::imageops::FilterType::Lanczos3);
    }
    let analysis = analyze(&img);
    let document_like = !analysis.transparent && analysis.white_ratio > 0.5;
    let pure_text = document_like && analysis.color_ratio < 0.005 && !matches!(level, Level::High);
    let too_large_for_jpeg = img.width() > 65535 || img.height() > 65535;
    let use_png = analysis.transparent || document_like || too_large_for_jpeg;
    let ext = if use_png { "png" } else { "jpg" };
    let dir = parent_dir(input);
    let target = unique_path(&dir, &format!("{}-压缩.{}", file_stem(input), ext));

    if analysis.transparent {
        save_png_best(&img, &target)?;
    } else if pure_text {
        save_binary_png(&img, &target)?;
    } else if document_like {
        save_indexed_png(&img, doc_colors, &target)?;
    } else if too_large_for_jpeg {
        save_png_best(&img, &target)?;
    } else {
        let rgb = flatten_to_rgb(&img);
        let mut buf = Vec::new();
        let mut enc = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut buf, jpeg_quality);
        enc.encode_image(&rgb).map_err(|e| format!("编码 JPG 失败：{}", e))?;
        std::fs::write(&target, &buf).map_err(|e| format!("写入压缩图片失败：{}", e))?;
    }
    let compressed = std::fs::metadata(&target).map(|m| m.len()).unwrap_or(u64::MAX);
    if compressed >= original_bytes {
        let _ = std::fs::remove_file(&target);
        return Ok(None);
    }
    let note = format!(
        "{} → {}（{}）",
        super::format_size(original_bytes),
        super::format_size(compressed),
        if analysis.transparent {
            "PNG 原样"
        } else if pure_text {
            "1 位黑白 PNG"
        } else if document_like {
            "索引色 PNG"
        } else {
            "JPEG"
        }
    );
    Ok(Some((target, note)))
}

fn analyze(img: &image::DynamicImage) -> Analysis {
    let rgba = img.to_rgba8();
    let (w, h) = rgba.dimensions();
    let total = (w as u64) * (h as u64);
    if total == 0 {
        return Analysis { transparent: false, color_ratio: 0.0, white_ratio: 0.0 };
    }
    let step = (((total / 200_000).max(1)) as usize);
    let mut transparent = false;
    let mut samples = 0u64;
    let mut color = 0u64;
    let mut white = 0u64;
    let data = rgba.as_raw();
    let mut idx = 0usize;
    for y in 0..h {
        let row = (y as usize) * (w as usize);
        let mut x = 0u32;
        while x < w {
            let p = row + (x as usize);
            let (r, g, b, a) = (data[p * 4], data[p * 4 + 1], data[p * 4 + 2], data[p * 4 + 3]);
            if a < 250 {
                transparent = true;
            }
            let maxc = r.max(g).max(b);
            let minc = r.min(g).min(b);
            if (maxc - minc) > 24 {
                color += 1;
            }
            let lum = (r as u32 * 299 + g as u32 * 587 + b as u32 * 114) / 1000;
            if lum > 240 && a > 0 {
                white += 1;
            }
            samples += 1;
            x += step as u32;
            idx += 1;
        }
        let _ = idx;
    }
    let samples = samples.max(1);
    Analysis {
        transparent,
        color_ratio: color as f64 / samples as f64,
        white_ratio: white as f64 / samples as f64,
    }
}

fn save_png_best(img: &image::DynamicImage, path: &Path) -> Result<(), String> {
    let file = std::fs::File::create(path).map_err(|e| format!("创建文件失败：{}", e))?;
    let w = BufWriter::new(file);
    let mut enc = image::codecs::png::PngEncoder::new_with_quality(
        w,
        image::codecs::png::CompressionType::Best,
        image::codecs::png::FilterType::Adaptive,
    );
    let rgba = img.to_rgba8();
    enc.write_image(&rgba, rgba.width(), rgba.height(), image::ExtendedColorType::Rgba8)
        .map_err(|e| format!("写入 PNG 失败：{}", e))
}

fn otsu_threshold(luma: &[u8]) -> u8 {
    let mut hist = [0u64; 256];
    for &v in luma {
        hist[v as usize] += 1;
    }
    let total = luma.len() as f64;
    let sum_all: f64 = hist.iter().enumerate().map(|(i, &c)| i as f64 * c as f64).sum();
    let mut sum_b = 0.0f64;
    let mut w_b = 0.0f64;
    let mut best_t = 128u8;
    let mut best_var = -1.0f64;
    for t in 0..256usize {
        w_b += hist[t] as f64;
        if w_b <= 0.0 {
            continue;
        }
        let w_f = total - w_b;
        if w_f <= 0.0 {
            break;
        }
        sum_b += t as f64 * hist[t] as f64;
        let m_b = sum_b / w_b;
        let m_f = (sum_all - sum_b) / w_f;
        let var = w_b * w_f * (m_b - m_f) * (m_b - m_f);
        if var > best_var {
            best_var = var;
            best_t = t as u8;
        }
    }
    best_t
}

/// 1 位黑白 PNG（灰度、1 bit/像素）：纯文字/扫描件最锐利、体积最小。
fn save_binary_png(img: &image::DynamicImage, path: &Path) -> Result<(), String> {
    let gray = img.to_luma8();
    let (w, h) = gray.dimensions();
    let src = gray.as_raw();
    // 白底黑字：统计时用 255-亮度 作为前景，Otsu 阈值直接作用于亮度
    let threshold = otsu_threshold(src);
    let row_bytes = (w as usize).div_ceil(8);
    let mut data = vec![0u8; row_bytes * h as usize];
    for y in 0..h as usize {
        for x in 0..w as usize {
            let lum = src[y * w as usize + x];
            let bit = if lum >= threshold { 1u8 } else { 0u8 };
            if bit == 1 {
                data[y * row_bytes + x / 8] |= 0x80 >> (x % 8);
            }
        }
    }
    let file = std::fs::File::create(path).map_err(|e| format!("创建文件失败：{}", e))?;
    let wtr = BufWriter::new(file);
    let mut encoder = png::Encoder::new(wtr, w, h);
    encoder.set_color(png::ColorType::Grayscale);
    encoder.set_depth(png::BitDepth::One);
    encoder.set_compression(png::Compression::High);
    let mut writer = encoder.write_header().map_err(|e| format!("写入 PNG 失败：{}", e))?;
    writer.write_image_data(&data).map_err(|e| format!("写入 PNG 失败：{}", e))?;
    Ok(())
}

/// 索引色 PNG：用 5-5-5 直方图 + 中位切分量化到 N 色，再通过 32768 项查找表映射下标，速度较快。
fn save_indexed_png(img: &image::DynamicImage, colors: usize, path: &Path) -> Result<(), String> {
    let rgb = img.to_rgb8();
    let (w, h) = rgb.dimensions();
    let src = rgb.as_raw();
    let pixel_count = (w as usize) * (h as usize);
    let colors = colors.clamp(2, 256);

    // 直方图（5bit/通道 = 32768 桶）
    let mut hist: HashMap<u32, (u64, u64, u64, u64)> = HashMap::new();
    // 对超大图抽样建直方图
    let step = ((pixel_count / 500_000).max(1)) as usize;
    let mut i = 0usize;
    while i < pixel_count {
        let r = src[i * 3];
        let g = src[i * 3 + 1];
        let b = src[i * 3 + 2];
        let key = (((r >> 3) as u32) << 10) | (((g >> 3) as u32) << 5) | ((b >> 3) as u32);
        let e = hist.entry(key).or_insert((0, 0, 0, 0));
        e.0 += 1;
        e.1 += r as u64;
        e.2 += g as u64;
        e.3 += b as u64;
        i += step;
    }
    #[derive(Clone)]
    struct Color {
        r: u8,
        g: u8,
        b: u8,
        count: u64,
    }
    #[derive(Clone)]
    struct Box {
        colors: Vec<Color>,
    }
    impl Box {
        fn count(&self) -> u64 {
            self.colors.iter().map(|c| c.count).sum()
        }
        fn ranges(&self) -> (u8, u8, u8) {
            let (mut r0, mut g0, mut b0) = (255u8, 255u8, 255u8);
            let (mut r1, mut g1, mut b1) = (0u8, 0u8, 0u8);
            for c in &self.colors {
                r0 = r0.min(c.r);
                r1 = r1.max(c.r);
                g0 = g0.min(c.g);
                g1 = g1.max(c.g);
                b0 = b0.min(c.b);
                b1 = b1.max(c.b);
            }
            (r1 - r0, g1 - g0, b1 - b0)
        }
    }
    let mut colors_vec: Vec<Color> = hist
        .values()
        .map(|&(cnt, sr, sg, sb)| Color {
            r: (sr / cnt) as u8,
            g: (sg / cnt) as u8,
            b: (sb / cnt) as u8,
            count: cnt,
        })
        .collect();
    if colors_vec.is_empty() {
        colors_vec.push(Color { r: 255, g: 255, b: 255, count: 1 });
    }
    let mut boxes: Vec<Box> = vec![Box { colors: colors_vec }];
    while boxes.len() < colors {
        // 选“颜色跨度 × 像素数”最大的可分割盒子
        let mut best_i = None;
        let mut best_score = 0u64;
        for (i, b) in boxes.iter().enumerate() {
            if b.colors.len() <= 1 {
                continue;
            }
            let (dr, dg, db) = b.ranges();
            let score = (dr.max(dg).max(db) as u64) * b.count();
            if score > best_score {
                best_score = score;
                best_i = Some(i);
            }
        }
        let Some(i) = best_i else { break };
        let b = boxes.remove(i);
        let (rr, rg, rb) = b.ranges();
        let channel = if rr >= rg && rr >= rb {
            0
        } else if rg >= rr && rg >= rb {
            1
        } else {
            2
        };
        let mut cs = b.colors;
        cs.sort_by_key(|c| match channel {
            0 => c.r,
            1 => c.g,
            _ => c.b,
        });
        let total: u64 = cs.iter().map(|c| c.count).sum();
        let mut acc = 0u64;
        let mut split = cs.len() / 2;
        for (j, c) in cs.iter().enumerate() {
            acc += c.count;
            if acc >= total / 2 {
                split = (j + 1).clamp(1, cs.len() - 1);
                break;
            }
        }
        if split == 0 || split >= cs.len() {
            split = cs.len() / 2;
        }
        let right = cs.split_off(split);
        let left = cs;
        boxes.push(Box { colors: left });
        boxes.push(Box { colors: right });
    }
    let mut palette: Vec<[u8; 3]> = Vec::new();
    for b in &boxes {
        let mut cnt = 0u64;
        let (mut sr, mut sg, mut sb) = (0u64, 0u64, 0u64);
        for c in &b.colors {
            cnt += c.count;
            sr += c.r as u64 * c.count;
            sg += c.g as u64 * c.count;
            sb += c.b as u64 * c.count;
        }
        if cnt > 0 {
            palette.push([(sr / cnt) as u8, (sg / cnt) as u8, (sb / cnt) as u8]);
        }
    }
    if palette.is_empty() {
        palette.push([255, 255, 255]);
    }
    // 5-5-5 查找表：最近调色板颜色
    let mut lut = vec![0u8; 32768];
    for key in 0..32768usize {
        let r = ((key >> 10) & 31) as i32 * 8 + 4;
        let g = ((key >> 5) & 31) as i32 * 8 + 4;
        let b = (key & 31) as i32 * 8 + 4;
        let mut best = 0usize;
        let mut best_d = i32::MAX;
        for (i, c) in palette.iter().enumerate() {
            let dr = r - c[0] as i32;
            let dg = g - c[1] as i32;
            let db = b - c[2] as i32;
            let d = dr * dr + dg * dg + db * db;
            if d < best_d {
                best_d = d;
                best = i;
            }
        }
        lut[key] = best as u8;
    }
    let mut indices = vec![0u8; pixel_count];
    for i in 0..pixel_count {
        let r = src[i * 3] >> 3;
        let g = src[i * 3 + 1] >> 3;
        let b = src[i * 3 + 2] >> 3;
        let key = ((r as usize) << 10) | ((g as usize) << 5) | (b as usize);
        indices[i] = lut[key];
    }
    let file = std::fs::File::create(path).map_err(|e| format!("创建文件失败：{}", e))?;
    let wtr = BufWriter::new(file);
    let mut encoder = png::Encoder::new(wtr, w, h);
    encoder.set_color(png::ColorType::Indexed);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.set_compression(png::Compression::High);
    let pal: Vec<u8> = palette.iter().flat_map(|c| [c[0], c[1], c[2]]).collect();
    encoder.set_palette(pal);
    let mut writer = encoder.write_header().map_err(|e| format!("写入 PNG 失败：{}", e))?;
    writer.write_image_data(&indices).map_err(|e| format!("写入 PNG 失败：{}", e))?;
    Ok(())
}

// ---------------------------------------------------------------- EXIF 方向

/// 从 JPEG 的 APP1/EXIF 中读取 Orientation（1..8）；读不到返回 None。
fn jpeg_orientation(path: &Path) -> Option<u8> {
    let data = std::fs::read(path).ok()?;
    if data.len() < 4 || data[0] != 0xFF || data[1] != 0xD8 {
        return None;
    }
    let mut i = 2usize;
    while i + 4 <= data.len() {
        if data[i] != 0xFF {
            break;
        }
        let marker = data[i + 1];
        if marker == 0xDA || marker == 0xD9 {
            break;
        }
        let len = u16::from_be_bytes([data[i + 2], data[i + 3]]) as usize;
        if len < 2 || i + 2 + len > data.len() {
            break;
        }
        let seg = &data[i + 4..i + 2 + len];
        if marker == 0xE1 && seg.len() > 14 && seg.starts_with(b"Exif\0\0") {
            let tiff = &seg[6..];
            if tiff.len() >= 8 {
                let le = &tiff[0..2] == b"II";
                let rd16 = |off: usize| -> u16 {
                    if le {
                        u16::from_le_bytes([tiff[off], tiff[off + 1]])
                    } else {
                        u16::from_be_bytes([tiff[off], tiff[off + 1]])
                    }
                };
                let rd32 = |off: usize| -> u32 {
                    if le {
                        u32::from_le_bytes([tiff[off], tiff[off + 1], tiff[off + 2], tiff[off + 3]])
                    } else {
                        u32::from_be_bytes([tiff[off], tiff[off + 1], tiff[off + 2], tiff[off + 3]])
                    }
                };
                if rd16(2) == 42 {
                    let ifd = rd32(4) as usize;
                    if ifd + 2 <= tiff.len() {
                        let count = rd16(ifd) as usize;
                        for k in 0..count {
                            let e = ifd + 2 + k * 12;
                            if e + 12 > tiff.len() {
                                break;
                            }
                            if rd16(e) == 0x0112 {
                                let val = rd16(e + 8);
                                if (1..=8).contains(&val) {
                                    return Some(val as u8);
                                }
                            }
                        }
                    }
                }
            }
        }
        i += 2 + len;
    }
    None
}

fn apply_orientation(img: image::DynamicImage, orientation: u8) -> image::DynamicImage {
    match orientation {
        2 => img.fliph(),
        3 => img.rotate180(),
        4 => img.flipv(),
        5 => img.rotate90().fliph(),
        6 => img.rotate90(),
        7 => img.rotate270().fliph(),
        8 => img.rotate270(),
        _ => img,
    }
}