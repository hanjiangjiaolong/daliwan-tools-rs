//! 用 printpdf 生成带中文嵌入式字体的 PDF（Office → PDF、CSV → PDF 共用）。

use printpdf::*;

const PAGE_W: f32 = 210.0;
const PAGE_H: f32 = 297.0;
const MARGIN_X: f32 = 16.0;
const MARGIN_TOP: f32 = 16.0;
const MARGIN_BOTTOM: f32 = 16.0;
const LINE_FACTOR_PT: f32 = 1.32;

pub struct PdfWriter {
    doc: PdfDocument,
    font: Option<PdfFontHandle>,
    pages: Vec<PdfPage>,
    ops: Vec<Op>,
    page_w: f32,
    page_h: f32,
    y: f32,
    font_size: f32,
}

impl PdfWriter {
    pub fn new(title: &str) -> Result<Self, String> {
        Self::with_size(title, PAGE_W, PAGE_H, 10.5)
    }

    pub fn landscape(title: &str) -> Result<Self, String> {
        Self::with_size(title, PAGE_H, PAGE_W, 10.5)
    }

    fn with_size(title: &str, page_w: f32, page_h: f32, font_size: f32) -> Result<Self, String> {
        let mut doc = PdfDocument::new(title);
        let mut warnings = Vec::new();
        let font = load_cjk_font(&mut warnings);
        let font_handle = if let Some(parsed) = font {
            let id = doc.add_font(&parsed);
            Some(PdfFontHandle::External(id))
        } else {
            None
        };
        Ok(Self {
            doc,
            font: font_handle,
            pages: Vec::new(),
            ops: Vec::new(),
            page_w,
            page_h,
            y: MARGIN_TOP,
            font_size,
        })
    }

    pub fn set_font_size(&mut self, size: f32) {
        self.font_size = size;
    }

    fn line_height(&self, size: f32) -> f32 {
        size * 0.3528 * LINE_FACTOR_PT
    }

    fn ensure_space(&mut self, needed_mm: f32) {
        if self.y + needed_mm > self.page_h - MARGIN_BOTTOM && self.y > MARGIN_TOP + 0.01 {
            self.finish_page();
        }
    }

    fn finish_page(&mut self) {
        let mut ops = std::mem::take(&mut self.ops);
        ops.insert(0, Op::SetFillColor { col: Color::Greyscale(Greyscale::new(0.0, None)) });
        self.pages.push(PdfPage::new(Mm(self.page_w), Mm(self.page_h), ops));
        self.y = MARGIN_TOP;
    }

    pub fn new_page(&mut self) {
        if !self.ops.is_empty() {
            self.finish_page();
        } else {
            self.y = MARGIN_TOP;
        }
    }

    pub fn add_space(&mut self, mm: f32) {
        self.y += mm;
    }

    fn draw_text_at(&mut self, x_mm: f32, top_y_mm: f32, text: &str, size: f32) {
        if text.is_empty() {
            return;
        }
        let baseline = self.page_h - top_y_mm - size * 0.3528 * 0.92;
        self.ops.push(Op::StartTextSection);
        self.ops.push(Op::SetFillColor { col: Color::Greyscale(Greyscale::new(0.0, None)) });
        self.ops.push(Op::SetTextCursor { pos: Point::new(Mm(x_mm), Mm(baseline)) });
        let handle = self.font.clone().unwrap_or(PdfFontHandle::Builtin(BuiltinFont::Helvetica));
        self.ops.push(Op::SetFont { font: handle, size: Pt(size) });
        self.ops.push(Op::ShowText { items: vec![TextItem::Text(text.to_string())] });
        self.ops.push(Op::EndTextSection);
    }

    /// 以当前字号添加一段文字（自动按页宽折行并翻页）。
    pub fn add_text(&mut self, text: &str) {
        let size = self.font_size;
        let line_h = self.line_height(size);
        let avail = self.page_w - MARGIN_X * 2.0;
        for raw_line in text.split('\n') {
            let lines = wrap_text(raw_line, size, avail);
            for line in lines {
                self.ensure_space(line_h);
                let y = self.y;
                self.draw_text_at(MARGIN_X, y, &line, size);
                self.y += line_h;
            }
        }
    }

    pub fn add_heading(&mut self, text: &str, size: f32, space_before_mm: f32, space_after_mm: f32) {
        self.y += space_before_mm;
        let line_h = self.line_height(size);
        let avail = self.page_w - MARGIN_X * 2.0;
        for line in wrap_text(text, size, avail) {
            self.ensure_space(line_h);
            let y = self.y;
            self.draw_text_at(MARGIN_X, y, &line, size);
            self.y += line_h;
        }
        self.y += space_after_mm;
    }

