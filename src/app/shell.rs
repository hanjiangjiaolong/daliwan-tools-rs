//! 应用外壳（侧栏 + 顶栏）的布局与绘制。
//!
//! 视觉语言参考 Windows 11 Fluent / Argus：
//! - 大面积留白 + 纯白/中性灰表面，层级只靠 1px 细描边区分，不堆投影；
//! - 侧栏导航选中态收敛为「浅蓝底 + 左侧细指示条 + 图标/文字强调色」，去掉厚重的实心色块；
//! - 顶栏保持紧凑（58px），页面标题层级清晰，右侧动作区轻量化。

use super::{App, NAV, NavItem, PageId, nav_item};
use crate::ui::{self, BtnKind, icon};
use gpui::{AnyElement, Context, FontWeight, SharedString, Styled, div, prelude::*, px, rgb, transparent_black};
use gpui_component::scroll::{Scrollbar, ScrollbarMode};

impl App {
    /// 侧栏：品牌区 → 可滚动导航 → 「更多 / 收起」→ 本地离线条与版本号。
    pub(super) fn render_sidebar(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let th = *self.theme();
        let hidden: Vec<&'static str> = NAV.iter().map(|n| n.key).filter(|k| self.settings.hidden.iter().any(|h| h == k)).collect();
        let hidden_count = hidden.len();
        let visible: Vec<&NavItem> = NAV.iter().filter(|n| !hidden.contains(&n.key)).collect();

        let mut col = div()
            .flex()
            .flex_col()
            .w(px(208.0))
            .h_full()
            .flex_none()
            .bg(rgb(th.sidebar))
            .border_r_1()
            .border_color(rgb(th.border))
            .pt(px(12.0))
            .pb(px(8.0))
            // 右侧只留 2px：让导航滚动条可以贴近侧栏最右缘，而不是悬在内容区里侧。
            .pl(px(10.0))
            .pr(px(2.0))
            // 品牌区：小巧的强调色徽标 + 产品名，克制、不抢内容区视觉焦点。
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(9.0))
                    .ml(px(2.0))
                    .mr(px(10.0))
                    .px(px(6.0))
                    .pt(px(2.0))
                    .pb(px(11.0))
                    .mb(px(2.0))
                    .border_b_1()
                    .border_color(rgb(th.border))
                    .child(
                        div()
                            .flex()
                            .flex_none()
                            .items_center()
                            .justify_center()
                            .size(px(28.0))
                            .rounded(px(7.0))
                            .bg(rgb(th.accent))
                            .child(icon("shield", 15.0, th.on_accent)),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(1.0))
                            .min_w(px(0.0))
                            .child(div().text_size(px(14.5)).font_weight(FontWeight::SEMIBOLD).text_color(rgb(th.text)).child("大力丸"))
                            .child(div().text_size(px(10.0)).text_color(rgb(th.text_3)).child("开发者工具箱 · 离线版")),
                    ),
            );

        // 分组顺序按 NAV 中首次出现的顺序生成，保持与原版侧栏一致。
        let mut groups: Vec<&'static str> = Vec::new();
        for n in &visible {
            if !groups.contains(&n.group) {
                groups.push(n.group);
            }
        }

        // 导航主体：统一滚动容器 + 自绘细滚动条。
        // 滚动容器本身延伸到侧栏右侧边缘，仅给内部内容留 8px 右边距：
        // 这样选中项/悬停底色仍保持原来的宽度，而滚动条滑块能贴在侧栏最右侧（距边框约 4px）。
        let hidden_items: Vec<&NavItem> = NAV.iter().filter(|n| hidden.contains(&n.key)).collect();
        let mut content = div()
            .flex()
            .flex_col()
            .w_full()
            .pr(px(8.0))
            .child(self.render_nav_groups(&visible, &groups, cx));
        if self.show_hidden && hidden_count > 0 {
            content = content.child(self.render_nav_group("已隐藏", &hidden_items, cx));
        }
        let thumb = rgb(th.scroll);
        let thumb_hover = rgb(th.scroll_hover);
        let nav = div()
            .id("nav-scroll")
            .relative()
            .flex()
            .flex_col()
            .flex_1()
            .min_h(px(0.0))
            .overflow_y_scroll()
            .track_scroll(&self.nav_scroll)
            .pt(px(2.0))
            .child(content)
            .child(
                Scrollbar::vertical(&self.nav_scroll)
                    .id("nav-scrollbar")
                    .mode(ScrollbarMode::Hover)
                    .styles(move |styles| {
                        styles
                            .track(|s| s.bg(transparent_black()).width(px(8.0)))
                            .track_hover(|s| s.bg(transparent_black()).width(px(8.0)))
                            .track_active(|s| s.bg(transparent_black()).width(px(8.0)))
                            .thumb(|s| s.bg(thumb).width(px(4.0)).inset(px(2.0)).radius(px(2.0)).min_length(px(28.0)))
                            .thumb_hover(|s| s.bg(thumb_hover).width(px(5.0)).inset(px(1.5)).radius(px(2.5)))
                            .thumb_active(|s| s.bg(thumb_hover).width(px(5.0)).inset(px(1.5)).radius(px(2.5)))
                    }),
            );
        col = col.child(nav);

        // 「更多 / 收起」：低存在感的文本行按钮，不与正常导航项抢层级。
        if hidden_count > 0 {
            let label = if self.show_hidden { "收起".to_string() } else { format!("更多（{}）", hidden_count) };
            col = col.child(
                div()
                    .id("nav-more")
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(8.0))
                    .px(px(10.0))
                    .py(px(6.0))
                    .mt(px(4.0))
                    .mr(px(8.0))
                    .rounded(px(6.0))
                    .cursor_pointer()
                    .text_size(px(11.5))
                    .text_color(rgb(th.text_3))
                    .hover(move |s| s.bg(rgb(th.hover)).text_color(rgb(th.text)))
                    .on_click(cx.listener(|this, _: &gpui::ClickEvent, _w, cx| {
                        this.show_hidden = !this.show_hidden;
                        cx.notify();
                    }))
                    .child(icon("more", 14.0, th.icon))
                    .child(label),
            );
        }

        // 侧栏底部状态条：绿点表示本地离线可用，右侧版本号保持轻量。
        col = col.child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .ml(px(2.0))
                .mr(px(10.0))
                .px(px(8.0))
                .pt(px(8.0))
                .pb(px(2.0))
                .border_t_1()
                .border_color(rgb(th.border))
                .text_size(px(10.0))
                .text_color(rgb(th.text_3))
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(6.0))
                        .child(div().size(px(5.5)).rounded(px(3.0)).bg(rgb(th.success)))
                        .child("本地离线可用"),
                )
                .child(
                    div()
                        .font_family(ui::MONO_FONT)
                        .text_size(px(9.5))
                        .text_color(rgb(th.text_3))
                        .child(format!("v{}", crate::APP_VERSION)),
                ),
        );
        col.into_any_element()
    }

    /// 按分组顺序渲染所有可见导航项。
    fn render_nav_groups(&mut self, visible: &[&NavItem], groups: &[&'static str], cx: &mut Context<Self>) -> AnyElement {
        let mut col = div().flex().flex_col();
        for g in groups {
            let items: Vec<&NavItem> = visible.iter().filter(|n| n.group == *g).cloned().collect();
            col = col.child(self.render_nav_group(g, &items, cx));
        }
        col.into_any_element()
    }

    /// 单个导航分组：小号分组标题 + 若干导航项。
    ///
    /// 导航项内部分为三列：图标（24×24 占位）、标题/副标题、选中态左侧指示条。
    /// 图标始终等宽占位，避免选中切换时文字左右抖动。
    fn render_nav_group(&mut self, title: &str, items: &[&NavItem], cx: &mut Context<Self>) -> AnyElement {
        let th = *self.theme();
        let mut col = div()
            .flex()
            .flex_col()
            .child(div().px(px(12.0)).pt(px(10.0)).pb(px(4.0)).text_size(px(10.5)).font_weight(FontWeight::MEDIUM).text_color(rgb(th.text_3)).child(title.to_string()));
        for n in items {
            let selected = self.page == n.id;
            let id = n.id;
            let icon_color = if selected { th.accent } else { th.icon };
            col = col.child(
                div()
                    .id(SharedString::from(format!("nav-{}", n.key)))
                    .relative()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(8.0))
                    .px(px(10.0))
                    .py(px(5.0))
                    .rounded(px(6.0))
                    .cursor_pointer()
                    .when(selected, |d| d.bg(rgb(th.accent_soft)))
                    .when(!selected, |d| d.hover(move |s| s.bg(rgb(th.hover))))
                    .on_click(cx.listener(move |this, _: &gpui::ClickEvent, _w, cx| this.navigate(id, cx)))
                    // 选中态左侧细指示条（Fluent NavigationView 风格）
                    .when(selected, |d| {
                        d.child(
                            div()
                                .absolute()
                                .left(px(0.0))
                                .top(px(9.0))
                                .bottom(px(9.0))
                                .w(px(2.5))
                                .rounded(px(1.5))
                                .bg(rgb(th.accent)),
                        )
                    })
                    .child(
                        div()
                            .flex()
                            .flex_none()
                            .items_center()
                            .justify_center()
                            .size(px(24.0))
                            .child(icon(n.icon, 15.0, icon_color)),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .min_w(px(0.0))
                            .child(
                                div()
                                    .text_size(px(12.5))
                                    .text_color(rgb(if selected { th.accent } else { th.text_2 }))
                                    .when(selected, |d| d.font_weight(FontWeight::SEMIBOLD))
                                    .child(n.title),
                            )
                            .child(
                                div()
                                    .text_size(px(10.0))
                                    .text_color(rgb(th.text_3))
                                    .child(n.subtitle),
                            ),
                    ),
            );
        }
        col.into_any_element()
    }

    /// 顶栏：左侧页面图标 + 标题/副标题，右侧全局动作区（主题、授权、关于、设置、离线状态）。
    pub(super) fn render_header(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let th = *self.theme();
        let (title, subtitle, icon_name): (&str, &'static str, &'static str) = if self.page == PageId::Settings {
            ("设置", "界面偏好 · 工具显隐 · 重置", "settings")
        } else {
            let n = nav_item(self.page);
            (n.title, n.subtitle, n.icon)
        };
        let licensed = self.license.is_activated();
        let mut actions = div().flex().flex_row().items_center().gap(px(4.0));
        if self.page == PageId::Settings {
            let prev = self.prev_page;
            actions = actions.child(
                ui::btn("hdr-back", BtnKind::Ghost, "返回", &th)
                    .child(icon("back", 13.0, th.text_2))
                    .on_click(cx.listener(move |this, _: &gpui::ClickEvent, _w, cx| {
                        let target = if prev == PageId::Settings { crate::app::first_visible_page(&this.settings) } else { prev };
                        this.navigate(target, cx);
                    })),
            );
        }
        let license_bg = if licensed { th.success_soft } else { th.surface_2 };
        let license_border = if licensed { th.success_soft } else { th.border };
        let license_text = if licensed { th.success } else { th.text_2 };
        actions = actions
            .child(
                ui::icon_btn("hdr-theme", self.theme_icon(), &th)
                    .on_click(cx.listener(|this, _: &gpui::ClickEvent, _w, cx| this.cycle_theme(cx))),
            )
            .child(
                ui::btn("hdr-license", BtnKind::Ghost, if licensed { "已授权" } else { "授权" }, &th)
                    .px(px(9.0))
                    .py(px(4.5))
                    .rounded(px(6.0))
                    .bg(rgb(license_bg))
                    .border_color(rgb(license_border))
                    .text_color(rgb(license_text))
                    .child(icon("rsa", 13.0, license_text))
                    .on_click(cx.listener(|this, _: &gpui::ClickEvent, _w, cx| {
                        this.modal = super::Modal::License { input: String::new(), error: None, ok: false };
                        cx.notify();
                    })),
            )
            .child(ui::icon_btn("hdr-about", "info", &th).on_click(cx.listener(|this, _: &gpui::ClickEvent, _w, cx| {
                this.modal = super::Modal::About;
                cx.notify();
            })))
            .child(ui::icon_btn("hdr-settings", "settings", &th).on_click(cx.listener(|this, _: &gpui::ClickEvent, _w, cx| {
                this.open_settings(cx);
            })))
            .child(ui::vline(&th))
            // 离线状态：小绿点 + 文字，避免再增加一块有色胶囊。
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(5.0))
                    .px(px(4.0))
                    .child(div().size(px(6.0)).rounded(px(3.0)).bg(rgb(th.success)))
                    .child(div().text_size(px(11.0)).font_weight(FontWeight::MEDIUM).text_color(rgb(th.text_2)).child("离线可用")),
            );

        div()
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .h(px(58.0))
            .flex_none()
            .px(px(22.0))
            .bg(rgb(th.surface))
            .border_b_1()
            .border_color(rgb(th.border))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(10.0))
                    .child(
                        div()
                            .flex()
                            .flex_none()
                            .items_center()
                            .justify_center()
                            .size(px(30.0))
                            .rounded(px(7.0))
                            .bg(rgb(th.surface_2))
                            .child(icon(icon_name, 16.0, th.accent)),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(1.0))
                            .min_w(px(0.0))
                            .child(div().text_size(px(16.0)).font_weight(FontWeight::SEMIBOLD).text_color(rgb(th.text)).child(title.to_string()))
                            .child(div().text_size(px(11.5)).text_color(rgb(th.text_3)).child(subtitle)),
                    ),
            )
            .child(actions)
            .into_any_element()
    }
}