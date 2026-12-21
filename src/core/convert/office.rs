//! Office → PDF（纯 Rust 解析，不依赖 Office / LibreOffice）。
//!
//! 支持格式与策略：
//! - OOXML：`.docx` 解析段落与表格；`.pptx/.pptm/.ppsx` 按页读取文本框；`.xlsx/.xlsm/.xlsb` 用 calamine 读表；
//! - ODF：`.odt/.odp` 解析 `content.xml`；`.ods` 交给 calamine；
//! - RTF：内置轻量解析器提取控制字与文本；`.csv` 由 `data` 模块处理；
//! - 旧版二进制 `.doc/.ppt/.pps`：仅做 UTF-16LE / ASCII 文本启发式提取，复杂排版建议先另存为新格式。
//!
//! 统一交给 [`pdf_write::PdfWriter`] 排版输出，中文字体随 PDF 内嵌。

use super::pdf_write::PdfWriter;
use super::{ext_lower, file_stem, parent_dir, unique_path};
use calamine::{Data, Reader, open_workbook_auto};
use roxmltree::Document;
use std::io::Read;
use std::path::Path;

pub fn convert_to_pdf(input: &Path) -> Result<std::path::PathBuf, String> {
    let ext = ext_lower(input);
    let dir = parent_dir(input);
    let out = unique_path(&dir, &format!("{}.pdf", file_stem(input)));
    let title = file_stem(input);
    match ext.as_str() {
        ".docx" => {
            let text = docx_text(input)?;
            write_text_pdf(&title, &text, &out)?;
        }
        ".doc" => {
            let data = std::fs::read(input).map_err(|e| format!("读取失败：{}", e))?;
            let text = binary_text(&data);
            if text.trim().is_empty() {
                return Err("无法从旧版 .doc 中提取文本；请先用 Word/WPS 另存为 .docx 再转换".into());
            }
            write_text_pdf(&title, &text, &out)?;
        }
        ".rtf" => {
            let data = std::fs::read(input).map_err(|e| format!("读取失败：{}", e))?;
            let text = rtf_to_text(&data);
            write_text_pdf(&title, &text, &out)?;
        }
        ".odt" => {
            let text = odt_text(input)?;
            write_text_pdf(&title, &text, &out)?;
        }
        ".xlsx" | ".xls" | ".xlsm" | ".xlsb" | ".ods" => {
            write_spreadsheet_pdf(input, &out)?;
        }
        ".pptx" | ".pptm" | ".ppsx" => {
            pptx_to_pdf(input, &out)?;
        }
        ".ppt" | ".pps" => {
            let data = std::fs::read(input).map_err(|e| format!("读取失败：{}", e))?;
            let text = binary_text(&data);
            if text.trim().is_empty() {
                return Err("无法从旧版 .ppt 中提取文本；请先用 PowerPoint/WPS 另存为 .pptx 再转换".into());
            }
            write_text_pdf(&title, &text, &out)?;
        }
        ".odp" => {
            odp_to_pdf(input, &out)?;
        }
        _ => return Err(format!("不支持的文件类型：{}", if ext.is_empty() { "(无扩展名)" } else { &ext })),
    }
    Ok(out)
}

fn write_text_pdf(title: &str, text: &str, out: &Path) -> Result<(), String> {
    let mut w = PdfWriter::new(title)?;
    w.add_heading(title, 16.0, 0.0, 3.0);
    w.add_text(text);
    let bytes = w.finish()?;
    std::fs::write(out, bytes).map_err(|e| format!("写入 PDF 失败：{}", e))
}

fn read_zip_entry(path: &Path, name: &str) -> Result<String, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("读取失败：{}", e))?;
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes)).map_err(|e| format!("不是有效的压缩文档：{}", e))?;
    let mut file = zip.by_name(name).map_err(|e| format!("文档缺少 {}：{}", name, e))?;
    let mut s = String::new();
    file.read_to_string(&mut s).map_err(|e| format!("读取 XML 失败：{}", e))?;
    Ok(s)
}

