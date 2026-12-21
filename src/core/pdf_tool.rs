//! PDF 工具：页面信息、按页拆分、合并、图片转 PDF（基于 lopdf）。

use lopdf::{Dictionary, Document, Object, ObjectId, Stream};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug)]
pub struct PdfInfo {
    pub pages: usize,
    pub version: String,
    pub encrypted: bool,
    pub file_size: u64,
}

pub fn info(path: &Path) -> Result<PdfInfo, String> {
    let meta = std::fs::metadata(path).map_err(|e| format!("读取失败：{}", e))?;
    let doc = Document::load(path).map_err(|e| format!("不是合法的 PDF：{}", e))?;
    Ok(PdfInfo {
        pages: doc.get_pages().len(),
        version: doc.version.clone(),
        encrypted: doc.is_encrypted(),
        file_size: meta.len(),
    })
}

/// 解析页码表达式，如 "1-3, 5, 8-10"；返回 1 起始的页码列表。
pub fn parse_page_spec(spec: &str, total: usize) -> Result<Vec<u32>, String> {
    let mut pages: Vec<u32> = Vec::new();
    let trimmed = spec.trim();
    if trimmed.is_empty() {
        return Err("请填写页码范围，例如 1-3,5".into());
    }
    for part in trimmed.split([',', '，', ';', '；']) {
        let p = part.trim();
        if p.is_empty() { continue; }
        if let Some(idx) = p.find(['-', '~', '—']) {
            let a: u32 = p[..idx].trim().parse().map_err(|_| format!("无法识别页码：{}", p))?;
            let b: u32 = p[idx + 1..].trim().parse().map_err(|_| format!("无法识别页码：{}", p))?;
            if a == 0 || b == 0 || a > b {
                return Err(format!("页码范围不正确：{}", p));
            }
            if b as usize > total {
                return Err(format!("页码 {} 超出文档总页数 {}", b, total));
            }
            for n in a..=b {
                if !pages.contains(&n) { pages.push(n); }
            }
        } else {
            let n: u32 = p.parse().map_err(|_| format!("无法识别页码：{}", p))?;
            if n == 0 || n as usize > total {
                return Err(format!("页码 {} 超出文档总页数 {}", n, total));
            }
            if !pages.contains(&n) { pages.push(n); }
        }
    }
    if pages.is_empty() {
        return Err("没有可提取的页码".into());
    }
    Ok(pages)
}

struct Copier<'a> {
    src: &'a Document,
    dst: Document,
    map: HashMap<ObjectId, ObjectId>,
    pages_root: ObjectId,
}

impl<'a> Copier<'a> {
    fn copy_value(&mut self, obj: &Object) -> Object {
        match obj {
            Object::Reference(id) => {
                let new_id = self.copy_ref(*id);
                Object::Reference(new_id)
            }
            Object::Array(items) => Object::Array(items.iter().map(|o| self.copy_value(o)).collect()),
            Object::Dictionary(d) => Object::Dictionary(self.copy_dict(d)),
            Object::Stream(s) => {
                let dict = self.copy_dict(&s.dict);
                Object::Stream(Stream::new(dict, s.content.clone()))
            }
            other => other.clone(),
        }
    }

    fn copy_dict(&mut self, d: &Dictionary) -> Dictionary {
        let mut out = Dictionary::new();
        for (k, v) in d.iter() {
            out.set(k.clone(), self.copy_value(v));
        }
        out
    }

    fn copy_ref(&mut self, id: ObjectId) -> ObjectId {
        if let Some(mapped) = self.map.get(&id) {
            return *mapped;
        }
        let new_id = self.dst.add_object(Object::Null);
        self.map.insert(id, new_id);
        let copied = match self.src.get_object(id) {
            Ok(obj) => self.copy_value(obj),
            Err(_) => Object::Null,
        };
        self.dst.objects.insert(new_id, copied);
        new_id
    }

    fn inherited(&self, page_dict: &Dictionary, key: &[u8]) -> Option<Object> {
        if let Ok(v) = page_dict.get(key) {
            return Some(v.clone());
        }
        let mut cur = page_dict.clone();
        for _ in 0..32 {
            let parent = match cur.get(b"Parent") {
                Ok(Object::Reference(pid)) => self.src.get_dictionary(*pid).ok()?,
                _ => return None,
            };
            if let Ok(v) = parent.get(key) {
                return Some(v.clone());
            }
            cur = parent.clone();
        }
        None
    }

