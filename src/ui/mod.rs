//! 通用组件与图标：按钮、输入触发器、下拉浮层、卡片、开关与文本域样式入口。
//!
//! 所有组件的颜色都从 [`Theme`] 语义色板读取，保证深 / 浅主题一致；
//! 组件只负责外观与 hover / selected 反馈，具体业务行为由页面通过 `on_click` 注入。

pub mod json_editor;
pub mod sql_editor;
pub mod textarea;

use crate::theme::{Theme, ca};
use gpui::{
    Anchor, AnchoredPositionMode, Bounds, Div, ElementId, FontWeight, Hsla, ParentElement,
    Pixels, SharedString, Stateful, Styled, anchored, canvas, deferred, div, point, prelude::*,
    px, rgb, svg,
};
use std::cell::RefCell;
use std::collections::HashMap;

thread_local! {
    /// 记录各下拉触发器最近一次布局后的窗口坐标，供浮层在窗口坐标系内精准贴靠。
    static POPUP_ANCHORS: RefCell<HashMap<String, Bounds<Pixels>>> = RefCell::new(HashMap::new());
}

pub const UI_FONT: &str = "Microsoft YaHei UI";
pub const MONO_FONT: &str = "Cascadia Mono";

pub fn icon(name: &str, size: f32, color: u32) -> impl IntoElement {
    svg()
        .path(SharedString::from(format!("icons/{}.svg", name)))
        .w(px(size))
        .h(px(size))
        .flex_none()
        .text_color(rgb(color))
}

/// 按钮语义：
/// - `Primary` 页面主操作；`Ghost` 次操作；`Danger` 危险操作；
/// - `Copy` / `CopyDone` 复制按钮的两种反馈态；
/// - `Mode` / `ModeOn` 互斥模式切换；`Tab` / `TabOn` 页签；`Subtle` 弱化文字按钮。
///
/// 视觉参照 Windows 11 Fluent / Argus：小圆角（6px）、无重投影、细描边；
/// 页签采用「选中项文字强调 + 底部指示条」的扁平样式，而不是厚底胶囊。
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum BtnKind {
    Primary,
    Ghost,
    Copy,
    CopyDone,
    Mode,
    ModeOn,
    Tab,
    TabOn,
    Danger,
    Subtle,
}

