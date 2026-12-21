//! 哈希摘要页。

use crate::app::{App, MenuId};
use crate::core::hash::{self, HashAlgorithm, HashResult};
use crate::pages::spawn_dialog_task;
use crate::theme::Theme;
use crate::ui::{self, BtnKind};
use gpui::{AnyElement, Context, ExternalPaths, FontWeight, IntoElement, ParentElement, SharedString, Styled, Window, div, prelude::*, px, rgb};

pub const ALGOS: [HashAlgorithm; 5] = HashAlgorithm::ALL;

pub fn current_algo(app: &App) -> HashAlgorithm {
    ALGOS[app.hash.algo.min(ALGOS.len() - 1)]
}

pub fn compute(app: &mut App, window: &mut Window, cx: &mut Context<App>) {
    if app.hash.tab_file {
        let Some(path) = app.hash.file_path.clone() else {
            app.hash.file_msg = Some(("请先选择要计算哈希的文件".into(), true));
            return;
        };
        let algo = current_algo(app);
        match hash::hash_file(&path, algo) {
            Ok(r) => {
                app.hash.file_result = Some(r);
                app.hash.file_msg = None;
            }
            Err(e) => {
                app.hash.file_result = None;
                app.hash.file_msg = Some((format!("读取文件失败：{}", e), true));
            }
        }
    } else {
        let text = app.hash.input.read(cx).content().to_string();
        if text.is_empty() {
            app.hash.result = None;
            cx.notify();
            return;
        }
        app.hash.result = Some(hash::hash_text(&text, current_algo(app)));
    }
    let _ = window;
    cx.notify();
}

pub fn on_input(app: &mut App, cx: &mut Context<App>) {
    // 原版行为：输入即实时计算（不再要求先点「计算哈希」），清空输入时结果同步消失
    let text = app.hash.input.read(cx).content().to_string();
    if text.is_empty() {
        app.hash.result = None;
    } else {
        app.hash.result = Some(hash::hash_text(&text, current_algo(app)));
    }
    app.hash.copied = None;
    cx.notify();
}

pub fn refresh_after_config_change(app: &mut App, cx: &mut Context<App>) {
    // 与原版一致：算法 / 大小写 / 文本或文件模式切换后，只要已有输入就立即重新计算，
    // 不需要再点一次「计算哈希」。
    if !app.hash.tab_file {
        let text = app.hash.input.read(cx).content().to_string();
        if text.is_empty() {
            app.hash.result = None;
        } else {
            app.hash.result = Some(hash::hash_text(&text, current_algo(app)));
        }
    } else {
        match app.hash.file_path.clone() {
            Some(path) => match hash::hash_file(&path, current_algo(app)) {
                Ok(r) => {
                    app.hash.file_result = Some(r);
                    app.hash.file_msg = None;
                }
                Err(e) => {
                    app.hash.file_result = None;
                    app.hash.file_msg = Some((format!("读取文件失败：{}", e), true));
                }
            },
            None => {
                app.hash.file_result = None;
            }
        }
    }
    app.hash.copied = None;
}

