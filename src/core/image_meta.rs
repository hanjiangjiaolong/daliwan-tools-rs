//! 图片信息：基础属性、EXIF（JPEG）、PNG 文本块；去除元信息（重编码）；压缩。

use std::path::Path;

#[derive(Clone, Debug)]
pub struct ImageInfo {
    pub file_name: String,
    pub file_size: u64,
    pub format: String,
    pub width: u32,
    pub height: u32,
    pub color_model: String,
    pub bit_depth: u32,
    pub has_alpha: bool,
    pub dpi: Option<(f64, f64)>,
    pub exif: Vec<(String, String)>,
    pub note: String,
}

fn exif_tag_name(tag: u16) -> Option<&'static str> {
    Some(match tag {
        0x0100 => "图像宽度",
        0x0101 => "图像高度",
        0x010e => "图像描述",
        0x010f => "制造商",
        0x0110 => "相机型号",
        0x0112 => "方向",
        0x011a => "水平分辨率",
        0x011b => "垂直分辨率",
        0x0128 => "分辨率单位",
        0x0131 => "软件",
        0x0132 => "修改时间",
        0x013b => "作者",
        0x8298 => "版权",
        0x8769 => "__exif_ifd__",
        0x8825 => "__gps_ifd__",
        0x829a => "曝光时间",
        0x829d => "光圈值",
        0x8822 => "曝光程序",
        0x8827 => "ISO 感光度",
        0x9000 => "Exif 版本",
        0x9003 => "拍摄时间",
        0x9004 => "数字化时间",
        0x9201 => "快门速度",
        0x9202 => "光圈",
        0x9209 => "闪光灯",
        0x920a => "焦距",
        0x9286 => "用户注释",
        0xa000 => "FlashPix 版本",
        0xa001 => "色彩空间",
        0xa002 => "像素 X 尺寸",
        0xa003 => "像素 Y 尺寸",
        0xa405 => "等效焦距",
        0xa406 => "场景拍摄类型",
        0xa433 => "镜头制造商",
        0xa434 => "镜头型号",
        0xa403 => "白平衡",
        _ => return None,
    })
}

fn gps_tag_name(tag: u16) -> Option<&'static str> {
    Some(match tag {
        0x0000 => "GPS 版本",
        0x0001 => "纬度参考",
        0x0002 => "纬度",
        0x0003 => "经度参考",
        0x0004 => "经度",
        0x0005 => "海拔参考",
        0x0006 => "海拔",
        0x0007 => "GPS 时间",
        0x001d => "GPS 日期",
        _ => return None,
    })
}

fn orientation_text(v: u32) -> String {
    match v {
        1 => "1（正常）".into(),
        2 => "2（水平翻转）".into(),
        3 => "3（旋转 180°）".into(),
        4 => "4（垂直翻转）".into(),
        5 => "5（顺时针 90° + 翻转）".into(),
        6 => "6（顺时针 90°）".into(),
        7 => "7（逆时针 90° + 翻转）".into(),
        8 => "8（逆时针 90°）".into(),
        other => other.to_string(),
    }
}

struct TiffReader<'a> {
    data: &'a [u8],
    le: bool,
}

impl<'a> TiffReader<'a> {
    fn u16(&self, off: usize) -> Option<u16> {
        let b = self.data.get(off..off + 2)?;
        Some(if self.le { u16::from_le_bytes([b[0], b[1]]) } else { u16::from_be_bytes([b[0], b[1]]) })
    }
    fn u32(&self, off: usize) -> Option<u32> {
        let b = self.data.get(off..off + 4)?;
        Some(if self.le {
            u32::from_le_bytes([b[0], b[1], b[2], b[3]])
        } else {
            u32::from_be_bytes([b[0], b[1], b[2], b[3]])
        })
    }
    fn i32(&self, off: usize) -> Option<i32> {
        self.u32(off).map(|v| v as i32)
    }