fn docx_text(path: &Path) -> Result<String, String> {
    let xml = read_zip_entry(path, "word/document.xml")?;
    let doc = Document::parse(&xml).map_err(|e| format!("解析 document.xml 失败：{}", e))?;
    let mut lines: Vec<String> = Vec::new();
    if let Some(body) = doc.descendants().find(|n| n.is_element() && n.tag_name().name() == "body") {
        walk_docx_blocks(body, &mut lines);
    } else {
        for p in doc.descendants().filter(|n| n.is_element() && n.tag_name().name() == "p") {
            lines.push(paragraph_text(p));
        }
    }
    Ok(lines.join("\n"))
}

fn walk_docx_blocks(node: roxmltree::Node, out: &mut Vec<String>) {
    for child in node.children().filter(|n| n.is_element()) {
        match child.tag_name().name() {
            "p" => out.push(paragraph_text(child)),
            "tbl" => {
                for tr in child.children().filter(|n| n.is_element() && n.tag_name().name() == "tr") {
                    let mut cells = Vec::new();
                    for tc in tr.children().filter(|n| n.is_element() && n.tag_name().name() == "tc") {
                        let mut ps = Vec::new();
                        for p in tc.descendants().filter(|n| n.is_element() && n.tag_name().name() == "p") {
                            let t = paragraph_text(p);
                            if !t.trim().is_empty() {
                                ps.push(t);
                            }
                        }
                        cells.push(ps.join(" / "));
                    }
                    out.push(cells.join(" | "));
                }
            }
            _ => walk_docx_blocks(child, out),
        }
    }
}

fn paragraph_text(p: roxmltree::Node) -> String {
    let mut s = String::new();
    for n in p.descendants() {
        if !n.is_element() {
            continue;
        }
        match n.tag_name().name() {
            "t" => {
                if let Some(t) = n.text() {
                    s.push_str(t);
                }
            }
            "tab" => s.push('\t'),
            "br" | "cr" => s.push('\n'),
            _ => {}
        }
    }
    s
}

fn extract_paragraphs_from_content(xml: &str, paragraph_tags: &[&str]) -> Vec<String> {
    let Ok(doc) = Document::parse(xml) else { return Vec::new() };
    let mut out = Vec::new();
    for n in doc.descendants().filter(|n| n.is_element()) {
        let name = n.tag_name().name();
        if paragraph_tags.contains(&name) {
            let mut s = String::new();
            for d in n.descendants() {
                if d.is_element() {
                    match d.tag_name().name() {
                        "s" => {
                            let n = d
                                .attribute("c")
                                .or_else(|| d.attribute(("urn:oasis:names:tc:opendocument:xmlns:text:1.0", "c")))
                                .and_then(|v| v.parse::<usize>().ok())
                                .unwrap_or(1)
                                .min(200);
                            for _ in 0..n {
                                s.push(' ');
                            }
                        }
                        "tab" => s.push('\t'),
                        "line-break" => s.push('\n'),
                        _ => {}
                    }
                } else if let Some(t) = d.text() {
                    // 计算文本所属的最近元素，只有不在 annotation 里才收
                    let mut inside_note = false;
                    let mut cur = d.parent();
                    while let Some(p) = cur {
                        if p.is_element() && p.tag_name().name() == "annotation" {
                            inside_note = true;
                            break;
                        }
                        cur = p.parent();
                    }
                    if !inside_note {
                        s.push_str(t);
                    }
                }
            }
            out.push(s);
        }
    }
    out
}

fn odt_text(path: &Path) -> Result<String, String> {
    let xml = read_zip_entry(path, "content.xml")?;
    Ok(extract_paragraphs_from_content(&xml, &["p", "h"]).join("\n"))
}

fn slide_text_lines(xml: &str) -> Vec<String> {
    let Ok(doc) = Document::parse(xml) else { return Vec::new() };
    let mut lines = Vec::new();
    for p in doc.descendants().filter(|n| n.is_element() && n.tag_name().name() == "p") {
        let mut s = String::new();
        for d in p.descendants() {
            if d.is_element() && d.tag_name().name() == "br" {
                s.push('\n');
            } else if let Some(t) = d.text() {
                if d.parent().is_some_and(|par| par.tag_name().name() == "t") {
                    s.push_str(t);
                }
            }
        }
        if !s.trim().is_empty() {
            lines.push(s);
        }
    }
    lines
}

