//! OCR 识别页：对齐原版 OcrPane 布局（顶部提示栏 + 预览 / 识别结果左右分栏 + 底部操作栏）。
//! 识别引擎为内置 RapidOCR PP-OCRv4（本地 ONNX Runtime，无需联网与额外安装）。

use crate::app::App;
use crate::core::ocr::ENGINE_DESC;
use crate::pages::base64_page::to_render_image;
use crate::pages::{page_root, spawn_dialog_task, status_line};
use crate::ui::{self, BtnKind};
use gpui::{AnyElement, Context, ExternalPaths, IntoElement, ParentElement, Styled, Window, div, prelude::*, px, rgb};
use std::path::PathBuf;
use std::sync::mpsc::TryRecvError;

fn load(app: &mut App, path: PathBuf, cx: &mut Context<App>) {
    let name = path.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
    app.ocr.busy = false;
    app.ocr.rx = None;
    let bytes = match std::fs::read(&path) {
        Ok(b) => b,
        Err(e) => {
            app.ocr.path = None;
            app.ocr.info = None;
            app.ocr.preview = None;
            app.ocr.msg = Some((format!("无法读取图片：{}（{}）", name, e), true));
            cx.notify();
            return;
        }
    };
    let meta = image::load_from_memory(&bytes).ok();
    match (to_render_image(&bytes), meta) {
        (Some(img), Some(meta)) => {
            let fmt = image::guess_format(&bytes).map(|f| format!("{:?}", f).to_uppercase()).unwrap_or_else(|_| "IMAGE".into());
            let size = crate::pages::hash::format_size(bytes.len() as u64);
            app.ocr.path = Some(path);
            app.ocr.preview = Some(img);
            app.ocr.info = Some(format!("{} × {} · {} · {}", meta.width(), meta.height(), fmt, size));
            app.ocr.msg = Some((format!("已载入 {}（{} × {}）", name, meta.width(), meta.height()), false));
        }
        _ => {
            app.ocr.path = None;
            app.ocr.info = None;
            app.ocr.preview = None;
            app.ocr.msg = Some((format!("无法读取图片：{}", name), true));
        }
    }
    cx.notify();
}

fn start_warmup(app: &mut App) {
    if app.ocr.warm_started {
        return;
    }
    app.ocr.warm_started = true;
    app.ocr.msg = Some(("正在准备识别引擎…".into(), false));
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = tx.send(crate::core::ocr::warmup());
    });
    app.ocr.warm_rx = Some(rx);
}

/// 由主循环每 250ms 调用：取回后台预热 / 识别结果并刷新界面。
pub fn poll(app: &mut App, window: &mut Window, cx: &mut Context<App>) -> bool {
    let mut dirty = false;

    // 预热结果
    let warm = app.ocr.warm_rx.as_ref().map(|rx| match rx.try_recv() {
        Ok(r) => Ok(r),
        Err(TryRecvError::Empty) => Err(false),
        Err(TryRecvError::Disconnected) => Err(true),
    });
    match warm {
        Some(Ok(Ok(()))) => {
            app.ocr.warm_rx = None;
            let preparing = app.ocr.msg.as_ref().map(|(m, _)| m.contains("正在准备识别引擎")).unwrap_or(false);
            if app.ocr.msg.is_none() || preparing {
                app.ocr.msg = Some((format!("引擎就绪：{}", ENGINE_DESC), false));
            }
            dirty = true;
        }
        Some(Ok(Err(e))) => {
            app.ocr.warm_rx = None;
            app.ocr.msg = Some((format!("✗ {}", e), true));
            dirty = true;
        }
        Some(Err(true)) => {
            app.ocr.warm_rx = None;
        }
        _ => {}
    }

    // 识别结果
    enum Recv {
        Done(crate::core::ocr::OcrOutcome),
        Closed,
        Empty,
    }
    let got = app.ocr.rx.as_ref().map(|rx| match rx.try_recv() {
        Ok(o) => Recv::Done(o),
        Err(TryRecvError::Empty) => Recv::Empty,
        Err(TryRecvError::Disconnected) => Recv::Closed,
    });
    match got {
        Some(Recv::Done(out)) => {
            app.ocr.rx = None;
            app.ocr.busy = false;
            match out.text {
                Ok(text) => {
                    let chars = text.chars().count();
                    app.ocr.output.update(cx, |ta, cx| ta.set_content(text, window, cx));
                    app.ocr.msg = Some((format!("✓ 识别完成，{} 字符，耗时 {} ms", chars, out.elapsed_ms), false));
                }
                Err(e) => {
                    app.ocr.msg = Some((format!("✗ {}", e), true));
                }
            }
            dirty = true;
        }
        Some(Recv::Closed) => {
            app.ocr.rx = None;
            app.ocr.busy = false;
            dirty = true;
        }
        _ => {}
    }

    dirty
}