    /// 渲染简单表格：表头灰底加粗（同字体），带边框，跨页重复表头。
    pub fn add_table(&mut self, rows: &[Vec<String>], font_size: f32) {
        if rows.is_empty() {
            return;
        }
        let max_cols = rows.iter().map(|r| r.len()).max().unwrap_or(0).max(1);
        let avail = self.page_w - MARGIN_X * 2.0;
        // 按各列内容最大长度分配列宽（中文按 2 个宽度单位）
        let mut weights = vec![1.0f32; max_cols];
        for row in rows.iter().take(200) {
            for (i, cell) in row.iter().enumerate() {
                if i < max_cols {
                    let w = cell.chars().map(display_width).sum::<f32>().max(1.0);
                    weights[i] = weights[i].max(w.min(40.0));
                }
            }
        }
        let total: f32 = weights.iter().sum::<f32>().max(1.0);
        let col_w: Vec<f32> = weights.iter().map(|w| (w / total * avail).max(8.0)).collect();
        let line_h = self.line_height(font_size);
        let pad = 1.4f32;

        let draw_row = |w: &mut PdfWriter, row: &[String], header: bool| {
            let mut cell_lines: Vec<Vec<String>> = Vec::with_capacity(max_cols);
            for (i, w_mm) in col_w.iter().enumerate() {
                let text = row.get(i).cloned().unwrap_or_default();
                let inner = (w_mm - pad * 2.0).max(4.0);
                let mut lines = wrap_text(&text, font_size, inner);
                if lines.len() > 14 {
                    lines.truncate(14);
                    if let Some(last) = lines.last_mut() {
                        last.push('…');
                    }
                }
                cell_lines.push(lines);
            }
            let max_lines = cell_lines.iter().map(|l| l.len()).max().unwrap_or(1);
            let row_h = max_lines as f32 * line_h + pad * 2.0;
            w.ensure_space(row_h);
            let top = w.y;
            let mut x = MARGIN_X;
            for (i, lines) in cell_lines.iter().enumerate() {
                let width = col_w[i];
                let bottom_pt = (w.page_h - top - row_h) * 72.0 / 25.4;
                let rect = Rect {
                    x: Pt(x * 72.0 / 25.4),
                    y: Pt(bottom_pt),
                    width: Pt(width * 72.0 / 25.4),
                    height: Pt(row_h * 72.0 / 25.4),
                    mode: Some(PaintMode::Fill),
                    winding_order: Some(WindingOrder::NonZero),
                };
                w.ops.push(Op::SetFillColor {
                    col: if header {
                        Color::Greyscale(Greyscale::new(0.88, None))
                    } else {
                        Color::Greyscale(Greyscale::new(1.0, None))
                    },
                });
                w.ops.push(Op::DrawRectangle { rectangle: rect.clone() });
                let mut border = rect;
                border.mode = Some(PaintMode::Stroke);
                w.ops.push(Op::SetOutlineColor { col: Color::Greyscale(Greyscale::new(0.72, None)) });
                w.ops.push(Op::SetOutlineThickness { pt: Pt(0.4) });
                w.ops.push(Op::DrawRectangle { rectangle: border });
                for (li, line) in lines.iter().enumerate() {
                    let ty = top + pad + li as f32 * line_h;
                    w.draw_text_at(x + pad, ty, line, font_size);
                }
                x += width;
            }
            w.y += row_h;
        };

        let header = rows[0].clone();
        draw_row(self, &header, true);
        for row in rows.iter().skip(1) {
            let needed = line_h + pad * 2.0 + 1.0;
            if self.y + needed > self.page_h - MARGIN_BOTTOM {
                self.finish_page();
                draw_row(self, &header, true);
            }
            draw_row(self, row, false);
        }
    }

    pub fn finish(mut self) -> Result<Vec<u8>, String> {
        if !self.ops.is_empty() || self.pages.is_empty() {
            self.finish_page();
        }
        let _opts = PdfSaveOptions::default();
        let _ = &self.doc;
        // 用全部页面替换空文档并保存
        self.doc.with_pages(std::mem::take(&mut self.pages));
        let mut warnings = Vec::new();
        let bytes = self.doc.save(&_opts, &mut warnings);
        if bytes.is_empty() {
            return Err("生成的 PDF 内容为空".into());
        }
        Ok(bytes)
    }
}

fn load_cjk_font(warnings: &mut Vec<PdfFontParseWarning>) -> Option<ParsedFont> {
    let candidates: [(&str, usize); 4] = [
        (r"C:\Windows\Fonts\simhei.ttf", 0),
        (r"C:\Windows\Fonts\msyh.ttc", 0),
        (r"C:\Windows\Fonts\simsun.ttc", 0),
        (r"C:\Windows\Fonts\simhei.ttf", 0),
    ];
    for (path, idx) in candidates {
        if let Ok(bytes) = std::fs::read(path) {
            if let Some(f) = ParsedFont::from_bytes(&bytes, idx, warnings) {
                return Some(f);
            }
        }
    }
    None
}

fn display_width(c: char) -> f32 {
    if c.is_ascii() {
        if c == ' ' { 0.32 } else { 0.56 }
    } else {
        1.0
    }
}

/// 按估算字宽折行（中文按 1em，ASCII 按约 0.56em）。
pub fn wrap_text(text: &str, font_size_pt: f32, avail_mm: f32) -> Vec<String> {
    if text.is_empty() {
        return vec![String::new()];
    }
    let pt_to_mm = 0.3528;
    let avail_units = avail_mm / (font_size_pt * pt_to_mm);
    let mut out = Vec::new();
    for hard in text.split('\n') {
        if hard.is_empty() {
            out.push(String::new());
            continue;
        }
        let mut cur = String::new();
        let mut used = 0.0f32;
        for ch in hard.chars() {
            if ch == '\r' {
                continue;
            }
            let w = display_width(ch);
            if used + w > avail_units && !cur.is_empty() {
                out.push(std::mem::take(&mut cur));
                used = 0.0;
            }
            if ch == '\t' {
                cur.push_str("    ");
                used += 4.0 * 0.56;
            } else {
                cur.push(ch);
                used += w;
            }
        }
        out.push(cur);
    }
    out
}