fn pptx_to_pdf(path: &Path, out: &Path) -> Result<(), String> {
    let bytes = std::fs::read(path).map_err(|e| format!("读取失败：{}", e))?;
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes)).map_err(|e| format!("不是有效的 pptx：{}", e))?;
    let mut names: Vec<(usize, String)> = Vec::new();
    for i in 0..zip.len() {
        if let Ok(f) = zip.by_index(i) {
            let n = f.name().to_string();
            if let Some(rest) = n.strip_prefix("ppt/slides/slide") {
                if let Some(num) = rest.strip_suffix(".xml") {
                    if let Ok(idx) = num.parse::<usize>() {
                        names.push((idx, n));
                    }
                }
            }
        }
    }
    names.sort_by_key(|(i, _)| *i);
    if names.is_empty() {
        return Err("pptx 中没有可读取的幻灯片".into());
    }
    let mut w = PdfWriter::landscape(&file_stem(path))?;
    for (pos, (_, name)) in names.iter().enumerate() {
        let mut xml = String::new();
        {
            let mut f = zip.by_name(name).map_err(|e| format!("读取 {} 失败：{}", name, e))?;
            let _ = f.read_to_string(&mut xml);
        }
        if pos > 0 {
            w.new_page();
        }
        let lines = slide_text_lines(&xml);
        w.set_font_size(20.0);
        w.add_heading(&format!("幻灯片 {}", pos + 1), 12.0, 0.0, 2.0);
        w.set_font_size(14.0);
        if lines.is_empty() {
            w.add_text("（本页没有可提取的文字）");
        } else {
            for l in lines {
                w.add_text(&l);
                w.add_space(2.0);
            }
        }
    }
    let bytes = w.finish()?;
    std::fs::write(out, bytes).map_err(|e| format!("写入 PDF 失败：{}", e))
}

fn odp_to_pdf(path: &Path, out: &Path) -> Result<(), String> {
    let xml = read_zip_entry(path, "content.xml")?;
    let doc = Document::parse(&xml).map_err(|e| format!("解析 content.xml 失败：{}", e))?;
    let pages: Vec<_> = doc.descendants().filter(|n| n.is_element() && n.tag_name().name() == "page").collect();
    let mut w = PdfWriter::landscape(&file_stem(path))?;
    if pages.is_empty() {
        let lines = extract_paragraphs_from_content(&xml, &["p", "h"]);
        w.add_text(&lines.join("\n"));
        let bytes = w.finish()?;
        std::fs::write(out, bytes).map_err(|e| format!("写入 PDF 失败：{}", e))?;
        return Ok(());
    }
    for (i, page) in pages.iter().enumerate() {
        if i > 0 {
            w.new_page();
        }
        w.set_font_size(12.0);
        w.add_heading(&format!("幻灯片 {}", i + 1), 12.0, 0.0, 2.0);
        w.set_font_size(14.0);
        let mut texts = Vec::new();
        for p in page.descendants().filter(|n| n.is_element() && matches!(n.tag_name().name(), "p" | "h")) {
            let t: String = p.descendants().filter_map(|d| if d.is_text() { d.text() } else { None }).collect();
            if !t.trim().is_empty() {
                texts.push(t);
            }
        }
        if texts.is_empty() {
            w.add_text("（本页没有可提取的文字）");
        } else {
            for t in texts {
                w.add_text(&t);
                w.add_space(2.0);
            }
        }
    }
    let bytes = w.finish()?;
    std::fs::write(out, bytes).map_err(|e| format!("写入 PDF 失败：{}", e))
}

fn cell_text(cell: &Data) -> String {
    match cell {
        Data::Empty => String::new(),
        Data::String(s) => s.clone(),
        Data::Int(i) => i.to_string(),
        Data::Float(f) => {
            if f.fract() == 0.0 && f.abs() < 1e15 {
                format!("{}", *f as i64)
            } else {
                let s = format!("{}", f);
                s
            }
        }
        Data::Bool(b) => if *b { "TRUE" } else { "FALSE" }.to_string(),
        Data::DateTime(dt) => format!("{}", dt),
        Data::DateTimeIso(s) | Data::DurationIso(s) => s.clone(),
        Data::Error(e) => format!("{}", e),
    }
}

