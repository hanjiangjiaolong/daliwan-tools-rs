//! Base64 页：文本 ⇄ Base64（可选字符集 / URL-safe），图片 ⇄ Base64。

use crate::app::{App, MenuId};
use crate::core::encode::{self, Charset};
use crate::pages::spawn_dialog_task;
use crate::ui::{self, BtnKind};
use gpui::{AnyElement, Context, ExternalPaths, IntoElement, ParentElement, SharedString, Styled, Window, div, prelude::*, px, rgb};
use std::path::PathBuf;
use std::sync::Arc;

pub fn to_render_image(bytes: &[u8]) -> Option<Arc<gpui::RenderImage>> {
    let img = image::load_from_memory(bytes).ok()?;
    let rgba = img.to_rgba8();
    let (w, h) = (rgba.width(), rgba.height());
    let mut buf = rgba.into_raw();
    for px in buf.chunks_exact_mut(4) {
        px.swap(0, 2); // RGBA -> BGRA
    }
    let buffer = image::RgbaImage::from_raw(w, h, buf)?;
    Some(Arc::new(gpui::RenderImage::new(vec![image::Frame::new(buffer)])))
}

fn load_image_path(app: &mut App, path: PathBuf, cx: &mut Context<App>) {
    match std::fs::read(&path) {
        Ok(bytes) => {
            let name = path.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
            let size = bytes.len() as u64;
            let info = match image::load_from_memory(&bytes) {
                Ok(img) => {
                    let fmt = image::guess_format(&bytes).map(|f| format!("{:?}", f).to_uppercase()).unwrap_or_else(|_| "IMAGE".into());
                    format!("{} × {} · {} · {}", img.width(), img.height(), fmt, crate::pages::hash::format_size(size))
                }
                Err(e) => format!("无法解析图片：{}", e),
            };
            let preview = to_render_image(&bytes);
            let b64 = encode::b64_encode(&bytes);
            app.b64.img_name = Some(name);
            app.b64.img_info = Some(info);
            app.b64.img_size = Some(size);
            app.b64.img_data = Some(b64);
            app.b64.img_preview = preview;
            app.b64.msg = Some((format!("已读取图片 · {}", crate::pages::hash::format_size(size)), false));
        }
        Err(e) => {
            app.b64.msg = Some((format!("读取图片失败：{}", e), true));
        }
    }
    cx.notify();
}

fn decode_image_base64(app: &mut App, window: &mut Window, cx: &mut Context<App>) {
    let raw = app.b64.dec_input.read(cx).full_content().to_string();
    if raw.trim().is_empty() {
        app.b64.msg = Some(("请先粘贴图片的 Base64 内容".into(), true));
        cx.notify();
        return;
    }
    // 支持 data:image/png;base64,… 以及纯 Base64；只把逗号后的负载交给解码器。
    let payload = if raw.len() >= 5 && raw[..5].eq_ignore_ascii_case("data:") {
        match raw.find(',') {
            Some(idx) => &raw[idx + 1..],
            None => {
                app.b64.msg = Some(("Base64 可以解码，但不是可识别的图片格式".into(), true));
                cx.notify();
                return;
            }
        }
    } else {
        raw.as_str()
    };
    match encode::b64_decode_to_bytes(payload) {
        Ok(bytes) => {
            let size = bytes.len() as u64;
            match to_render_image(&bytes) {
                Some(img) => {
                    let fmt = image::guess_format(&bytes).map(|f| format!("{:?}", f).to_uppercase()).unwrap_or_else(|_| "IMAGE".into());
                    let (w, h) = match image::load_from_memory(&bytes) {
                        Ok(i) => (i.width(), i.height()),
                        Err(_) => (0, 0),
                    };
                    app.b64.dec_preview = Some(img);
                    app.b64.dec_info = Some(format!("{} × {} · {} · {}", w, h, fmt, crate::pages::hash::format_size(size)));
                    app.b64.dec_hex = Some(hex::encode(&bytes));
                    app.b64.msg = Some((format!("解码成功 · {} · {}", fmt, crate::pages::hash::format_size(size)), false));
                }
                None => {
                    app.b64.dec_preview = None;
                    app.b64.dec_info = None;
                    app.b64.dec_hex = None;
                    app.b64.msg = Some(("Base64 可以解码，但不是可识别的图片格式".into(), true));
                }
            }
        }
        Err(e) => {
            app.b64.dec_preview = None;
            app.b64.dec_info = None;
            app.b64.dec_hex = None;
            app.b64.msg = Some((e, true));
        }
    }
    let _ = window;
    cx.notify();
}

