//! 表格与矢量数据转换：CSV → XLSX / PDF，SVG / SVGZ → ICO。
//!
//! - CSV 读取内置编码探测（UTF-8 BOM、UTF-16、严格 UTF-8 失败后回退 GBK），
//!   并按 RFC 4180 处理引号与单元格内逗号；
//! - SVG 先用 `usvg` 解析为矢量树，再用 `resvg` 渲染 7 档尺寸并写成 PNG 内嵌的 ICO。

use super::pdf_write::PdfWriter;
use super::{file_stem, parent_dir, unique_path};
use std::io::Write;
use std::path::{Path, PathBuf};

// ---------------------------------------------------------------- CSV

pub struct CsvData {
    pub columns: Vec<String>,
    pub rows: Vec<Vec<String>>,
}

fn decode_csv_bytes(bytes: &[u8]) -> String {
    if bytes.len() >= 3 && bytes[0] == 0xEF && bytes[1] == 0xBB && bytes[2] == 0xBF {
        return String::from_utf8_lossy(&bytes[3..]).into_owned();
    }
    if bytes.len() >= 2 && bytes[0] == 0xFF && bytes[1] == 0xFE {
        let (s, _, _) = encoding_rs::UTF_16LE.decode(&bytes[2..]);
        return s.into_owned();
    }
    if bytes.len() >= 2 && bytes[0] == 0xFE && bytes[1] == 0xFF {
        let (s, _, _) = encoding_rs::UTF_16BE.decode(&bytes[2..]);
        return s.into_owned();
    }
    if let Ok(s) = std::str::from_utf8(bytes) {
        return s.to_string();
    }
    let (s, _, _) = encoding_rs::GBK.decode(bytes);
    s.into_owned()
}

pub fn read_csv(path: &Path) -> Result<CsvData, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("读取 CSV 失败：{}", e))?;
    let text = decode_csv_bytes(&bytes);
    let body = text.strip_prefix('\u{FEFF}').unwrap_or(&text);
    let parsed = parse_csv_rows(body);
    let rows: Vec<Vec<String>> = parsed.into_iter().filter(|r| !is_blank_row(r)).collect();
    if rows.is_empty() {
        return Err("CSV 文件是空的".into());
    }
    let width = rows.iter().map(|r| r.len()).max().unwrap_or(0).max(1);
    let mut iter = rows.into_iter();
    let mut columns = iter.next().unwrap_or_default();
    columns.resize(width, String::new());
    let mut data = Vec::new();
    for mut row in iter {
        row.resize(width, String::new());
        data.push(row);
    }
    Ok(CsvData { columns, rows: data })
}

fn is_blank_row(row: &[String]) -> bool {
    row.iter().all(|c| c.trim().is_empty())
}

fn parse_csv_rows(text: &str) -> Vec<Vec<String>> {
    let chars: Vec<char> = text.chars().collect();
    let mut rows: Vec<Vec<String>> = Vec::new();
    let mut current: Vec<String> = Vec::new();
    let mut cell = String::new();
    let mut quoted = false;
    let mut any_cell = false;
    let mut i = 0usize;
    let end_row = |rows: &mut Vec<Vec<String>>, current: &mut Vec<String>, cell: &mut String| {
        current.push(std::mem::take(cell));
        rows.push(std::mem::take(current));
    };
    while i < chars.len() {
        let c = chars[i];
        if quoted {
            if c == '"' {
                if i + 1 < chars.len() && chars[i + 1] == '"' {
                    cell.push('"');
                    i += 2;
                    continue;
                }
                quoted = false;
                i += 1;
                continue;
            }
            cell.push(c);
            i += 1;
            continue;
        }
        match c {
            '"' => {
                if cell.is_empty() {
                    quoted = true;
                } else {
                    cell.push('"');
                }
                any_cell = true;
                i += 1;
            }
            ',' => {
                current.push(std::mem::take(&mut cell));
                any_cell = true;
                i += 1;
            }
            '\r' => {
                i += 1;
                if i < chars.len() && chars[i] == '\n' {
                    i += 1;
                }
                end_row(&mut rows, &mut current, &mut cell);
                any_cell = false;
            }
            '\n' => {
                i += 1;
                end_row(&mut rows, &mut current, &mut cell);
                any_cell = false;
            }
            _ => {
                cell.push(c);
                any_cell = true;
                i += 1;
            }
        }
    }
    if any_cell || !cell.is_empty() || !current.is_empty() {
        end_row(&mut rows, &mut current, &mut cell);
    }
    rows
}

pub fn csv_to_xlsx(input: &Path) -> Result<PathBuf, String> {
    let data = read_csv(input)?;
    let dir = parent_dir(input);
    let out = unique_path(&dir, &format!("{}.xlsx", file_stem(input)));
    let total_rows = data.rows.len();
    let table = crate::core::json_ext::Table {
        columns: data.columns,
        rows: data.rows,
        total_rows,
        truncated_rows: false,
        truncated_columns: false,
    };
    crate::core::json_ext::write_xlsx(&out, &file_stem(input), &table)?;
    Ok(out)
}