    fn add_page(&mut self, page_id: ObjectId) {
        let page_dict = match self.src.get_dictionary(page_id) {
            Ok(d) => d.clone(),
            Err(_) => return,
        };
        let mut new_page = Dictionary::new();
        for (k, v) in page_dict.iter() {
            if k.as_slice() == b"Parent" {
                continue;
            }
            new_page.set(k.clone(), self.copy_value(v));
        }
        new_page.set("Parent", Object::Reference(self.pages_root));
        for key in [b"Resources".as_slice(), b"MediaBox", b"Rotate"] {
            if !new_page.has(key) {
                if let Some(v) = self.inherited(&page_dict, key) {
                    new_page.set(key.to_vec(), self.copy_value(&v));
                }
            }
        }
        if !new_page.has(b"CropBox".as_slice()) {
            if let Some(v) = self.inherited(&page_dict, b"CropBox") {
                new_page.set("CropBox", self.copy_value(&v));
            }
        }
        let new_page_id = self.dst.add_object(Object::Dictionary(new_page));
        match self.dst.objects.get_mut(&self.pages_root) {
            Some(Object::Array(kids)) => kids.push(Object::Reference(new_page_id)),
            _ => {}
        }
    }

    fn finish(mut self) -> Result<Document, String> {
        let count = match self.dst.objects.get(&self.pages_root) {
            Some(Object::Array(kids)) => kids.len() as i64,
            _ => 0,
        };
        let mut pages_dict = Dictionary::new();
        pages_dict.set("Type", Object::Name(b"Pages".to_vec()));
        pages_dict.set("Count", Object::Integer(count));
        let kids = match self.dst.objects.get(&self.pages_root) {
            Some(Object::Array(kids)) => kids.clone(),
            _ => vec![],
        };
        pages_dict.set("Kids", Object::Array(kids));
        self.dst.objects.insert(self.pages_root, Object::Dictionary(pages_dict));
        let mut catalog = Dictionary::new();
        catalog.set("Type", Object::Name(b"Catalog".to_vec()));
        catalog.set("Pages", Object::Reference(self.pages_root));
        let catalog_id = self.dst.add_object(Object::Dictionary(catalog));
        self.dst.trailer.set("Root", Object::Reference(catalog_id));
        Ok(self.dst)
    }
}

/// 从源文档提取指定页（1 起始）生成一份新的 PDF 字节。
pub fn extract_pages(src: &Document, pages: &[u32]) -> Result<Vec<u8>, String> {
    let page_map = src.get_pages();
    let mut dst = Document::with_version("1.5");
    let pages_root = dst.add_object(Object::Null);
    let mut copier = Copier { src, dst: Document::with_version("1.5"), map: HashMap::new(), pages_root };
    for n in pages {
        if let Some(id) = page_map.get(n) {
            copier.add_page(*id);
        }
    }
    let mut doc = copier.finish()?;
    let mut out = Vec::new();
    doc.save_to(&mut out).map_err(|e| format!("写入 PDF 失败：{}", e))?;
    Ok(out)
}

fn unique_path(dir: &Path, stem: &str, suffix: &str, ext: &str) -> PathBuf {
    let mut candidate = dir.join(format!("{}_{}.{}", stem, suffix, ext));
    let mut i = 2;
    while candidate.exists() {
        candidate = dir.join(format!("{}_{}_{}.{}", stem, suffix, i, ext));
        i += 1;
    }
    candidate
}

pub struct SplitOutput {
    pub page_spec: String,
    pub pages: usize,
    pub path: PathBuf,
}

