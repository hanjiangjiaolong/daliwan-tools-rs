//! 图片信息页：预览 + 元数据 / EXIF 查看、去除元信息、压缩。

use crate::app::{App, MenuId};
use crate::core::image_meta::{self, CompressLevel, ImageInfo};
use crate::pages::base64_page::to_render_image;
use crate::pages::{dropdown, page_root, spawn_dialog_task};
use crate::ui::{self, BtnKind};
use gpui::{AnyElement, Context, ExternalPaths, IntoElement, ParentElement, SharedString, Styled, Window, div, prelude::*, px, rgb};
use std::path::PathBuf;

const LEVELS: [CompressLevel; 4] = [CompressLevel::High, CompressLevel::Normal, CompressLevel::Compact, CompressLevel::Tiny];

fn load_image(app: &mut App, path: PathBuf, cx: &mut Context<App>) {
    let bytes = std::fs::read(&path);
    app.img_meta.path = Some(path.clone());
    app.img_meta.preview = bytes.as_ref().ok().and_then(|b| to_render_image(b));
    match image_meta::inspect(&path) {
        Ok(info) => {
            let n = info.exif.len();
            app.img_meta.msg = Some((format!("已读取 {} · {} 条元数据", info.file_name, n), false));
            app.img_meta.info = Some(info);
        }
        Err(e) => {
            app.img_meta.info = None;
            app.img_meta.msg = Some((format!("读取失败：{}", e), true));
        }
    }
    cx.notify();
}

