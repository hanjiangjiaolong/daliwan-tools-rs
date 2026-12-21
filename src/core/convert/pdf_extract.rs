//! PDF 解析：文字提取（→ TXT / Word / Excel / PPT）、逐页渲染 PNG、长图、压缩。
//!
//! # 引擎分工
//! - 文字与坐标：用 `printpdf` 的 `PdfDocument::parse + extract_text_boxes` 读取文字框，
//!   再按行 / 列聚类重组为表格（Excel）或分页文本（Word / PPT / TXT）；
//! - 页面栅格化：用 `hayro` 按 DPI 渲染，`pdf_to_png` 输出逐页 PNG，`pdf_to_long_image`
//!   把多页纵向拼成一张长图（超过 PNG 高度上限时自动降 DPI 或分段）；
//! - 体积压缩：用 `lopdf` 找到 PDF 内的图片 XObject，重新编码为 JPEG，仅在更小时替换。

use super::{Action, Level};
use super::{file_stem, parent_dir, split_name, unique_dir, unique_path};
use printpdf::text_boxes::{PageTextBoxes, TextLine};
use printpdf::{PdfDocument, PdfParseOptions};
use std::io::Write;
use std::path::{Path, PathBuf};

const PNG_DPI: f32 = 150.0;
const LONG_DPI: f32 = 120.0;
const LONG_MAX_HEIGHT: u32 = 60_000;

fn parse_boxes(input: &Path) -> Result<(PdfDocument, Vec<PageTextBoxes>), String> {
    let bytes = std::fs::read(input).map_err(|e| format!("读取 PDF 失败：{}", e))?;
    if bytes.is_empty() {
        return Err("PDF 文件为空".into());
    }
    let mut warnings = Vec::new();
    let doc = PdfDocument::parse(&bytes, &PdfParseOptions::default(), &mut warnings)
        .map_err(|e| format!("无法解析 PDF（可能已加密或文件损坏）：{}", e))?;
    let boxes = doc.extract_text_boxes();
    Ok((doc, boxes))
}

fn line_text(line: &TextLine) -> String {
    let mut s = String::new();
    let mut prev_end: Option<f32> = None;
    for w in &line.words {
        if let Some(pe) = prev_end {
            let gap = w.bbox[0] - pe;
            let size = w.font_size.max(4.0);
            if gap > size * 0.28 && !s.ends_with(' ') && !w.text.starts_with(' ') {
                s.push(' ');
            }
        }
        s.push_str(&w.text);
        prev_end = Some(w.bbox[2]);
    }
    s.trim_end().to_string()
}

fn page_lines(pb: &PageTextBoxes) -> Vec<String> {
    let mut lines: Vec<(f32, f32, String)> = pb
        .lines
        .iter()
        .map(|l| {
            let text = line_text(l);
            (l.bbox[1], l.bbox[0], text)
        })
        .filter(|(_, _, t)| !t.trim().is_empty())
        .collect();
    // 按从上到下排序（同一行内按 x 排序），让提取结果更贴近肉眼顺序
    lines.sort_by(|a, b| {
        if (a.0 - b.0).abs() < 2.0 {
            a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal)
        } else {
            a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal)
        }
    });
    lines.into_iter().map(|(_, _, t)| t).collect()
}

fn xml_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 8);
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            // XML 1.0 不允许的控制字符
            c if (c as u32) < 0x20 && c != '\t' && c != '\n' && c != '\r' => out.push(' '),
            _ => out.push(c),
        }
    }
    out
}

fn write_zip(path: &Path, entries: &[(String, Vec<u8>)]) -> Result<(), String> {
    let file = std::fs::File::create(path).map_err(|e| format!("创建文件失败：{}", e))?;
    let mut zip = zip::ZipWriter::new(std::io::BufWriter::new(file));
    let opts = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    for (name, data) in entries {
        zip.start_file(name.as_str(), opts).map_err(|e| format!("写入压缩包失败：{}", e))?;
        zip.write_all(data).map_err(|e| format!("写入压缩包失败：{}", e))?;
    }
    zip.finish().map_err(|e| format!("完成压缩包失败：{}", e))?;
    Ok(())
}