pub fn render(app: &mut App, window: &mut Window, cx: &mut Context<App>) -> AnyElement {
    let th = *app.theme();
    let algo = current_algo(app);
    let open_algo = app.open_menu == Some(MenuId::HashAlg);

    let root = div()
        .id("page-hash")
        .flex()
        .flex_col()
        .flex_1()
        .min_h(px(0.0))
        .overflow_y_scroll()
        .px(px(18.0))
        .py(px(18.0))
        .gap(px(12.0));

    // 页签
    let tabs = div()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(6.0))
        .child(
            ui::btn("hash-tab-text", if !app.hash.tab_file { BtnKind::TabOn } else { BtnKind::Tab }, "文本", &th)
                .on_click(cx.listener(|this, _: &gpui::ClickEvent, _w, cx| {
                    this.hash.tab_file = false;
                    refresh_after_config_change(this, cx);
                    cx.notify();
                })),
        )
        .child(
            ui::btn("hash-tab-file", if app.hash.tab_file { BtnKind::TabOn } else { BtnKind::Tab }, "文件", &th)
                .on_click(cx.listener(|this, _: &gpui::ClickEvent, _w, cx| {
                    this.hash.tab_file = true;
                    refresh_after_config_change(this, cx);
                    cx.notify();
                })),
        );

    let body: AnyElement;
    let mut result_block: Option<AnyElement> = None;

    if !app.hash.tab_file {
        let input = app.hash.input.clone();
        body = div()
            .flex()
            .flex_col()
            .gap(px(8.0))
            .child(ui::section_label("文本内容", &th))
            .child(input)
            .into_any_element();
        if app.hash.result.is_some() {
            let r = app.hash.result.clone().unwrap();
            let mut panel = ui::panel(&th);
            panel = panel.child(header_result(&r, &th));
            panel = panel.child(result_rows_impl(app, &r, &th, cx));
            result_block = Some(panel.into_any_element());
        } else {
            result_block = Some(ui::hint("支持 UTF-8 文本，输入即实时计算哈希；结果支持一键复制。", &th).into_any_element());
        }
    } else {
        let has_file = app.hash.file_path.is_some();
        let file_name = app
            .hash
            .file_path
            .as_ref()
            .and_then(|p| p.file_name())
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_default();
        let file_size = app
            .hash
            .file_path
            .as_ref()
            .and_then(|p| std::fs::metadata(p).ok())
            .map(|m| format_size(m.len()))
            .unwrap_or_default();

        if !has_file {
            body = drop_zone(&th, cx);
        } else {
            body = div()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(12.0))
                .px(px(16.0))
                .py(px(14.0))
                .rounded(px(10.0))
                .bg(rgb(th.surface_2))
                .border_1()
                .border_color(rgb(th.border))
                .child(ui::icon("hash", 22.0, th.accent))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(2.0))
                        .flex_1()
                        .min_w(px(0.0))
                        .child(div().text_size(px(12.5)).text_color(rgb(th.text)).child(file_name))
                        .child(div().text_size(px(11.0)).text_color(rgb(th.text_3)).child(file_size)),
                )
                .child(
                    ui::btn("hash-file-pick", BtnKind::Ghost, "重新选择", &th).on_click(cx.listener(|_this, _: &gpui::ClickEvent, w, cx| {
                        spawn_dialog_task(
                            w,
                            cx,
                            || rfd::FileDialog::new().pick_file(),
                            |this, _w, cx, path| {
                                if let Some(path) = path {
                                    set_file(this, path, cx);
                                }
                            },
                        );
                    })),
                )
                .child(
                    ui::btn("hash-file-clear", BtnKind::Ghost, "清空", &th).on_click(cx.listener(|this, _: &gpui::ClickEvent, _w, cx| {
                        this.hash.file_path = None;
                        this.hash.file_result = None;
                        this.hash.file_msg = None;
                        cx.notify();
                    })),
                )
                .on_drop(cx.listener(|this, paths: &ExternalPaths, _w, cx| {
                    if let Some(p) = paths.paths().first() {
                        set_file(this, p.clone(), cx);
                    }
                }))
                .into_any_element();
        }
        if let Some((msg, _err)) = &app.hash.file_msg {
            result_block = Some(div().text_size(px(11.5)).text_color(rgb(th.danger)).child(msg.clone()).into_any_element());
        } else if let Some(r) = app.hash.file_result.clone() {
            let mut panel = ui::panel(&th);
            panel = panel.child(header_result(&r, &th));
            panel = panel.child(result_rows_impl(app, &r, &th, cx));
            result_block = Some(panel.into_any_element());
        }
    }

    // 配置行：算法 + 大写 + 操作按钮
    let select_area = div()
        .relative()
        .w(px(168.0))
        .child(
            ui::select_trigger("hash-algo", algo.display(), open_algo, Some(168.0), &th).on_click(cx.listener(
                |this, _: &gpui::ClickEvent, _w, cx| {
                    this.open_menu = if this.open_menu == Some(MenuId::HashAlg) { None } else { Some(MenuId::HashAlg) };
                    cx.notify();
                },
            )),
        )
        .child(ui::track_bounds("hash-algo"));
    let mut select_area = select_area;
    if open_algo {
        let mut menu = ui::menu_panel(168.0, &th);
        for (i, a) in ALGOS.iter().enumerate() {
            let selected = i == app.hash.algo;
            menu = menu.child(
                ui::menu_item(SharedString::from(format!("hash-algo-{}", i)), a.display(), selected, &th).on_click(cx.listener(
                    move |this, _: &gpui::ClickEvent, _w, cx| {
                        this.hash.algo = i;
                        this.open_menu = None;
                        refresh_after_config_change(this, cx);
                        cx.notify();
                    },
                )),
            );
        }
        select_area = select_area.child(ui::anchored_popup_for("hash-algo", 4.0, menu));
    }

    let config_row = div()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(10.0))
        .child(ui::field_label("算法", &th))
        .child(select_area)
        .child(
            ui::checkbox("hash-upper", app.hash.upper, "大写", &th).on_click(cx.listener(|this, _: &gpui::ClickEvent, _w, cx| {
                this.hash.upper = !this.hash.upper;
                refresh_after_config_change(this, cx);
                cx.notify();
            })),
        )
        .child(div().flex_1())
        .child(
            ui::btn("hash-clear", BtnKind::Ghost, "清空", &th).on_click(cx.listener(|this, _: &gpui::ClickEvent, w, cx| {
                if this.hash.tab_file {
                    this.hash.file_path = None;
                    this.hash.file_result = None;
                    this.hash.file_msg = None;
                } else {
                    this.hash.input.update(cx, |ta, cx| ta.clear(w, cx));
                    this.hash.result = None;
                }
                cx.notify();
            })),
        )
        .child(
            ui::btn("hash-compute", BtnKind::Primary, "计算哈希", &th).on_click(cx.listener(|this, _: &gpui::ClickEvent, w, cx| {
                compute(this, w, cx);
            })),
        );

    let mut root = root.child(tabs).child(body).child(config_row);
    if let Some(block) = result_block {
        root = root.child(block);
    }
    let _ = window;
    root.into_any_element()
}

