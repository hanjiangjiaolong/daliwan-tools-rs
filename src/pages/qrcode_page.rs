//! 二维码页：文本生成二维码（实时预览），支持保存 / 复制图片，以及
//! 从图片文件、剪贴板位图 / 文件、整页拖入识别二维码。

use crate::app::{App, MenuId};
use crate::pages::{dropdown, page_root, spawn_dialog_task, status_line};
use crate::ui::{self, BtnKind};
use gpui::{AnyElement, Context, ExternalPaths, Focusable, IntoElement, ParentElement, SharedString, Styled, Window, div, prelude::*, px, rgb};
use qrcode::{EcLevel, QrCode};
use std::borrow::Cow;
use std::path::Path;
use std::sync::Arc;
use std::time::Instant;

/// 与原版一致：期望边长 256 / 384 / 512 / 768 / 1024 像素，默认 512。
const SIZES: [u32; 5] = [256, 384, 512, 768, 1024];
const LEVELS: [(&str, EcLevel); 4] = [
    ("L · 约 7%", EcLevel::L),
    ("M · 约 15%", EcLevel::M),
    ("Q · 约 25%", EcLevel::Q),
    ("H · 约 30%", EcLevel::H),
];
const PREVIEW_LIMIT: usize = 52;

fn fnv(s: &str) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in s.as_bytes() {
        h ^= *b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

/// 把二维码按期望边长生成位图：模块取整缩放，四周留白 2 个模块（与 ZXing QRCodeWriter 一致）。
fn qr_layout(text: &str, size: u32, level: EcLevel) -> Result<(Vec<qrcode::Color>, usize, u32), String> {
    let code = QrCode::with_error_correction_level(text.as_bytes(), level).map_err(|_| "内容过长，超出二维码容量（约 2900 字节），请缩短后重试".to_string())?;
    let w = code.width();
    let quiet = 2usize;
    let modules = w + quiet * 2;
    let scale = ((size as usize) / modules).max(1) as u32;
    Ok((code.to_colors(), w, scale))
}

fn generate(text: &str, size: u32, level: EcLevel, dark_fg: bool) -> Result<(Arc<gpui::RenderImage>, u32, u32), String> {
    let (colors, w, scale) = qr_layout(text, size, level)?;
    let quiet = 2u32;
    let total = (w as u32 + quiet * 2) * scale;
    let (fg, bg): ([u8; 3], [u8; 3]) = if dark_fg { ([0x11, 0x12, 0x16], [0xff, 0xff, 0xff]) } else { ([0xff, 0xff, 0xff], [0x11, 0x12, 0x16]) };
    let mut buf = vec![0u8; (total * total * 4) as usize];
    for y in 0..total {
        for x in 0..total {
            let mx = (x / scale) as i32 - quiet as i32;
            let my = (y / scale) as i32 - quiet as i32;
            let dark = if mx >= 0 && my >= 0 && (mx as usize) < w && (my as usize) < w {
                colors[my as usize * w + mx as usize] == qrcode::Color::Dark
            } else {
                false
            };
            let c = if dark { fg } else { bg };
            let i = ((y * total + x) * 4) as usize;
            // BGRA 顺序
            buf[i] = c[2];
            buf[i + 1] = c[1];
            buf[i + 2] = c[0];
            buf[i + 3] = 0xff;
        }
    }
    let img = image::RgbaImage::from_raw(total, total, buf).ok_or_else(|| "图像缓冲创建失败".to_string())?;
    Ok((Arc::new(gpui::RenderImage::new(vec![image::Frame::new(img)])), total, total))
}

/// 生成标准 RGBA 像素缓冲（剪贴板复制图片用）。
fn build_rgba(text: &str, size: u32, level: EcLevel, dark_fg: bool) -> Result<(u32, u32, Vec<u8>), String> {
    let (colors, w, scale) = qr_layout(text, size, level)?;
    let quiet = 2u32;
    let total = (w as u32 + quiet * 2) * scale;
    let (fg, bg): ([u8; 3], [u8; 3]) = if dark_fg { ([0x11, 0x12, 0x16], [0xff, 0xff, 0xff]) } else { ([0xff, 0xff, 0xff], [0x11, 0x12, 0x16]) };
    let mut buf = vec![0u8; (total * total * 4) as usize];
    for y in 0..total {
        for x in 0..total {
            let mx = (x / scale) as i32 - quiet as i32;
            let my = (y / scale) as i32 - quiet as i32;
            let dark = mx >= 0 && my >= 0 && (mx as usize) < w && (my as usize) < w
                && colors[my as usize * w + mx as usize] == qrcode::Color::Dark;
            let c = if dark { fg } else { bg };
            let i = ((y * total + x) * 4) as usize;
            buf[i] = c[0];
            buf[i + 1] = c[1];
            buf[i + 2] = c[2];
            buf[i + 3] = 0xff;
        }
    }
    Ok((total, total, buf))
}

fn recompute(app: &mut App, cx: &mut Context<App>) {
    let text = app.qr.input.read(cx).content().to_string();
    let h = fnv(&text) ^ ((app.qr.scale as u64) << 1) ^ ((app.qr.level as u64) << 4) ^ ((app.qr.fg_dark as u64) << 8);
    if app.qr.last == h {
        return;
    }
    app.qr.last = h;
    if text.trim().is_empty() {
        app.qr.preview = None;
        app.qr.msg = None;
        return;
    }
    let size = SIZES[app.qr.scale.min(SIZES.len() - 1)];
    let level = LEVELS[app.qr.level.min(LEVELS.len() - 1)].1;
    match generate(&text, size, level, app.qr.fg_dark) {
        Ok((img, total, _)) => {
            app.qr.preview = Some(img);
            if app.qr.keep_msg_once {
                app.qr.keep_msg_once = false;
            } else {
                app.qr.msg = Some((format!("✓ 已生成 {} × {} 像素 · {} 字符", total, total, text.chars().count()), false));
            }
        }
        Err(e) => {
            app.qr.preview = None;
            app.qr.keep_msg_once = false;
            app.qr.msg = Some((e, true));
        }
    }
}

fn preview_text(text: &str) -> String {
    let one: Vec<char> = text.split_whitespace().collect::<Vec<_>>().join(" ").chars().collect();
    if one.len() <= PREVIEW_LIMIT {
        one.into_iter().collect()
    } else {
        let mut s: String = one.into_iter().take(PREVIEW_LIMIT).collect();
        s.push('…');
        s
    }
}

fn looks_like_image(path: &Path) -> bool {
    path.file_name()
        .map(|n| n.to_string_lossy().to_lowercase())
        .map(|n| n.ends_with(".png") || n.ends_with(".jpg") || n.ends_with(".jpeg") || n.ends_with(".bmp") || n.ends_with(".gif") || n.ends_with(".webp"))
        .unwrap_or(false)
}

fn fill_recognized(app: &mut App, text: String, window: &mut Window, cx: &mut Context<App>) {
    let status = format!("✓ 已识别：{}（{} 字符）", preview_text(&text), text.chars().count());
    app.qr.input.update(cx, |ta, cx| ta.set_content(text, window, cx));
    app.qr.keep_msg_once = true;
    app.qr.last = 0;
    app.qr.msg = Some((status, false));
    cx.notify();
}

fn recognize_bytes(app: &mut App, bytes: &[u8], window: &mut Window, cx: &mut Context<App>) {
    match crate::core::qr_code::decode_bytes(bytes) {
        Ok(text) => fill_recognized(app, text, window, cx),
        Err(e) => {
            app.qr.msg = Some((format!("✗ {}", e), true));
            cx.notify();
        }
    }
}

fn recognize_file_path(app: &mut App, path: &Path, window: &mut Window, cx: &mut Context<App>) {
    if !looks_like_image(path) {
        app.qr.msg = Some(("✗ 请拖入图片文件（png / jpg / bmp / gif / webp）".into(), true));
        cx.notify();
        return;
    }
    let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    match std::fs::read(path) {
        Ok(bytes) => recognize_bytes(app, &bytes, window, cx),
        Err(_) => {
            app.qr.msg = Some((format!("✗ 图片无法读取：{}", name), true));
            cx.notify();
        }
    }
}

fn paste_from_clipboard(app: &mut App, window: &mut Window, cx: &mut Context<App>) {
    let mut cb = match arboard::Clipboard::new() {
        Ok(c) => c,
        Err(_) => {
            app.qr.msg = Some(("✗ 无法访问系统剪贴板".into(), true));
            cx.notify();
            return;
        }
    };
    if let Ok(img) = cb.get_image() {
        if img.width > 0 && img.height > 0 {
            match crate::core::qr_code::decode_rgba(img.width as u32, img.height as u32, &img.bytes) {
                Ok(text) => fill_recognized(app, text, window, cx),
                Err(e) => {
                    app.qr.msg = Some((format!("✗ {}", e), true));
                    cx.notify();
                }
            }
            return;
        }
    }
    if let Ok(files) = cb.get().file_list() {
        if let Some(p) = files.into_iter().find(|p| looks_like_image(p)) {
            recognize_file_path(app, &p, window, cx);
            return;
        }
    }
    app.qr.msg = Some(("✗ 剪贴板里没有图片".into(), true));
    cx.notify();
}

pub fn render(app: &mut App, window: &mut Window, cx: &mut Context<App>) -> AnyElement {
    let th = *app.theme();
    let open_scale = app.open_menu == Some(MenuId::QrScale);
    recompute(app, cx);
    let copied_img = app.copied_key == Some("qr-copy");

    let sizes: Vec<SharedString> = SIZES.iter().map(|n| SharedString::from(format!("{} px", n))).collect();
    let toolbar = div()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(10.0))
        .child(ui::hint("文本与二维码互转 · 拖入图片或 Ctrl+V 粘贴识别", &th))
        .child(div().flex_1())
        .child(ui::field_label("尺寸", &th))
        .child(dropdown("qr-scale", format!("{} px", SIZES[app.qr.scale.min(SIZES.len() - 1)]), open_scale, 112.0, sizes, app.qr.scale, MenuId::QrScale, &th, cx, |this, i| {
            this.qr.scale = i;
            this.qr.last = 0;
        }))
        .child(ui::field_label("容错", &th))
        .child(dropdown("qr-level", LEVELS[app.qr.level.min(LEVELS.len() - 1)].0, app.open_menu == Some(MenuId::QrLevel), 140.0, LEVELS.iter().map(|(n, _)| SharedString::from(*n)).collect(), app.qr.level, MenuId::QrLevel, &th, cx, |this, i| {
            this.qr.level = i;
            this.qr.last = 0;
        }))
        .child(
            ui::checkbox("qr-invert", !app.qr.fg_dark, "反色（浅点深底）", &th).on_click(cx.listener(|this, _: &gpui::ClickEvent, _w, cx| {
                this.qr.fg_dark = !this.qr.fg_dark;
                cx.notify();
            })),
        )
        .child(ui::btn("qr-clear", BtnKind::Ghost, "清空", &th).on_click(cx.listener(|this, _: &gpui::ClickEvent, w, cx| {
            this.qr.input.update(cx, |ta, cx| ta.clear(w, cx));
            cx.notify();
        })));

    let mut preview_box = div()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(px(10.0))
        .w(px(340.0))
        .flex_none()
        .py(px(18.0))
        .rounded(px(12.0))
        .bg(rgb(th.surface_2))
        .border_1()
        .border_color(rgb(th.border));
    match app.qr.preview.clone() {
        Some(img) => {
            preview_box = preview_box.child(
                div()
                    .rounded(px(8.0))
                    .overflow_hidden()
                    .border_1()
                    .border_color(rgb(th.border))
                    .child(gpui::img(img).w(px(280.0)).h(px(280.0)).object_fit(gpui::ObjectFit::Contain)),
            );
        }
        None => {
            preview_box = preview_box
                .child(ui::icon("qrcode", 40.0, th.text_3))
                .child(div().text_size(px(12.0)).text_color(rgb(th.text_3)).child("输入内容后自动生成二维码"));
        }
    }

    let left = div()
        .flex()
        .flex_col()
        .flex_1()
        .min_w(px(0.0))
        .gap(px(8.0))
        .child(ui::section_label("内容", &th))
        .child(div().flex().flex_col().flex_1().min_h(px(220.0)).child(app.qr.input.clone()))
        .child(ui::hint("内容越多，点阵越密；超过约 2900 字节将无法编码。支持中文与任意文本。", &th));

    let footer = div()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(8.0))
        .child(ui::btn("qr-recognize", BtnKind::Ghost, "识别图片", &th).on_click(cx.listener(|_this, _: &gpui::ClickEvent, w, cx| {
            spawn_dialog_task(
                w,
                cx,
                || rfd::FileDialog::new().add_filter("图片文件", &["png", "jpg", "jpeg", "bmp", "gif", "webp"]).pick_file(),
                |this, w, cx, path| {
                    if let Some(path) = path {
                        recognize_file_path(this, &path, w, cx);
                    }
                },
            );
        })))
        .child(ui::btn("qr-paste", BtnKind::Ghost, "粘贴识别", &th).on_click(cx.listener(|this, _: &gpui::ClickEvent, w, cx| {
            paste_from_clipboard(this, w, cx);
        })))
        .child(ui::btn("qr-save", BtnKind::Primary, "保存图片", &th).on_click(cx.listener(|this, _: &gpui::ClickEvent, w, cx| {
            let text = this.qr.input.read(cx).content().to_string();
            if text.trim().is_empty() {
                this.qr.msg = Some(("请先输入要生成二维码的内容".into(), true));
                cx.notify();
                return;
            }
            let size = SIZES[this.qr.scale.min(SIZES.len() - 1)];
            let level = LEVELS[this.qr.level.min(LEVELS.len() - 1)].1;
            let fg_dark = this.qr.fg_dark;
            if let Err(e) = qr_layout(&text, size, level) {
                this.qr.msg = Some((format!("✗ {}", e), true));
                cx.notify();
                return;
            }
            // 文件对话框放到工作线程，避免在 GPUI 回调中启动模态消息循环导致重入崩溃。
            spawn_dialog_task(
                w,
                cx,
                || {
                    rfd::FileDialog::new()
                        .set_file_name("qrcode.png")
                        .add_filter("PNG 图片", &["png"])
                        .save_file()
                },
                move |this, _w, cx, path| {
                    if let Some(path) = path {
                        let path = if path.extension().is_none() { path.with_extension("png") } else { path };
                        match render_png(&text, size, level, fg_dark) {
                            Ok(bytes) => match std::fs::write(&path, bytes) {
                                Ok(_) => this.qr.msg = Some((format!("✓ 已保存到 {}", path.display()), false)),
                                Err(e) => this.qr.msg = Some((format!("✗ 保存失败：{}", e), true)),
                            },
                            Err(e) => this.qr.msg = Some((format!("✗ {}", e), true)),
                        }
                    }
                    cx.notify();
                },
            );
        })))
        .child(ui::btn("qr-copy-img", if copied_img { BtnKind::CopyDone } else { BtnKind::Copy }, if copied_img { "已复制" } else { "复制图片" }, &th).on_click(cx.listener(|this, _: &gpui::ClickEvent, _w, cx| {
            let text = this.qr.input.read(cx).content().to_string();
            if text.trim().is_empty() {
                this.qr.msg = Some(("请先输入要生成二维码的内容".into(), true));
                cx.notify();
                return;
            }
            let size = SIZES[this.qr.scale.min(SIZES.len() - 1)];
            let level = LEVELS[this.qr.level.min(LEVELS.len() - 1)].1;
            match build_rgba(&text, size, level, this.qr.fg_dark) {
                Ok((w, h, rgba)) => match arboard::Clipboard::new() {
                    Ok(mut cb) => {
                        let data = arboard::ImageData { width: w as usize, height: h as usize, bytes: Cow::Owned(rgba) };
                        match cb.set_image(data) {
                            Ok(_) => {
                                this.copied_key = Some("qr-copy");
                                this.copied_at = Some(Instant::now());
                                this.qr.msg = Some(("✓ 已复制二维码图片到剪贴板".into(), false));
                            }
                            Err(e) => this.qr.msg = Some((format!("✗ 复制图片失败：{}", e), true)),
                        }
                    }
                    Err(_) => this.qr.msg = Some(("✗ 无法访问系统剪贴板".into(), true)),
                },
                Err(e) => this.qr.msg = Some((format!("✗ {}", e), true)),
            }
            cx.notify();
        })))
        .child(div().flex_1())
        .child(status_line(&app.qr.msg, &th));

    let _ = window;
    page_root("page-qrcode")
        .on_key_down(cx.listener(|this, ev: &gpui::KeyDownEvent, w, cx| {
            let ks = &ev.keystroke;
            let ctrl = ks.modifiers.control || ks.modifiers.platform;
            if ctrl && ks.key == "v" {
                let focused = w.focused(cx);
                let in_input = focused.is_some() && focused == Some(this.qr.input.read(cx).focus_handle(cx));
                if !in_input {
                    paste_from_clipboard(this, w, cx);
                    cx.stop_propagation();
                }
            }
        }))
        .on_drop(cx.listener(|this, paths: &ExternalPaths, w, cx| {
            match paths.paths().first() {
                Some(p) => recognize_file_path(this, p, w, cx),
                None => {
                    this.qr.msg = Some(("✗ 请拖入图片文件（png / jpg / bmp / gif / webp）".into(), true));
                    cx.notify();
                }
            }
        }))
        .child(toolbar)
        .child(
            div()
                .flex()
                .flex_row()
                .gap(px(16.0))
                .child(left)
                .child(preview_box),
        )
        .child(footer)
        .into_any_element()
}

