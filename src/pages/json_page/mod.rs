//! JSON 工具页（复刻原 JavaFX 版 JsonPane 的操作逻辑）：
//! - 文本视图：单文本源 + 行号 + 语法高亮；格式化 / 压缩 / 还原转义原地改写，可 Ctrl+Z 撤销；实时校验。
//! - 树视图：可展开/折叠，类型徽章，选中、右键菜单（复制路径 / 键名 / 值，删除节点），展开全部 / 收起全部。
//! - 表格视图：自动识别（优先对象数组），切换数据源，单元格选中 / 双击详情 / 右键菜单，导出 CSV / Excel。
//! - 查找条：三种视图各自查找并定位（Ctrl+F 打开，Esc 关闭）。
//!
//! 代码结构（按职责拆到本目录各子模块，本文件只做模块声明、公共常量和对外再导出）：
//! - `actions`：编辑器文本级操作（同步 / 格式化 / 压缩 / 去转义 / 清空 / 载入 / 视图切换）
//! - `render`：页面组装（工具栏、查找条、主内容区、状态栏、浮层）
//! - `tree`：树视图的数据构建与渲染
//! - `table`：表格视图的数据构建、导出与渲染
//! - `find`：查找条的匹配、跳转
//! - `ctx_menu`：右键菜单渲染与节点类型配色

mod actions;
mod ctx_menu;
mod find;
mod render;
mod table;
mod tree;

pub use actions::*;
pub use ctx_menu::*;
pub use find::*;
pub use render::*;
pub use table::*;
pub use tree::*;

use crate::app::{App, JsonCtxMenu, JsonTreeRow, MenuId, Modal};
use crate::core::json_ext::{self, Candidate, NodeType, TreeNode, DEFAULT_MAX_COLUMNS, DEFAULT_MAX_ROWS};
use crate::core::json_tool;
use crate::pages::spawn_dialog_task;
use crate::theme::Theme;
use crate::ui::{self, BtnKind};
use gpui::{
    Anchor, AnchoredPositionMode, AnyElement, ClickEvent, Context, ExternalPaths, FontWeight,
    IntoElement, MouseButton, ParentElement, ScrollStrategy, SharedString, Styled, WeakEntity, Window,
    anchored, deferred, div, prelude::*, px, relative, rgb, transparent_black, uniform_list,
};
use gpui_component::input::Editor;
use gpui_component::scroll::{Scrollbar, ScrollbarMode, ScrollableElement};
use std::collections::HashSet;
use std::path::PathBuf;
use std::rc::Rc;

const INDENT_LABELS: [&str; 3] = ["2 个空格", "4 个空格", "制表符"];
const MAX_VISIBLE_TREE_ROWS: usize = 60_000;
/// 原版 TextArea 示例：一组列表数据，加载后直接切到树视图查看结构。
const SAMPLE: &str = r#"{"code":0,"message":"ok","data":{"total":2,"page":1,"list":[{"id":1001,"name":"张三","tags":["admin","dev"],"active":true,"score":98.5,"remark":null},{"id":1002,"name":"李四","tags":[],"active":false,"score":76,"remark":"试用期"}]}}"#;
/// 表格视图里点「示例」用：接口常见的列表包裹结构，自动定位到 data.list。
const SAMPLE_ROWS: &str = r#"{"code":0,"message":"ok","data":{"total":3,"page":1,"list":[{"id":1001,"name":"张三","tags":["admin","dev"],"active":true,"score":98.5},{"id":1002,"name":"李四","tags":[],"active":false,"score":76,"remark":"试用期"},{"id":1003,"name":"王五","active":true,"owner":{"team":"平台组"}}]}}"#;

// ---------------------------------------------------------------- 单元格详情弹窗

impl App {
    pub fn render_json_detail_modal(&mut self, title: &str, subtitle: &str, content: &str, cx: &mut Context<Self>) -> AnyElement {
        let th = *self.theme();
        let done = self.copied_key == Some("json-detail-copy");
        let content_copy = content.to_string();
        let overlay = div()
            .id("modal-json-detail")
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
                    .w(px(620.0))
                    .max_h(px(560.0))
                    .p(px(18.0))
                    .rounded(px(12.0))
                    .bg(rgb(th.surface))
                    .border_1()
                    .border_color(rgb(th.border))
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(2.0))
                            .child(div().text_size(px(14.5)).font_weight(FontWeight::SEMIBOLD).text_color(rgb(th.text)).child(title.to_string()))
                            .child(div().text_size(px(11.5)).text_color(rgb(th.text_3)).child(subtitle.to_string())),
                    )
                    .child(ui::hline(&th))
                    .child(
                        div()
                            .id("json-detail-scroll")
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_h(px(0.0))
                            .overflow_y_scrollbar()
                            .rounded(px(8.0))
                            .bg(rgb(th.input_bg))
                            .border_1()
                            .border_color(rgb(th.border))
                            .p(px(12.0))
                            .font_family(ui::MONO_FONT)
                            .text_size(px(12.0))
                            .text_color(rgb(th.text))
                            .child(div().child(content.to_string())),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .justify_end()
                            .gap(px(8.0))
                            .pt(px(2.0))
                            .child(
                                ui::btn("json-detail-copy", if done { BtnKind::CopyDone } else { BtnKind::Ghost }, if done { "已复制" } else { "复制" }, &th)
                                    .on_click(cx.listener(move |this, _: &ClickEvent, _w, cx| {
                                        this.copy(&content_copy, "json-detail-copy", cx);
                                        cx.notify();
                                    })),
                            )
                            .child(
                                ui::btn("json-detail-close", BtnKind::Primary, "关闭", &th).on_click(cx.listener(|this, _: &ClickEvent, _w, cx| {
                                    this.modal = Modal::None;
                                    cx.notify();
                                })),
                            ),
                    ),
            );
        overlay.into_any_element()
    }
}