    fn read_value(&self, tag: u16, kind: u16, count: u32, value_off: usize) -> Option<String> {
        let size = match kind { 1 | 2 | 6 | 7 => 1, 3 | 8 => 2, 4 | 9 => 4, 5 | 10 => 8, 11 => 4, 12 => 8, _ => return None };
        let total = size * count as usize;
        let data_off = if total <= 4 { value_off } else { self.u32(value_off)? as usize };
        let bytes = self.data.get(data_off..data_off + total)?;
        let numeric = |i: usize| -> Option<f64> {
            match kind {
                1 => bytes.get(i).map(|v| *v as f64),
                3 => {
                    let b = [bytes[i], bytes[i + 1]];
                    Some(if self.le { u16::from_le_bytes(b) } else { u16::from_be_bytes(b) } as f64)
                }
                4 => {
                    let b = [bytes[i], bytes[i + 1], bytes[i + 2], bytes[i + 3]];
                    Some(if self.le { u32::from_le_bytes(b) } else { u32::from_be_bytes(b) } as f64)
                }
                5 => {
                    let n = self.u32(data_off + i)? as f64;
                    let d = self.u32(data_off + i + 4)? as f64;
                    if d == 0.0 { None } else { Some(n / d) }
                }
                9 => {
                    let n = self.i32(data_off + i)? as f64;
                    let d = self.i32(data_off + i + 4)? as f64;
                    if d == 0.0 { None } else { Some(n / d) }
                }
                10 => {
                    let n = self.i32(data_off + i)? as f64;
                    let d = self.i32(data_off + i + 4)? as f64;
                    if d == 0.0 { None } else { Some(n / d) }
                }
                _ => None,
            }
        };
        match kind {
            2 => {
                let end = bytes.iter().position(|b| *b == 0).unwrap_or(bytes.len());
                let text = String::from_utf8_lossy(&bytes[..end]).trim().to_string();
                if tag == 0x0112 { return Some(text); }
                Some(text)
            }
            3 => {
                let first = self.u16(data_off)? as u32;
                if tag == 0x0112 { return Some(orientation_text(first)); }
                if tag == 0x0128 {
                    return Some(match first { 2 => "英寸".into(), 3 => "厘米".into(), _ => first.to_string() });
                }
                if count == 1 { return Some(numeric(0)?.to_string()); }
                let vals: Vec<String> = (0..count as usize).filter_map(|i| numeric(i * size).map(|v| v.to_string())).collect();
                Some(vals.join(", "))
            }
            1 | 6 | 7 => {
                if count == 1 { return Some(bytes[0].to_string()); }
                Some("…".into())
            }
            4 | 9 => {
                if count == 1 {
                    let v = numeric(0)?;
                    if tag == 0x9209 {
                        return Some(if ((v as u32) & 1) == 1 { "已闪光".into() } else { "未闪光".into() });
                    }
                    return Some(v.to_string());
                }
                let vals: Vec<String> = (0..count as usize).filter_map(|i| numeric(i * size).map(|v| v.to_string())).collect();
                Some(vals.join(", "))
            }
            5 | 10 => {
                if tag == 0x829a || tag == 0x920a || tag == 0x9202 || tag == 0x829d || (0x0001..=0x001d).contains(&tag) {
                    // 曝光时间 / 焦距 / GPS 度分秒
                    let vals: Vec<String> = (0..count as usize).filter_map(|i| numeric(i * size).map(|v| format!("{}", (v * 10000.0).round() / 10000.0))).collect();
                    if tag == 0x829a {
                        if let Some(v) = numeric(0) {
                            if v > 0.0 && v < 1.0 { return Some(format!("1/{:.0} 秒", 1.0 / v)); }
                        }
                    }
                    return Some(vals.join(", "));
                }
                let vals: Vec<String> = (0..count as usize).filter_map(|i| numeric(i * size).map(|v| format!("{:.2}", v))).collect();
                Some(vals.join(", "))
            }
            _ => None,
        }
    }