pub fn pdf_to_office(input: &Path, action: Action) -> Result<PathBuf, String> {
    let (_doc, boxes) = parse_boxes(input)?;
    if boxes.is_empty() {
        return Err("PDF 中没有可读取的页面".into());
    }
    let dir = parent_dir(input);
    let stem = file_stem(input);
    match action {
        Action::ToTxt => {
            let out = unique_path(&dir, &format!("{}.txt", stem));
            let mut content = String::new();
            for (i, pb) in boxes.iter().enumerate() {
                if i > 0 {
                    content.push_str("\n\n");
                }
                content.push_str(&page_lines(pb).join("\n"));
            }
            std::fs::write(&out, content).map_err(|e| format!("写入 TXT 失败：{}", e))?;
            Ok(out)
        }
        Action::ToDocx => {
            let out = unique_path(&dir, &format!("{}.docx", stem));
            let mut body = String::new();
            let mut first_page = true;
            for pb in &boxes {
                let lines = page_lines(pb);
                if !first_page {
                    body.push_str("<w:p><w:r><w:br w:type=\"page\"/></w:r></w:p>");
                }
                first_page = false;
                if lines.is_empty() {
                    body.push_str("<w:p/>");
                }
                for line in lines {
                    let is_heading = line.chars().count() <= 30 && !line.trim_end().ends_with(['。', '；', '.', ',', '，', '：', ':']);
                    if is_heading {
                        body.push_str(&format!(
                            "<w:p><w:pPr><w:spacing w:before=\"120\" w:after=\"80\"/></w:pPr><w:r><w:rPr><w:b/><w:sz w:val=\"28\"/></w:rPr><w:t xml:space=\"preserve\">{}</w:t></w:r></w:p>",
                            xml_escape(&line)
                        ));
                    } else {
                        body.push_str(&format!(
                            "<w:p><w:pPr><w:spacing w:after=\"60\" w:line=\"360\" w:lineRule=\"auto\"/></w:pPr><w:r><w:rPr><w:sz w:val=\"21\"/></w:rPr><w:t xml:space=\"preserve\">{}</w:t></w:r></w:p>",
                            xml_escape(&line)
                        ));
                    }
                }
            }
            let document = format!(
                r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body>{}<w:sectPr><w:pgSz w:w="11906" w:h="16838"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440" w:header="851" w:footer="992" w:gutter="0"/></w:sectPr></w:body></w:document>"#,
                body
            );
            let entries = vec![
                (
                    "[Content_Types].xml".to_string(),
                    br#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/></Types>"#.to_vec(),
                ),
                (
                    "_rels/.rels".to_string(),
                    br#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>"#.to_vec(),
                ),
                ("word/document.xml".to_string(), document.into_bytes()),
            ];
            write_zip(&out, &entries)?;
            Ok(out)
        }
        Action::ToXlsx => {
            let out = unique_path(&dir, &format!("{}.xlsx", stem));
            let rows = pdf_rows(&boxes);
            let max_cols = rows.iter().map(|r| r.len()).max().unwrap_or(1).max(1);
            let columns: Vec<String> = (1..=max_cols).map(|i| format!("列{}", i)).collect();
            let total = rows.len();
            let mut normalized = rows;
            for r in &mut normalized {
                r.resize(max_cols, String::new());
            }
            let table = crate::core::json_ext::Table {
                columns,
                rows: normalized,
                total_rows: total,
                truncated_rows: false,
                truncated_columns: false,
            };
            crate::core::json_ext::write_xlsx(&out, "PDF内容", &table)?;
            Ok(out)
        }
        Action::ToPptx => {
            let out = unique_path(&dir, &format!("{}.pptx", stem));
            let slides: Vec<Vec<String>> = boxes.iter().map(page_lines).collect();
            write_pptx(&out, &slides)?;
            Ok(out)
        }
        _ => Err("不支持的 PDF 转 Office 目标".into()),
    }
}