pub fn csv_to_pdf(input: &Path) -> Result<PathBuf, String> {
    let data = read_csv(input)?;
    let dir = parent_dir(input);
    let out = unique_path(&dir, &format!("{}.pdf", file_stem(input)));
    let title = file_stem(input);
    let landscape = data.columns.len() > 6;
    let mut w = if landscape { PdfWriter::landscape(&title)? } else { PdfWriter::new(&title)? };
    w.add_heading(&title, 15.0, 0.0, 3.0);
    let mut rows: Vec<Vec<String>> = Vec::with_capacity(data.rows.len() + 1);
    let max_cols = data.columns.len().min(16);
    let mut header: Vec<String> = data.columns.iter().take(max_cols).cloned().collect();
    let mut truncated = data.columns.len() > 16;
    if truncated {
        header.push("…".into());
    }
    rows.push(header);
    for row in data.rows.iter().take(5000) {
        let mut r: Vec<String> = row.iter().take(max_cols).cloned().collect();
        if truncated {
            r.push("…".into());
        }
        rows.push(r);
    }
    w.add_table(&rows, 8.5);
    if data.rows.len() > 5000 {
        w.add_space(2.0);
        w.add_text(&format!("提示：仅显示前 5000 行（共 {} 行）。", data.rows.len()));
    }
    let bytes = w.finish()?;
    std::fs::write(&out, bytes).map_err(|e| format!("写入 PDF 失败：{}", e))?;
    Ok(out)
}

// ---------------------------------------------------------------- SVG → ICO

const ICO_SIZES: [u32; 7] = [16, 24, 32, 48, 64, 128, 256];

pub fn svg_to_ico(input: &Path) -> Result<PathBuf, String> {
    use resvg::tiny_skia;
    use resvg::usvg;

    let ext = super::ext_lower(input);
    let raw = std::fs::read(input).map_err(|e| format!("读取 SVG 失败：{}", e))?;
    let data: Vec<u8> = if ext == ".svgz" || (raw.len() >= 2 && raw[0] == 0x1F && raw[1] == 0x8B) {
        let mut dec = flate2::read::GzDecoder::new(&raw[..]);
        let mut out = Vec::new();
        std::io::Read::read_to_end(&mut dec, &mut out).map_err(|e| format!("解压 SVGZ 失败：{}", e))?;
        out
    } else {
        raw
    };
    if data.is_empty() {
        return Err("SVG 文件为空".into());
    }
    // 原版（jsvg）把未显式设色的 currentColor 按白色渲染；usvg 默认解析为黑色，
    // 导致只写 fill/stroke="currentColor" 的图标转出来一片黑。这里给根节点补默认 color=#fff。
    let patched = std::str::from_utf8(&data).ok().map(inject_default_color);
    let svg_src: &[u8] = match &patched {
        Some(s) => s.as_bytes(),
        None => &data,
    };
    let opt = usvg::Options {
        resources_dir: std::fs::canonicalize(input).ok().and_then(|p| p.parent().map(|p| p.to_path_buf())),
        ..usvg::Options::default()
    };
    let font_resolver = usvg::FontdbResolver::system();
    let resolvers = usvg::Resolvers { font: &font_resolver, ..usvg::Resolvers::default() };
    let tree = usvg::Tree::from_data(svg_src, &opt, &resolvers).map_err(|e| format!("无法解析 SVG：{}", e))?;
    let size = tree.size();
    if size.width() <= 0.0 || size.height() <= 0.0 {
        return Err("SVG 尺寸为空".into());
    }
    let mut entries: Vec<(u32, Vec<u8>)> = Vec::new();
    for target in ICO_SIZES {
        let mut pixmap = tiny_skia::Pixmap::new(target, target).ok_or_else(|| "创建画布失败".to_string())?;
        let scale = (target as f32 / size.width()).min(target as f32 / size.height());
        let w = size.width() * scale;
        let h = size.height() * scale;
        let dx = (target as f32 - w) / 2.0;
        let dy = (target as f32 - h) / 2.0;
        let transform = tiny_skia::Transform::from_translate(dx, dy).pre_scale(scale, scale);
        resvg::render(&tree, transform, &mut pixmap.as_mut());
        let png = pixmap.encode_png().map_err(|e| format!("编码图标 PNG 失败：{}", e))?;
        entries.push((target, png));
    }
    // 组装 ICO 容器（各尺寸以 PNG 压缩格式内嵌，Windows Vista+ 原生支持）
    let count = entries.len() as u16;
    let mut ico: Vec<u8> = Vec::new();
    ico.extend_from_slice(&0u16.to_le_bytes());
    ico.extend_from_slice(&1u16.to_le_bytes());
    ico.extend_from_slice(&count.to_le_bytes());
    let header_len = 6 + 16 * entries.len();
    let mut offset = header_len as u32;
    for (size, png) in &entries {
        ico.push(if *size >= 256 { 0 } else { *size as u8 });
        ico.push(if *size >= 256 { 0 } else { *size as u8 });
        ico.push(0);
        ico.push(0);
        ico.extend_from_slice(&1u16.to_le_bytes());
        ico.extend_from_slice(&32u16.to_le_bytes());
        ico.extend_from_slice(&(png.len() as u32).to_le_bytes());
        ico.extend_from_slice(&offset.to_le_bytes());
        offset += png.len() as u32;
    }
    for (_, png) in &entries {
        ico.extend_from_slice(png);
    }
    let dir = parent_dir(input);
    let out = unique_path(&dir, &format!("{}.ico", file_stem(input)));
    let mut f = std::fs::File::create(&out).map_err(|e| format!("创建 ICO 失败：{}", e))?;
    f.write_all(&ico).map_err(|e| format!("写入 ICO 失败：{}", e))?;
    Ok(out)
}