pub fn render(app: &mut App, window: &mut Window, cx: &mut Context<App>) -> AnyElement {
    let th = *app.theme();
    let copied = app.copied_key == Some("imgmeta-copy");
    let open_level = app.open_menu == Some(MenuId::ImgCompress);
    let level = LEVELS[app.img_meta.level];

    let toolbar = div()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(8.0))
        .child(ui::btn("imgmeta-choose", BtnKind::Primary, "选择图片", &th).on_click(cx.listener(|_this, _: &gpui::ClickEvent, w, cx| {
            spawn_dialog_task(
                w,
                cx,
                || {
                    rfd::FileDialog::new()
                        .add_filter("图片文件", &["png", "jpg", "jpeg", "gif", "bmp", "webp", "tif", "tiff", "ico"])
                        .pick_file()
                },
                |this, _w, cx, path| {
                    if let Some(path) = path {
                        load_image(this, path, cx);
                    }
                },
            );
        })))
        .child(ui::btn("imgmeta-clear", BtnKind::Ghost, "清空", &th).on_click(cx.listener(|this, _: &gpui::ClickEvent, _w, cx| {
            this.img_meta.path = None;
            this.img_meta.info = None;
            this.img_meta.preview = None;
            this.img_meta.msg = None;
            cx.notify();
        })))
        .child(
            ui::btn("imgmeta-copy", if copied { BtnKind::CopyDone } else { BtnKind::Copy }, if copied { "已复制" } else { "复制全部" }, &th).on_click(cx.listener(|this, _: &gpui::ClickEvent, _w, cx| {
                if let Some(info) = &this.img_meta.info {
                    let text = info_to_text(info);
                    this.copy(&text, "imgmeta-copy", cx);
                }
                cx.notify();
            })),
        )
        .child(div().flex_1())
        .child(ui::field_label("压缩", &th))
        .child(dropdown("imgmeta-level", level.display(), open_level, 142.0, LEVELS.iter().map(|l| SharedString::from(l.display())).collect(), app.img_meta.level, MenuId::ImgCompress, &th, cx, |this, i| {
            this.img_meta.level = i;
            this.settings.image_compress_level = LEVELS[i].key().to_string();
            this.settings.save();
        }))
        .child(ui::btn("imgmeta-compress", BtnKind::Ghost, "压缩图片…", &th).on_click(cx.listener(|this, _: &gpui::ClickEvent, w, cx| {
            let Some(path) = this.img_meta.path.clone() else {
                this.img_meta.msg = Some(("请先选择图片".into(), true));
                cx.notify();
                return;
            };
            let lv = LEVELS[this.img_meta.level];
            let stem = path.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| "image".into());
            let is_jpg = matches!(image::guess_format(&std::fs::read(&path).unwrap_or_default()), Ok(image::ImageFormat::Jpeg));
            let default_name = format!("{}-compressed.{}", stem, if is_jpg { "jpg" } else { "png" });
            spawn_dialog_task(
                w,
                cx,
                move || {
                    rfd::FileDialog::new()
                        .set_file_name(default_name)
                        .add_filter("图片文件", &["png", "jpg", "jpeg"])
                        .save_file()
                },
                move |this, _w, cx, out| {
                    if let Some(out) = out {
                        match image_meta::compress(&path, lv) {
                            Ok((bytes, fmt)) => {
                                let before = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
                                match std::fs::write(&out, &bytes) {
                                    Ok(_) => {
                                        let pct = if before > 0 { 100.0 - bytes.len() as f64 * 100.0 / before as f64 } else { 0.0 };
                                        this.img_meta.msg = Some((format!("已压缩为 {}（{}，{} → {}，节省 {:.0}%）", out.display(), fmt, crate::pages::hash::format_size(before), crate::pages::hash::format_size(bytes.len() as u64), pct), false));
                                    }
                                    Err(e) => this.img_meta.msg = Some((format!("保存失败：{}", e), true)),
                                }
                            }
                            Err(e) => this.img_meta.msg = Some((e, true)),
                        }
                        cx.notify();
                    }
                },
            );
        })))
        .child(ui::btn("imgmeta-strip", BtnKind::Ghost, "去除元信息…", &th).on_click(cx.listener(|this, _: &gpui::ClickEvent, w, cx| {
            let Some(path) = this.img_meta.path.clone() else {
                this.img_meta.msg = Some(("请先选择图片".into(), true));
                cx.notify();
                return;
            };
            let stem = path.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| "image".into());
            let ext = path.extension().map(|e| e.to_string_lossy().to_string()).unwrap_or_else(|| "png".into());
            let default_name = format!("{}-clean.{}", stem, ext);
            spawn_dialog_task(
                w,
                cx,
                move || rfd::FileDialog::new().set_file_name(default_name).save_file(),
                move |this, _w, cx, out| {
                    if let Some(out) = out {
                        match image_meta::strip_metadata(&path) {
                            Ok((bytes, fmt)) => match std::fs::write(&out, &bytes) {
                                Ok(_) => {
                                    this.img_meta.msg = Some((format!("已去除元信息并保存为 {}（{}）", out.display(), fmt), false));
                                    load_image(this, out, cx);
                                }
                                Err(e) => this.img_meta.msg = Some((format!("保存失败：{}", e), true)),
                            },
                            Err(e) => this.img_meta.msg = Some((e, true)),
                        }
                        cx.notify();
                    }
                },
            );
        })));

    let has_image = app.img_meta.path.is_some();
    let mut preview_box = div()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .w(px(300.0))
        .h(px(260.0))
        .flex_none()
        .rounded(px(12.0))
        .bg(rgb(th.surface_2))
        .border_1()
        .border_color(rgb(th.border));
    match app.img_meta.preview.clone() {
        Some(img) => {
            preview_box = preview_box.child(gpui::img(img).w(px(276.0)).h(px(236.0)).object_fit(gpui::ObjectFit::Contain));
        }
        None => {
            preview_box = preview_box
                .child(ui::icon("img-meta", 34.0, th.text_3))
                .child(div().pt(px(6.0)).text_size(px(12.0)).text_color(rgb(th.text_3)).child(if has_image { "该格式不支持预览" } else { "尚未选择图片" }))
                .child(div().text_size(px(10.5)).text_color(rgb(th.text_3)).child("拖入图片即可读取元数据"));
        }
    }

    let mut meta = div()
        .id("imgmeta-meta")
        .flex()
        .flex_col()
        .flex_1()
        .min_w(px(0.0))
        .h(px(260.0))
        .overflow_y_scroll()
        .rounded(px(10.0))
        .bg(rgb(th.surface_2))
        .border_1()
        .border_color(rgb(th.border))
        .p(px(12.0))
        .gap(px(4.0));
    if let Some(info) = &app.img_meta.info {
        meta = meta
            .child(ui::section_label("基本信息", &th))
            .child(kv("文件名", &info.file_name, &th))
            .child(kv("文件大小", &format!("{}（{} 字节）", crate::pages::hash::format_size(info.file_size), info.file_size), &th))
            .child(kv("格式", &info.format, &th))
            .child(kv("尺寸", &format!("{} × {} 像素", info.width, info.height), &th))
            .child(kv("色彩模式", &format!("{}{}", info.color_model, if info.has_alpha { "（含透明通道）" } else { "" }), &th))
            .child(kv("位深", &format!("{} 位", info.bit_depth), &th))
            .child(kv("DPI", &info.dpi.map(|(x, y)| format!("{:.0} × {:.0}", x, y)).unwrap_or_else(|| "未记录".into()), &th));
        if !info.note.is_empty() {
            meta = meta.child(kv("说明", &info.note, &th));
        }
        meta = meta.child(ui::hline(&th)).child(ui::section_label(&format!("EXIF 元数据（{} 条）", info.exif.len()), &th));
        if info.exif.is_empty() {
            meta = meta.child(ui::hint("无 EXIF 元数据", &th));
        } else {
            for (k, v) in &info.exif {
                meta = meta.child(kv(k, v, &th));
            }
        }
    } else {
        meta = meta.child(ui::hint("选择或拖入图片后，这里会显示尺寸、格式、色彩与 EXIF 信息。", &th));
    }

    page_root("page-imgmeta")
        .id("page-imgmeta-root")
        .on_drop(cx.listener(|this, paths: &ExternalPaths, _w, cx| {
            if let Some(p) = paths.paths().first() {
                load_image(this, p.clone(), cx);
            }
        }))
        .child(toolbar)
        .child(
            div()
                .flex()
                .flex_row()
                .gap(px(14.0))
                .child(preview_box)
                .child(meta),
        )
        .child(crate::pages::status_line(&app.img_meta.msg, &th))
        .into_any_element()
}

fn kv(k: &str, v: &str, th: &crate::theme::Theme) -> AnyElement {
    div()
        .flex()
        .flex_row()
        .items_start()
        .gap(px(10.0))
        .py(px(2.0))
        .child(div().w(px(96.0)).flex_none().text_size(px(11.5)).text_color(rgb(th.text_3)).child(k.to_string()))
        .child(div().flex_1().min_w(px(0.0)).text_size(px(11.5)).font_family(ui::MONO_FONT).text_color(rgb(th.text)).child(v.to_string()))
        .into_any_element()
}

fn info_to_text(info: &ImageInfo) -> String {
    let mut s = String::new();
    s.push_str(&format!("文件名: {}\n文件大小: {} 字节\n格式: {}\n尺寸: {} × {}\n色彩模式: {}\n位深: {}\nDPI: {}\n",
        info.file_name, info.file_size, info.format, info.width, info.height, info.color_model, info.bit_depth,
        info.dpi.map(|(x, y)| format!("{:.0} × {:.0}", x, y)).unwrap_or_else(|| "未记录".into())));
    if !info.note.is_empty() {
        s.push_str(&format!("说明: {}\n", info.note));
    }
    for (k, v) in &info.exif {
        s.push_str(&format!("{}: {}\n", k, v));
    }
    s
}