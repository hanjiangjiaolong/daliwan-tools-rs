//! 文本比对页：输入 / 结果两个页签；输入页签左右分栏（撑满高度，支持拖入文本文件），
//! 结果页签整页展示差异对照 + 行内高亮。

use crate::app::App;
use crate::core::diff::{self, SideLine};
use crate::ui::{self, BtnKind};
use gpui::{AnyElement, Context, ExternalPaths, IntoElement, ParentElement, Styled, Window, div, prelude::*, px, rgb};
use std::path::Path;

fn fnv(s: &str) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in s.as_bytes() {
        h ^= *b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

fn recompute(app: &mut App, cx: &mut Context<App>) {
    let a = app.diff.left.read(cx).content().to_string();
    let b = app.diff.right.read(cx).content().to_string();
    let h = fnv(&a)
        .wrapping_mul(31)
        .wrapping_add(fnv(&b))
        ^ ((app.diff.ignore_case as u64) << 1)
        ^ ((app.diff.ignore_space as u64) << 2)
        ^ ((app.diff.inline as u64) << 3);
    if app.diff.last == h {
        return;
    }
    app.diff.last = h;
    if a.is_empty() && b.is_empty() {
        app.diff.result = None;
        app.diff.msg = None;
        return;
    }
    let r = diff::diff(&a, &b, app.diff.ignore_case, app.diff.ignore_space, app.diff.inline);
    if r.identical {
        app.diff.msg = Some((format!("✓ 两侧内容一致（{} 行）", r.rows.len()), false));
    } else {
        app.diff.msg = Some((format!("新增 {} 行，删除 {} 行，未变 {} 行", r.added, r.removed, r.rows.len().saturating_sub(r.added.max(r.removed)), ), false));
    }
    app.diff.result = Some(r);
}

fn line_cell(line: &Option<SideLine>, is_left: bool, th: &crate::theme::Theme) -> AnyElement {
    let (bg, marker, fg) = match (line, is_left) {
        (Some(l), true) => {
            if l.changed {
                (Some(th.diff_del_bg), "-", th.text)
            } else {
                (None, " ", th.text)
            }
        }
        (Some(l), false) => {
            if l.changed {
                (Some(th.diff_ins_bg), "+", th.text)
            } else {
                (None, " ", th.text)
            }
        }
        (None, _) => (Some(th.diff_filler_bg), " ", th.text_3),
    };
    let mut cell = div()
        .flex()
        .flex_row()
        .items_center()
        .flex_1()
        .min_w(px(0.0))
        .h(px(20.0))
        .when_some(bg, |d, c| d.bg(rgb(c)));
    if let Some(l) = line {
        cell = cell
            .child(div().w(px(38.0)).flex_none().pr(px(6.0)).text_size(px(10.5)).font_family(ui::MONO_FONT).text_color(rgb(th.diff_line_no)).text_align(gpui::TextAlign::Right).child(l.no.to_string()))
            .child(div().w(px(14.0)).flex_none().text_size(px(11.5)).font_family(ui::MONO_FONT).text_color(rgb(if is_left { th.diff_delete } else { th.diff_insert })).child(marker));
        let highlight_bg = if is_left { th.diff_del_strong } else { th.diff_ins_strong };
        let mut text_row = div().flex().flex_row().flex_1().min_w(px(0.0)).overflow_hidden().text_size(px(12.0)).font_family(ui::MONO_FONT);
        if l.segments.is_empty() {
            text_row = text_row.child(div().text_color(rgb(fg)).whitespace_nowrap().child(l.text.clone()));
        } else {
            for seg in &l.segments {
                if seg.text.is_empty() {
                    continue;
                }
                text_row = text_row.child(
                    div()
                        .when(seg.highlight, |d| d.bg(rgb(highlight_bg)))
                        .text_color(rgb(fg))
                        .whitespace_nowrap()
                        .child(seg.text.clone()),
                );
            }
        }
        cell = cell.child(text_row);
    } else {
        cell = cell.child(div().w(px(38.0)).flex_none());
    }
    cell.into_any_element()
}

/// 读取文本文件：自动识别 UTF-8（含 BOM）/ UTF-16（BOM）/ GBK（GB18030）编码。
fn read_text_file(path: &Path) -> Result<String, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("读取失败：{}", e))?;
    if bytes.starts_with(&[0xEF, 0xBB, 0xBF]) {
        return Ok(String::from_utf8_lossy(&bytes[3..]).into_owned());
    }
    if bytes.starts_with(&[0xFF, 0xFE]) {
        let (s, _, _) = encoding_rs::UTF_16LE.decode(&bytes[2..]);
        return Ok(s.into_owned());
    }
    if bytes.starts_with(&[0xFE, 0xFF]) {
        let (s, _, _) = encoding_rs::UTF_16BE.decode(&bytes[2..]);
        return Ok(s.into_owned());
    }
    match std::str::from_utf8(&bytes) {
        Ok(s) => Ok(s.to_string()),
        Err(_) => {
            let (s, _, _) = encoding_rs::GB18030.decode(&bytes);
            Ok(s.into_owned())
        }
    }
}

