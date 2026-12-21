//! 图片转 PDF 页：多图合成一份 PDF。

use crate::app::{App, MenuId};
use crate::core::pdf_tool::{self, PageFit};
use crate::pages::{dropdown, page_root, spawn_dialog_task, status_line};
use crate::ui::{self, BtnKind};
use gpui::{AnyElement, Context, ExternalPaths, IntoElement, ParentElement, SharedString, Styled, Window, div, prelude::*, px, rgb};

const FITS: [PageFit; 3] = [PageFit::ImageSize, PageFit::A4, PageFit::A4Landscape];

pub fn render(app: &mut App, window: &mut Window, cx: &mut Context<App>) -> AnyElement {
    let th = *app.theme();
    let open_fit = app.open_menu == Some(MenuId::PageFit);

    let toolbar = div()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(8.0))
        .child(ui::btn("i2p-add", BtnKind::Primary, "添加图片", &th).on_click(cx.listener(|_this, _: &gpui::ClickEvent, w, cx| {
            spawn_dialog_task(
                w,
                cx,
                || {
                    rfd::FileDialog::new()
                        .add_filter("图片文件", &["png", "jpg", "jpeg", "bmp", "webp", "tif", "tiff", "gif"])
                        .pick_files()
                },
                |this, _w, cx, paths| {
                    if let Some(paths) = paths {
                        this.img2pdf.files.extend(paths);
                        cx.notify();
                    }
                },
            );
        })))
        .child(ui::btn("i2p-clear", BtnKind::Ghost, "清空", &th).on_click(cx.listener(|this, _: &gpui::ClickEvent, _w, cx| {
            this.img2pdf.files.clear();
            this.img2pdf.msg = None;
            cx.notify();
        })))
        .child(ui::field_label("页面尺寸", &th))
        .child(dropdown("i2p-fit", FITS[app.img2pdf.fit].display(), open_fit, 216.0, FITS.iter().map(|f| SharedString::from(f.display())).collect(), app.img2pdf.fit, MenuId::PageFit, &th, cx, |this, i| this.img2pdf.fit = i))
        .child(div().flex_1())
        .child(ui::btn("i2p-run", BtnKind::Primary, "生成 PDF…", &th).on_click(cx.listener(|this, _: &gpui::ClickEvent, w, cx| {
            if this.img2pdf.files.is_empty() {
                this.img2pdf.msg = Some(("请先添加至少一张图片".into(), true));
                cx.notify();
                return;
            }
            let files = this.img2pdf.files.clone();
            let fit = FITS[this.img2pdf.fit];
            spawn_dialog_task(
                w,
                cx,
                || {
                    rfd::FileDialog::new()
                        .set_file_name("images.pdf")
                        .add_filter("PDF 文档", &["pdf"])
                        .save_file()
                },
                move |this, _w, cx, out| {
                    if let Some(out) = out {
                        let out = if out.extension().is_none() { out.with_extension("pdf") } else { out };
                        match pdf_tool::images_to_pdf(&files, &out, fit) {
                            Ok(n) => this.img2pdf.msg = Some((format!("✓ 已生成 PDF（{} 页）→ {}", n, out.display()), false)),
                            Err(e) => this.img2pdf.msg = Some((e, true)),
                        }
                        cx.notify();
                    }
                },
            );
        })));

    let mut list = div()
        .id("i2p-list")
        .flex()
        .flex_col()
        .flex_1()
        .min_h(px(220.0))
        .overflow_y_scroll()
        .gap(px(4.0))
        .p(px(10.0))
        .rounded(px(10.0))
        .bg(rgb(th.surface_2))
        .border_1()
        .border_color(rgb(th.border));
    if app.img2pdf.files.is_empty() {
        list = list
            .child(div().flex().items_center().justify_center().h(px(200.0)).text_size(px(12.0)).text_color(rgb(th.text_3)).child("点击「添加图片」或把图片拖到这里（按添加顺序合成）"));
    } else {
        for (i, f) in app.img2pdf.files.iter().enumerate() {
            let name = f.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
            let size = std::fs::metadata(f).map(|m| crate::pages::hash::format_size(m.len())).unwrap_or_default();
            list = list.child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(10.0))
                    .px(px(10.0))
                    .py(px(6.0))
                    .rounded(px(7.0))
                    .bg(rgb(th.surface))
                    .border_1()
                    .border_color(rgb(th.border))
                    .child(div().w(px(24.0)).text_size(px(11.5)).text_color(rgb(th.text_3)).child(format!("{}", i + 1)))
                    .child(ui::icon("img2pdf", 14.0, th.icon))
                    .child(div().flex_1().min_w(px(0.0)).text_size(px(12.0)).text_color(rgb(th.text)).whitespace_nowrap().overflow_hidden().child(name))
                    .child(div().text_size(px(11.0)).text_color(rgb(th.text_3)).child(size))
                    .child(ui::btn(SharedString::from(format!("i2p-rm-{}", i)), BtnKind::Subtle, "移除", &th).on_click(cx.listener(move |this, _: &gpui::ClickEvent, _w, cx| {
                        if i < this.img2pdf.files.len() {
                            this.img2pdf.files.remove(i);
                        }
                        cx.notify();
                    }))),
            );
        }
    }

    page_root("page-img2pdf")
        .on_drop(cx.listener(|this, paths: &ExternalPaths, _w, cx| {
            for p in paths.paths() {
                this.img2pdf.files.push(p.clone());
            }
            cx.notify();
        }))
        .child(toolbar)
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .child(ui::section_label(&format!("图片列表（{} 张）", app.img2pdf.files.len()), &th))
                .child(ui::hint("支持 PNG / JPG / BMP / WEBP / TIFF / GIF", &th)),
        )
        .child(list)
        .child(status_line(&app.img2pdf.msg, &th))
        .into_any_element()
}