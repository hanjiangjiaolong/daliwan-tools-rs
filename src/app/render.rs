//! `Render` 实现：把侧栏、顶栏、当前页面、浮层与弹窗组装成窗口根节点。

use crate::theme::ThemeMode;
use crate::ui;
use gpui::{AnyElement, Context, IntoElement, ParentElement, Render, Styled, Window, div, prelude::*, px, rgb};

use super::*;

impl Render for App {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let th = *self.theme();
        // 窗口句柄拿到之前（首帧前窗口尚未显示）apply 会跳过，这里每帧兜底直到绑定成功。
        if !self.frame_styled || !crate::winframe::bound() {
            crate::winframe::apply(self.mode == ThemeMode::Dark, th.surface, th.text, th.border);
            self.frame_styled = crate::winframe::bound();
        }
        let page_el: AnyElement = match self.page {
            PageId::Settings => crate::pages::settings::render(self, cx),
            PageId::Hash => crate::pages::hash::render(self, window, cx),
            PageId::Timestamp => crate::pages::timestamp::render(self, window, cx),
            PageId::Url => crate::pages::url::render(self, window, cx),
            PageId::Unicode => crate::pages::unicode::render(self, window, cx),
            PageId::Uuid => crate::pages::uuid::render(self, window, cx),
            PageId::Base64 => crate::pages::base64_page::render(self, window, cx),
            PageId::Json => crate::pages::json_page::render(self, window, cx),
            PageId::Sql => crate::pages::sql_page::render(self, window, cx),
            PageId::QrCode => crate::pages::qrcode_page::render(self, window, cx),
            PageId::Diff => crate::pages::diff_page::render(self, window, cx),
            PageId::ImgMeta => crate::pages::imgmeta_page::render(self, window, cx),
            PageId::Ocr => crate::pages::ocr_page::render(self, window, cx),
            PageId::Cipher => crate::pages::cipher_page::render(self, window, cx),
            PageId::Rsa => crate::pages::rsa_page::render(self, window, cx),
            PageId::PdfTools => crate::pages::pdf_page::render(self, window, cx),
            PageId::Img2Pdf => crate::pages::img2pdf_page::render(self, window, cx),
            PageId::WinUpdate => crate::pages::winupdate_page::render(self, window, cx),
        };

        let mut root = div()
            .relative()
            .flex()
            .flex_row()
            .size_full()
            .bg(rgb(th.bg))
            .font_family(ui::UI_FONT)
            .text_size(px(13.0))
            .text_color(rgb(th.text))
            .child(self.render_sidebar(cx))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w(px(0.0))
                    .h_full()
                    .child(self.render_header(cx))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_h(px(0.0))
                            // 所有页面统一使用冷灰画布底色，白色卡片 / 输入区浮在画布之上，
                            // 与顶栏、侧栏形成清晰的三级层次（浅色与深色主题共用同一结构）。
                            .bg(rgb(th.bg))
                            .child(page_el),
                    ),
            );
        if self.open_menu.is_some() || self.json.export_open {
            // 任意下拉菜单展开时铺一层透明点击捕获层：点菜单外关闭，且不会误触下层控件。
            // 菜单本身以 deferred 高优先级绘制，始终位于这层之上。
            let dismiss = div()
                .id("menu-dismiss")
                .absolute()
                .top_0()
                .left_0()
                .size_full()
                .occlude()
                .on_mouse_down(gpui::MouseButton::Left, cx.listener(|this, _: &gpui::MouseDownEvent, _w, cx| {
                    this.open_menu = None;
                    this.json.export_open = false;
                    cx.notify();
                }));
            root = root.child(dismiss);
        }
        if let Some(modal) = self.render_modal(cx) {
            root = root.child(modal);
        }
        root
    }
}
