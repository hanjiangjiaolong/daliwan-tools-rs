//! 文本域：单行 / 多行、只读可选、占位符、选区、复制粘贴与 IME 输入。
//!
//! 底层改用 gpui-component 的 `Input` / `Textarea`（gpui-base 的编辑引擎），
//! 外层保留原有的 `TextArea` 实体接口与商务风配色，页面代码无需改动。

use gpui::{
    AnyElement, Context, Entity, FocusHandle, Focusable, IntoElement, Render, SharedString,
    Subscription, Window, div, prelude::*, px, relative, rgb, rgba,
};
use gpui_component::input::{Input, InputState, Textarea, TextareaState};

#[derive(Clone, Copy)]
pub struct TaColors {
    pub bg: u32,
    pub bg_focus: u32,
    pub border: u32,
    pub border_focus: u32,
    pub text: u32,
    pub placeholder: u32,
    /// 0xRRGGBB
    pub selection: u32,
}

pub struct TaOptions {
    pub tag: &'static str,
    pub placeholder: &'static str,
    pub multiline: bool,
    pub readonly: bool,
    pub mono: bool,
    pub rows: usize,
    /// 多行文本域自动增高的最大行数；等于 `rows` 时固定高度并在内部滚动。
    pub max_rows: usize,
    /// 超大粘贴保护阈值（字符数）；0 表示关闭。
    /// 超过阈值时完整内容缓存在内存中，文本框只显示摘要，避免数 MB Base64 撑爆排版引擎。
    pub large_paste_limit: usize,
    pub borderless: bool,
    pub transparent: bool,
    /// 撑满父容器剩余高度（用于输入/结果分页签后的大编辑区）。
    pub fill: bool,
    pub radius: f32,
    pub padding_x: f32,
    pub padding_y: f32,
    pub font_size: f32,
}

impl Default for TaOptions {
    fn default() -> Self {
        TaOptions {
            tag: "text",
            placeholder: "",
            multiline: false,
            readonly: false,
            mono: false,
            rows: 1,
            max_rows: 60,
            large_paste_limit: 0,
            borderless: false,
            transparent: false,
            fill: false,
            radius: 7.0,
            padding_x: 10.0,
            padding_y: 6.0,
            font_size: 13.0,
        }
    }
}

enum Inner {
    Single(Entity<InputState>),
    Multi(Entity<TextareaState>),
}

pub struct TextArea {
    pub tag: &'static str,
    pub content: SharedString,
    pub placeholder: SharedString,
    pub multiline: bool,
    pub readonly: bool,
    pub mono: bool,
    pub rows: usize,
    pub borderless: bool,
    pub transparent: bool,
    pub fill: bool,
    pub radius: f32,
    pub padding_x: f32,
    pub padding_y: f32,
    pub font_size: f32,
    pub colors: TaColors,
    focus_handle: FocusHandle,
    inner: Inner,
    /// 超大粘贴保护的阈值（0 = 关闭）。
    large_paste_limit: usize,
    /// 超长粘贴的完整原文（仅在显示摘要时存在）。
    large_text: Option<String>,
    /// 摘要文本，用于区分「程序设置的摘要」与「用户手动修改」。
    large_summary: Option<SharedString>,
    _sub: Subscription,
}

pub fn colors(bg: u32, border: u32, border_focus: u32, text: u32, placeholder: u32) -> TaColors {
    TaColors { bg, bg_focus: bg, border, border_focus, text, placeholder, selection: 0x5b8def }
}

impl TextArea {
    pub fn new(tag: &'static str, opts: TaOptions, colors: TaColors, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let placeholder: SharedString = opts.placeholder.into();
        let rows = opts.rows.max(1);
        let max_rows = opts.max_rows.max(rows);
        let inner = if opts.multiline {
            let ph = placeholder.clone();
            Inner::Multi(cx.new(|cx| {
                let st = TextareaState::new(window, cx);
                // 固定高度模式（max_rows == rows）避免大段 Base64 把页面撑成数万像素并触发重排卡死。
                if max_rows > rows {
                    st.auto_grow(rows, max_rows)
                } else {
                    st.rows(rows)
                }
                .soft_wrap(true)
                .placeholder(ph)
            }))
        } else {
            let ph = placeholder.clone();
            Inner::Single(cx.new(|cx| InputState::new(window, cx).placeholder(ph)))
        };
        let focus_handle = match &inner {
            Inner::Single(e) => e.read(cx).focus_handle(cx),
            Inner::Multi(e) => e.read(cx).focus_handle(cx),
        };
        let sub = match &inner {
            Inner::Single(e) => cx.observe(e, |this: &mut TextArea, e, cx| {
                let val = e.read(cx).value();
                if let Some(summary) = &this.large_summary {
                    // 显示摘要期间若用户手动编辑了文本框，则退出超大粘贴缓存。
                    if val != *summary {
                        this.large_text = None;
                        this.large_summary = None;
                        this.content = val;
                    }
                } else {
                    this.content = val;
                }
                cx.notify();
            }),
            Inner::Multi(e) => cx.observe(e, |this: &mut TextArea, e, cx| {
                let val = e.read(cx).value();
                if let Some(summary) = &this.large_summary {
                    if val != *summary {
                        this.large_text = None;
                        this.large_summary = None;
                        this.content = val;
                    }
                } else {
                    this.content = val;
                }
                cx.notify();
            }),
        };
        TextArea {
            tag,
            content: SharedString::default(),
            placeholder,
            multiline: opts.multiline,
            readonly: opts.readonly,
            mono: opts.mono,
            rows,
            borderless: opts.borderless,
            transparent: opts.transparent,
            fill: opts.fill,
            radius: opts.radius,
            padding_x: opts.padding_x,
            padding_y: opts.padding_y,
            font_size: opts.font_size,
            colors,
            focus_handle,
            inner,
            large_paste_limit: opts.large_paste_limit,
            large_text: None,
            large_summary: None,
            _sub: sub,
        }
    }