/// 构造统一样式的按钮。返回 `Stateful<Div>`，调用方可以继续追加图标、覆盖少量颜色或挂 `on_click`。
///
/// 尺寸规范：主/次按钮高约 30px，圆角 6px；紧凑型按钮（复制/模式）圆角 5px；页签为底部下划线样式。
pub fn btn(id: impl Into<ElementId>, kind: BtnKind, label: impl Into<SharedString>, th: &Theme) -> Stateful<Div> {
    let th = *th;
    let base = div()
        .id(id)
        .relative()
        .flex()
        .flex_row()
        .items_center()
        .justify_center()
        .gap(px(5.0))
        .cursor_pointer()
        .whitespace_nowrap()
        .child(label.into());
    match kind {
        BtnKind::Primary => base
            .px(px(15.0))
            .py(px(5.5))
            .rounded(px(6.0))
            .bg(rgb(th.accent))
            .text_color(rgb(th.on_accent))
            .text_size(px(12.0))
            .font_weight(FontWeight::MEDIUM)
            .hover(|s| s.bg(rgb(th.accent_hover))),
        BtnKind::Ghost => base
            .px(px(12.0))
            .py(px(5.5))
            .rounded(px(6.0))
            .border_1()
            .border_color(rgb(th.border_strong))
            .bg(rgb(th.surface))
            .text_color(rgb(th.text_2))
            .text_size(px(12.0))
            .hover(move |s| s.bg(rgb(th.hover)).border_color(rgb(th.accent_dim)).text_color(rgb(th.text))),
        BtnKind::Danger => base
            .px(px(12.0))
            .py(px(5.5))
            .rounded(px(6.0))
            .border_1()
            .border_color(rgb(th.danger))
            .text_color(rgb(th.danger))
            .text_size(px(12.0))
            .hover(move |s| s.bg(rgb(th.hover))),
        BtnKind::Copy => base
            .px(px(9.0))
            .py(px(4.0))
            .rounded(px(5.0))
            .bg(rgb(th.surface_3))
            .text_color(rgb(th.text_2))
            .text_size(px(11.5))
            .hover(move |s| s.bg(rgb(th.hover)).text_color(rgb(th.text))),
        BtnKind::CopyDone => base
            .px(px(9.0))
            .py(px(4.0))
            .rounded(px(5.0))
            .bg(rgb(th.success_soft))
            .text_color(rgb(th.success))
            .text_size(px(11.5)),
        BtnKind::Mode => base
            .px(px(11.0))
            .py(px(5.0))
            .rounded(px(5.0))
            .bg(rgb(th.surface_3))
            .text_color(rgb(th.text_2))
            .text_size(px(12.0))
            .hover(move |s| s.text_color(rgb(th.text)).bg(rgb(th.hover))),
        BtnKind::ModeOn => base
            .px(px(11.0))
            .py(px(5.0))
            .rounded(px(5.0))
            .bg(rgb(th.accent_soft))
            .text_color(rgb(th.accent))
            .text_size(px(12.0))
            .font_weight(FontWeight::MEDIUM),
        BtnKind::Tab => base
            .px(px(12.0))
            .py(px(7.0))
            .text_color(rgb(th.text_2))
            .text_size(px(12.5))
            .hover(move |s| s.text_color(rgb(th.text))),
        BtnKind::TabOn => base
            .px(px(12.0))
            .py(px(7.0))
            .text_color(rgb(th.accent))
            .text_size(px(12.5))
            .font_weight(FontWeight::SEMIBOLD)
            .child(
                div()
                    .absolute()
                    .left(px(10.0))
                    .right(px(10.0))
                    .bottom(px(0.0))
                    .h(px(2.0))
                    .rounded(px(1.0))
                    .bg(rgb(th.accent)),
            ),
        BtnKind::Subtle => base
            .px(px(10.0))
            .py(px(4.5))
            .rounded(px(5.0))
            .text_color(rgb(th.text_2))
            .text_size(px(12.0))
            .hover(move |s| s.bg(rgb(th.hover)).text_color(rgb(th.text))),
    }
}

/// 图标按钮：顶栏与工具条使用，固定 30×30 点击热区，圆角 6。
pub fn icon_btn(id: impl Into<ElementId>, name: &str, th: &Theme) -> Stateful<Div> {
    let th = *th;
    div()
        .id(id)
        .flex()
        .items_center()
        .justify_center()
        .size(px(30.0))
        .rounded(px(6.0))
        .cursor_pointer()
        .hover(move |s| s.bg(rgb(th.hover)))
        .child(icon(name, 16.0, th.icon))
}

pub fn checkbox(id: impl Into<ElementId>, checked: bool, label: &str, th: &Theme) -> Stateful<Div> {
    let th = *th;
    div()
        .id(id)
        .flex()
        .flex_row()
        .items_center()
        .gap(px(6.0))
        .cursor_pointer()
        .child(
            div()
                .flex()
                .items_center()
                .justify_center()
                .size(px(15.0))
                .rounded(px(3.5))
                .border_1()
                .border_color(rgb(if checked { th.accent } else { th.border_strong }))
                .bg(rgb(if checked { th.accent } else { th.input_bg }))
                .when(checked, |d| d.child(icon("check", 10.0, th.on_accent))),
        )
        .child(div().text_size(px(12.0)).text_color(rgb(th.text_2)).child(label.to_string()))
}