/// 拆分：每个逗号分段输出一个文件（同一目录，原文件名_页码.pdf）。
pub fn split(path: &Path, spec: &str) -> Result<Vec<SplitOutput>, String> {
    let doc = Document::load(path).map_err(|e| format!("不是合法的 PDF：{}", e))?;
    let total = doc.get_pages().len();
    let spec_parts: Vec<String> = spec.split([',', '，', ';', '；']).map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect();
    let dir = path.parent().unwrap_or(Path::new("."));
    let stem = path.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| "document".into());
    let mut outputs = Vec::new();
    if spec_parts.is_empty() {
        // 与原版一致：页码范围留空则每页拆成一个文件，命名为 原文件名_p1.pdf、_p2.pdf…
        if total == 0 {
            return Err("PDF 中没有页面".into());
        }
        for n in 1..=total {
            let pages = vec![n as u32];
            let bytes = extract_pages(&doc, &pages)?;
            let out_path = unique_path(dir, &stem, &format!("p{}", n), "pdf");
            std::fs::write(&out_path, bytes).map_err(|e| format!("写入失败：{}", e))?;
            outputs.push(SplitOutput { page_spec: format!("{}", n), pages: 1, path: out_path });
        }
        return Ok(outputs);
    }
    for part in spec_parts {
        let pages = parse_page_spec(&part, total)?;
        let bytes = extract_pages(&doc, &pages)?;
        let label = part.replace(['-', '~', '—'], "-");
        let out_path = unique_path(dir, &stem, &label, "pdf");
        std::fs::write(&out_path, bytes).map_err(|e| format!("写入失败：{}", e))?;
        outputs.push(SplitOutput { page_spec: part, pages: pages.len(), path: out_path });
    }
    Ok(outputs)
}

/// 合并多个 PDF 为一个新文件。
pub fn merge(paths: &[PathBuf], out_path: &Path) -> Result<usize, String> {
    if paths.is_empty() {
        return Err("请先添加要合并的 PDF 文件".into());
    }
    let mut total_pages = 0usize;
    let mut dst = Document::with_version("1.5");
    let pages_root = dst.add_object(Object::Null);
    for p in paths {
        let src = Document::load(p).map_err(|e| format!("{}：不是合法的 PDF（{}）", p.display(), e))?;
        let page_map = src.get_pages();
        let list: Vec<ObjectId> = page_map.into_values().collect();
        total_pages += list.len();
        let mut copier = Copier { src: &src, dst, map: HashMap::new(), pages_root };
        for id in list {
            copier.add_page(id);
        }
        dst = copier.dst;
    }
    let mut copier = Copier { src: &Document::new(), dst, map: HashMap::new(), pages_root };
    let mut doc = copier.finish()?;
    let bytes = {
        let mut out = Vec::new();
        doc.save_to(&mut out).map_err(|e| format!("写入 PDF 失败：{}", e))?;
        out
    };
    std::fs::write(out_path, bytes).map_err(|e| format!("写入失败：{}", e))?;
    Ok(total_pages)
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum PageFit {
    ImageSize,
    A4,
    A4Landscape,
}

impl PageFit {
    pub fn display(&self) -> &'static str {
        match self {
            PageFit::ImageSize => "页面 = 图片尺寸",
            PageFit::A4 => "A4 纵向（自动缩放居中）",
            PageFit::A4Landscape => "A4 横向（自动缩放居中）",
        }
    }
}