fn save_decoded(app: &mut App, window: &mut Window, cx: &mut Context<App>) {
    let Some(hexed) = app.b64.dec_hex.clone() else {
        app.b64.msg = Some(("没有可保存的图片，请先解码".into(), true));
        cx.notify();
        return;
    };
    let Ok(bytes) = hex::decode(hexed) else { return };
    let ext = match image::guess_format(&bytes) {
        Ok(image::ImageFormat::Jpeg) => "jpg",
        Ok(image::ImageFormat::Png) => "png",
        Ok(image::ImageFormat::Gif) => "gif",
        Ok(image::ImageFormat::WebP) => "webp",
        Ok(image::ImageFormat::Bmp) => "bmp",
        Ok(image::ImageFormat::Ico) => "ico",
        Ok(image::ImageFormat::Tiff) => "tiff",
        _ => "bin",
    };
    spawn_dialog_task(
        window,
        cx,
        move || rfd::FileDialog::new().set_file_name(format!("image.{}", ext)).save_file(),
        move |app, _w, cx, path| {
            if let Some(path) = path {
                match std::fs::write(&path, &bytes) {
                    Ok(_) => app.b64.msg = Some((format!("✓ 已保存 {}", path.display()), false)),
                    Err(e) => app.b64.msg = Some((format!("保存失败：{}", e), true)),
                }
            }
            cx.notify();
        },
    );
}

fn clear_all(app: &mut App, window: &mut Window, cx: &mut Context<App>) {
    app.b64.input.update(cx, |ta, cx| ta.clear(window, cx));
    app.b64.output.update(cx, |ta, cx| ta.clear(window, cx));
    app.b64.dec_input.update(cx, |ta, cx| ta.clear(window, cx));
    app.b64.img_name = None;
    app.b64.img_info = None;
    app.b64.img_data = None;
    app.b64.img_preview = None;
    app.b64.img_size = None;
    app.b64.dec_info = None;
    app.b64.dec_hex = None;
    app.b64.dec_preview = None;
    app.b64.msg = None;
    cx.notify();
}

fn is_image_path(path: &std::path::Path) -> bool {
    let lower = path.to_string_lossy().to_lowercase();
    [".png", ".jpg", ".jpeg", ".gif", ".webp", ".bmp", ".ico", ".tif", ".tiff"].iter().any(|e| lower.ends_with(e))
}