/// 开关：36×20 胶囊轨道 + 14px 白色滑块。
pub fn switch(id: impl Into<ElementId>, on: bool, th: &Theme) -> Stateful<Div> {
    let th = *th;
    div()
        .id(id)
        .relative()
        .w(px(36.0))
        .h(px(20.0))
        .rounded(px(10.0))
        .bg(rgb(if on { th.accent } else { th.switch_off }))
        .cursor_pointer()
        .child(
            div()
                .absolute()
                .top(px(3.0))
                .left(px(if on { 19.0 } else { 3.0 }))
                .size(px(14.0))
                .rounded(px(7.0))
                .bg(rgb(0xffffff)),
        )
}

pub fn section_label(text: &str, th: &Theme) -> Div {
    div().text_size(px(11.0)).font_weight(FontWeight::MEDIUM).text_color(rgb(th.text_3)).child(text.to_string())
}

pub fn hint(text: impl Into<SharedString>, th: &Theme) -> Div {
    div().text_size(px(11.5)).text_color(rgb(th.text_3)).child(text.into())
}

pub fn field_label(text: &str, th: &Theme) -> Div {
    div().text_size(px(12.0)).font_weight(FontWeight::MEDIUM).text_color(rgb(th.text_2)).child(text.to_string())
}

/// 通用卡片：浮在浅灰画布之上的纯白表面，10px 圆角 + 1px 细描边（无重投影，贴近 Argus 的扁平层次）。
pub fn card(th: &Theme) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(px(10.0))
        .bg(rgb(th.surface))
        .border_1()
        .border_color(rgb(th.border))
        .rounded(px(10.0))
        .px(px(16.0))
        .py(px(14.0))
}

/// 结果 / 信息面板：与卡片同层级，间距更紧凑，适合承载计算结果与键值行。
pub fn panel(th: &Theme) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(px(8.0))
        .bg(rgb(th.surface))
        .border_1()
        .border_color(rgb(th.border))
        .rounded(px(10.0))
        .px(px(16.0))
        .py(px(14.0))
}

pub fn result_value_row(label: &str, value: &str, th: &Theme) -> Div {
    div()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(10.0))
        .child(div().w(px(118.0)).flex_none().text_size(px(11.5)).text_color(rgb(th.text_3)).child(label.to_string()))
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .font_family(MONO_FONT)
                .text_size(px(12.0))
                .text_color(rgb(th.text))
                .child(value.to_string()),
        )
}

/// 粗略估算单行文本宽度：ASCII 按比例、中文/全角按 1em，用于给下拉框定宽，避免文字溢出。
pub fn estimate_text_w(s: &str, font_px: f32) -> f32 {
    s.chars()
        .map(|c| {
            if c.is_ascii() {
                match c {
                    ' ' | '.' | ',' | ':' | ';' | 'i' | 'l' | 'I' | '!' | '\'' | '|' => font_px * 0.34,
                    'm' | 'w' | 'M' | 'W' => font_px * 0.88,
                    c if c.is_ascii_uppercase() || c.is_ascii_digit() => font_px * 0.64,
                    _ => font_px * 0.56,
                }
            } else {
                font_px
            }
        })
        .sum()
}

/// 下拉触发器（外框）：与输入框同高 30px、圆角 6px，展开时边框变为强调色。
/// 调用方在 `.relative()` 容器中放置，并在打开时插入 popup。
pub fn select_trigger(id: impl Into<ElementId>, label: impl Into<SharedString>, open: bool, fixed_w: Option<f32>, th: &Theme) -> Stateful<Div> {
    let th = *th;
    div()
        .id(id)
        .flex()
        .flex_row()
        .items_center()
        .justify_between()
        .gap(px(8.0))
        .h(px(30.0))
        .px(px(10.0))
        .rounded(px(6.0))
        .bg(rgb(th.input_bg))
        .border_1()
        .border_color(rgb(if open { th.accent } else { th.border_strong }))
        .text_size(px(12.0))
        .text_color(rgb(th.text))
        .cursor_pointer()
        .when_some(fixed_w, |d, w| d.w(px(w)))
        .hover(move |s| s.border_color(rgb(if open { th.accent } else { th.accent_dim })))
        .child(div().whitespace_nowrap().child(label.into()))
        .child(icon("more", 12.0, th.text_2))
}

