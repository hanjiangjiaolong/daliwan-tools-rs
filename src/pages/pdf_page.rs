//! PDF 拆分合并页：对齐原版 PdfToolsPane —— 「按页拆分」与「多文件合并」两个独立页签。

use crate::app::App;
use crate::core::pdf_tool;
use crate::pages::{page_root, spawn_dialog_task, status_line};
use crate::ui::{self, BtnKind};
use gpui::{AnyElement, Context, ExternalPaths, IntoElement, ParentElement, SharedString, Styled, Window, div, prelude::*, px, rgb};
use std::path::{Path, PathBuf};

fn load_pdf(app: &mut App, path: PathBuf, cx: &mut Context<App>) {
    app.pdf.path = Some(path.clone());
    match pdf_tool::info(&path) {
        Ok(info) => {
            app.pdf.split_msg = Some((format!("已读取 {} · 共 {} 页", path.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default(), info.pages), false));
            app.pdf.info = Some(info);
        }
        Err(e) => {
            app.pdf.info = None;
            app.pdf.split_msg = Some((e, true));
        }
    }
    cx.notify();
}

fn unique_target(dir: &Path, file_name: &str) -> PathBuf {
    let candidate = dir.join(file_name);
    if !candidate.exists() {
        return candidate;
    }
    let p = Path::new(file_name);
    let stem = p.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| "合并结果".into());
    let ext = p.extension().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| "pdf".into());
    for i in 1..=9999 {
        let c = dir.join(format!("{}({}).{}", stem, i, ext));
        if !c.exists() {
            return c;
        }
    }
    candidate
}

pub fn render(app: &mut App, window: &mut Window, cx: &mut Context<App>) -> AnyElement {
    let th = *app.theme();
    let tab = app.pdf.tab.min(1);

    let tabs = div()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(8.0))
        .child(ui::btn("pdf-tab-split", if tab == 0 { BtnKind::TabOn } else { BtnKind::Tab }, "按页拆分", &th).on_click(cx.listener(|this, _: &gpui::ClickEvent, _w, cx| {
            this.pdf.tab = 0;
            cx.notify();
        })))
        .child(ui::btn("pdf-tab-merge", if tab == 1 { BtnKind::TabOn } else { BtnKind::Tab }, "多文件合并", &th).on_click(cx.listener(|this, _: &gpui::ClickEvent, _w, cx| {
            this.pdf.tab = 1;
            cx.notify();
        })));

    let body: AnyElement = if tab == 0 { split_tab(app, window, &th, cx) } else { merge_tab(app, window, &th, cx) };

    page_root("page-pdf")
        .on_drop(cx.listener(|this, paths: &ExternalPaths, _w, cx| {
            let pdfs: Vec<PathBuf> = paths.paths().iter().filter(|p| p.extension().map(|e| e.eq_ignore_ascii_case("pdf")).unwrap_or(false)).cloned().collect();
            if pdfs.len() > 1 {
                // 一次拖入多个 PDF：切到合并页签并追加（去重）。
                let mut added = 0usize;
                for p in pdfs {
                    if !this.pdf.merge_files.iter().any(|f| f == &p) {
                        this.pdf.merge_files.push(p);
                        added += 1;
                    }
                }
                this.pdf.tab = 1;
                this.pdf.merge_msg = Some((format!("已添加 {} 个文件（共 {} 个）", added, this.pdf.merge_files.len()), false));
                cx.notify();
            } else if let Some(first) = pdfs.first() {
                this.pdf.tab = 0;
                load_pdf(this, first.clone(), cx);
            }
        }))
        .child(tabs)
        .child(body)
        .into_any_element()
}

