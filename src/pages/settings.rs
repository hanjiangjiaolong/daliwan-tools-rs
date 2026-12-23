//! 设置页 + 关于 / 授权 / 确认弹窗。

use crate::app::{App, ConfirmAction, Modal, NAV, PageId};
use crate::core::license::{self, LicenseState};
use crate::core::settings::{THEME_DARK, THEME_LIGHT, THEME_SYSTEM};
use crate::ui::{self, BtnKind};
use gpui::{
    AnyElement, Context, FontWeight, IntoElement, MouseButton, ParentElement, SharedString, Styled, Window, div, prelude::*, px, rgb,
};

impl App {
    pub fn open_settings(&mut self, cx: &mut Context<Self>) {
        if self.page != PageId::Settings {
            self.prev_page = self.page;
        }
        self.page = PageId::Settings;
        self.open_menu = None;
        cx.notify();
    }

    pub fn render_about_modal(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let th = *self.theme();
        let close = |this: &mut App, cx: &mut Context<App>| {
            this.modal = Modal::None;
            cx.notify();
        };
        let overlay = div()
            .id("modal-about")
            .absolute()
            .inset_0()
            .occlude()
            .flex()
            .items_center()
            .justify_center()
            .bg(ui::scrim(&th))
            .on_mouse_down(MouseButton::Left, cx.listener(move |this, _: &gpui::MouseDownEvent, _w, cx| close(this, cx)))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(10.0))
                    .w(px(400.0))
                    .p(px(18.0))
                    .rounded(px(12.0))
                    .bg(rgb(th.surface))
                    .border_1()
                    .border_color(rgb(th.border))
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .child(div().flex().flex_row().items_center().gap(px(10.0)).child(ui::icon("shield", 22.0, th.accent)).child(div().text_size(px(19.0)).font_weight(FontWeight::BOLD).text_color(rgb(th.text)).child("大力丸")))
                    .child(div().text_size(px(11.5)).text_color(rgb(th.text_3)).child(format!("版本 {} · 本地开发者工具箱", crate::APP_VERSION)))
                    .child(ui::hline(&th))
                    .child(kv("定位", "日常开发里的高频小工具集合，全部在本机完成。", &th))
                    .child(kv("网络", "不联网、不上传、不收集任何使用数据。", &th))
                    .child(kv("配置", "~/.daliwan/settings.properties", &th))
                    .child(kv("授权", "~/.daliwan/license.properties", &th))
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(10.0))
                            .child(ui::hint("开源地址", &th))
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap(px(3.0))
                                    .child(
                                        div()
                                            .id("about-link-github")
                                            .cursor_pointer()
                                            .text_size(px(11.5))
                                            .text_color(rgb(th.accent))
                                            .on_click(|_, _, _cx| {
                                                let _ = open::that("https://github.com/hanjiangjiaolong/daliwan-tools-rs");
                                            })
                                            .child("github.com/hanjiangjiaolong/daliwan-tools-rs"),
                                    )
                                    .child(
                                        div()
                                            .id("about-link-gitee")
                                            .cursor_pointer()
                                            .text_size(px(11.5))
                                            .text_color(rgb(th.accent))
                                            .on_click(|_, _, _cx| {
                                                let _ = open::that("https://gitee.com/hanjiangjiaolong/daliwan-tools-rs");
                                            })
                                            .child("gitee.com/hanjiangjiaolong/daliwan-tools-rs"),
                                    ),
                            ),
                    )
                    .child(div().flex().flex_row().justify_end().pt(px(4.0)).child(
                        ui::btn("about-ok", BtnKind::Primary, "知道了", &th).on_click(cx.listener(|this, _: &gpui::ClickEvent, _w, cx| {
                            this.modal = Modal::None;
                            cx.notify();
                        })),
                    )),
            );
        overlay.into_any_element()
    }

    pub fn render_license_modal(&mut self, input: String, error: Option<String>, _ok: bool, cx: &mut Context<Self>) -> AnyElement {
        let th = *self.theme();
        let machine = match &self.license {
            LicenseState::Activated { machine, .. }
            | LicenseState::Trial { machine, .. }
            | LicenseState::Expired { machine, .. } => machine.clone(),
        };
        let state_line = match &self.license {
            LicenseState::Activated { activated_at, .. } => format!("已激活 · {}", activated_at),
            LicenseState::Trial { days_left, .. } => format!("试用中 · 剩余 {} 天", days_left),
            LicenseState::Expired { expired_days, .. } => format!("试用已到期 {} 天", expired_days),
        };
        let machine_for_copy = machine.clone();
        let machine_copied = self.copied_key == Some("lic-machine");
        let activated = self.license.is_activated();
        let overlay = div()
            .id("modal-license")
            .absolute()
            .inset_0()
            .occlude()
            .flex()
            .items_center()
            .justify_center()
            .bg(ui::scrim(&th))
            .on_mouse_down(MouseButton::Left, cx.listener(|this, _: &gpui::MouseDownEvent, _w, cx| {
                this.modal = Modal::None;
                cx.notify();
            }))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(10.0))
                    .w(px(420.0))
                    .p(px(18.0))
                    .rounded(px(12.0))
                    .bg(rgb(th.surface))
                    .border_1()
                    .border_color(rgb(th.border))
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .child(div().text_size(px(13.5)).font_weight(FontWeight::BOLD).text_color(rgb(th.text)).child("离线授权"))
                    .child(div().text_size(px(11.5)).text_color(rgb(th.text_2)).child("本软件采用设备绑定 + 离线校验：把下方机器码发给作者换取注册码，粘贴后即可永久激活。"))
                    .child(ui::section_label("本机机器码", &th))
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(8.0))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w(px(0.0))
                                    .px(px(10.0))
                                    .py(px(7.0))
                                    .rounded(px(7.0))
                                    .bg(rgb(th.surface_2))
                                    .border_1()
                                    .border_color(rgb(th.border))
                                    .font_family(ui::MONO_FONT)
                                    .text_size(px(12.5))
                                    .text_color(rgb(th.text))
                                    .child(machine.clone()),
                            )
                            .child(
                                ui::btn("lic-copy-machine", if machine_copied { BtnKind::CopyDone } else { BtnKind::Copy }, if machine_copied { "已复制" } else { "复制" }, &th).on_click(cx.listener(move |this, _: &gpui::ClickEvent, _w, cx| {
                                    this.copy(&machine_for_copy, "lic-machine", cx);
                                    cx.notify();
                                })),
                            ),
                    )
                    .child(ui::section_label("注册码", &th))
                    .child(self.lic_input.clone())
                    .when_some(error.clone(), |d, e| d.child(div().text_size(px(11.5)).text_color(rgb(th.danger)).child(e)))
                    .when(!error.is_some() && !input.is_empty(), |d| d.child(div().text_size(px(11.5)).text_color(rgb(th.text_3)).child(format!("已输入 {} 个字符", input.chars().filter(|c| c.is_ascii_hexdigit()).count()))))
                    .child(ui::hline(&th))
                    .child(div().text_size(px(11.0)).text_color(rgb(th.text_3)).child(state_line))
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .justify_between()
                            .gap(px(8.0))
                            .child(if activated {
                                ui::btn("lic-deactivate", BtnKind::Danger, "移除授权", &th)
                                    .on_click(cx.listener(|this, _: &gpui::ClickEvent, _w, cx| {
                                        this.modal = Modal::Confirm {
                                            title: "移除授权".into(),
                                            message: "将删除本机已保存的注册码并回到未激活状态（受原试用期约束）。之后可随时重新激活。".into(),
                                            action: ConfirmAction::Deactivate,
                                        };
                                        cx.notify();
                                    }))
                                    .into_any_element()
                            } else {
                                div().into_any_element()
                            })
                            .child(
                                div()
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .gap(px(8.0))
                                    .child(ui::btn("lic-close", BtnKind::Ghost, "关闭", &th).on_click(cx.listener(|this, _: &gpui::ClickEvent, _w, cx| {
                                        this.modal = Modal::None;
                                        cx.notify();
                                    })))
                                    .child(
                                        ui::btn("lic-activate", BtnKind::Primary, "激活", &th).on_click(cx.listener(move |this, _: &gpui::ClickEvent, _w, cx| {
                                            let code = this.lic_input.read(cx).content().to_string();
                                            this.activate_code(&code, cx);
                                        })),
                                    ),
                            ),
                    ),
            );
        let _ = input;
        overlay.into_any_element()
    }

    pub fn render_confirm_modal(&mut self, title: &str, message: &str, action: ConfirmAction, cx: &mut Context<Self>) -> AnyElement {
        let th = *self.theme();
        let msg = message.to_string();
        let action_for_ok = action.clone();
        let overlay = div()
            .id("modal-confirm")
            .absolute()
            .inset_0()
            .occlude()
            .flex()
            .items_center()
            .justify_center()
            .bg(ui::scrim(&th))
            .on_mouse_down(MouseButton::Left, cx.listener(|this, _: &gpui::MouseDownEvent, _w, cx| {
                this.modal = Modal::None;
                cx.notify();
            }))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(10.0))
                    .w(px(408.0))
                    .p(px(18.0))
                    .rounded(px(12.0))
                    .bg(rgb(th.surface))
                    .border_1()
                    .border_color(rgb(th.border))
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .child(div().text_size(px(13.5)).font_weight(FontWeight::BOLD).text_color(rgb(th.text)).child(title.to_string()))
                    .child(div().text_size(px(11.5)).text_color(rgb(th.text_2)).child(msg))
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .justify_end()
                            .gap(px(8.0))
                            .pt(px(4.0))
                            .child(ui::btn("confirm-cancel", BtnKind::Ghost, "取消", &th).on_click(cx.listener(|this, _: &gpui::ClickEvent, _w, cx| {
                                this.modal = Modal::None;
                                cx.notify();
                            })))
                            .child(
                                ui::btn("confirm-ok", if matches!(action, ConfirmAction::ResetAll | ConfirmAction::ResetUi | ConfirmAction::Deactivate) { BtnKind::Danger } else { BtnKind::Primary }, "确认", &th)
                                    .on_click(cx.listener(move |this, _: &gpui::ClickEvent, _w, cx| {
                                        this.run_confirm(action_for_ok.clone(), cx);
                                    })),
                            ),
                    ),
            );
        overlay.into_any_element()
    }
}

