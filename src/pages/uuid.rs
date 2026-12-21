//! UUID 与随机串页：对齐原版 RandomPane —— 顶部模式切换 + 数量下拉，下方只显示当前模式的选项。

use crate::app::{App, MenuId, UUID_COUNTS};
use crate::core::random::{self, RandomOptions, MAX_LENGTH};
use crate::pages::dropdown;
use crate::ui::{self, BtnKind};
use gpui::{AnyElement, Context, IntoElement, ParentElement, SharedString, Styled, Window, div, prelude::*, px, rgb};

fn parse_length(app: &App, cx: &Context<App>) -> Result<usize, String> {
    let t = app.uuid.length.read(cx).content().trim().to_string();
    let n: usize = t.parse().map_err(|_| "长度需为整数".to_string())?;
    if n == 0 || n > MAX_LENGTH {
        return Err(format!("长度需在 1 ~ {} 之间", MAX_LENGTH));
    }
    Ok(n)
}

fn current_options(app: &App, length: usize) -> RandomOptions {
    RandomOptions {
        length,
        digits: app.uuid.digits,
        lower: app.uuid.lower,
        upper: app.uuid.upper,
        symbols: app.uuid.symbols,
        avoid_confusing: app.uuid.avoid,
    }
}

fn generate(app: &mut App, window: &mut Window, cx: &mut Context<App>) {
    let count = UUID_COUNTS[app.uuid.count.min(UUID_COUNTS.len() - 1)];
    if !app.uuid.string_mode {
        let values = random::uuids(count, app.uuid.hyphen, app.uuid.upper_hex);
        app.uuid.output.update(cx, |ta, cx| ta.set_content(values.join("\n"), window, cx));
        app.uuid.msg = Some((format!("✓ 已生成 {} 个 UUID", count), false));
        cx.notify();
        return;
    }
    let length = match parse_length(app, cx) {
        Ok(n) => n,
        Err(e) => {
            app.uuid.output.update(cx, |ta, cx| ta.clear(window, cx));
            app.uuid.msg = Some((format!("✗ {}", e), true));
            cx.notify();
            return;
        }
    };
    let opts = current_options(app, length);
    match random::random_strings(count, &opts) {
        Ok(values) => {
            app.uuid.output.update(cx, |ta, cx| ta.set_content(values.join("\n"), window, cx));
            app.uuid.msg = Some((format!("✓ 已生成 {} 条 × {} 字符", count, length), false));
        }
        Err(e) => {
            app.uuid.output.update(cx, |ta, cx| ta.clear(window, cx));
            app.uuid.msg = Some((format!("✗ {}", e), true));
        }
    }
    cx.notify();
}