pub fn render(app: &mut App, window: &mut Window, cx: &mut Context<App>) -> AnyElement {
    let th = *app.theme();
    let tab_img = app.b64.tab_image;
    let cs_idx = app.b64.charset.min(Charset::B64_ALL.len() - 1);
    let charset = Charset::B64_ALL[cs_idx];
    let open_cs = app.open_menu == Some(MenuId::B64Charset);

    let mut cs_select = div()
        .relative()
        .w(px(116.0))
        .flex_none()
        .child(
            ui::select_trigger("b64-charset", charset.display(), open_cs, Some(116.0), &th).on_click(cx.listener(|this, _: &gpui::ClickEvent, _w, cx| {
                this.open_menu = if this.open_menu == Some(MenuId::B64Charset) { None } else { Some(MenuId::B64Charset) };
                cx.notify();
            })),
        )
        .child(ui::track_bounds("b64-charset"));
    if open_cs {
        let mut menu = ui::menu_panel(116.0, &th);
        for (i, c) in Charset::B64_ALL.iter().enumerate() {
            menu = menu.child(ui::menu_item(SharedString::from(format!("b64-cs-opt-{}", i)), c.display(), i == cs_idx, &th).on_click(
                cx.listener(move |this, _: &gpui::ClickEvent, _w, cx| {
                    this.b64.charset = i;
                    this.open_menu = None;
                    cx.notify();
                }),
            ));
        }
        cs_select = cs_select.child(ui::anchored_popup_for("b64-charset", 4.0, menu));
    }

    let mut toolbar = div()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(8.0))
        .child(ui::btn("b64-tab-text", if !tab_img { BtnKind::TabOn } else { BtnKind::Tab }, "文本", &th).on_click(cx.listener(|this, _: &gpui::ClickEvent, _w, cx| {
            this.b64.tab_image = false;
            this.b64.msg = None;
            cx.notify();
        })))
        .child(ui::btn("b64-tab-img", if tab_img { BtnKind::TabOn } else { BtnKind::Tab }, "图片", &th).on_click(cx.listener(|this, _: &gpui::ClickEvent, _w, cx| {
            this.b64.tab_image = true;
            this.b64.msg = None;
            cx.notify();
        })))
        .child(div().flex_1());
    if !tab_img {
        toolbar = toolbar
            .child(ui::field_label("字符集", &th))
            .child(cs_select)
            .child(ui::checkbox("b64-urlsafe", app.b64.url_safe, "URL-safe（-_ 且无填充）", &th).on_click(cx.listener(|this, _: &gpui::ClickEvent, _w, cx| {
                this.b64.url_safe = !this.b64.url_safe;
                cx.notify();
            })));
    }
    toolbar = toolbar.child(ui::btn("b64-clear", BtnKind::Ghost, "清空", &th).on_click(cx.listener(|this, _: &gpui::ClickEvent, w, cx| clear_all(this, w, cx))));

    let status = app.b64.msg.clone().map(|(m, err)| {
        div().text_size(px(11.5)).text_color(rgb(if err { th.danger } else { th.text_3 })).child(m).into_any_element()
    });

    let mut root = div()
        .id("page-b64")
        .flex()
        .flex_col()
        .flex_1()
        .min_h(px(0.0))
        .overflow_y_scroll()
        .px(px(18.0))
        .py(px(18.0))
        .gap(px(10.0))
        .on_drop(cx.listener(|this, paths: &ExternalPaths, _w, cx| {
            if let Some(p) = paths.paths().first() {
                if is_image_path(p) {
                    this.b64.tab_image = true;
                    this.b64.encode = true;
                    this.b64.msg = None;
                    load_image_path(this, p.clone(), cx);
                }
            }
        }))
        .child(toolbar);

    if tab_img {
        // 方向切换：对齐原版 ImageBase64Pane 的「图片 → Base64 / Base64 → 图片」，
        // 同一时间只展示当前方向的面板。
        let enc_on = app.b64.encode;
        root = root.child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(8.0))
                .child(ui::btn("b64-dir-enc", if enc_on { BtnKind::TabOn } else { BtnKind::Tab }, "图片 → Base64", &th).on_click(cx.listener(|this, _: &gpui::ClickEvent, _w, cx| {
                    this.b64.encode = true;
                    this.b64.msg = None;
                    cx.notify();
                })))
                .child(ui::btn("b64-dir-dec", if !enc_on { BtnKind::TabOn } else { BtnKind::Tab }, "Base64 → 图片", &th).on_click(cx.listener(|this, _: &gpui::ClickEvent, _w, cx| {
                    this.b64.encode = false;
                    this.b64.msg = None;
                    cx.notify();
                }))),
        );
    }

    if !tab_img {
        let copied = app.copied_key == Some("b64-copy");
        root = root
            .child(ui::section_label("输入", &th))
            .child(app.b64.input.clone())
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(8.0))
                    .child(
                        ui::btn("b64-encode", BtnKind::Primary, "编码 →", &th).on_click(cx.listener(|this, _: &gpui::ClickEvent, w, cx| {
                            let input = this.b64.input.read(cx).content().to_string();
                            if input.is_empty() {
                                this.b64.msg = Some(("请先输入内容".into(), true));
                            } else {
                                let cs = Charset::B64_ALL[this.b64.charset.min(Charset::B64_ALL.len() - 1)];
                                let (out, bytes) = encode::b64_encode_with(&input, cs, this.b64.url_safe);
                                let n = out.chars().count();
                                this.b64.output.update(cx, |ta, cx| ta.set_content(out, w, cx));
                                this.b64.msg = Some((format!("✓ 编码完成，{} 字节 → {} 字符", bytes, n), false));
                            }
                            cx.notify();
                        })),
                    )
                    .child(
                        ui::btn("b64-decode", BtnKind::Ghost, "← 解码", &th).on_click(cx.listener(|this, _: &gpui::ClickEvent, w, cx| {
                            let input = this.b64.input.read(cx).content().to_string();
                            if input.trim().is_empty() {
                                this.b64.msg = Some(("请先输入 Base64 内容".into(), true));
                            } else {
                                let cs = Charset::B64_ALL[this.b64.charset.min(Charset::B64_ALL.len() - 1)];
                                let cleaned_len = input.chars().filter(|c| !c.is_whitespace()).count();
                                match encode::b64_decode_with(&input, cs) {
                                    Ok((out, bytes)) => {
                                        this.b64.output.update(cx, |ta, cx| ta.set_content(out, w, cx));
                                        this.b64.msg = Some((format!("✓ 解码完成，{} 字符 → {} 字节", cleaned_len, bytes), false));
                                    }
                                    Err(e) => {
                                        this.b64.output.update(cx, |ta, cx| ta.clear(w, cx));
                                        this.b64.msg = Some((e, true));
                                    }
                                }
                            }
                            cx.notify();
                        })),
                    )
                    .when_some(status, |d, s| d.child(s))
                    .child(div().flex_1())
                    .child(
                        ui::btn("b64-copy-btn", if copied { BtnKind::CopyDone } else { BtnKind::Copy }, if copied { "已复制" } else { "复制结果" }, &th).on_click(
                            cx.listener(|this, _: &gpui::ClickEvent, _w, cx| {
                                let out = this.b64.output.read(cx).content().to_string();
                                if !out.is_empty() {
                                    this.copy(&out, "b64-copy", cx);
                                }
                                cx.notify();
                            }),
                        ),
                    ),
            )
            .child(ui::section_label("结果", &th))
            .child(app.b64.output.clone());
    } else if app.b64.encode {
        // 图片 → Base64
        let has_img = app.b64.img_preview.is_some() && app.b64.img_name.is_some();
        let mut enc_card = ui::card(&th).child(div().text_size(px(12.0)).font_weight(gpui::FontWeight::SEMIBOLD).text_color(rgb(th.text)).child("图片 → Base64"));
        if !has_img {
            enc_card = enc_card.child(
                div()
                    .id("b64-drop")
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .gap(px(8.0))
                    .h(px(120.0))
                    .rounded(px(10.0))
                    .bg(rgb(th.surface_3))
                    .border_1()
                    .border_color(rgb(th.border_strong))
                    .cursor_pointer()
                    .hover(move |s| s.border_color(rgb(th.accent)))
                    .on_click(cx.listener(|_this, _: &gpui::ClickEvent, w, cx| {
                        spawn_dialog_task(
                            w,
                            cx,
                            || {
                                rfd::FileDialog::new()
                                    .add_filter("图片", &["png", "jpg", "jpeg", "gif", "webp", "bmp", "ico", "tiff"])
                                    .pick_file()
                            },
                            |this, _w, cx, path| {
                                if let Some(path) = path {
                                    load_image_path(this, path, cx);
                                }
                            },
                        );
                    }))
                    .on_drop(cx.listener(|this, paths: &ExternalPaths, _w, cx| {
                        if let Some(p) = paths.paths().first() {
                            load_image_path(this, p.clone(), cx);
                        }
                    }))
                    .child(ui::icon("base64", 26.0, th.text_3))
                    .child(div().text_size(px(12.5)).text_color(rgb(th.text_2)).child("点击选择图片，或将图片拖到这里"))
                    .child(div().text_size(px(11.0)).text_color(rgb(th.text_3)).child("支持 PNG / JPEG / GIF / WebP / BMP / ICO")),
            );
        } else {
            let name = app.b64.img_name.clone().unwrap_or_default();
            let info = app.b64.img_info.clone().unwrap_or_default();
            let preview = app.b64.img_preview.clone();
            let data_url = app.b64.img_data_url;
            let mime = guess_mime(&name);
            let b64 = app.b64.img_data.clone().unwrap_or_default();
            let full_text = if data_url { format!("data:{};base64,{}", mime, b64) } else { b64.clone() };
            let copied = app.copied_key == Some("b64-img-copy");
            let save_txt = full_text.clone();
            enc_card = enc_card.child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(12.0))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_center()
                            .size(px(64.0))
                            .rounded(px(8.0))
                            .bg(rgb(th.surface_3))
                            .border_1()
                            .border_color(rgb(th.border))
                            .overflow_hidden()
                            .when_some(preview, |d, img| d.child(gpui::img(img).w(px(60.0)).h(px(60.0)).object_fit(gpui::ObjectFit::Contain))),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(2.0))
                            .flex_1()
                            .min_w(px(0.0))
                            .child(div().text_size(px(12.5)).text_color(rgb(th.text)).child(name))
                            .child(div().text_size(px(11.0)).text_color(rgb(th.text_3)).child(info))
                            .child(div().text_size(px(11.0)).text_color(rgb(th.text_3)).child(format!("Base64 长度 {} 字符", full_text.len()))),
                    )
                    .child(
                        ui::checkbox("b64-dataurl", data_url, "带 data URL 前缀", &th).on_click(cx.listener(|this, _: &gpui::ClickEvent, _w, cx| {
                            this.b64.img_data_url = !this.b64.img_data_url;
                            cx.notify();
                        })),
                    )
                    .child(
                        ui::btn("b64-img-copy", if copied { BtnKind::CopyDone } else { BtnKind::Primary }, if copied { "已复制" } else { "复制 Base64" }, &th).on_click(
                            cx.listener(move |this, _: &gpui::ClickEvent, _w, cx| {
                                this.copy(&save_txt, "b64-img-copy", cx);
                                cx.notify();
                            }),
                        ),
                    )
                    .child(
                        ui::btn("b64-img-clear", BtnKind::Ghost, "清空", &th).on_click(cx.listener(|this, _: &gpui::ClickEvent, _w, cx| {
                            this.b64.img_name = None;
                            this.b64.img_info = None;
                            this.b64.img_data = None;
                            this.b64.img_preview = None;
                            this.b64.msg = None;
                            cx.notify();
                        })),
                    ),
            );
            enc_card = enc_card.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(6.0))
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .justify_between()
                            .child(ui::section_label(if data_url { "Base64（data URL）" } else { "Base64" }, &th))
                            .child(ui::hint(if data_url { "可直接粘贴到 <img src> 或 CSS 中" } else { "纯 Base64 内容" }, &th)),
                    )
                    .child(
                        div()
                            .h(px(120.0))
                            .w_full()
                            .overflow_hidden()
                            .rounded(px(8.0))
                            .bg(rgb(th.surface_3))
                            .border_1()
                            .border_color(rgb(th.border))
                            .p(px(8.0))
                            .font_family(ui::MONO_FONT)
                            .text_size(px(11.0))
                            .text_color(rgb(th.text_2))
                            .child(if full_text.len() > 600 { format!("{}…（共 {} 字符）", &full_text[..600.min(full_text.len())], full_text.len()) } else { full_text.clone() }),
                    ),
            );
        }
        if let Some((m, err)) = &app.b64.msg {
            enc_card = enc_card.child(div().text_size(px(11.5)).text_color(rgb(if *err { th.danger } else { th.text_3 })).child(m.clone()));
        }
        root = root.child(enc_card);
    } else {
        // Base64 → 图片
        let dec_preview = app.b64.dec_preview.clone();
        let has_decoded = dec_preview.is_some() && app.b64.dec_info.is_some();
        let mut dec_card = ui::card(&th)
            .child(div().text_size(px(12.0)).font_weight(gpui::FontWeight::SEMIBOLD).text_color(rgb(th.text)).child("Base64 → 图片"))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(8.0))
                    .child(ui::btn("b64-dec-preview", BtnKind::Primary, "解码预览", &th).on_click(cx.listener(|this, _: &gpui::ClickEvent, w, cx| {
                        decode_image_base64(this, w, cx);
                    })))
                    .child(ui::btn("b64-dec-save", BtnKind::Ghost, "另存为…", &th).on_click(cx.listener(|this, _: &gpui::ClickEvent, w, cx| {
                        save_decoded(this, w, cx);
                    })))
                    .child(div().flex_1())
                    .child(ui::hint("支持 data:image/png;base64,… 与纯 Base64", &th)),
            )
            .child(app.b64.dec_input.clone());
        if let Some((m, err)) = &app.b64.msg {
            dec_card = dec_card.child(div().text_size(px(11.5)).text_color(rgb(if *err { th.danger } else { th.text_3 })).child(m.clone()));
        }
        let preview_box = div()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(14.0))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_center()
                    .w(px(220.0))
                    .h(px(160.0))
                    .flex_none()
                    .rounded(px(8.0))
                    .bg(rgb(th.surface_3))
                    .border_1()
                    .border_color(rgb(th.border))
                    .overflow_hidden()
                    .when_some(dec_preview, |d, img| d.child(gpui::img(img).w(px(208.0)).h(px(148.0)).object_fit(gpui::ObjectFit::Contain)))
                    .when(!has_decoded, |d| d.child(div().text_size(px(11.0)).text_color(rgb(th.text_3)).child("解码后在这里预览"))),
            );
        if has_decoded {
            dec_card = dec_card.child(preview_box.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(4.0))
                    .child(div().text_size(px(12.0)).text_color(rgb(th.text)).child("解码成功"))
                    .child(div().text_size(px(11.0)).text_color(rgb(th.text_3)).child(app.b64.dec_info.clone().unwrap_or_default())),
            ));
        } else {
            dec_card = dec_card.child(preview_box);
        }
        root = root.child(dec_card);
    }
    let _ = window;
    root.into_any_element()
}

fn guess_mime(name: &str) -> &'static str {
    let lower = name.to_lowercase();
    if lower.ends_with(".png") {
        "image/png"
    } else if lower.ends_with(".gif") {
        "image/gif"
    } else if lower.ends_with(".webp") {
        "image/webp"
    } else if lower.ends_with(".bmp") {
        "image/bmp"
    } else {
        "image/jpeg"
    }
}

pub fn _keep(_: App, _: SharedString) {}