/// 把 PDF 每页文本整理成按行/列对齐的表格行。
fn pdf_rows(boxes: &[PageTextBoxes]) -> Vec<Vec<String>> {
    // 先把每一行拆成单元格（词间距大于阈值时切分），并收集所有 x 起点
    let mut line_cells: Vec<Vec<(f32, String)>> = Vec::new();
    for pb in boxes {
        let mut lines: Vec<&TextLine> = pb.lines.iter().filter(|l| !line_text(l).trim().is_empty()).collect();
        lines.sort_by(|a, b| a.bbox[1].partial_cmp(&b.bbox[1]).unwrap_or(std::cmp::Ordering::Equal));
        for l in lines {
            let mut cells: Vec<(f32, String)> = Vec::new();
            let mut cur_x = 0.0f32;
            let mut cur = String::new();
            let mut prev_end: Option<f32> = None;
            for w in &l.words {
                if let Some(pe) = prev_end {
                    let gap = w.bbox[0] - pe;
                    let threshold = w.font_size.max(6.0) * 1.15;
                    if gap > threshold && !cur.trim().is_empty() {
                        cells.push((cur_x, cur.trim().to_string()));
                        cur.clear();
                    }
                }
                if cur.is_empty() {
                    cur_x = w.bbox[0];
                } else {
                    let gap = prev_end.map(|pe| w.bbox[0] - pe).unwrap_or(0.0);
                    if gap > w.font_size.max(6.0) * 0.28 {
                        cur.push(' ');
                    }
                }
                cur.push_str(&w.text);
                prev_end = Some(w.bbox[2]);
            }
            if !cur.trim().is_empty() {
                cells.push((cur_x, cur.trim().to_string()));
            }
            if !cells.is_empty() {
                line_cells.push(cells);
            }
        }
    }
    // 对所有单元格的 x0 做一维聚类，得到列边界
    let mut xs: Vec<f32> = line_cells.iter().flat_map(|l| l.iter().map(|c| c.0)).collect();
    xs.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let mut centers: Vec<f32> = Vec::new();
    let mut group_sum = 0.0f32;
    let mut group_cnt = 0usize;
    let mut group_last = 0.0f32;
    for x in xs {
        if group_cnt == 0 || (x - group_last) <= 16.0 {
            group_sum += x;
            group_cnt += 1;
            group_last = x;
        } else {
            centers.push(group_sum / group_cnt as f32);
            group_sum = x;
            group_cnt = 1;
            group_last = x;
        }
    }
    if group_cnt > 0 {
        centers.push(group_sum / group_cnt as f32);
    }
    // 列间距过大的合并（避免单列抖动变成多列）
    let mut cols: Vec<f32> = Vec::new();
    for c in centers {
        if let Some(last) = cols.last_mut() {
            if (c - *last).abs() < 24.0 {
                *last = (*last + c) / 2.0;
                continue;
            }
        }
        cols.push(c);
    }
    let mut rows = Vec::new();
    for line in line_cells {
        let mut row = vec![String::new(); cols.len().max(1)];
        for (x, text) in line {
            let mut best = 0usize;
            let mut best_d = f32::MAX;
            for (i, c) in cols.iter().enumerate() {
                let d = (x - c).abs();
                if d < best_d {
                    best_d = d;
                    best = i;
                }
            }
            if row[best].is_empty() {
                row[best] = text;
            } else {
                row[best].push_str(" / ");
                row[best].push_str(&text);
            }
        }
        rows.push(row);
    }
    rows
}

// ---------------------------------------------------------------- PPTX 写入