fn kv(key: &str, value: &str, th: &crate::theme::Theme) -> impl IntoElement {
    div()
        .flex()
        .flex_row()
        .gap(px(10.0))
        .child(div().w(px(48.0)).flex_none().text_size(px(11.5)).text_color(rgb(th.text_3)).child(key.to_string()))
        .child(div().flex_1().text_size(px(11.5)).text_color(rgb(th.text_2)).child(value.to_string()))
}

pub fn render(app: &mut App, cx: &mut Context<App>) -> AnyElement {
    let th = *app.theme();
    let pref = app.theme_pref.clone();

    // 外观
    let appearance = div()
        .flex()
        .flex_col()
        .gap(px(6.0))
        .child(div().px(px(8.0)).pt(px(4.0)).text_size(px(10.5)).text_color(rgb(th.text_3)).child("外观"))
        .child(
            div()
                .flex()
                .flex_col()
                .rounded(px(10.0))
                .bg(rgb(th.surface))
                .border_1()
                .border_color(rgb(th.border))
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .px(px(16.0))
                        .py(px(12.0))
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap(px(2.0))
                                .child(div().text_size(px(12.5)).text_color(rgb(th.text)).child("主题"))
                                .child(div().text_size(px(10.5)).text_color(rgb(th.text_3)).child("点击右上角图标也可在 深色 → 浅色 → 跟随系统 之间切换")),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_row()
                                .items_center()
                                .gap(px(6.0))
                                .child(theme_btn(app, "settings-theme-dark", "深色", "moon", &pref, THEME_DARK, &th, cx))
                                .child(theme_btn(app, "settings-theme-light", "浅色", "sun", &pref, THEME_LIGHT, &th, cx))
                                .child(theme_btn(app, "settings-theme-auto", "跟随系统", "auto", &pref, THEME_SYSTEM, &th, cx)),
                        ),
                ),
        );

    // 侧栏工具显示
    let mut tools = div()
        .flex()
        .flex_col()
        .rounded(px(10.0))
        .bg(rgb(th.surface))
        .border_1()
        .border_color(rgb(th.border));
    for (i, n) in NAV.iter().enumerate() {
        let hidden = app.settings.hidden.iter().any(|h| h == n.key);
        let key = n.key;
        let id = n.id;
        tools = tools.child(
            div()
                .id(SharedString::from(format!("set-row-{}", key)))
                .flex()
                .flex_row()
                .items_center()
                .gap(px(10.0))
                .px(px(16.0))
                .py(px(9.0))
                .when(i > 0, |d| d.border_t_1().border_color(rgb(th.border)))
                .child(ui::icon(n.icon, 15.0, if hidden { th.text_3 } else { th.icon }))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(1.0))
                        .flex_1()
                        .min_w(px(0.0))
                        .child(div().text_size(px(12.5)).text_color(rgb(if hidden { th.text_3 } else { th.text })).child(n.title))
                        .child(div().text_size(px(10.5)).text_color(rgb(th.text_3)).child(n.subtitle)),
                )
                .child(ui::hint(format!("{} · {}", n.group, key), &th))
                .child(ui::switch(SharedString::from(format!("set-sw-{}", key)), !hidden, &th).on_click(cx.listener(move |this, _: &gpui::ClickEvent, _w, cx| {
                    if this.settings.hidden.iter().any(|h| h == key) {
                        this.settings.hidden.retain(|h| h != key);
                    } else {
                        // 至少保留一个可见工具
                        if NAV.iter().filter(|x| !this.settings.hidden.contains(&x.key.to_string())).count() <= 1 {
                            return;
                        }
                        this.settings.hidden.push(key.to_string());
                    }
                    this.settings.save();
                    if this.page == id && this.settings.hidden.contains(&key.to_string()) {
                        // 当前页被隐藏：跳到第一个可见工具
                        if let Some(first) = NAV.iter().find(|x| !this.settings.hidden.contains(&x.key.to_string())) {
                            this.page = first.id;
                        }
                    }
                    cx.notify();
                }))),
        );
    }
    let tools_section = div()
        .flex()
        .flex_col()
        .gap(px(6.0))
        .child(div().px(px(8.0)).pt(px(4.0)).text_size(px(10.5)).text_color(rgb(th.text_3)).child("侧栏工具（关闭后收进「更多」）"))
        .child(tools);

    // 系统集成：资源管理器右键菜单（写入 HKCU，无需管理员）
    let mut sys_card = div()
        .flex()
        .flex_col()
        .rounded(px(10.0))
        .bg(rgb(th.surface))
        .border_1()
        .border_color(rgb(th.border));
    for (i, g) in crate::core::shell::GROUPS.iter().enumerate() {
        let enabled = crate::core::shell::is_enabled(&app.settings, g.id);
        let gid = g.id;
        let g_title = g.title;
        let g_desc = g.desc;
        sys_card = sys_card.child(
            div()
                .id(SharedString::from(format!("set-shell-row-{}", gid)))
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .gap(px(14.0))
                .px(px(16.0))
                .py(px(11.0))
                .when(i > 0, |d| d.border_t_1().border_color(rgb(th.border)))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(2.0))
                        .flex_1()
                        .min_w(px(0.0))
                        .child(div().text_size(px(12.5)).text_color(rgb(th.text)).child(g_title))
                        .child(div().text_size(px(10.5)).text_color(rgb(th.text_3)).child(g_desc)),
                )
                .child(ui::switch(SharedString::from(format!("set-shell-sw-{}", gid)), enabled, &th).on_click(cx.listener(move |this, _: &gpui::ClickEvent, _w, cx| {
                    let want = !crate::core::shell::is_enabled(&this.settings, gid);
                    match crate::core::shell::set_group_enabled(&mut this.settings, gid, want) {
                        Ok(()) => {
                            this.shell_msg = Some((if want { format!("已开启「{}」，右键菜单立即生效", g_title) } else { format!("已关闭「{}」", g_title) }, false));
                        }
                        Err(e) => {
                            this.shell_msg = Some((format!("操作失败：{}", e), true));
                        }
                    }
                    cx.notify();
                }))),
        );
    }
    if let Some((msg, is_err)) = &app.shell_msg {
        sys_card = sys_card.child(
            div()
                .px(px(16.0))
                .py(px(8.0))
                .border_t_1()
                .border_color(rgb(th.border))
                .text_size(px(10.5))
                .text_color(rgb(if *is_err { 0xF87171 } else { 0x34D399 }))
                .child(msg.clone()),
        );
    }
    let system_section = div()
        .flex()
        .flex_col()
        .gap(px(6.0))
        .child(div().px(px(8.0)).pt(px(4.0)).text_size(px(10.5)).text_color(rgb(th.text_3)).child("系统集成 · 资源管理器右键菜单"))
        .child(sys_card);

    // 重置
    let reset_card = div()
        .flex()
        .flex_col()
        .rounded(px(10.0))
        .bg(rgb(th.surface))
        .border_1()
        .border_color(rgb(th.border))
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .px(px(16.0))
                .py(px(12.0))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(2.0))
                        .child(div().text_size(px(12.5)).text_color(rgb(th.text)).child("恢复默认显示"))
                        .child(div().text_size(px(10.5)).text_color(rgb(th.text_3)).child("让侧栏重新显示全部 17 个工具")),
                )
                .child(
                    ui::btn("settings-reset-ui", BtnKind::Ghost, "恢复默认", &th).on_click(cx.listener(|this, _: &gpui::ClickEvent, _w, cx| {
                        this.modal = Modal::Confirm {
                            title: "恢复默认显示".into(),
                            message: "将让侧栏重新显示全部 17 个工具，外观与其它设置保持不变。".into(),
                            action: ConfirmAction::ResetUi,
                        };
                        cx.notify();
                    })),
                ),
        )
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .px(px(16.0))
                .py(px(12.0))
                .border_t_1()
                .border_color(rgb(th.border))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(2.0))
                        .child(div().text_size(px(12.5)).text_color(rgb(th.text)).child("重置全部设置"))
                        .child(div().text_size(px(10.5)).text_color(rgb(th.text_3)).child("清除工具显隐、主题偏好等全部本地设置（不影响授权状态）")),
                )
                .child(
                    ui::btn("settings-reset-all", BtnKind::Danger, "重置全部", &th).on_click(cx.listener(|this, _: &gpui::ClickEvent, _w, cx| {
                        this.modal = Modal::Confirm {
                            title: "重置全部设置".into(),
                            message: "将清除全部本地设置并恢复默认值，此操作不可撤销。授权状态不受影响。".into(),
                            action: ConfirmAction::ResetAll,
                        };
                        cx.notify();
                    })),
                ),
        );

    let reset_section = div()
        .flex()
        .flex_col()
        .gap(px(6.0))
        .child(div().px(px(8.0)).pt(px(4.0)).text_size(px(10.5)).text_color(rgb(th.text_3)).child("重置"))
        .child(reset_card);

    div()
        .flex()
        .flex_col()
        .flex_1()
        .min_h(px(0.0))
        .child(
            div()
                .id("settings-scroll")
                .flex()
                .flex_col()
                .flex_1()
                .min_h(px(0.0))
                .overflow_y_scroll()
                .px(px(22.0))
                .py(px(16.0))
                .gap(px(12.0))
                .child(appearance)
                .child(system_section)
                .child(tools_section)
                .child(reset_section),
        )
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .px(px(24.0))
                .py(px(12.0))
                .flex_none()
                .bg(rgb(th.surface))
                .border_t_1()
                .border_color(rgb(th.border))
                .child(div().text_size(px(10.0)).text_color(rgb(th.text_3)).child(format!("设置保存于 {} · 修改即时生效", crate::core::settings::settings_file().display())))
                .child(div().text_size(px(10.0)).text_color(rgb(th.text_3)).child("无需手动保存")),
        )
        .into_any_element()
}