    fn read_ifd(&self, offset: usize, is_gps: bool, out: &mut Vec<(String, String)>, sub_ifds: &mut Vec<(usize, u16)>) -> Option<()> {
        let count = self.u16(offset)? as usize;
        for i in 0..count {
            let entry = offset + 2 + i * 12;
            let tag = self.u16(entry)?;
            let kind = self.u16(entry + 2)?;
            let n = self.u32(entry + 4)?;
            let value_off = entry + 8;
            if tag == 0x8769 || tag == 0x8825 {
                if let Some(ptr) = self.u32(value_off) {
                    sub_ifds.push((ptr as usize, tag));
                }
                continue;
            }
            let name = if is_gps { gps_tag_name(tag) } else { exif_tag_name(tag) };
            if let Some(name) = name {
                if let Some(val) = self.read_value(tag, kind, n, value_off) {
                    if !val.is_empty() {
                        out.push((name.to_string(), val));
                    }
                }
            }
        }
        Some(())
    }
}

fn parse_exif_tiff(tiff: &[u8]) -> Vec<(String, String)> {
    let mut out = Vec::new();
    if tiff.len() < 8 { return out; }
    let le = match &tiff[0..2] { b"II" => true, b"MM" => false, _ => return out };
    let reader = TiffReader { data: tiff, le };
    let Some(first_ifd) = reader.u32(4) else { return out };
    let mut sub: Vec<(usize, u16)> = Vec::new();
    reader.read_ifd(first_ifd as usize, false, &mut out, &mut sub);
    let mut guard = 0;
    while let Some((ptr, kind)) = sub.pop() {
        guard += 1;
        if guard > 8 { break; }
        let mut nested = Vec::new();
        reader.read_ifd(ptr, kind == 0x8825, &mut out, &mut nested);
    }
    out
}

fn jpeg_exif(data: &[u8]) -> Vec<(String, String)> {
    let mut i = 2usize;
    while i + 4 <= data.len() {
        if data[i] != 0xFF { break; }
        let marker = data[i + 1];
        if marker == 0xDA || marker == 0xD9 { break; }
        let len = u16::from_be_bytes([data[i + 2], data[i + 3]]) as usize;
        if len < 2 { break; }
        let seg = &data[i + 4..(i + 2 + len).min(data.len())];
        if marker == 0xE1 && seg.starts_with(b"Exif\0\0") {
            return parse_exif_tiff(&seg[6..]);
        }
        i += 2 + len;
    }
    vec![]
}

fn png_text_chunks(data: &[u8]) -> (Vec<(String, String)>, Option<(f64, f64)>) {
    let mut out = Vec::new();
    let mut dpi = None;
    let mut i = 8usize;
    while i + 8 <= data.len() {
        let len = u32::from_be_bytes([data[i], data[i + 1], data[i + 2], data[i + 3]]) as usize;
        let ty = &data[i + 4..i + 8];
        let start = i + 8;
        let end = (start + len).min(data.len());
        if end < start { break; }
        let body = &data[start..end];
        match ty {
            b"tEXt" => {
                if let Some(zero) = body.iter().position(|b| *b == 0) {
                    let key = String::from_utf8_lossy(&body[..zero]).to_string();
                    let raw = &body[zero + 1..];
                    // PNG tEXt 通常为 Latin-1，这里做常见字符兜底
                    let val: String = raw.iter().map(|b| *b as char).collect();
                    out.push((key, val.trim().to_string()));
                }
            }
            b"iTXt" => {
                if let Some(zero) = body.iter().position(|b| *b == 0) {
                    let key = String::from_utf8_lossy(&body[..zero]).to_string();
                    // keyword \0 compFlag compMethod lang \0 translated \0 text
                    let rest = &body[zero + 1..];
                    if rest.len() > 2 {
                        let comp = rest[0];
                        if let Some(lang_end) = rest[2..].iter().position(|b| *b == 0) {
                            let after_lang = &rest[2 + lang_end + 1..];
                            if let Some(trans_end) = after_lang.iter().position(|b| *b == 0) {
                                let text_bytes = &after_lang[trans_end + 1..];
                                if comp == 0 {
                                    out.push((key, String::from_utf8_lossy(text_bytes).trim().replace('\n', " ")));
                                } else {
                                    use std::io::Read;
                                    let mut dec = flate2::read::ZlibDecoder::new(text_bytes);
                                    let mut s = String::new();
                                    let _ = dec.read_to_string(&mut s);
                                    if !s.is_empty() { out.push((key, s.trim().replace('\n', " "))); }
                                }
                            }
                        }
                    }
                }
            }
            b"pHYs" => {
                if body.len() >= 9 {
                    let ppu_x = u32::from_be_bytes([body[0], body[1], body[2], body[3]]);
                    let ppu_y = u32::from_be_bytes([body[4], body[5], body[6], body[7]]);
                    let unit = body[8];
                    if unit == 1 && ppu_x > 0 && ppu_y > 0 {
                        dpi = Some((ppu_x as f64 * 0.0254, ppu_y as f64 * 0.0254));
                    }
                }
            }
            b"IEND" => break,
            _ => {}
        }
        i = end + 4;
    }
    (out, dpi)
}