fn write_spreadsheet_pdf(path: &Path, out: &Path) -> Result<(), String> {
    let mut wb = open_workbook_auto(path).map_err(|e| format!("无法读取表格：{}", e))?;
    let mut w = PdfWriter::new(&file_stem(path))?;
    let sheets = wb.sheet_names().to_vec();
    if sheets.is_empty() {
        return Err("表格里没有工作表".into());
    }
    for (si, sheet) in sheets.iter().enumerate() {
        let range = wb.worksheet_range(sheet).map_err(|e| format!("读取工作表失败：{}", e))?;
        if si > 0 {
            w.new_page();
        }
        w.add_heading(sheet, 14.0, 0.0, 2.0);
        let mut rows: Vec<Vec<String>> = Vec::new();
        for row in range.rows() {
            let cells: Vec<String> = row.iter().map(cell_text).collect();
            if cells.iter().all(|c| c.trim().is_empty()) {
                continue;
            }
            // 去掉行尾空单元格
            let mut cells = cells;
            while cells.last().is_some_and(|c| c.trim().is_empty()) {
                cells.pop();
            }
            rows.push(cells);
        }
        if rows.is_empty() {
            w.add_text("（空工作表）");
            continue;
        }
        let max_cols = rows.iter().map(|r| r.len()).max().unwrap_or(0);
        if max_cols > 16 {
            for r in &mut rows {
                if r.len() > 16 {
                    r.truncate(16);
                    r.push("…".into());
                }
            }
            w.add_text("提示：列数较多，仅显示前 16 列。");
        }
        w.add_table(&rows, 8.5);
    }
    let bytes = w.finish()?;
    std::fs::write(out, bytes).map_err(|e| format!("写入 PDF 失败：{}", e))
}

// ---------------------------------------------------------------- RTF