pub fn render(app: &mut App, window: &mut Window, cx: &mut Context<App>) -> AnyElement {
    let th = *app.theme();
    let copied = app.copied_key == Some("uuid-copy");
    let string_mode = app.uuid.string_mode;
    let count_idx = app.uuid.count.min(UUID_COUNTS.len() - 1);
    let open_count = app.open_menu == Some(MenuId::UuidCount);

    let toolbar = div()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(8.0))
        .child(
            ui::btn("uuid-tab-uuid", if !string_mode { BtnKind::TabOn } else { BtnKind::Tab }, "UUID", &th).on_click(cx.listener(|this, _: &gpui::ClickEvent, w, cx| {
                if this.uuid.string_mode {
                    this.uuid.string_mode = false;
                    this.uuid.msg = None;
                    generate(this, w, cx);
                }
                cx.notify();
            })),
        )
        .child(
            ui::btn("uuid-tab-string", if string_mode { BtnKind::TabOn } else { BtnKind::Tab }, "随机字符串", &th).on_click(cx.listener(|this, _: &gpui::ClickEvent, w, cx| {
                if !this.uuid.string_mode {
                    this.uuid.string_mode = true;
                    this.uuid.msg = None;
                    generate(this, w, cx);
                }
                cx.notify();
            })),
        )
        .child(div().flex_1())
        .child(ui::field_label("数量", &th))
        .child(dropdown(
            "uuid-count",
            UUID_COUNTS[count_idx].to_string(),
            open_count,
            92.0,
            UUID_COUNTS.iter().map(|n| SharedString::from(n.to_string())).collect(),
            count_idx,
            MenuId::UuidCount,
            &th,
            cx,
            |this, i| {
                this.uuid.count = i;
                this.uuid.msg = None;
            },
        ));
    let mut root = div()
        .id("page-uuid")
        .flex()
        .flex_col()
        .flex_1()
        .min_h(px(0.0))
        .overflow_y_scroll()
        .px(px(18.0))
        .py(px(18.0))
        .gap(px(12.0))
        .child(toolbar);

    if !string_mode {
        root = root.child(
            ui::card(&th)
                .child(div().text_size(px(12.0)).font_weight(gpui::FontWeight::SEMIBOLD).text_color(rgb(th.text)).child("UUID 选项"))
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(14.0))
                        .child(
                            ui::checkbox("uuid-hyphen", app.uuid.hyphen, "保留连字符", &th).on_click(cx.listener(|this, _: &gpui::ClickEvent, w, cx| {
                                this.uuid.hyphen = !this.uuid.hyphen;
                                this.uuid.msg = None;
                                generate(this, w, cx);
                            })),
                        )
                        .child(
                            ui::checkbox("uuid-upper", app.uuid.upper_hex, "大写", &th).on_click(cx.listener(|this, _: &gpui::ClickEvent, w, cx| {
                                this.uuid.upper_hex = !this.uuid.upper_hex;
                                this.uuid.msg = None;
                                generate(this, w, cx);
                            })),
                        ),
                ),
        );
    } else {
        let length = parse_length(app, cx).unwrap_or(16);
        let pool_line: (String, bool) = match random::pool_text(&current_options(app, length)) {
            Ok(pool) => {
                let preview: String = if pool.chars().count() > 90 { pool.chars().take(90).collect::<String>() + "…" } else { pool.clone() };
                (format!("可用字符（{} 个）：{}", pool.chars().count(), preview), false)
            }
            Err(e) => (e, true),
        };
        root = root.child(
            ui::card(&th)
                .child(div().text_size(px(12.0)).font_weight(gpui::FontWeight::SEMIBOLD).text_color(rgb(th.text)).child("随机字符串选项"))
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(8.0))
                        .child(ui::field_label("长度", &th))
                        .child(div().w(px(112.0)).child(app.uuid.length.clone())),
                )
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .flex_row()
                        .items_center()
                        .gap(px(14.0))
                        .child(
                            ui::checkbox("uuid-digits", app.uuid.digits, "数字 0-9", &th).on_click(cx.listener(|this, _: &gpui::ClickEvent, _w, cx| {
                                this.uuid.digits = !this.uuid.digits;
                                cx.notify();
                            })),
                        )
                        .child(
                            ui::checkbox("uuid-lower", app.uuid.lower, "小写 a-z", &th).on_click(cx.listener(|this, _: &gpui::ClickEvent, _w, cx| {
                                this.uuid.lower = !this.uuid.lower;
                                cx.notify();
                            })),
                        )
                        .child(
                            ui::checkbox("uuid-upper2", app.uuid.upper, "大写 A-Z", &th).on_click(cx.listener(|this, _: &gpui::ClickEvent, _w, cx| {
                                this.uuid.upper = !this.uuid.upper;
                                cx.notify();
                            })),
                        )
                        .child(
                            ui::checkbox("uuid-symbols", app.uuid.symbols, "符号 !@#$", &th).on_click(cx.listener(|this, _: &gpui::ClickEvent, _w, cx| {
                                this.uuid.symbols = !this.uuid.symbols;
                                cx.notify();
                            })),
                        )
                        .child(
                            ui::checkbox("uuid-avoid", app.uuid.avoid, "排除易混淆字符（0 O l I）", &th).on_click(cx.listener(|this, _: &gpui::ClickEvent, _w, cx| {
                                this.uuid.avoid = !this.uuid.avoid;
                                cx.notify();
                            })),
                        ),
                )
                .child(div().text_size(px(11.5)).text_color(rgb(if pool_line.1 { th.danger } else { th.text_3 })).child(pool_line.0)),
        );
    }

    root = root.child(ui::section_label("生成结果", &th));
    root = root.child(app.uuid.output.clone());

    let msg_el = app.uuid.msg.clone().map(|(m, err)| {
        div().text_size(px(11.5)).text_color(rgb(if err { th.danger } else { th.text_3 })).child(m).into_any_element()
    });
    root = root.child(
        div()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(8.0))
            .child(ui::btn("uuid-gen", BtnKind::Primary, "生成", &th).on_click(cx.listener(|this, _: &gpui::ClickEvent, w, cx| {
                this.uuid.msg = None;
                generate(this, w, cx);
            })))
            .child(
                ui::btn("uuid-copy-btn", if copied { BtnKind::CopyDone } else { BtnKind::Copy }, if copied { "已复制" } else { "复制结果" }, &th).on_click(
                    cx.listener(|this, _: &gpui::ClickEvent, _w, cx| {
                        let out = this.uuid.output.read(cx).content().to_string();
                        if !out.is_empty() {
                            this.copy(&out, "uuid-copy", cx);
                        }
                        cx.notify();
                    }),
                ),
            )
            .when_some(msg_el, |d, m| d.child(m)),
    );

    root.into_any_element()
}