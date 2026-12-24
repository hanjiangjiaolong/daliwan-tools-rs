//! `App` 的通用方法：主题切换、复制、文本域登记、计时刷新、导航与弹窗分发。

use crate::core::settings::{THEME_DARK, THEME_LIGHT, THEME_SYSTEM};
use crate::theme::{Theme, ThemeMode};
use crate::ui::textarea::{TaOptions, TextArea};
use crate::ui::{self, BtnKind};
use gpui::{AnyElement, Context, Entity, IntoElement, SharedString, Window, prelude::*};
use std::time::Instant;

use super::*;

impl App {
    pub fn theme(&self) -> &'static Theme {
        Theme::of(self.mode)
    }

    pub fn resolve_mode(pref: &str) -> ThemeMode {
        match pref {
            THEME_LIGHT => ThemeMode::Light,
            THEME_DARK => ThemeMode::Dark,
            _ => ThemeMode::Dark,
        }
    }

    pub(super) fn new_ta(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        tag: &'static str,
        kind: TaKind,
        opts: TaOptions,
    ) -> Entity<TextArea> {
        let colors = ta_colors(kind, self.theme());
        let ta = cx.new(|cx| TextArea::new(tag, opts, colors, window, cx));
        self.tas.push((ta.clone(), kind));
        let sub = cx.observe(&ta, |this, entity, cx| {
            let tag = entity.read(cx).tag;
            this.on_text_changed(tag, cx);
            cx.notify();
        });
        self.subs.push(sub);
        ta
    }

    pub fn restyle_all(&mut self, cx: &mut Context<Self>) {
        let th = *self.theme();
        for (ta, kind) in &self.tas {
            let colors = ta_colors(*kind, &th);
            ta.update(cx, |ta, cx| ta.set_colors(colors, cx));
        }
        sync_component_theme(self.mode, cx);
    }

    pub fn copy(&mut self, text: &str, key: &'static str, cx: &mut Context<Self>) {
        cx.write_to_clipboard(gpui::ClipboardItem::new_string(text.to_string()));
        self.copied_key = Some(key);
        self.copied_at = Some(Instant::now());
        // 复制态复位交给主循环定时器统一处理（不在异步任务里直接重入更新视图，避免嵌套消息循环下借用冲突）。
    }

    pub fn copy_btn(&self, id: &'static str, text: &str, label: &'static str, th: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let key = self.copied_key;
        let done = key == Some(id);
        let txt = text.to_string();
        let mut b = ui::btn(SharedString::from(format!("copy-{}", id)), if done { BtnKind::CopyDone } else { BtnKind::Copy }, if done { "已复制" } else { label }, th);
        b = b.on_click(cx.listener(move |this, _: &gpui::ClickEvent, _w, cx| {
            this.copy(&txt, id, cx);
            cx.notify();
        }));
        b.into_any_element()
    }

    pub fn tick(&mut self) {
        self.now = chrono::Local::now();
        self.hash_live_tick();
    }

    // 由各页面文件实现
    fn on_text_changed(&mut self, tag: &'static str, cx: &mut Context<Self>) {
        crate::pages::on_text_changed(self, tag, cx);
    }
    fn hash_live_tick(&mut self) {}

    pub fn theme_icon(&self) -> &'static str {
        match self.theme_pref.as_str() {
            THEME_DARK => "moon",
            THEME_LIGHT => "sun",
            _ => "auto",
        }
    }

    pub fn cycle_theme(&mut self, cx: &mut Context<Self>) {
        let next = match self.theme_pref.as_str() {
            THEME_DARK => THEME_LIGHT,
            THEME_LIGHT => THEME_SYSTEM,
            _ => THEME_DARK,
        };
        self.set_theme_pref(next, cx);
    }

    pub fn set_theme_pref(&mut self, pref: &str, cx: &mut Context<Self>) {
        self.theme_pref = pref.to_string();
        self.settings.theme = pref.to_string();
        self.settings.theme_explicit = true;
        self.mode = Self::resolve_mode(pref);
        self.settings.save();
        self.restyle_all(cx);
        cx.notify();
    }

    pub fn navigate(&mut self, page: PageId, cx: &mut Context<Self>) {
        if self.page != PageId::Settings {
            self.prev_page = self.page;
        }
        self.page = page;
        self.open_menu = None;
        // 记住上次停留的页面，下次启动恢复（设置页只是临时入口，不记录）
        if page != PageId::Settings {
            let key = page_key(page);
            if self.settings.last_page != key {
                self.settings.last_page = key.to_string();
                self.settings.save();
            }
        }
        cx.notify();
    }

    pub(super) fn render_modal(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        match self.modal.clone() {
            Modal::None => None,
            Modal::About => Some(self.render_about_modal(cx)),
            Modal::License { input, error, ok } => Some(self.render_license_modal(input, error, ok, cx)),
            Modal::Confirm { title, message, action } => Some(self.render_confirm_modal(&title, &message, action, cx)),
            Modal::JsonDetail { title, subtitle, content } => Some(self.render_json_detail_modal(&title, &subtitle, &content, cx)),
        }
    }
}
