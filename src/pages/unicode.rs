//! Unicode 转义 / 还原页。

use crate::app::{App, MenuId};
use crate::core::encode::{self, LetterCase, UnicodeScope};
use crate::ui::{self, BtnKind};
use gpui::{AnyElement, Context, IntoElement, ParentElement, SharedString, Styled, Window, div, prelude::*, px, rgb};

pub const SCOPES: [UnicodeScope; 2] = [UnicodeScope::NonAscii, UnicodeScope::All];
pub const CASES: [LetterCase; 2] = [LetterCase::Lower, LetterCase::Upper];

pub fn render(app: &mut App, _window: &mut Window, cx: &mut Context<App>) -> AnyElement {
    let th = *app.theme();
    let scope = SCOPES[app.uni.scope];
    let case = CASES[app.uni.case];
    let open_scope = app.open_menu == Some(MenuId::UniScope);
    let open_case = app.open_menu == Some(MenuId::UniCase);

    let mut scope_select = div()
        .relative()
        .w(px(132.0))
        .child(
            ui::select_trigger("uni-scope", scope.display(), open_scope, Some(132.0), &th).on_click(cx.listener(|this, _: &gpui::ClickEvent, _w, cx| {
                this.open_menu = if this.open_menu == Some(MenuId::UniScope) { None } else { Some(MenuId::UniScope) };
                cx.notify();
            })),
        )
        .child(ui::track_bounds("uni-scope"));
    if open_scope {
        let mut menu = ui::menu_panel(132.0, &th);
        for (i, s) in SCOPES.iter().enumerate() {
            menu = menu.child(ui::menu_item(SharedString::from(format!("uni-scope-{}", i)), s.display(), i == app.uni.scope, &th).on_click(
                cx.listener(move |this, _: &gpui::ClickEvent, _w, cx| {
                    this.uni.scope = i;
                    this.open_menu = None;
                    cx.notify();
                }),
            ));
        }
        scope_select = scope_select.child(ui::anchored_popup_for("uni-scope", 4.0, menu));
    }

    let mut case_select = div()
        .relative()
        .w(px(132.0))
        .child(
            ui::select_trigger("uni-case", case.display(), open_case, Some(132.0), &th).on_click(cx.listener(|this, _: &gpui::ClickEvent, _w, cx| {
                this.open_menu = if this.open_menu == Some(MenuId::UniCase) { None } else { Some(MenuId::UniCase) };
                cx.notify();
            })),
        )
        .child(ui::track_bounds("uni-case"));
    if open_case {
        let mut menu = ui::menu_panel(132.0, &th);
        for (i, c) in CASES.iter().enumerate() {
            menu = menu.child(ui::menu_item(SharedString::from(format!("uni-case-{}", i)), c.display(), i == app.uni.case, &th).on_click(
                cx.listener(move |this, _: &gpui::ClickEvent, _w, cx| {
                    this.uni.case = i;
                    this.open_menu = None;
                    cx.notify();
                }),
            ));
        }
        case_select = case_select.child(ui::anchored_popup_for("uni-case", 4.0, menu));
    }

    let copied = app.copied_key == Some("uni-copy");

    div()
        .id("page-unicode")
        .flex()
        .flex_col()
        .flex_1()
        .min_h(px(0.0))
        .overflow_y_scroll()
        .px(px(18.0))
        .py(px(18.0))
        .gap(px(10.0))
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(10.0))
                .child(ui::field_label("转义范围", &th))
                .child(scope_select)
                .child(ui::field_label("字母大小写", &th))
                .child(case_select)
                .child(div().flex_1())
                .child(ui::hint("按 UTF-16 码元输出，emoji 会变成代理对", &th)),
        )
        .child(ui::section_label("输入", &th))
        .child(app.uni.input.clone())
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(8.0))
                .child(ui::btn("uni-escape", BtnKind::Primary, "转义为 \\uXXXX", &th).on_click(cx.listener(|this, _: &gpui::ClickEvent, w, cx| {
                    let input = this.uni.input.read(cx).content().to_string();
                    let out = encode::unicode_escape(&input, SCOPES[this.uni.scope], CASES[this.uni.case]);
                    this.uni.output.update(cx, |ta, cx| ta.set_content(out, w, cx));
                    cx.notify();
                })))
                .child(ui::btn("uni-unescape", BtnKind::Primary, "还原为文本", &th).on_click(cx.listener(|this, _: &gpui::ClickEvent, w, cx| {
                    let input = this.uni.input.read(cx).content().to_string();
                    let out = encode::unicode_unescape(&input);
                    this.uni.output.update(cx, |ta, cx| ta.set_content(out, w, cx));
                    cx.notify();
                })))
                .child(ui::btn("uni-clear", BtnKind::Ghost, "清空", &th).on_click(cx.listener(|this, _: &gpui::ClickEvent, w, cx| {
                    this.uni.input.update(cx, |ta, cx| ta.clear(w, cx));
                    this.uni.output.update(cx, |ta, cx| ta.clear(w, cx));
                    cx.notify();
                }))),
        )
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .child(ui::section_label("结果", &th))
                .child(
                    ui::btn("uni-copy-btn", if copied { BtnKind::CopyDone } else { BtnKind::Copy }, if copied { "已复制" } else { "复制结果" }, &th)
                        .on_click(cx.listener(|this, _: &gpui::ClickEvent, _w, cx| {
                            let out = this.uni.output.read(cx).content().to_string();
                            if !out.is_empty() {
                                this.copy(&out, "uni-copy", cx);
                            }
                            cx.notify();
                        })),
                ),
        )
        .child(app.uni.output.clone())
        .child(ui::hint("还原时非法的 \\u 序列会原样保留；遇到残缺序列不会破坏其余文本。", &th))
        .into_any_element()
}