pub fn format_label(format: image::ImageFormat) -> &'static str {
    match format {
        image::ImageFormat::Png => "PNG",
        image::ImageFormat::Jpeg => "JPEG",
        image::ImageFormat::Gif => "GIF",
        image::ImageFormat::WebP => "WebP",
        image::ImageFormat::Bmp => "BMP",
        image::ImageFormat::Tiff => "TIFF",
        image::ImageFormat::Ico => "ICO",
        _ => "图片",
    }
}

pub fn inspect(path: &Path) -> Result<ImageInfo, String> {
    let data = std::fs::read(path).map_err(|e| format!("读取失败：{}", e))?;
    let reader = image::ImageReader::new(std::io::Cursor::new(&data))
        .with_guessed_format()
        .map_err(|e| format!("无法识别图片格式：{}", e))?;
    let format = reader.format().ok_or("无法识别图片格式")?;
    let img = reader.decode().map_err(|e| format!("图片解码失败：{}", e))?;
    let color = img.color();
    let has_alpha = color.has_alpha();
    let bit_depth = match color {
        image::ColorType::L8 | image::ColorType::La8 | image::ColorType::Rgb8 | image::ColorType::Rgba8 => 8,
        image::ColorType::L16 | image::ColorType::La16 | image::ColorType::Rgb16 | image::ColorType::Rgba16 => 16,
        image::ColorType::Rgb32F | image::ColorType::Rgba32F => 32,
        _ => 8,
    };
    let color_model = match color {
        image::ColorType::L8 | image::ColorType::L16 => "灰度",
        image::ColorType::La8 | image::ColorType::La16 => "灰度 + 透明",
        image::ColorType::Rgb8 | image::ColorType::Rgb16 => "RGB 真彩色",
        image::ColorType::Rgba8 | image::ColorType::Rgba16 => "RGBA 真彩色 + 透明",
        _ => "其它",
    };
    let mut exif = Vec::new();
    let mut dpi = None;
    let mut note = String::new();
    match format {
        image::ImageFormat::Jpeg => exif = jpeg_exif(&data),
        image::ImageFormat::Png => {
            let (texts, p) = png_text_chunks(&data);
            dpi = p;
            for (k, v) in texts {
                exif.push((format!("PNG:{}", k), v));
            }
        }
        _ => {
            note = "该格式不携带 EXIF".into();
        }
    }
    Ok(ImageInfo {
        file_name: path.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default(),
        file_size: data.len() as u64,
        format: format_label(format).to_string(),
        width: img.width(),
        height: img.height(),
        color_model: color_model.to_string(),
        bit_depth,
        has_alpha,
        dpi,
        exif,
        note,
    })
}

/// 重新编码以去除元信息（像素不变，仅丢弃元数据）。返回新文件字节与建议文件名。
pub fn strip_metadata(path: &Path) -> Result<(Vec<u8>, String), String> {
    let data = std::fs::read(path).map_err(|e| format!("读取失败：{}", e))?;
    let reader = image::ImageReader::new(std::io::Cursor::new(&data))
        .with_guessed_format()
        .map_err(|e| format!("无法识别图片格式：{}", e))?;
    let format = reader.format().ok_or("无法识别图片格式")?;
    let img = reader.decode().map_err(|e| format!("图片解码失败：{}", e))?;
    let mut out = Vec::new();
    let ext = match format {
        image::ImageFormat::Png => {
            img.write_to(&mut std::io::Cursor::new(&mut out), image::ImageFormat::Png)
                .map_err(|e| e.to_string())?;
            "png"
        }
        image::ImageFormat::Jpeg => {
            let mut enc = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 95);
            enc.encode_image(&img).map_err(|e| e.to_string())?;
            "jpg"
        }
        image::ImageFormat::WebP => {
            img.write_to(&mut std::io::Cursor::new(&mut out), image::ImageFormat::WebP)
                .map_err(|e| e.to_string())?;
            "webp"
        }
        other => return Err(format!("该格式（{}）暂不支持重新编码去除元信息", format_label(other))),
    };
    let stem = path.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| "image".into());
    Ok((out, format!("{}-clean.{}", stem, ext)))
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum CompressLevel {
    High,
    Normal,
    Compact,
    Tiny,
}