/// 根 `<svg>` 起始标签没有 `color` 属性时，注入 `color="#ffffff"`。
///
/// 原版用 jsvg，未显式定色的 `currentColor` 默认按白色渲染；Rust 版用 usvg，
/// 按 CSS 规范默认黑色。很多图标素材只写 `fill="currentColor"` / `stroke="currentColor"`，
/// 不补默认色就会整个转成黑乎乎一团。显式写了 `color`（属性或 style）的保持原样。
fn inject_default_color(svg: &str) -> String {
    let Some(start) = svg.find("<svg") else { return svg.to_string() };
    let bytes = svg.as_bytes();
    // 确认是 <svg 元素本身（后跟空白、'>' 或 '/'），而不是注释/其它名字前缀
    match bytes.get(start + 4) {
        Some(b) if b.is_ascii_whitespace() || *b == b'>' || *b == b'/' => {}
        _ => return svg.to_string(),
    }
    let mut i = start + 4;
    let mut quote: Option<u8> = None;
    while i < bytes.len() {
        let b = bytes[i];
        match quote {
            Some(q) => {
                if b == q {
                    quote = None;
                }
            }
            None => {
                if b == b'"' || b == b'\'' {
                    quote = Some(b);
                } else if b == b'>' {
                    break;
                }
            }
        }
        i += 1;
    }
    if i >= bytes.len() {
        return svg.to_string();
    }
    if tag_has_attr(&svg[start..i], "color") {
        return svg.to_string();
    }
    let mut out = String::with_capacity(svg.len() + 18);
    out.push_str(&svg[..i]);
    out.push_str(" color=\"#ffffff\"");
    out.push_str(&svg[i..]);
    out
}

/// 在标签名之后（`<svg` 起始）扫描属性名，判断是否已有 `color` 属性（忽略大小写）。
fn tag_has_attr(tag: &str, name: &str) -> bool {
    let bytes = tag.as_bytes();
    let mut i = 4; // 跳过 "<svg"
    while i < bytes.len() {
        while i < bytes.len() && (bytes[i].is_ascii_whitespace() || bytes[i] == b'/') {
            i += 1;
        }
        let ns = i;
        while i < bytes.len() && !bytes[i].is_ascii_whitespace() && bytes[i] != b'=' && bytes[i] != b'/' {
            i += 1;
        }
        if ns < i && tag[ns..i].eq_ignore_ascii_case(name) {
            return true;
        }
        // 跳过该属性的值（可能带引号、含空格）
        let mut quote: Option<u8> = None;
        while i < bytes.len() {
            let b = bytes[i];
            match quote {
                Some(q) => {
                    if b == q {
                        quote = None;
                    }
                }
                None => {
                    if b == b'"' || b == b'\'' {
                        quote = Some(b);
                    } else if b.is_ascii_whitespace() {
                        break;
                    }
                }
            }
            i += 1;
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn injects_default_color_when_missing() {
        let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><path d="M0 0h24v24H0z" fill="currentColor"/></svg>"##;
        let out = inject_default_color(svg);
        assert!(out.contains(r##"color="#ffffff""##), "应注入默认白色");
        assert!(out.contains(r##"fill="currentColor""##));
        assert!(out.ends_with("</svg>"));
    }

    #[test]
    fn keeps_explicit_color() {
        let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" color="#1677ff" viewBox="0 0 24 24"></svg>"##;
        assert_eq!(inject_default_color(svg), svg);
        let svg2 = r##"<svg xmlns="http://www.w3.org/2000/svg" style="color:#e53935" viewBox="0 0 24 24"></svg>"##;
        let out2 = inject_default_color(svg2);
        assert!(out2.contains(r##" color="#ffffff""##), "style 定色时仍可注入属性（style 优先级更高）");
    }
}