/// 把文件载入指定一侧（0 = 原始文本，1 = 修改后文本）。
fn load_side(app: &mut App, window: &mut Window, cx: &mut Context<App>, side: usize, path: &Path) {
    let name = path.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| path.display().to_string());
    match read_text_file(path) {
        Ok(text) => {
            let lines = text.lines().count();
            if side == 0 {
                app.diff.left.update(cx, |ta, cx| ta.set_content(text, window, cx));
                app.diff.left_name = Some(name.clone());
            } else {
                app.diff.right.update(cx, |ta, cx| ta.set_content(text, window, cx));
                app.diff.right_name = Some(name.clone());
            }
            app.diff.last = 0;
            app.diff.msg = Some((format!("已载入 {}（{} 行）到「{}」", name, lines, if side == 0 { "原始文本" } else { "修改后文本" }), false));
        }
        Err(e) => {
            app.diff.msg = Some((format!("{}：{}", name, e), true));
        }
    }
    cx.notify();
}

pub fn render(app: &mut App, _window: &mut Window, cx: &mut Context<App>) -> AnyElement {
    let th = *app.theme();
    recompute(app, cx);
    let copied = app.copied_key == Some("diff-copy");
    let tab = app.diff.tab.min(1);

    // ============ 顶部：页签 + 比对选项 ============
    let tabs = div()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(2.0))
        .flex_none()
        .child(ui::btn("diff-tab-input", if tab == 0 { BtnKind::TabOn } else { BtnKind::Tab }, "输入文本", &th).on_click(cx.listener(|this, _: &gpui::ClickEvent, _w, cx| {
            this.diff.tab = 0;
            cx.notify();
        })))
        .child(ui::btn("diff-tab-result", if tab == 1 { BtnKind::TabOn } else { BtnKind::Tab }, "查看结果", &th).on_click(cx.listener(|this, _: &gpui::ClickEvent, _w, cx| {
            this.diff.tab = 1;
            cx.notify();
        })));

    let options = div()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(12.0))
        .child(
            ui::checkbox("diff-ignore-case", app.diff.ignore_case, "忽略大小写", &th).on_click(cx.listener(|this, _: &gpui::ClickEvent, _w, cx| {
                this.diff.ignore_case = !this.diff.ignore_case;
                cx.notify();
            })),
        )
        .child(
            ui::checkbox("diff-ignore-space", app.diff.ignore_space, "忽略空白", &th).on_click(cx.listener(|this, _: &gpui::ClickEvent, _w, cx| {
                this.diff.ignore_space = !this.diff.ignore_space;
                cx.notify();
            })),
        )
        .child(
            ui::checkbox("diff-inline", app.diff.inline, "行内高亮", &th).on_click(cx.listener(|this, _: &gpui::ClickEvent, _w, cx| {
                this.diff.inline = !this.diff.inline;
                cx.notify();
            })),
        );

    let header = div()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(12.0))
        .child(tabs)
        .child(div().flex_1())
        .child(options);

    // 状态行
    let msg_color = match &app.diff.msg {
        Some((_, true)) => th.danger,
        Some((_, false)) if app.diff.result.as_ref().map(|r| r.identical).unwrap_or(false) => th.success,
        _ => th.text_3,
    };
    let status = match &app.diff.msg {
        Some((m, _)) => div().text_size(px(11.5)).text_color(rgb(msg_color)).child(m.clone()).into_any_element(),
        None => div().into_any_element(),
    };

    let mut root = div()
        .id("page-diff")
        .flex()
        .flex_col()
        .flex_1()
        .min_h(px(0.0))
        .px(px(18.0))
        .py(px(18.0))
        .gap(px(12.0))
        .child(header);

    if tab == 0 {
        // ============ 输入文本页签：两栏撑满剩余高度，各栏可直接拖入文本文件 ============
        let left_title = match &app.diff.left_name {
            Some(n) => format!("原始文本 · {}", n),
            None => "原始文本".to_string(),
        };
        let right_title = match &app.diff.right_name {
            Some(n) => format!("修改后文本 · {}", n),
            None => "修改后文本".to_string(),
        };
        let left_card = div()
            .id("diff-drop-left")
            .flex()
            .flex_col()
            .flex_1()
            .min_w(px(0.0))
            .min_h(px(0.0))
            .gap(px(6.0))
            .child(ui::section_label(&left_title, &th))
            .child(app.diff.left.clone())
            .on_drop(cx.listener(|this, paths: &ExternalPaths, w, cx| {
                if let Some(p) = paths.paths().first() {
                    load_side(this, w, cx, 0, &p);
                }
            }));
        let right_card = div()
            .id("diff-drop-right")
            .flex()
            .flex_col()
            .flex_1()
            .min_w(px(0.0))
            .min_h(px(0.0))
            .gap(px(6.0))
            .child(ui::section_label(&right_title, &th))
            .child(app.diff.right.clone())
            .on_drop(cx.listener(|this, paths: &ExternalPaths, w, cx| {
                if let Some(p) = paths.paths().first() {
                    load_side(this, w, cx, 1, &p);
                }
            }));
        let inputs = div()
            .flex()
            .flex_row()
            .flex_1()
            .min_h(px(0.0))
            .gap(px(14.0))
            .child(left_card)
            .child(ui::vline(&th))
            .child(right_card);

        let actions = div()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(8.0))
            .child(ui::hint("可直接把 .txt 文本文件拖到左右对应栏；自动识别 UTF-8 / UTF-16 / GBK 编码。", &th))
            .child(div().flex_1())
            .child(ui::btn("diff-swap", BtnKind::Ghost, "交换两侧", &th).on_click(cx.listener(|this, _: &gpui::ClickEvent, w, cx| {
                let l = this.diff.left.read(cx).content().to_string();
                let r = this.diff.right.read(cx).content().to_string();
                this.diff.left.update(cx, |ta, cx| ta.set_content(r, w, cx));
                this.diff.right.update(cx, |ta, cx| ta.set_content(l, w, cx));
                std::mem::swap(&mut this.diff.left_name, &mut this.diff.right_name);
                cx.notify();
            })))
            .child(ui::btn("diff-clear", BtnKind::Ghost, "清空", &th).on_click(cx.listener(|this, _: &gpui::ClickEvent, w, cx| {
                this.diff.left.update(cx, |ta, cx| ta.clear(w, cx));
                this.diff.right.update(cx, |ta, cx| ta.clear(w, cx));
                this.diff.left_name = None;
                this.diff.right_name = None;
                this.diff.last = 0;
                cx.notify();
            })))
            .child(ui::btn("diff-goto-result", BtnKind::Primary, "查看结果", &th).on_click(cx.listener(|this, _: &gpui::ClickEvent, _w, cx| {
                this.diff.tab = 1;
                cx.notify();
            })));

        root = root.child(inputs).child(actions).child(status);
    } else {
        // ============ 查看结果页签：差异对照占满整页 ============
        let result_head = div()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(10.0))
            .child(ui::section_label("差异对照（左：原始 · 右：修改后）", &th))
            .child(div().flex_1())
            .child(ui::btn("diff-copy", if copied { BtnKind::CopyDone } else { BtnKind::Copy }, if copied { "已复制" } else { "复制结果" }, &th).on_click(cx.listener(|this, _: &gpui::ClickEvent, _w, cx| {
                let mut out = String::new();
                if let Some(r) = &this.diff.result {
                    for row in &r.rows {
                        match (&row.left, &row.right) {
                            (Some(l), Some(rr)) if !l.changed && !rr.changed => out.push_str(&format!("  {}\n", l.text)),
                            (l, rr) => {
                                if let Some(l) = l { out.push_str(&format!("- {}\n", l.text)); }
                                if let Some(rr) = rr { out.push_str(&format!("+ {}\n", rr.text)); }
                            }
                        }
                    }
                }
                if !out.is_empty() {
                    this.copy(&out, "diff-copy", cx);
                }
                cx.notify();
            })));

        let mut diff_panel = div()
            .id("diff-scroll")
            .flex()
            .flex_col()
            .flex_1()
            .min_h(px(280.0))
            .overflow_y_scroll()
            .rounded(px(8.0))
            .border_1()
            .border_color(rgb(th.border))
            .bg(rgb(th.surface))
            .font_family(ui::MONO_FONT);
        if let Some(r) = &app.diff.result {
            let total = r.rows.len();
            for (i, row) in r.rows.iter().take(600).enumerate() {
                let sep = if i % 2 == 1 { th.surface_2 } else { th.surface };
                diff_panel = diff_panel.child(
                    div().flex().flex_row().bg(rgb(sep)).child(line_cell(&row.left, true, &th)).child(div().w(px(1.0)).h_full().bg(rgb(th.border))).child(line_cell(&row.right, false, &th)),
                );
            }
            if total > 600 {
                diff_panel = diff_panel.child(div().px(px(10.0)).py(px(6.0)).text_size(px(11.5)).text_color(rgb(th.text_3)).child(format!("仅展示前 600 行差异（共 {} 行）", total)));
            }
        } else {
            diff_panel = diff_panel.child(div().flex().items_center().justify_center().flex_1().text_size(px(12.0)).text_color(rgb(th.text_3)).child("两侧文本输入后自动比对"));
        }
        root = root.child(result_head).child(diff_panel).child(status);
    }

    root.into_any_element()
}