/// 图片转 PDF：每张图片一页。
pub fn images_to_pdf(paths: &[PathBuf], out_path: &Path, fit: PageFit) -> Result<usize, String> {
    if paths.is_empty() {
        return Err("请先添加图片".into());
    }
    let mut doc = Document::with_version("1.5");
    let pages_root = doc.add_object(Object::Null);
    let mut page_ids: Vec<ObjectId> = Vec::new();
    for p in paths {
        let data = std::fs::read(p).map_err(|e| format!("{}：读取失败（{}）", p.display(), e))?;
        let (w, h, jpeg_bytes) = encode_for_pdf(&data, p)?;
        // 图像 XObject
        let mut img_dict = Dictionary::new();
        img_dict.set("Type", Object::Name(b"XObject".to_vec()));
        img_dict.set("Subtype", Object::Name(b"Image".to_vec()));
        img_dict.set("Width", Object::Integer(w as i64));
        img_dict.set("Height", Object::Integer(h as i64));
        img_dict.set("ColorSpace", Object::Name(b"DeviceRGB".to_vec()));
        img_dict.set("BitsPerComponent", Object::Integer(8));
        img_dict.set("Filter", Object::Name(b"DCTDecode".to_vec()));
        img_dict.set("Length", Object::Integer(jpeg_bytes.len() as i64));
        let img_id = doc.add_object(Object::Stream(Stream::new(img_dict, jpeg_bytes)));

        let (page_w, page_h, draw_w, draw_h, x, y) = match fit {
            PageFit::ImageSize => (w as f32, h as f32, w as f32, h as f32, 0.0f32, 0.0f32),
            PageFit::A4 => {
                let (pw, ph) = (595.28f32, 841.89f32);
                let scale = (pw / w as f32).min(ph / h as f32);
                let (dw, dh) = (w as f32 * scale, h as f32 * scale);
                (pw, ph, dw, dh, (pw - dw) / 2.0, (ph - dh) / 2.0)
            }
            PageFit::A4Landscape => {
                let (pw, ph) = (841.89f32, 595.28f32);
                let scale = (pw / w as f32).min(ph / h as f32);
                let (dw, dh) = (w as f32 * scale, h as f32 * scale);
                (pw, ph, dw, dh, (pw - dw) / 2.0, (ph - dh) / 2.0)
            }
        };
        let content = format!("q {:.2} 0 0 {:.2} {:.2} {:.2} cm /Im0 Do Q", draw_w, draw_h, x, y);
        let content_id = doc.add_object(Object::Stream(Stream::new(Dictionary::new(), content.into_bytes())));

        let mut resources = Dictionary::new();
        let mut xobjects = Dictionary::new();
        xobjects.set("Im0", Object::Reference(img_id));
        resources.set("XObject", Object::Dictionary(xobjects));

        let mut page_dict = Dictionary::new();
        page_dict.set("Type", Object::Name(b"Page".to_vec()));
        page_dict.set("Parent", Object::Reference(pages_root));
        page_dict.set(
            "MediaBox",
            Object::Array(vec![
                Object::Real(0.0),
                Object::Real(0.0),
                Object::Real(page_w),
                Object::Real(page_h),
            ]),
        );
        page_dict.set("Resources", Object::Dictionary(resources));
        page_dict.set("Contents", Object::Reference(content_id));
        let page_id = doc.add_object(Object::Dictionary(page_dict));
        page_ids.push(page_id);
    }
    let kids: Vec<Object> = page_ids.iter().map(|id| Object::Reference(*id)).collect();
    let mut pages = Dictionary::new();
    pages.set("Type", Object::Name(b"Pages".to_vec()));
    pages.set("Count", Object::Integer(page_ids.len() as i64));
    pages.set("Kids", Object::Array(kids));
    doc.objects.insert(pages_root, Object::Dictionary(pages));
    let mut catalog = Dictionary::new();
    catalog.set("Type", Object::Name(b"Catalog".to_vec()));
    catalog.set("Pages", Object::Reference(pages_root));
    let catalog_id = doc.add_object(Object::Dictionary(catalog));
    doc.trailer.set("Root", Object::Reference(catalog_id));
    let mut out = Vec::new();
    doc.save_to(&mut out).map_err(|e| format!("写入 PDF 失败：{}", e))?;
    std::fs::write(out_path, out).map_err(|e| format!("写入失败：{}", e))?;
    Ok(page_ids.len())
}

/// 把任意图片重编码为 RGB JPEG（PDF 用 DCTDecode 直接内嵌）。
fn encode_for_pdf(data: &[u8], path: &Path) -> Result<(u32, u32, Vec<u8>), String> {
    let reader = image::ImageReader::new(std::io::Cursor::new(data))
        .with_guessed_format()
        .map_err(|e| format!("{}：无法识别图片格式（{}）", path.display(), e))?;
    let format = reader.format();
    let img = reader.decode().map_err(|e| format!("{}：图片解码失败（{}）", path.display(), e))?;
    let (w, h) = (img.width(), img.height());
    // JPEG 且色彩空间为 RGB/灰度时可直接内嵌，避免二次压缩
    if format == Some(image::ImageFormat::Jpeg)
        && matches!(img.color(), image::ColorType::Rgb8 | image::ColorType::L8)
    {
        // 灰度 JPEG 需 DeviceGray 色彩空间，这里为简化统一转 RGB
        if matches!(img.color(), image::ColorType::Rgb8) {
            return Ok((w, h, data.to_vec()));
        }
    }
    let rgb = img.to_rgb8();
    let mut out = Vec::new();
    let mut enc = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 92);
    enc.encode_image(&rgb).map_err(|e| e.to_string())?;
    Ok((w, h, out))
}