    /// 文本框当前显示的内容（若是超大粘贴摘要，则为摘要文本）。
    pub fn content(&self) -> &str {
        &self.content
    }

    /// 完整内容：存在超大粘贴缓存时返回原始全文，否则返回文本框内容。
    pub fn full_content(&self) -> &str {
        self.large_text.as_deref().unwrap_or(&self.content)
    }

    pub fn is_empty(&self) -> bool {
        self.full_content().is_empty()
    }

    /// 将超长文本收进内存缓存，仅在文本框内展示摘要，避免大段 Base64 卡死界面。
    fn store_large(&mut self, text: String, window: &mut Window, cx: &mut Context<Self>) {
        let chars = text.chars().count();
        let kb = text.len() as f64 / 1024.0;
        let prefix = if text.trim_start().to_ascii_lowercase().starts_with("data:") {
            "Data URI"
        } else {
            "Base64"
        };
        let summary: SharedString = format!(
            "已载入 {chars} 字符（约 {kb:.1} KB）的超长 {prefix} 内容，已完整缓存，点击「解码预览」直接使用。"
        )
        .into();
        self.large_summary = Some(summary.clone());
        self.large_text = Some(text);
        self.content = summary.clone();
        match &self.inner {
            Inner::Single(e) => e.update(cx, |st, cx| st.set_value(summary.to_string(), window, cx)),
            Inner::Multi(e) => e.update(cx, |st, cx| st.set_value(summary.to_string(), window, cx)),
        }
        cx.notify();
    }

    pub fn set_colors(&mut self, colors: TaColors, cx: &mut Context<Self>) {
        self.colors = colors;
        cx.notify();
    }

    /// 程序设置内容。
    pub fn set_content(&mut self, text: impl Into<String>, window: &mut Window, cx: &mut Context<Self>) {
        let text: String = text.into();
        self.large_text = None;
        self.large_summary = None;
        if self.large_paste_limit > 0 && text.len() > self.large_paste_limit {
            self.store_large(text, window, cx);
            return;
        }
        self.content = SharedString::from(text.clone());
        match &self.inner {
            Inner::Single(e) => e.update(cx, |st, cx| st.set_value(text, window, cx)),
            Inner::Multi(e) => e.update(cx, |st, cx| st.set_value(text, window, cx)),
        }
        cx.notify();
    }

    pub fn clear(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.set_content("", window, cx);
    }

    pub fn set_placeholder(&mut self, text: impl Into<SharedString>, window: &mut Window, cx: &mut Context<Self>) {
        let text: SharedString = text.into();
        self.placeholder = text.clone();
        match &self.inner {
            Inner::Single(e) => e.update(cx, |st, cx| st.set_placeholder(text.clone(), window, cx)),
            Inner::Multi(e) => e.update(cx, |st, cx| st.set_placeholder(text.clone(), window, cx)),
        }
        cx.notify();
    }

    /// 让组件内层获得焦点（供弹窗打开时自动聚焦输入框）。
    pub fn focus(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.focus_handle, cx);
    }
}

impl Focusable for TextArea {
    fn focus_handle(&self, _: &gpui::App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for TextArea {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let _ = cx;
        let font = if self.mono { crate::ui::MONO_FONT } else { crate::ui::UI_FONT };
        let bg = if self.transparent { rgba(0x00000000) } else { rgb(self.colors.bg) };
        let _ = (self.rows, self.padding_x, self.padding_y, self.colors.placeholder);

        let el: AnyElement = match &self.inner {
            Inner::Single(e) => {
                let mut it = Input::new(e).readonly(self.readonly);
                if self.borderless {
                    it = it.bordered(false);
                }
                it.bg(bg)
                    .border_color(rgb(self.colors.border))
                    .rounded(px(self.radius))
                    .text_color(rgb(self.colors.text))
                    .text_size(px(self.font_size))
                    .font_family(font)
                    .w_full()
                    .into_any_element()
            }
            Inner::Multi(e) => {
                let mut it = Textarea::new(e).readonly(self.readonly);
                // 超大粘贴保护：超过阈值时不交给编辑引擎排版，直接缓存原文并显示摘要。
                let limit = self.large_paste_limit;
                if limit > 0 && !self.readonly {
                    let this = cx.entity();
                    it = it.on_paste(move |item, window, cx| {
                        let Some(text) = item.text() else { return false };
                        if text.len() <= limit {
                            return false;
                        }
                        this.update(cx, |ta, cx| ta.store_large(text, window, cx));
                        true
                    });
                }
                if self.borderless {
                    it = it.bordered(false);
                }
                it.bg(bg)
                    .border_color(rgb(self.colors.border))
                    .rounded(px(self.radius))
                    .text_color(rgb(self.colors.text))
                    .text_size(px(self.font_size))
                    .font_family(font)
                    .when(self.fill, |it| it.h(relative(1.0)))
                    .w_full()
                    .into_any_element()
            }
        };
        if self.fill {
            div().w_full().flex().flex_col().flex_1().min_h(px(0.0)).child(el)
        } else {
            div().w_full().child(el)
        }
    }
}