fn rtf_to_text(data: &[u8]) -> String {
    let src = String::from_utf8_lossy(data);
    let chars: Vec<char> = src.chars().collect();
    let mut out = String::new();
    let mut i = 0usize;
    let mut skip_stack: Vec<bool> = vec![false];
    let mut uc_skip = 1usize;
    let skip_dests = [
        "fonttbl", "colortbl", "stylesheet", "info", "pict", "object", "header", "footer", "footnote",
        "listtable", "listoverridetable", "revtbl", "rsidtbl", "generator", "xmlnstbl", "themedata", "colorschememapping",
        "latentstyles", "datastore", "filetbl", "pict", "fldinst", "bkmkstart", "bkmkend", "comment", "nonshppict",
    ];
    while i < chars.len() {
        let c = chars[i];
        let skipping = *skip_stack.last().unwrap_or(&false);
        match c {
            '{' => {
                skip_stack.push(skipping);
                i += 1;
            }
            '}' => {
                if skip_stack.len() > 1 {
                    skip_stack.pop();
                }
                i += 1;
            }
            '\\' => {
                if i + 1 >= chars.len() {
                    break;
                }
                let n = chars[i + 1];
                if n == '\\' || n == '{' || n == '}' {
                    if !skipping {
                        out.push(n);
                    }
                    i += 2;
                } else if n == '\'' {
                    // \'hh
                    if i + 3 < chars.len() {
                        let h: String = chars[i + 2..=i + 3].iter().collect();
                        if let Ok(b) = u8::from_str_radix(&h, 16) {
                            if !skipping {
                                out.push(b as char);
                            }
                        }
                        i += 4;
                    } else {
                        i += 2;
                    }
                } else if n == '~' {
                    if !skipping {
                        out.push('\u{00a0}');
                    }
                    i += 2;
                } else if n == '-' {
                    i += 2;
                } else if n == '*' {
                    if let Some(last) = skip_stack.last_mut() {
                        *last = true;
                    }
                    i += 2;
                } else if n.is_ascii_alphabetic() {
                    let mut j = i + 1;
                    let mut word = String::new();
                    while j < chars.len() && chars[j].is_ascii_alphabetic() {
                        word.push(chars[j]);
                        j += 1;
                    }
                    let mut num_str = String::new();
                    if j < chars.len() && chars[j] == '-' {
                        num_str.push('-');
                        j += 1;
                    }
                    while j < chars.len() && chars[j].is_ascii_digit() {
                        num_str.push(chars[j]);
                        j += 1;
                    }
                    let num: i32 = num_str.parse().unwrap_or(0);
                    // 吃掉控制词后的一个空格
                    if j < chars.len() && chars[j] == ' ' {
                        j += 1;
                    }
                    if skip_dests.contains(&word.as_str()) {
                        if let Some(last) = skip_stack.last_mut() {
                            *last = true;
                        }
                    } else if !skipping {
                        match word.as_str() {
                            "par" | "line" => out.push('\n'),
                            "tab" => out.push('\t'),
                            "emdash" => out.push('—'),
                            "endash" => out.push('–'),
                            "bullet" => out.push('•'),
                            "lquote" => out.push('‘'),
                            "rquote" => out.push('’'),
                            "ldblquote" => out.push('“'),
                            "rdblquote" => out.push('”'),
                            "u" => {
                                let v = if num < 0 { (num + 65536) as u32 } else { num as u32 };
                                if let Some(ch) = char::from_u32(v) {
                                    out.push(ch);
                                }
                                // 跳过替代字符
                                for _ in 0..uc_skip.min(4) {
                                    if j < chars.len() && chars[j] != '\\' && chars[j] != '{' && chars[j] != '}' {
                                        j += 1;
                                    }
                                }
                            }
                            "uc" => {
                                uc_skip = num.clamp(0, 4) as usize;
                            }
                            _ => {}
                        }
                    }
                    i = j;
                } else {
                    i += 2;
                }
            }
            '\r' | '\n' => {
                i += 1;
            }
            _ => {
                if !skipping {
                    out.push(c);
                }
                i += 1;
            }
        }
    }
    // 清理多余换行
    let converted = out.replace("\r", "");
    converted
        .split('\n')
        .map(|l| l.trim_end().to_string())
        .collect::<Vec<_>>()
        .join("\n")
}

/// 旧版二进制 Office（.doc/.ppt）没有通用纯 Rust 解析器：提取可读的文本片段。
fn binary_text(data: &[u8]) -> String {
    let mut runs: Vec<String> = Vec::new();
    // UTF-16LE 可打印片段（中文/字母数字/常见标点）
    let mut i = 0usize;
    let mut cur = String::new();
    while i + 1 < data.len() {
        let v = u16::from_le_bytes([data[i], data[i + 1]]);
        let ch = char::from_u32(v as u32);
        let ok = match ch {
            Some(c) => c == '\n' || c == '\r' || c == '\t' || (c >= ' ' && c != '\u{fffd}' && !(c as u32 >= 0xE000 && c as u32 <= 0xF8FF)),
            None => false,
        };
        if ok {
            cur.push(ch.unwrap());
            i += 2;
        } else {
            if cur.chars().filter(|c| c.is_alphanumeric()).count() >= 3 {
                runs.push(std::mem::take(&mut cur));
            } else {
                cur.clear();
            }
            i += 1;
        }
    }
    if cur.chars().filter(|c| c.is_alphanumeric()).count() >= 3 {
        runs.push(cur);
    }
    // ASCII/GBK 可打印片段
    let mut cur2 = String::new();
    for &b in data {
        if b == b'\n' || b == b'\r' || b == b'\t' || (0x20..0x7f).contains(&b) {
            cur2.push(b as char);
        } else {
            if cur2.chars().filter(|c| c.is_alphanumeric()).count() >= 4 {
                runs.push(std::mem::take(&mut cur2));
            } else {
                cur2.clear();
            }
        }
    }
    if cur2.chars().filter(|c| c.is_alphanumeric()).count() >= 4 {
        runs.push(cur2);
    }
    runs.retain(|r| r.trim().len() >= 4 && !r.contains("Microsoft") && !r.contains("Root Entry"));
    runs.dedup();
    runs.join("\n")
}