/// 下拉浮层容器：8px 圆角 + 清晰阴影，与页面卡片统一语言。
pub fn menu_panel(width: f32, th: &Theme) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(px(1.0))
        .w(px(width))
        .p(px(4.0))
        .rounded(px(8.0))
        .bg(rgb(th.popup))
        .border_1()
        .border_color(rgb(th.border))
        .shadow_lg()
        .occlude()
}

/// 下拉菜单项：选中态使用强调色柔和底 + 中等字重。
pub fn menu_item(id: impl Into<ElementId>, label: impl Into<SharedString>, selected: bool, th: &Theme) -> Stateful<Div> {
    let th = *th;
    div()
        .id(id)
        .px(px(9.0))
        .py(px(6.0))
        .rounded(px(5.0))
        .text_size(px(12.0))
        .text_color(rgb(if selected { th.accent } else { th.text_2 }))
        .when(selected, |d| d.bg(rgb(th.accent_soft)).font_weight(FontWeight::MEDIUM))
        .cursor_pointer()
        .whitespace_nowrap()
        .hover(move |s| s.bg(rgb(th.hover)).text_color(rgb(th.text)))
        .child(label.into())
}

/// 记录所在元素（下拉触发器）的实时布局边界；每帧 prepaint 时写入，供浮层贴靠。
pub fn track_bounds(id: impl Into<String>) -> impl IntoElement {
    let id = id.into();
    canvas(
        move |bounds, _window, _cx| {
            POPUP_ANCHORS.with(|m| {
                m.borrow_mut().insert(id.clone(), bounds);
            });
        },
        |_, _, _, _| {},
    )
    .absolute()
    .top_0()
    .left_0()
    .size_full()
}

fn anchor_of(id: &str) -> Option<Bounds<Pixels>> {
    POPUP_ANCHORS.with(|m| m.borrow().get(id).copied())
}

/// 在触发器正下方弹出浮层（窗口坐标系 + 贴边回弹），不会漂移，也不会被外层布局裁掉。
pub fn anchored_popup_for(id: &str, gap: f32, content: impl IntoElement + 'static) -> impl IntoElement {
    let (x, y) = match anchor_of(id) {
        Some(b) => (b.origin.x, b.origin.y + b.size.height + px(gap)),
        None => (px(0.0), px(32.0)),
    };
    deferred(
        anchored()
            .anchor(Anchor::TopLeft)
            .position(point(x, y))
            .position_mode(AnchoredPositionMode::Window)
            .snap_to_window()
            .child(content),
    )
    .with_priority(1000)
}

/// 在触发器正上方弹出浮层（用于贴近窗口底部的按钮，如 JSON 表格导出）。
pub fn anchored_popup_above_for(id: &str, gap: f32, content: impl IntoElement + 'static) -> impl IntoElement {
    let (x, y) = match anchor_of(id) {
        Some(b) => (b.origin.x, b.origin.y - px(gap)),
        None => (px(0.0), px(32.0)),
    };
    deferred(
        anchored()
            .anchor(Anchor::BottomLeft)
            .position(point(x, y))
            .position_mode(AnchoredPositionMode::Window)
            .snap_to_window()
            .child(content),
    )
    .with_priority(1000)
}

pub fn scrim(th: &Theme) -> Hsla {
    ca(th.scrim).into()
}

pub fn vline(th: &Theme) -> Div {
    div().w(px(1.0)).h(px(20.0)).bg(rgb(th.border)).flex_none()
}

pub fn hline(th: &Theme) -> Div {
    div().h(px(1.0)).w_full().bg(rgb(th.border)).flex_none()
}