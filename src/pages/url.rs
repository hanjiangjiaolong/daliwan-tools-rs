//! URL 编解码页。

use crate::app::{App, MenuId};
use crate::core::encode::{self, Charset, UrlRule};
use crate::theme::Theme;
use crate::ui::{self, BtnKind};
use gpui::{AnyElement, Context, IntoElement, ParentElement, SharedString, Styled, Window, div, prelude::*, px, rgb};

pub const RULES: [UrlRule; 2] = [UrlRule::Form, UrlRule::Rfc3986];

pub fn render(app: &mut App, _window: &mut Window, cx: &mut Context<App>) -> AnyElement {
    let th = *app.theme();
    let rule = RULES[app.url.rule];
    let charset = Charset::ALL[app.url.charset];
    let open_rule = app.open_menu == Some(MenuId::UrlRule);
    let open_cs = app.open_menu == Some(MenuId::UrlCharset);

    let rule_select = div()
        .relative()
        .w(px(204.0))
        .child(
            ui::select_trigger("url-rule", rule.display(), open_rule, Some(204.0), &th).on_click(cx.listener(|this, _: &gpui::ClickEvent, _w, cx| {
                this.open_menu = if this.open_menu == Some(MenuId::UrlRule) { None } else { Some(MenuId::UrlRule) };
                cx.notify();
            })),
        )
        .child(ui::track_bounds("url-rule"));
    let mut rule_select = rule_select;
    if open_rule {
        let mut menu = ui::menu_panel(204.0, &th);
        for (i, r) in RULES.iter().enumerate() {
            menu = menu.child(ui::menu_item(SharedString::from(format!("url-rule-{}", i)), r.display(), i == app.url.rule, &th).on_click(
                cx.listener(move |this, _: &gpui::ClickEvent, _w, cx| {
                    this.url.rule = i;
                    this.open_menu = None;
                    cx.notify();
                }),
            ));
        }
        rule_select = rule_select.child(ui::anchored_popup_for("url-rule", 4.0, menu));
    }

    let mut cs_select = div()
        .relative()
        .w(px(112.0))
        .child(
            ui::select_trigger("url-charset", charset.display(), open_cs, Some(112.0), &th).on_click(cx.listener(|this, _: &gpui::ClickEvent, _w, cx| {
                this.open_menu = if this.open_menu == Some(MenuId::UrlCharset) { None } else { Some(MenuId::UrlCharset) };
                cx.notify();
            })),
        )
        .child(ui::track_bounds("url-charset"));
    if open_cs {
        let mut menu = ui::menu_panel(112.0, &th);
        for (i, c) in Charset::ALL.iter().enumerate() {
            menu = menu.child(ui::menu_item(SharedString::from(format!("url-cs-{}", i)), c.display(), i == app.url.charset, &th).on_click(
                cx.listener(move |this, _: &gpui::ClickEvent, _w, cx| {
                    this.url.charset = i;
                    this.open_menu = None;
                    cx.notify();
                }),
            ));
        }
        cs_select = cs_select.child(ui::anchored_popup_for("url-charset", 4.0, menu));
    }

    let status = app.url.msg.clone().map(|(m, err)| {
        div().text_size(px(11.5)).text_color(rgb(if err { th.danger } else { th.text_3 })).child(m).into_any_element()
    });

    let copied_id = app.copied_key == Some("url-copy");
    let out_text = app.url.output.read(cx).content().to_string();

    let mut root = div()
        .id("page-url")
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
                .child(ui::field_label("编码规则", &th))
                .child(rule_select)
                .child(ui::field_label("字符集", &th))
                .child(cs_select),
        )
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .child(ui::section_label("输入", &th))
                .child(ui::hint("表单编码把空格编成 +，RFC 3986 编成 %20", &th)),
        )
        .child(app.url.input.clone())
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(8.0))
                .child(ui::btn("url-encode", BtnKind::Primary, "URL 编码", &th).on_click(cx.listener(|this, _: &gpui::ClickEvent, w, cx| {
                    let input = this.url.input.read(cx).content().to_string();
                    if input.is_empty() {
                        this.url.msg = Some(("请先输入要编码的内容".into(), true));
                    } else {
                        let out = encode::url_encode(&input, RULES[this.url.rule], Charset::ALL[this.url.charset]);
                        this.url.output.update(cx, |ta, cx| ta.set_content(out, w, cx));
                        this.url.msg = Some((format!("编码完成 · {} · {}", RULES[this.url.rule].display_short(), Charset::ALL[this.url.charset].display()), false));
                    }
                    cx.notify();
                })))
                .child(ui::btn("url-decode", BtnKind::Primary, "URL 解码", &th).on_click(cx.listener(|this, _: &gpui::ClickEvent, w, cx| {
                    let input = this.url.input.read(cx).content().to_string();
                    if input.is_empty() {
                        this.url.msg = Some(("请先输入要解码的内容".into(), true));
                    } else {
                        match encode::url_decode(&input, RULES[this.url.rule], Charset::ALL[this.url.charset]) {
                            Ok(out) => {
                                this.url.output.update(cx, |ta, cx| ta.set_content(out, w, cx));
                                this.url.msg = Some((format!("解码完成 · {}", Charset::ALL[this.url.charset].display()), false));
                            }
                            Err(e) => this.url.msg = Some((e, true)),
                        }
                    }
                    cx.notify();
                })))
                .child(ui::btn("url-clear", BtnKind::Ghost, "清空", &th).on_click(cx.listener(|this, _: &gpui::ClickEvent, w, cx| {
                    this.url.input.update(cx, |ta, cx| ta.clear(w, cx));
                    this.url.output.update(cx, |ta, cx| ta.clear(w, cx));
                    this.url.msg = None;
                    cx.notify();
                })))
                .child(div().flex_1())
                .when_some(status, |d, s| d.child(s)),
        )
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .child(ui::section_label("结果", &th))
                .child(
                    ui::btn("url-copy-btn", if copied_id { BtnKind::CopyDone } else { BtnKind::Copy }, if copied_id { "已复制" } else { "复制结果" }, &th)
                        .on_click(cx.listener(|this, _: &gpui::ClickEvent, _w, cx| {
                            let out = this.url.output.read(cx).content().to_string();
                            if !out.is_empty() {
                                this.copy(&out, "url-copy", cx);
                            }
                            cx.notify();
                        })),
                ),
        )
        .child(app.url.output.clone());
    let _ = out_text;
    root = root.child(ui::hint("编码与解码均只在本地完成，不会发起任何网络请求。", &th));
    root.into_any_element()
}

impl UrlRule {
    fn display_short(&self) -> &'static str {
        match self {
            UrlRule::Form => "表单编码",
            UrlRule::Rfc3986 => "RFC 3986",
        }
    }
}