fn write_pptx(path: &Path, slides: &[Vec<String>]) -> Result<(), String> {
    let n = slides.len().max(1);
    let mut ct_slides = String::new();
    let mut pres_ids = String::new();
    let mut pres_rels = String::from(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slideMaster" Target="slideMasters/slideMaster1.xml"/>"#,
    );
    for i in 0..n {
        ct_slides.push_str(&format!(
            r#"<Override PartName="/ppt/slides/slide{}.xml" ContentType="application/vnd.openxmlformats-officedocument.presentationml.slide+xml"/>"#,
            i + 1
        ));
        pres_ids.push_str(&format!(r#"<p:sldId id="{}" r:id="rId{}"/>"#, 256 + i, i + 2));
        pres_rels.push_str(&format!(
            r#"<Relationship Id="rId{}" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slide" Target="slides/slide{}.xml"/>"#,
            i + 2,
            i + 1
        ));
    }
    pres_rels.push_str("</Relationships>");

    let content_types = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/ppt/presentation.xml" ContentType="application/vnd.openxmlformats-officedocument.presentationml.presentation.main+xml"/><Override PartName="/ppt/slideMasters/slideMaster1.xml" ContentType="application/vnd.openxmlformats-officedocument.presentationml.slideMaster+xml"/><Override PartName="/ppt/slideLayouts/slideLayout1.xml" ContentType="application/vnd.openxmlformats-officedocument.presentationml.slideLayout+xml"/><Override PartName="/ppt/theme/theme1.xml" ContentType="application/vnd.openxmlformats-officedocument.theme+xml"/>{}</Types>"#,
        ct_slides
    );
    let root_rels = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="ppt/presentation.xml"/></Relationships>"#.to_string();
    let presentation = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<p:presentation xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main"><p:sldMasterIdLst><p:sldMasterId id="2147483648" r:id="rId1"/></p:sldMasterIdLst><p:sldIdLst>{}</p:sldIdLst><p:sldSz cx="12192000" cy="6858000" type="screen16x9"/><p:notesSz cx="6858000" cy="9144000"/></p:presentation>"#,
        pres_ids
    );
    let slide_master = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<p:sldMaster xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main"><p:cSld><p:spTree><p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="0" cy="0"/><a:chOff x="0" y="0"/><a:chExt cx="0" cy="0"/></a:xfrm></p:grpSpPr></p:spTree></p:cSld><p:clrMap bg1="lt1" tx1="dk1" bg2="lt2" tx2="dk2" accent1="accent1" accent2="accent2" accent3="accent3" accent4="accent4" accent5="accent5" accent6="accent6" hlink="hlink" folHlink="folHlink"/><p:sldLayoutIdLst><p:sldLayoutId id="2147483649" r:id="rId1"/></p:sldLayoutIdLst></p:sldMaster>"#;
    let master_rels = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slideLayout" Target="../slideLayouts/slideLayout1.xml"/><Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/theme" Target="../theme/theme1.xml"/></Relationships>"#;
    let slide_layout = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<p:sldLayout xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" type="blank" preserve="1"><p:cSld name="Blank"><p:spTree><p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="0" cy="0"/><a:chOff x="0" y="0"/><a:chExt cx="0" cy="0"/></a:xfrm></p:grpSpPr></p:spTree></p:cSld><p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr></p:sldLayout>"#;
    let layout_rels = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slideMaster" Target="../slideMasters/slideMaster1.xml"/></Relationships>"#;
    let theme = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<a:theme xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" name="Office Theme"><a:themeElements><a:clrScheme name="Office"><a:dk1><a:sysClr val="windowText" lastClr="000000"/></a:dk1><a:lt1><a:sysClr val="window" lastClr="FFFFFF"/></a:lt1><a:dk2><a:srgbClr val="1F497D"/></a:dk2><a:lt2><a:srgbClr val="EEECE1"/></a:lt2><a:accent1><a:srgbClr val="4F81BD"/></a:accent1><a:accent2><a:srgbClr val="C0504D"/></a:accent2><a:accent3><a:srgbClr val="9BBB59"/></a:accent3><a:accent4><a:srgbClr val="8064A2"/></a:accent4><a:accent5><a:srgbClr val="4BACC6"/></a:accent5><a:accent6><a:srgbClr val="F79646"/></a:accent6><a:hlink><a:srgbClr val="0000FF"/></a:hlink><a:folHlink><a:srgbClr val="800080"/></a:folHlink></a:clrScheme><a:fontScheme name="Office"><a:majorFont><a:latin typeface="Calibri"/><a:ea typeface="宋体"/><a:cs typeface=""/></a:majorFont><a:minorFont><a:latin typeface="Calibri"/><a:ea typeface="宋体"/><a:cs typeface=""/></a:minorFont></a:fontScheme><a:fmtScheme name="Office"><a:fillStyleLst><a:solidFill><a:schemeClr val="phClr"/></a:solidFill><a:solidFill><a:schemeClr val="phClr"/></a:solidFill><a:solidFill><a:schemeClr val="phClr"/></a:solidFill></a:fillStyleLst><a:lnStyleLst><a:ln w="9525"><a:solidFill><a:schemeClr val="phClr"/></a:solidFill></a:ln><a:ln w="9525"><a:solidFill><a:schemeClr val="phClr"/></a:solidFill></a:ln><a:ln w="9525"><a:solidFill><a:schemeClr val="phClr"/></a:solidFill></a:ln></a:lnStyleLst><a:effectStyleLst><a:effectStyle><a:effectLst/></a:effectStyle><a:effectStyle><a:effectLst/></a:effectStyle><a:effectStyle><a:effectLst/></a:effectStyle></a:effectStyleLst><a:bgFillStyleLst><a:solidFill><a:schemeClr val="phClr"/></a:solidFill><a:solidFill><a:schemeClr val="phClr"/></a:solidFill><a:solidFill><a:schemeClr val="phClr"/></a:solidFill></a:bgFillStyleLst></a:fmtScheme></a:themeElements></a:theme>"#;

    let mut entries: Vec<(String, Vec<u8>)> = vec![
        ("[Content_Types].xml".into(), content_types.into_bytes()),
        ("_rels/.rels".into(), root_rels.into_bytes()),
        ("ppt/presentation.xml".into(), presentation.into_bytes()),
        ("ppt/_rels/presentation.xml.rels".into(), pres_rels.into_bytes()),
        ("ppt/slideMasters/slideMaster1.xml".into(), slide_master.as_bytes().to_vec()),
        ("ppt/slideMasters/_rels/slideMaster1.xml.rels".into(), master_rels.as_bytes().to_vec()),
        ("ppt/slideLayouts/slideLayout1.xml".into(), slide_layout.as_bytes().to_vec()),
        ("ppt/slideLayouts/_rels/slideLayout1.xml.rels".into(), layout_rels.as_bytes().to_vec()),
        ("ppt/theme/theme1.xml".into(), theme.as_bytes().to_vec()),
    ];
    let slide_rels = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slideLayout" Target="../slideLayouts/slideLayout1.xml"/></Relationships>"#;
    for (idx, lines) in slides.iter().enumerate() {
        let mut paras = String::new();
        if lines.is_empty() {
            paras.push_str("<a:p/>");
        }
        for line in lines {
            let size = if line.chars().count() <= 24 { 2400 } else { 1800 };
            paras.push_str(&format!(
                "<a:p><a:r><a:rPr lang=\"zh-CN\" sz=\"{}\"/><a:t>{}</a:t></a:r></a:p>",
                size,
                xml_escape(line)
            ));
        }
        let slide = format!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<p:sld xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main"><p:cSld><p:spTree><p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="0" cy="0"/><a:chOff x="0" y="0"/><a:chExt cx="0" cy="0"/></a:xfrm></p:grpSpPr><p:sp><p:nvSpPr><p:cNvPr id="2" name="TextBox"/><p:cNvSpPr txBox="1"/><p:nvPr/></p:nvSpPr><p:spPr><a:xfrm><a:off x="609600" y="457200"/><a:ext cx="10972800" cy="5943600"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom><a:noFill/></p:spPr><p:txBody><a:bodyPr wrap="square"/><a:lstStyle/>{}</p:txBody></p:sp></p:spTree></p:cSld></p:sld>"#,
            paras
        );
        entries.push((format!("ppt/slides/slide{}.xml", idx + 1), slide.into_bytes()));
        entries.push((format!("ppt/slides/_rels/slide{}.xml.rels", idx + 1), slide_rels.as_bytes().to_vec()));
    }
    write_zip(path, &entries)
}