fn header_result(r: &HashResult, th: &Theme) -> impl IntoElement {
    let algo = r.algorithm;
    div()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(8.0))
        .child(div().size(px(8.0)).rounded(px(4.0)).bg(rgb(th.accent)))
        .child(div().text_size(px(12.5)).font_weight(FontWeight::SEMIBOLD).text_color(rgb(th.text)).child(algo.jdk_name()))
        .child(div().text_size(px(11.0)).text_color(rgb(th.text_3)).child(format!("{} 位 · {} 个十六进制字符", algo.bit_len(), algo.hex_len())))
}

fn result_rows_impl(app: &mut App, r: &HashResult, th: &Theme, cx: &mut Context<App>) -> AnyElement {
    let algo = r.algorithm;
    let mut col = div().flex().flex_col().gap(px(9.0));
    let lower = r.hex_lower().to_string();
    col = col.child(copy_row(app, "hash-copy-lower", "十六进制（小写）", &lower, th, cx));
    let upper = r.hex_upper();
    col = col.child(copy_row(app, "hash-copy-upper", "十六进制（大写）", &upper, th, cx));
    let b64 = r.base64();
    col = col.child(copy_row(app, "hash-copy-b64", "Base64", &b64, th, cx));
    if algo.supports_16() {
        let h16 = r.hex16_lower();
        col = col.child(copy_row(app, "hash-copy-16", "16 位（8-16）", &h16, th, cx));
        let h16u = r.hex16_upper();
        col = col.child(copy_row(app, "hash-copy-16u", "16 位大写（8-16）", &h16u, th, cx));
    }
    col.into_any_element()
}

fn copy_row(app: &mut App, id: &'static str, label: &str, value: &str, th: &Theme, cx: &mut Context<App>) -> AnyElement {
    let done = app.copied_key == Some(id);
    let txt = value.to_string();
    let txt_copy = txt.clone();
    let btn = ui::btn(
        SharedString::from(format!("{}-btn", id)),
        if done { BtnKind::CopyDone } else { BtnKind::Copy },
        if done { "已复制" } else { "复制" },
        th,
    )
    .on_click(cx.listener(move |this, _: &gpui::ClickEvent, _w, cx| {
        this.copy(&txt_copy, id, cx);
        cx.notify();
    }));
    div()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(10.0))
        .child(div().w(px(128.0)).flex_none().text_size(px(11.5)).text_color(rgb(th.text_3)).child(label.to_string()))
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .font_family(ui::MONO_FONT)
                .text_size(px(12.0))
                .text_color(rgb(th.text))
                .child(txt),
        )
        .child(btn)
        .into_any_element()
}

fn drop_zone(th: &Theme, cx: &mut Context<App>) -> AnyElement {
    div()
        .id("hash-drop")
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(px(8.0))
        .h(px(150.0))
        .rounded(px(10.0))
        .bg(rgb(th.surface_2))
        .border_1()
        .border_color(rgb(th.border_strong))
        .cursor_pointer()
        .hover(move |s| s.border_color(rgb(th.accent)))
        .on_click(cx.listener(|_this, _: &gpui::ClickEvent, w, cx| {
            spawn_dialog_task(
                w,
                cx,
                || rfd::FileDialog::new().pick_file(),
                |this, _w, cx, path| {
                    if let Some(path) = path {
                        set_file(this, path, cx);
                    }
                },
            );
        }))
        .on_drop(cx.listener(|this, paths: &ExternalPaths, _w, cx| {
            if let Some(p) = paths.paths().first() {
                set_file(this, p.clone(), cx);
            }
        }))
        .child(ui::icon("hash", 28.0, th.text_3))
        .child(div().text_size(px(12.5)).text_color(rgb(th.text_2)).child("点击选择文件，或将文件拖到这里"))
        .child(div().text_size(px(11.0)).text_color(rgb(th.text_3)).child("文件只在本地读取，不会上传"))
        .into_any_element()
}

fn set_file(app: &mut App, path: std::path::PathBuf, cx: &mut Context<App>) {
    app.hash.file_path = Some(path);
    app.hash.file_result = None;
    app.hash.file_msg = None;
    // 选中文件后按当前算法立即计算（对应原版 handleFile 自动计算）
    if let Some(p) = app.hash.file_path.clone() {
        match hash::hash_file(&p, current_algo(app)) {
            Ok(r) => {
                app.hash.file_result = Some(r);
                app.hash.file_msg = None;
            }
            Err(e) => {
                app.hash.file_result = None;
                app.hash.file_msg = Some((format!("读取文件失败：{}", e), true));
            }
        }
    }
    cx.notify();
}

pub fn format_size(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    let b = bytes as f64;
    if b < KB {
        format!("{} B", bytes)
    } else if b < KB * KB {
        format!("{:.1} KB", b / KB)
    } else if b < KB * KB * KB {
        format!("{:.2} MB", b / KB / KB)
    } else {
        format!("{:.2} GB", b / KB / KB / KB)
    }
}