fn split_tab(app: &mut App, window: &mut Window, th: &crate::theme::Theme, cx: &mut Context<App>) -> AnyElement {
    let file_title = match (&app.pdf.path, &app.pdf.info) {
        (Some(p), Some(info)) => format!("{}　（共 {} 页）", p.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default(), info.pages),
        (Some(p), None) => format!("{}　（无法读取页数）", p.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default()),
        _ => "尚未选择 PDF".to_string(),
    };
    let meta_line = match (&app.pdf.path, &app.pdf.info) {
        (_, Some(info)) => format!(
            "{} · PDF {} · {}",
            crate::pages::hash::format_size(info.file_size),
            info.version,
            if info.encrypted { "已加密" } else { "未加密" }
        ),
        _ => "选择或拖入一个 PDF 文件，读取页数与版本信息".to_string(),
    };

    let file_row = div()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(12.0))
        .child(
            div()
                .flex()
                .items_center()
                .justify_center()
                .size(px(38.0))
                .flex_none()
                .rounded(px(9.0))
                .bg(rgb(th.accent_soft))
                .child(ui::icon("pdf-tools", 19.0, th.accent)),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(2.0))
                .flex_1()
                .min_w(px(0.0))
                .child(div().text_size(px(13.0)).font_weight(gpui::FontWeight::MEDIUM).text_color(rgb(th.text)).whitespace_nowrap().overflow_hidden().child(file_title))
                .child(ui::hint(meta_line, th)),
        )
        .child(ui::btn("pdf-choose", BtnKind::Ghost, if app.pdf.path.is_some() { "重新选择" } else { "选择 PDF" }, th).on_click(cx.listener(|_this, _: &gpui::ClickEvent, w, cx| {
            spawn_dialog_task(
                w,
                cx,
                || rfd::FileDialog::new().add_filter("PDF 文档", &["pdf"]).pick_file(),
                |this, _w, cx, path| {
                    if let Some(path) = path {
                        load_pdf(this, path, cx);
                    }
                },
            );
        })))
        .when(app.pdf.path.is_some(), |d| {
            d.child(ui::btn("pdf-clear", BtnKind::Subtle, "移除", th).on_click(cx.listener(|this, _: &gpui::ClickEvent, _w, cx| {
                this.pdf.path = None;
                this.pdf.info = None;
                this.pdf.split_msg = None;
                cx.notify();
            })))
        });

    let range_row = div()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(8.0))
        .child(ui::field_label("页码范围", th).flex_none())
        .child(div().flex_1().min_w(px(0.0)).child(app.pdf.spec.clone()))
        .child(ui::btn("pdf-split-run", BtnKind::Primary, "开始拆分", th).on_click(cx.listener(|this, _: &gpui::ClickEvent, _w, cx| {
            let Some(path) = this.pdf.path.clone() else {
                this.pdf.split_msg = Some(("请先选择 PDF 文件".into(), true));
                cx.notify();
                return;
            };
            let spec = this.pdf.spec.read(cx).content().to_string();
            match pdf_tool::split(&path, &spec) {
                Ok(outs) => {
                    let sample = outs.first().map(|o| o.path.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default()).unwrap_or_default();
                    this.pdf.split_msg = Some((format!("✓ 生成 {} 个文件，例如 {}", outs.len(), sample), false));
                }
                Err(e) => this.pdf.split_msg = Some((format!("✗ {}", e), true)),
            }
            cx.notify();
        })));

    let mut card = ui::card(th)
        .child(file_row)
        .child(div().h(px(1.0)).w_full().bg(rgb(th.border)))
        .child(range_row)
        .child(status_line(&app.pdf.split_msg, th))
        .child(ui::hint("输出到原文件同目录，命名如「合同_p1-3.pdf」；同名文件自动追加序号。页码范围留空则每页拆成一个文件。", th));

    div()
        .flex()
        .flex_col()
        .gap(px(10.0))
        .child(card)
        .into_any_element()
}