fn theme_btn(
    app: &mut App,
    id: &'static str,
    label: &str,
    icon_name: &'static str,
    pref: &str,
    value: &'static str,
    th: &crate::theme::Theme,
    cx: &mut Context<App>,
) -> AnyElement {
    let selected = pref == value;
    let _ = app;
    ui::btn(id, if selected { BtnKind::ModeOn } else { BtnKind::Mode }, label, th)
        .child(ui::icon(icon_name, 14.0, if selected { th.accent } else { th.text_2 }))
        .on_click(cx.listener(move |this, _: &gpui::ClickEvent, _w, cx| {
            this.set_theme_pref(value, cx);
        }))
        .into_any_element()
}

impl App {
    pub fn license_input_focus(&mut self, _window: &mut Window, _cx: &mut Context<Self>) {}

    pub fn activate_code(&mut self, code: &str, cx: &mut Context<Self>) {
        match license::activate(code) {
            Ok(state) => {
                self.license = state;
                self.modal = Modal::None;
                cx.notify();
            }
            Err(e) => {
                self.modal = Modal::License { input: code.to_string(), error: Some(e), ok: false };
                cx.notify();
            }
        }
    }

    pub fn run_confirm(&mut self, action: ConfirmAction, cx: &mut Context<Self>) {
        match action {
            ConfirmAction::ResetUi => {
                self.settings.hidden.clear();
                self.settings.save();
                self.modal = Modal::None;
                cx.notify();
            }
            ConfirmAction::ResetAll => {
                let license = self.license.clone();
                let enabled_menus: Vec<&'static str> = crate::core::shell::GROUPS
                    .iter()
                    .filter(|g| crate::core::shell::is_enabled(&self.settings, g.id))
                    .map(|g| g.id)
                    .collect();
                for id in enabled_menus {
                    let _ = crate::core::shell::set_group_enabled(&mut self.settings, id, false);
                }
                self.shell_msg = None;
                let mut fresh = crate::core::settings::Settings::default();
                fresh.theme = THEME_DARK.to_string();
                fresh.save();
                self.settings = fresh;
                self.theme_pref = THEME_DARK.to_string();
                self.mode = crate::theme::ThemeMode::Dark;
                self.show_hidden = false;
                self.license = license;
                self.restyle_all(cx);
                self.modal = Modal::None;
                cx.notify();
            }
            ConfirmAction::Activate(code) => self.activate_code(&code, cx),
            ConfirmAction::Deactivate => match license::deactivate() {
                Ok(state) => {
                    self.license = state;
                    self.modal = Modal::License { input: String::new(), error: None, ok: false };
                    cx.notify();
                }
                Err(e) => {
                    self.modal = Modal::License { input: String::new(), error: Some(e), ok: false };
                    cx.notify();
                }
            },
        }
    }
}