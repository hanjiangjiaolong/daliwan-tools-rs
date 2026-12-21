//! 文本比对页：左右分屏 + 行内高亮。

use crate::app::App;
use crate::core::diff::{self, SideLine};
use crate::ui::{self, BtnKind};
use gpui::{AnyElement, Context, IntoElement, ParentElement, SharedString, Styled, Window, div, prelude::*, px, rgb};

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

pub fn render(app: &mut App, _window: &mut Window, cx: &mut Context<App>) -> AnyElement {
    let th = *app.theme();
    recompute(app, cx);
    let copied = app.copied_key == Some("diff-copy");

    let toolbar = div()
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
        )
        .child(div().flex_1())
        .child(ui::btn("diff-swap", BtnKind::Ghost, "交换两侧", &th).on_click(cx.listener(|this, _: &gpui::ClickEvent, w, cx| {
            let l = this.diff.left.read(cx).content().to_string();
            let r = this.diff.right.read(cx).content().to_string();
            this.diff.left.update(cx, |ta, cx| ta.set_content(r, w, cx));
            this.diff.right.update(cx, |ta, cx| ta.set_content(l, w, cx));
            cx.notify();
        })))
        .child(ui::btn("diff-clear", BtnKind::Ghost, "清空", &th).on_click(cx.listener(|this, _: &gpui::ClickEvent, w, cx| {
            this.diff.left.update(cx, |ta, cx| ta.clear(w, cx));
            this.diff.right.update(cx, |ta, cx| ta.clear(w, cx));
            this.diff.last = 0;
            cx.notify();
        })))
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

    let inputs = div()
        .flex()
        .flex_row()
        .gap(px(14.0))
        .child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w(px(0.0))
                .gap(px(6.0))
                .child(ui::section_label("原始文本", &th))
                .child(app.diff.left.clone()),
        )
        .child(ui::vline(&th))
        .child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w(px(0.0))
                .gap(px(6.0))
                .child(ui::section_label("修改后文本", &th))
                .child(app.diff.right.clone()),
        );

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

    let msg_color = match &app.diff.msg {
        Some((_, true)) => th.danger,
        Some((_, false)) if app.diff.result.as_ref().map(|r| r.identical).unwrap_or(false) => th.success,
        _ => th.text_3,
    };
    let status = match &app.diff.msg {
        Some((m, _)) => div().text_size(px(11.5)).text_color(rgb(msg_color)).child(m.clone()).into_any_element(),
        None => div().into_any_element(),
    };

    // 页面占满窗口高度：上方输入区约 5 行，下方差异对照区自适应撑满剩余空间（比原先固定的 260px 更高）。
    div()
        .id("page-diff")
        .flex()
        .flex_col()
        .flex_1()
        .min_h(px(0.0))
        .px(px(18.0))
        .py(px(18.0))
        .gap(px(12.0))
        .child(toolbar)
        .child(inputs)
        .child(ui::section_label("差异对照（左：原始 · 右：修改后）", &th))
        .child(diff_panel)
        .child(status)
        .into_any_element()
}