// ---------------------------------------------------------------- PDF 渲染

pub fn pdf_to_png(input: &Path) -> Result<Vec<PathBuf>, String> {
    use hayro::hayro_interpret::InterpreterSettings;
    use hayro::hayro_interpret::hayro_syntax::Pdf;
    use hayro::vello_cpu::color::palette::css::WHITE;
    use hayro::{PixmapSettings, RenderCache, RenderSettings};

    let bytes = std::fs::read(input).map_err(|e| format!("读取 PDF 失败：{}", e))?;
    let pdf = Pdf::new(bytes).map_err(|e| format!("无法打开 PDF：{:?}", e))?;
    let pages = pdf.pages();
    if pages.is_empty() {
        return Err("PDF 中没有页面".into());
    }
    let dir_parent = parent_dir(input);
    let stem = file_stem(input);
    let mut outputs = Vec::new();
    let targets: Vec<PathBuf> = if pages.len() == 1 {
        vec![unique_path(&dir_parent, &format!("{}.png", stem))]
    } else {
        let dir = unique_dir(&dir_parent, &stem);
        std::fs::create_dir_all(&dir).map_err(|e| format!("创建输出目录失败：{}", e))?;
        let digits = pages.len().to_string().len().max(2);
        (0..pages.len())
            .map(|i| dir.join(format!("{}-{:0width$}.png", stem, i + 1, width = digits)))
            .collect()
    };
    let cache = RenderCache::new();
    let interpreter = InterpreterSettings::default();
    let render_settings = RenderSettings::default();
    let scale = PNG_DPI / 72.0;
    for (i, page) in pages.iter().enumerate() {
        let page = pages.get(i).unwrap_or(page);
        let settings = PixmapSettings { x_scale: scale, y_scale: scale, bg_color: WHITE };
        let pix = hayro::render(page, &cache, &interpreter, &render_settings, &settings);
        let png = pix.into_png().map_err(|e| format!("编码 PNG 失败：{:?}", e))?;
        std::fs::write(&targets[i], png).map_err(|e| format!("写入 PNG 失败：{}", e))?;
        outputs.push(targets[i].clone());
    }
    Ok(outputs)
}