fn render_png(text: &str, size: u32, level: EcLevel, dark_fg: bool) -> Result<Vec<u8>, String> {
    let (colors, w, scale) = qr_layout(text, size, level)?;
    let quiet = 2u32;
    let total = (w as u32 + quiet * 2) * scale;
    let mut img = image::RgbaImage::new(total, total);
    let (fg, bg) = if dark_fg { (image::Rgba([0x11, 0x12, 0x16, 255]), image::Rgba([255, 255, 255, 255])) } else { (image::Rgba([255, 255, 255, 255]), image::Rgba([0x11, 0x12, 0x16, 255])) };
    for y in 0..total {
        for x in 0..total {
            let mx = (x / scale) as i32 - quiet as i32;
            let my = (y / scale) as i32 - quiet as i32;
            let dark = mx >= 0 && my >= 0 && (mx as usize) < w && (my as usize) < w && colors[my as usize * w + mx as usize] == qrcode::Color::Dark;
            img.put_pixel(x, y, if dark { fg } else { bg });
        }
    }
    let mut out = std::io::Cursor::new(Vec::new());
    image::DynamicImage::ImageRgba8(img).write_to(&mut out, image::ImageFormat::Png).map_err(|e| format!("PNG 编码失败：{}", e))?;
    Ok(out.into_inner())
}