pub fn render(app: &mut App, window: &mut Window, cx: &mut Context<App>) -> AnyElement {
    start_warmup(app);
    let th = *app.theme();
    let copied = app.copied_key == Some("ocr-copy");
    let busy = app.ocr.busy;

    // 顶部：能力提示 + 自动纠正方向
    let top_bar = div()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(8.0))
        .child(ui::icon("ocr", 16.0, th.accent))
        .child(ui::hint("内置 PP-OCRv4，中英文混排效果好，支持 PNG / JPG / BMP / WEBP / TIFF；拖入图片或点击下方「选择图片」", &th))
        .child(div().flex_1())
        .child(
            ui::checkbox("ocr-angle", app.ocr.angle, "自动纠正方向", &th).on_click(cx.listener(|this, _: &gpui::ClickEvent, _w, cx| {
                this.ocr.angle = !this.ocr.angle;
                cx.notify();
            })),
        );

    // 左：图片预览
    let mut preview_area = div()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .flex_1()
        .min_h(px(300.0))
        .w_full()
        .rounded(px(8.0))
        .bg(rgb(th.surface_3))
        .border_1()
        .border_color(rgb(th.border))
        .overflow_hidden()
        .p(px(8.0));
    match app.ocr.preview.clone() {
        Some(img) => preview_area = preview_area.child(gpui::img(img).size_full().object_fit(gpui::ObjectFit::Contain)),
        None => {
            preview_area = preview_area
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_center()
                        .size(px(56.0))
                        .rounded(px(14.0))
                        .bg(rgb(th.accent_soft))
                        .child(ui::icon("ocr", 28.0, th.accent)),
                )
                .child(div().pt(px(10.0)).text_size(px(13.0)).text_color(rgb(th.text_2)).child("拖入图片，或点击下方「选择图片」"))
                .child(div().pt(px(4.0)).text_size(px(11.0)).text_color(rgb(th.text_3)).child("支持 PNG / JPG / BMP / WEBP / TIFF，也可直接拖放到窗口"));
        }
    }
    let preview_panel = ui::panel(&th)
        .flex_1()
        .min_w(px(0.0))
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(8.0))
                .child(ui::section_label("图片预览", &th))
                .child(div().flex_1())
                .child(ui::hint(app.ocr.info.clone().unwrap_or_else(|| "未选择图片".into()), &th)),
        )
        .child(preview_area);

    // 右：识别结果
    let result_panel = ui::panel(&th)
        .flex_1()
        .min_w(px(0.0))
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(8.0))
                .child(ui::section_label("识别结果", &th))
                .child(div().flex_1())
                .child(ui::hint("结果可直接编辑，支持复制", &th)),
        )
        .child(div().flex().flex_col().flex_1().min_h(px(300.0)).child(app.ocr.output.clone()));

    let body = div().flex().flex_row().items_stretch().gap(px(14.0)).child(preview_panel).child(result_panel);

    // 底部操作栏
    let run_label = if busy { "识别中…" } else { "开始识别" };
    let footer = div()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(8.0))
        .child(ui::btn("ocr-choose", BtnKind::Ghost, "选择图片", &th).on_click(cx.listener(|_this, _: &gpui::ClickEvent, w, cx| {
            spawn_dialog_task(
                w,
                cx,
                || {
                    rfd::FileDialog::new()
                        .add_filter("图片文件", &["png", "jpg", "jpeg", "bmp", "webp", "tif", "tiff"])
                        .pick_file()
                },
                |this, _w, cx, path| {
                    if let Some(path) = path {
                        load(this, path, cx);
                    }
                },
            );
        })))
        .child(ui::btn("ocr-run", BtnKind::Primary, run_label, &th).on_click(cx.listener(|this, _: &gpui::ClickEvent, _w, cx| {
            if this.ocr.busy {
                return;
            }
            let Some(path) = this.ocr.path.clone() else {
                this.ocr.msg = Some(("请先选择图片".into(), true));
                cx.notify();
                return;
            };
            let bytes = match std::fs::read(&path) {
                Ok(b) => b,
                Err(e) => {
                    this.ocr.msg = Some((format!("无法读取图片：{}", e), true));
                    cx.notify();
                    return;
                }
            };
            let angle = this.ocr.angle;
            let (tx, rx) = std::sync::mpsc::channel();
            std::thread::spawn(move || {
                let out = crate::core::ocr::recognize_timed(&bytes, angle);
                let _ = tx.send(out);
            });
            this.ocr.rx = Some(rx);
            this.ocr.busy = true;
            this.ocr.msg = Some(("正在识别…".into(), false));
            cx.notify();
        })))
        .child(ui::btn("ocr-copy", if copied { BtnKind::CopyDone } else { BtnKind::Copy }, if copied { "已复制" } else { "复制结果" }, &th).on_click(cx.listener(|this, _: &gpui::ClickEvent, _w, cx| {
            let text = this.ocr.output.read(cx).content().to_string();
            if !text.is_empty() {
                this.copy(&text, "ocr-copy", cx);
            }
            cx.notify();
        })))
        .child(div().flex_1())
        .child(status_line(&app.ocr.msg, &th));

    let root = page_root("page-ocr")
        .on_drop(cx.listener(|this, paths: &ExternalPaths, _w, cx| {
            if let Some(p) = paths.paths().first() {
                load(this, p.clone(), cx);
            }
        }))
        .child(top_bar)
        .child(body)
        .child(footer);

    root.into_any_element()
}