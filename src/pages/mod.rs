//! 页面集合：各页面以 `impl App` 方法的形式实现（`app::App` 为共享上下文）。
//!
//! 每个页面文件只负责本页的状态初始化与 `render`；跨页复用的文本域登记、
//! 页签、下拉框、状态行与页面根容器统一放在本文件，避免重复样板代码。

pub mod base64_page;
pub mod cipher_page;
pub mod diff_page;
pub mod hash;
pub mod img2pdf_page;
pub mod imgmeta_page;
pub mod json_page;
pub mod ocr_page;
pub mod pdf_page;
pub mod qrcode_page;
pub mod rsa_page;
pub mod settings;
pub mod sql_page;
pub mod timestamp;
pub mod unicode;
pub mod url;
pub mod uuid;
pub mod winupdate_page;

use crate::app::App;
use crate::ui;
use crate::theme::Theme;
use crate::ui::textarea::{TaOptions, TextArea};
use gpui::{AnyElement, Context, Entity, SharedString, Subscription, Window, div, prelude::*, px, rgb};

pub fn on_text_changed(app: &mut App, tag: &'static str, cx: &mut Context<App>) {
    match tag {
        "hash-input" => hash::on_input(app, cx),
        "ts-input" => crate::pages::timestamp::on_input(app, cx),
        "json-find" => json_page::on_find_changed(app, cx),
        "lic-input" => {
            let t = app.lic_input.read(cx).content().to_string();
            if let crate::app::Modal::License { input, error, .. } = &mut app.modal {
                *input = t;
                *error = None;
            }
        }
        _ => {}
    }
}

/// 在初始化阶段创建并登记一个文本域。
pub fn mk_ta(
    cx: &mut Context<App>,
    window: &mut Window,
    th: &Theme,
    tas: &mut Vec<(Entity<TextArea>, crate::app::TaKind)>,
    subs: &mut Vec<Subscription>,
    tag: &'static str,
    kind: crate::app::TaKind,
    opts: TaOptions,
) -> Entity<TextArea> {
    let colors = crate::app::ta_colors(kind, th);
    let ta = cx.new(|cx| TextArea::new(tag, opts, colors, window, cx));
    tas.push((ta.clone(), kind));
    subs.push(cx.observe(&ta, |this: &mut App, entity, cx| {
        let tag = entity.read(cx).tag;
        on_text_changed(this, tag, cx);
        cx.notify();
    }));
    ta
}

/// 通用下拉选择框（锚定浮层），`on_pick` 在选中某项后调用。
pub fn dropdown(
    id: &str,
    label: impl Into<SharedString>,
    open: bool,
    width: f32,
    items: Vec<SharedString>,
    selected: usize,
    menu: crate::app::MenuId,
    th: &Theme,
    cx: &mut Context<App>,
    on_pick: impl Fn(&mut App, usize) + Copy + 'static,
) -> gpui::Div {
    let label: SharedString = label.into();
    // 按最长选项与当前选中项估算宽度：触发器与浮层同宽，保证文字不被裁切 / 溢出边框。
    let mut width = width;
    for it in &items {
        width = width.max(ui::estimate_text_w(it.as_ref(), 12.0) + 46.0);
    }
    width = width.max(ui::estimate_text_w(label.as_ref(), 12.0) + 50.0);
    let id_s: String = id.to_string();
    let anchor_id = id_s.clone();
    let mut boxd = div()
        .relative()
        .w(px(width))
        .child(
            ui::select_trigger(id_s, label, open, Some(width), th).on_click(cx.listener(move |this, _: &gpui::ClickEvent, _w, cx| {
                this.open_menu = if this.open_menu == Some(menu) { None } else { Some(menu) };
                cx.notify();
            })),
        )
        .child(ui::track_bounds(anchor_id.clone()));
    if open {
        let mut m = ui::menu_panel(width, th);
        for (i, it) in items.iter().enumerate() {
            let item_id = SharedString::from(format!("{}-opt-{}", anchor_id, i));
            m = m.child(
                ui::menu_item(item_id, it.clone(), i == selected, th).on_click(cx.listener(move |this, _: &gpui::ClickEvent, _w, cx| {
                    on_pick(this, i);
                    this.open_menu = None;
                    cx.notify();
                })),
            );
        }
        boxd = boxd.child(ui::anchored_popup_for(&anchor_id, 4.0, m));
    }
    boxd
}

/// 状态行：错误为 danger，普通为 text_3。
pub fn status_line(msg: &Option<(String, bool)>, th: &Theme) -> AnyElement {
    match msg {
        Some((text, true)) => div().text_size(px(11.5)).text_color(rgb(th.danger)).child(text.clone()).into_any_element(),
        Some((text, false)) => div().text_size(px(11.5)).text_color(rgb(th.text_3)).child(text.clone()).into_any_element(),
        None => div().into_any_element(),
    }
}

pub fn page_root(id: &'static str) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .flex()
        .flex_col()
        .flex_1()
        .min_h(px(0.0))
        .overflow_y_scroll()
        .px(px(22.0))
        .py(px(18.0))
        .gap(px(12.0))
}

/// 在独立工作线程执行原生文件对话框 / 耗时任务，完成后回到 GPUI 主线程调用 `done`。
///
/// 不能在 GPUI 的点击回调里直接调用阻塞式 `rfd::FileDialog`：它会启动 Windows 模态消息循环，
/// 在 App 仍处于可变借用时重入分发定时器（如文本光标闪烁），触发 `RefCell already borrowed` panic。
pub fn spawn_dialog_task<R, F, C>(window: &mut Window, cx: &mut Context<App>, work: F, done: C)
where
    R: Send + 'static,
    F: FnOnce() -> R + Send + 'static,
    C: FnOnce(&mut App, &mut Window, &mut Context<App>, R) + 'static,
{
    use std::sync::mpsc;
    use std::time::Duration;
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let _ = tx.send(work());
    });
    cx.spawn_in(window, async move |this, cx| {
        let result = loop {
            match rx.try_recv() {
                Ok(v) => break Some(v),
                Err(mpsc::TryRecvError::Empty) => {
                    cx.background_executor().timer(Duration::from_millis(15)).await;
                }
                Err(mpsc::TryRecvError::Disconnected) => break None,
            }
        };
        if let Some(result) = result {
            let _ = cx.update(|window, cx| this.update(cx, |app, cx| done(app, window, cx, result)));
        }
    })
    .detach();
}