pub fn pdf_to_long_image(input: &Path) -> Result<Vec<PathBuf>, String> {
    use hayro::hayro_interpret::InterpreterSettings;
    use hayro::hayro_interpret::hayro_syntax::Pdf;
    use hayro::vello_cpu::color::palette::css::WHITE;
    use hayro::{PixmapSettings, RenderCache, RenderSettings};

    let bytes = std::fs::read(input).map_err(|e| format!("读取 PDF 失败：{}", e))?;
    let pdf = Pdf::new(bytes).map_err(|e| format!("无法打开 PDF：{:?}", e))?;
    let pages = pdf.pages();
    if pages.is_empty() {
        return Err("PDF 中没有页面".into());
    }
    // 先取页面的原始尺寸（pt），决定统一 DPI，保证总高度不超过 60000
    let mut dims: Vec<(f32, f32)> = pages.iter().map(|p| p.render_dimensions()).collect();
    let mut dpi = LONG_DPI;
    loop {
        let scale = dpi / 72.0;
        let total_h: f32 = dims.iter().map(|(_, h)| h * scale).sum();
        if total_h <= LONG_MAX_HEIGHT as f32 || dpi <= 40.0 {
            break;
        }
        dpi = (dpi - 10.0).max(40.0);
    }
    let scale = dpi / 72.0;
    let max_w = dims.iter().map(|(w, _)| *w).fold(0.0f32, f32::max) * scale;
    let width = (max_w.ceil() as u32).max(1).min(4000);
    // 逐页渲染并写入分段画布
    let cache = RenderCache::new();
    let interpreter = InterpreterSettings::default();
    let render_settings = RenderSettings::default();
    let mut segments: Vec<Vec<u8>> = Vec::new();
    let mut seg_heights: Vec<u32> = Vec::new();
    let mut cur: Vec<u8> = Vec::new();
    let mut cur_h: u32 = 0;
    let mut flush = |cur: &mut Vec<u8>, cur_h: &mut u32, segments: &mut Vec<Vec<u8>>, seg_heights: &mut Vec<u32>| {
        if *cur_h > 0 {
            segments.push(std::mem::take(cur));
            seg_heights.push(*cur_h);
            *cur_h = 0;
        }
    };
    for (i, page) in pages.iter().enumerate() {
        let settings = PixmapSettings { x_scale: scale, y_scale: scale, bg_color: WHITE };
        let pix = hayro::render(page, &cache, &interpreter, &render_settings, &settings);
        let pw = pix.width() as u32;
        let ph = pix.height() as u32;
        if ph == 0 || pw == 0 {
            continue;
        }
        if cur_h > 0 && cur_h + ph > LONG_MAX_HEIGHT {
            flush(&mut cur, &mut cur_h, &mut segments, &mut seg_heights);
        }
        let data = pix.data_as_u8_slice();
        let row_bytes = pw as usize * 4;
        cur.resize((width as usize) * ((cur_h + ph) as usize) * 4, 255);
        let x_off = (width.saturating_sub(pw)) / 2;
        for y in 0..ph {
            let dst_start = (((cur_h + y) as usize) * (width as usize) + x_off as usize) * 4;
            let src_start = (y as usize) * row_bytes;
            let copy_bytes = (row_bytes).min((width as usize).saturating_sub(x_off as usize) * 4);
            cur[dst_start..dst_start + copy_bytes].copy_from_slice(&data[src_start..src_start + copy_bytes]);
        }
        cur_h += ph;
        let _ = i;
    }
    flush(&mut cur, &mut cur_h, &mut segments, &mut seg_heights);
    if segments.is_empty() {
        return Err("PDF 页面无法渲染成图片".into());
    }
    let parent = parent_dir(input);
    let stem = file_stem(input);
    let multi = segments.len() > 1;
    let mut outputs = Vec::new();
    for (i, buf) in segments.into_iter().enumerate() {
        let name = if multi {
            format!("{}-长图-{}.png", stem, i + 1)
        } else {
            format!("{}-长图.png", stem)
        };
        let target = unique_path(&parent, &name);
        let img = image::RgbaImage::from_raw(width, seg_heights[i], buf)
            .ok_or_else(|| "拼图失败：像素缓冲区尺寸不匹配".to_string())?;
        img.save(&target).map_err(|e| format!("写入长图失败：{}", e))?;
        outputs.push(target);
    }
    Ok(outputs)
}