fn merge_tab(app: &mut App, window: &mut Window, th: &crate::theme::Theme, cx: &mut Context<App>) -> AnyElement {
    let files = app.pdf.merge_files.clone();
    let sel = app.pdf.merge_sel;

    let tools = div()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(8.0))
        .child(ui::btn("pdf-merge-add", BtnKind::Ghost, "添加 PDF", th).on_click(cx.listener(|_this, _: &gpui::ClickEvent, w, cx| {
            spawn_dialog_task(
                w,
                cx,
                || rfd::FileDialog::new().add_filter("PDF 文档", &["pdf"]).pick_files(),
                |this, _w, cx, paths| {
                    if let Some(paths) = paths {
                        let mut added = 0usize;
                        for p in paths {
                            if !this.pdf.merge_files.contains(&p) {
                                this.pdf.merge_files.push(p);
                                added += 1;
                            }
                        }
                        if added > 0 || !this.pdf.merge_files.is_empty() {
                            this.pdf.merge_msg = Some((format!("已添加 {} 个文件（共 {} 个）", added, this.pdf.merge_files.len()), false));
                        }
                        cx.notify();
                    }
                },
            );
        })))
        .child(ui::btn("pdf-merge-remove", BtnKind::Ghost, "移除选中", th).on_click(cx.listener(|this, _: &gpui::ClickEvent, _w, cx| {
            if let Some(i) = this.pdf.merge_sel.take() {
                if i < this.pdf.merge_files.len() {
                    this.pdf.merge_files.remove(i);
                    if this.pdf.merge_files.is_empty() {
                        this.pdf.merge_sel = None;
                    } else {
                        this.pdf.merge_sel = Some(i.min(this.pdf.merge_files.len() - 1));
                    }
                    cx.notify();
                }
            }
        })))
        .child(ui::btn("pdf-merge-up", BtnKind::Ghost, "上移", th).on_click(cx.listener(|this, _: &gpui::ClickEvent, _w, cx| {
            if let Some(i) = this.pdf.merge_sel {
                if i > 0 && i < this.pdf.merge_files.len() {
                    this.pdf.merge_files.swap(i, i - 1);
                    this.pdf.merge_sel = Some(i - 1);
                    cx.notify();
                }
            }
        })))
        .child(ui::btn("pdf-merge-down", BtnKind::Ghost, "下移", th).on_click(cx.listener(|this, _: &gpui::ClickEvent, _w, cx| {
            if let Some(i) = this.pdf.merge_sel {
                if i + 1 < this.pdf.merge_files.len() {
                    this.pdf.merge_files.swap(i, i + 1);
                    this.pdf.merge_sel = Some(i + 1);
                    cx.notify();
                }
            }
        })))
        .child(div().flex_1())
        .child(ui::hint(format!("共 {} 个文件 · 列表顺序即合并顺序", files.len()), th));

    let mut list = div()
        .id("pdf-merge-list")
        .flex()
        .flex_col()
        .gap(px(2.0))
        .flex_1()
        .min_h(px(180.0))
        .rounded(px(8.0))
        .border_1()
        .border_color(rgb(th.border))
        .bg(rgb(th.input_bg))
        .p(px(4.0))
        .overflow_y_scroll();
    if files.is_empty() {
        list = list.child(
            div()
                .flex()
                .flex_1()
                .items_center()
                .justify_center()
                .py(px(36.0))
                .child(ui::hint("添加要合并的 PDF，顺序即页面顺序", th)),
        );
    } else {
        for (i, f) in files.iter().enumerate() {
            let name = f.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
            let size = std::fs::metadata(f).map(|m| crate::pages::hash::format_size(m.len())).unwrap_or_default();
            let selected = sel == Some(i);
            list = list.child(
                div()
                    .id(SharedString::from(format!("pdf-mrow-{}", i)))
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(8.0))
                    .px(px(10.0))
                    .py(px(7.0))
                    .rounded(px(6.0))
                    .cursor_pointer()
                    .when(selected, |d| d.bg(rgb(th.accent_soft)).border_1().border_color(rgb(th.accent_line)))
                    .when(!selected, |d| d.hover(move |s| s.bg(rgb(th.hover))))
                    .on_click(cx.listener(move |this, _: &gpui::ClickEvent, _w, cx| {
                        this.pdf.merge_sel = Some(i);
                        cx.notify();
                    }))
                    .child(div().w(px(24.0)).flex_none().text_size(px(11.5)).font_weight(gpui::FontWeight::MEDIUM).text_color(rgb(if selected { th.accent } else { th.text_3 })).child(format!("{}", i + 1)))
                    .child(div().flex_1().min_w(px(0.0)).text_size(px(12.5)).text_color(rgb(th.text)).whitespace_nowrap().overflow_hidden().child(name))
                    .child(div().flex_none().text_size(px(11.0)).text_color(rgb(th.text_3)).child(size)),
            );
        }
    }

    let name_row = div()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(8.0))
        .child(ui::field_label("输出文件名", th).flex_none())
        .child(div().flex_1().min_w(px(0.0)).child(app.pdf.merge_name.clone()))
        .child(ui::btn("pdf-merge-run", BtnKind::Primary, "合并", th).on_click(cx.listener(|this, _: &gpui::ClickEvent, _w, cx| {
            if this.pdf.merge_files.len() < 2 {
                this.pdf.merge_msg = Some(("至少需要两个 PDF 才能合并".into(), true));
                cx.notify();
                return;
            }
            let first = this.pdf.merge_files[0].clone();
            let dir = first.parent().map(|p| p.to_path_buf()).unwrap_or_else(|| PathBuf::from("."));
            let mut name = this.pdf.merge_name.read(cx).content().trim().to_string();
            if name.is_empty() {
                name = "合并结果".into();
            }
            if !name.to_lowercase().ends_with(".pdf") {
                name.push_str(".pdf");
            }
            let out = unique_target(&dir, &name);
            match pdf_tool::merge(&this.pdf.merge_files, &out) {
                Ok(pages) => {
                    let fname = out.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
                    this.pdf.merge_msg = Some((format!("✓ 已合并 {} 个文件（共 {} 页）→ {}", this.pdf.merge_files.len(), pages, fname), false));
                }
                Err(e) => this.pdf.merge_msg = Some((format!("✗ {}", e), true)),
            }
            cx.notify();
        })));

    let mut card = ui::card(th)
        .child(tools)
        .child(list)
        .child(div().h(px(1.0)).w_full().bg(rgb(th.border)))
        .child(name_row)
        .child(status_line(&app.pdf.merge_msg, th))
        .child(ui::hint("合并顺序即列表顺序（点击列表项可选中，再使用上移 / 下移）；输出到第一个文件所在目录，同名文件自动追加序号。", th));

    div()
        .flex()
        .flex_col()
        .gap(px(10.0))
        .child(card)
        .into_any_element()
}