impl CompressLevel {
    pub fn key(&self) -> &'static str {
        match self { CompressLevel::High => "high", CompressLevel::Normal => "normal", CompressLevel::Compact => "compact", CompressLevel::Tiny => "tiny" }
    }
    pub fn from_key(s: &str) -> Self {
        match s { "high" => CompressLevel::High, "compact" => CompressLevel::Compact, "tiny" => CompressLevel::Tiny, _ => CompressLevel::Normal }
    }
    pub fn display(&self) -> &'static str {
        match self {
            CompressLevel::High => "高画质（90，仅重编码）",
            CompressLevel::Normal => "标准（82，最长边 2560）",
            CompressLevel::Compact => "轻量（72，最长边 1920）",
            CompressLevel::Tiny => "极限（60，最长边 1280）",
        }
    }
    fn quality(&self) -> u8 {
        match self { CompressLevel::High => 90, CompressLevel::Normal => 82, CompressLevel::Compact => 72, CompressLevel::Tiny => 60 }
    }
    fn max_edge(&self) -> Option<u32> {
        match self { CompressLevel::High => None, CompressLevel::Normal => Some(2560), CompressLevel::Compact => Some(1920), CompressLevel::Tiny => Some(1280) }
    }
}

/// 压缩图片：JPEG/PNG/WebP 输出同格式（GIF/BMP/TIFF 输出 JPEG）。返回（字节，扩展名）。
pub fn compress(path: &Path, level: CompressLevel) -> Result<(Vec<u8>, &'static str), String> {
    let data = std::fs::read(path).map_err(|e| format!("读取失败：{}", e))?;
    let reader = image::ImageReader::new(std::io::Cursor::new(&data))
        .with_guessed_format()
        .map_err(|e| format!("无法识别图片格式：{}", e))?;
    let format = reader.format().ok_or("无法识别图片格式")?;
    let mut img = reader.decode().map_err(|e| format!("图片解码失败：{}", e))?;
    if let Some(max) = level.max_edge() {
        let (w, h) = (img.width(), img.height());
        if w.max(h) > max {
            img = img.resize(max, max, image::imageops::FilterType::Lanczos3);
        }
    }
    let mut out = Vec::new();
    match format {
        image::ImageFormat::Png => {
            let rgba = img.to_rgba8();
            let (w, h) = (rgba.width(), rgba.height());
            let device = (level.max_edge().is_none(),);
            let _ = device;
            let mut enc = image::codecs::png::PngEncoder::new_with_quality(
                &mut out,
                image::codecs::png::CompressionType::Best,
                image::codecs::png::FilterType::Adaptive,
            );
            use image::ImageEncoder;
            enc.write_image(rgba.as_raw(), w, h, image::ExtendedColorType::Rgba8)
                .map_err(|e| e.to_string())?;
            Ok((out, "png"))
        }
        image::ImageFormat::WebP => {
            let rgba = img.to_rgba8();
            img.write_to(&mut std::io::Cursor::new(&mut out), image::ImageFormat::WebP)
                .map_err(|e| e.to_string())?;
            let _ = rgba;
            Ok((out, "webp"))
        }
        _ => {
            let rgb = img.to_rgb8();
            let mut enc = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, level.quality());
            enc.encode_image(&rgb).map_err(|e| e.to_string())?;
            Ok((out, if format == image::ImageFormat::Jpeg { "jpg" } else { "jpg" }))
        }
    }
}