// ---------------------------------------------------------------- PDF 压缩

pub fn compress_pdf(input: &Path, level: Level) -> Result<Option<(PathBuf, String)>, String> {
    let (max_side, quality, min_bytes): (u32, u8, usize) = match level {
        Level::High => (2400, 86, 256 * 1024),
        Level::Normal => (1600, 75, 160 * 1024),
        Level::Small => (1200, 62, 96 * 1024),
    };
    let orig_len = std::fs::metadata(input).map(|m| m.len()).unwrap_or(0);
    let mut doc = lopdf::Document::load(input).map_err(|e| format!("无法打开 PDF（可能已加密）：{}", e))?;
    let mut changed = 0usize;
    let mut before_total = 0usize;
    let mut after_total = 0usize;
    for (_id, obj) in doc.objects.iter_mut() {
        let lopdf::Object::Stream(stream) = obj else { continue };
        let is_image = stream.dict.get(b"Subtype").ok().and_then(|o| o.as_name().ok()) == Some(b"Image");
        if !is_image {
            continue;
        }
        // 带蒙版/透明通道的图片不处理
        if stream.dict.get(b"SMask").is_ok() || stream.dict.get(b"Mask").is_ok() {
            continue;
        }
        let width = stream.dict.get(b"Width").ok().and_then(|o| o.as_i64().ok()).unwrap_or(0);
        let height = stream.dict.get(b"Height").ok().and_then(|o| o.as_i64().ok()).unwrap_or(0);
        if width <= 0 || height <= 0 {
            continue;
        }
        let filter = stream.dict.get(b"Filter").ok().and_then(|o| o.as_name().ok()).map(|n| n.to_vec());
        if filter.as_deref() != Some(b"DCTDecode") && filter.as_deref() != Some(b"FlateDecode") {
            continue;
        }
        let original_size = stream.content.len();
        if filter.as_deref() == Some(b"DCTDecode") && original_size < min_bytes {
            continue;
        }
        let img_opt = if filter.as_deref() == Some(b"DCTDecode") {
            image::load_from_memory(&stream.content).ok()
        } else {
            // FlateDecode：只处理 8 位 DeviceRGB / DeviceGray
            let cs = stream.dict.get(b"ColorSpace").ok().and_then(|o| o.as_name().ok()).map(|n| n.to_vec());
            let bpc = stream.dict.get(b"BitsPerComponent").ok().and_then(|o| o.as_i64().ok()).unwrap_or(0);
            if bpc != 8 {
                None
            } else if let Ok(raw) = stream.decompressed_content() {
                match cs.as_deref() {
                    Some(b"DeviceRGB") if raw.len() == (width * height * 3) as usize => image::RgbImage::from_raw(width as u32, height as u32, raw).map(image::DynamicImage::ImageRgb8),
                    Some(b"DeviceGray") if raw.len() == (width * height) as usize => image::GrayImage::from_raw(width as u32, height as u32, raw).map(image::DynamicImage::ImageLuma8),
                    _ => None,
                }
            } else {
                None
            }
        };
        let Some(mut img) = img_opt else { continue };
        let w = img.width();
        let h = img.height();
        let longest = w.max(h);
        if longest > max_side {
            let ratio = max_side as f32 / longest as f32;
            let nw = ((w as f32 * ratio).round() as u32).max(1);
            let nh = ((h as f32 * ratio).round() as u32).max(1);
            img = img.resize_exact(nw, nh, image::imageops::FilterType::Lanczos3);
        }
        let mut jpeg = Vec::new();
        let mut enc = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpeg, quality);
        if enc.encode_image(&img).is_err() || jpeg.is_empty() {
            continue;
        }
        if jpeg.len() + 32 >= original_size {
            continue;
        }
        before_total += original_size;
        after_total += jpeg.len();
        changed += 1;
        stream.content = jpeg;
        let new_len = stream.content.len() as i64;
        stream.dict.set("Filter", lopdf::Object::Name(b"DCTDecode".to_vec()));
        stream.dict.remove(b"DecodeParms");
        stream.dict.set("Width", lopdf::Object::Integer(img.width() as i64));
        stream.dict.set("Height", lopdf::Object::Integer(img.height() as i64));
        stream.dict.set("ColorSpace", lopdf::Object::Name(b"DeviceRGB".to_vec()));
        stream.dict.set("BitsPerComponent", lopdf::Object::Integer(8));
        stream.dict.set("Length", lopdf::Object::Integer(new_len));
    }
    if changed == 0 {
        return Ok(None);
    }
    let dir = parent_dir(input);
    let stem = file_stem(input);
    let target = unique_path(&dir, &format!("{}-压缩.pdf", stem));
    let mut tmp = target.clone();
    tmp.set_extension("pdf.tmp");
    doc.save(&tmp).map_err(|e| format!("写入压缩 PDF 失败：{}", e))?;
    let new_len = std::fs::metadata(&tmp).map(|m| m.len()).unwrap_or(0);
    if new_len == 0 || new_len >= orig_len {
        let _ = std::fs::remove_file(&tmp);
        return Ok(None);
    }
    std::fs::rename(&tmp, &target).or_else(|_| {
        std::fs::copy(&tmp, &target).map(|_| ()).and_then(|_| std::fs::remove_file(&tmp))
    }).map_err(|e| format!("保存压缩 PDF 失败：{}", e))?;
    let note = format!(
        "{} → {}（优化 {} 张图片）",
        super::format_size(orig_len),
        super::format_size(new_len),
        changed
    );
    let (_, _) = (before_total, after_total);
    let (_, _) = split_name(&stem);
    Ok(Some((target, note)))
}