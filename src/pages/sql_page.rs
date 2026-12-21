//! MyBatis SQL 日志拼接页。

use crate::app::{App, MenuId};
use crate::core::sql::{self, SqlDialect};
use crate::pages::{dropdown, page_root, status_line};
use crate::ui::{self, BtnKind};
use gpui::{AnyElement, Context, IntoElement, ParentElement, SharedString, Styled, Window, div, prelude::*, px, relative, rgb};
use gpui_component::input::Editor;

const SAMPLE: &str = "==>  Preparing: SELECT id, name, status FROM t_order WHERE user_id = ? AND status IN (?, ?) ORDER BY id DESC\n==> Parameters: 10086(Integer), 1(String), 2(String)\n<==      Total: 12\n";

pub fn render(app: &mut App, window: &mut Window, cx: &mut Context<App>) -> AnyElement {
    let th = *app.theme();
    let dialect = SqlDialect::ALL[app.sql.dialect];
    let open = app.open_menu == Some(MenuId::SqlDialect);
    let copied = app.copied_key == Some("sql-copy");

    let toolbar = div()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(8.0))
        .child(ui::field_label("方言", &th))
        .child(dropdown(
            "sql-dialect",
            dialect.label(),
            open,
            132.0,
            SqlDialect::ALL.iter().map(|d| SharedString::from(d.label())).collect(),
            app.sql.dialect,
            MenuId::SqlDialect,
            &th,
            cx,
            |this, i| this.sql.dialect = i,
        ))
        .child(
            ui::checkbox("sql-upper", app.sql.uppercase, "关键字大写", &th).on_click(cx.listener(|this, _: &gpui::ClickEvent, _w, cx| {
                this.sql.uppercase = !this.sql.uppercase;
                cx.notify();
            })),
        )
        .child(
            ui::checkbox("sql-pretty", app.sql.pretty, "格式化", &th).on_click(cx.listener(|this, _: &gpui::ClickEvent, _w, cx| {
                this.sql.pretty = !this.sql.pretty;
                cx.notify();
            })),
        )
        .child(div().flex_1())
        .child(ui::btn("sql-sample", BtnKind::Subtle, "示例", &th).on_click(cx.listener(|this, _: &gpui::ClickEvent, w, cx| {
            this.sql.input.update(cx, |ta, cx| ta.set_content(SAMPLE, w, cx));
            cx.notify();
        })))
        .child(ui::btn("sql-clear", BtnKind::Ghost, "清空", &th).on_click(cx.listener(|this, _: &gpui::ClickEvent, w, cx| {
            this.sql.input.update(cx, |ta, cx| ta.clear(w, cx));
            this.sql.output.update(cx, |st, cx| st.replace_all("", w, cx));
            this.sql.stmts = 0;
            this.sql.params = 0;
            this.sql.last = 0;
            this.sql.msg = None;
            cx.notify();
        })))
        .child(ui::btn("sql-run", BtnKind::Primary, "拼接", &th).on_click(cx.listener(|this, _: &gpui::ClickEvent, w, cx| {
            this.sql.last = 0;
            recompute(this, w, cx);
            cx.notify();
        })))
        .child(ui::btn("sql-copy", if copied { BtnKind::CopyDone } else { BtnKind::Copy }, if copied { "已复制" } else { "复制 SQL" }, &th).on_click(cx.listener(|this, _: &gpui::ClickEvent, _w, cx| {
            let text = this.sql.output.read(cx).text().to_string();
            if !text.is_empty() {
                this.copy(&text, "sql-copy", cx);
            }
            cx.notify();
        })));

    // 输入、方言或选项变化后自动重新拼接
    recompute(app, window, cx);

    let stmts = app.sql.stmts;
    let params = app.sql.params;
    let summary = if stmts > 0 { format!("已拼接 {} 条语句 · 填入 {} 个参数", stmts, params) } else { "粘贴日志即可自动拼接，输入即刷新".to_string() };
    let output = app.sql.output.clone();
    let out_empty = output.read(cx).text().to_string().trim().is_empty();
    let mut out_box = div()
        .id("sql-output-box")
        .relative()
        .flex()
        .flex_col()
        .flex_1()
        .min_h(px(180.0))
        .rounded(px(8.0))
        .bg(rgb(th.input_bg))
        .border_1()
        .border_color(rgb(th.border))
        .overflow_hidden()
        .child(
            Editor::new(&output)
                .h(relative(1.0))
                .bordered(false)
                .readonly(true)
                .font_family(ui::MONO_FONT)
                .text_size(px(12.5)),
        );
    if out_empty {
        out_box = out_box.child(
            div()
                .absolute()
                .top(px(10.0))
                .left(px(64.0))
                .text_size(px(12.5))
                .text_color(rgb(th.text_3))
                .child("拼接后的 SQL 会出现在这里"),
        );
    }

    page_root("page-sql")
        .child(ui::hint("支持 MyBatis 的 Preparing / Parameters / Total 日志，或直接输入带 ? 占位符的 SQL 与参数列表。", &th))
        .child(toolbar)
        .child(ui::section_label("MyBatis 日志 / SQL", &th))
        .child(app.sql.input.clone())
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .child(ui::section_label("拼接结果", &th))
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(10.0))
                        .child(ui::hint(SharedString::from(summary), &th))
                        .child(ui::btn("sql-copy-result", if copied { BtnKind::CopyDone } else { BtnKind::Copy }, if copied { "已复制" } else { "复制 SQL" }, &th).on_click(cx.listener(|this, _: &gpui::ClickEvent, _w, cx| {
                            let text = this.sql.output.read(cx).text().to_string();
                            if !text.is_empty() {
                                this.copy(&text, "sql-copy", cx);
                            }
                            cx.notify();
                        }))),
                ),
        )
        .child(out_box)
        .child(status_line(&app.sql.msg, &th))
        .into_any_element()
}

fn fnv(s: &str) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in s.as_bytes() {
        h ^= *b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

fn recompute(app: &mut App, window: &mut Window, cx: &mut Context<App>) {
    let text = app.sql.input.read(cx).content().to_string();
    let h = fnv(&text) ^ fnv(if app.sql.uppercase { "u" } else { "n" }) ^ (app.sql.pretty as u64) << 3 ^ (app.sql.dialect as u64) << 5;
    if app.sql.last == h {
        return;
    }
    app.sql.last = h;
    let dialect = SqlDialect::ALL[app.sql.dialect];
    if text.trim().is_empty() {
        app.sql.stmts = 0;
        app.sql.params = 0;
        app.sql.msg = None;
        app.sql.output.update(cx, |st, cx| st.replace_all("", window, cx));
        return;
    }
    let r = sql::assemble(&text, dialect, app.sql.uppercase, app.sql.pretty);
    app.sql.stmts = r.statements;
    app.sql.params = r.parameters;
    if r.statements == 0 {
        app.sql.msg = Some((r.warnings.first().cloned().unwrap_or_else(|| "未识别到 SQL 语句或参数".into()), true));
    } else {
        let mut msg = format!("已拼接 {} 条语句 · 填入 {} 个参数", r.statements, r.parameters);
        if let Some(w) = r.warnings.first() {
            msg.push_str(&format!(" · {} 条提示", r.warnings.len()));
            let _ = w;
        }
        app.sql.msg = Some((msg, false));
    }
    app.sql.output.update(cx, |st, cx| st.replace_all(r.text, window, cx));
}