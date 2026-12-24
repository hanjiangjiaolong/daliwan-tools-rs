//! 右键菜单：树节点 / 表格行 / 单元格菜单的渲染，以及节点类型徽章配色。

use super::*;

// ---------------------------------------------------------------- 右键菜单动作

pub fn ctx_copied(app: &mut App, cx: &mut Context<App>, text: &str, key: &'static str) {
    app.copy(text, key, cx);
    app.json.ctx_menu = None;
    cx.notify();
}

// ---------------------------------------------------------------- 渲染辅助

pub fn type_color(ty: NodeType, th: &Theme) -> u32 {
    match ty {
        NodeType::Object => th.accent,
        NodeType::Array => th.code_func,
        NodeType::String => th.code_string,
        NodeType::Number => th.code_number,
        NodeType::Boolean => th.code_literal,
        NodeType::Null => th.text_3,
    }
}

pub fn badge(ty: NodeType, th: &Theme) -> impl IntoElement {
    let fg = type_color(ty, th);
    div()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .px(px(5.0))
        .rounded(px(3.0))
        .bg(gpui::rgba((fg << 8) | 0x22))
        .text_color(rgb(fg))
        .text_size(px(9.5))
        .line_height(px(15.0))
        .child(ty.label())
}

// ---------------------------------------------------------------- 右键菜单与导出菜单

pub fn menu_row(id: &str, label: &str, th: &Theme) -> gpui::Stateful<gpui::Div> {
    div()
        .id(SharedString::from(id.to_string()))
        .px(px(10.0))
        .py(px(6.0))
        .rounded(px(5.0))
        .text_size(px(12.0))
        .text_color(rgb(th.text_2))
        .cursor_pointer()
        .whitespace_nowrap()
        .hover(move |s| s.bg(rgb(th.hover)).text_color(rgb(th.text)))
        .child(label.to_string())
}

pub fn menu_row_disabled(id: &str, label: &str, th: &Theme) -> gpui::Stateful<gpui::Div> {
    div()
        .id(SharedString::from(id.to_string()))
        .px(px(10.0))
        .py(px(6.0))
        .rounded(px(5.0))
        .text_size(px(12.0))
        .text_color(rgb(th.text_3))
        .opacity(0.55)
        .whitespace_nowrap()
        .child(label.to_string())
}

pub fn render_ctx_menu(app: &mut App, menu: JsonCtxMenu, th: &Theme, cx: &mut Context<App>) -> AnyElement {
    let th = *th;
    let (at, mut panel) = match menu {
        JsonCtxMenu::Node { at, key, path, value, segments, has_name, is_root, is_container } => {
            let mut panel = ui::menu_panel(180.0, &th)
                .child(
                    menu_row("json-ctx-path", "复制路径", &th).on_click(cx.listener(move |this, _: &ClickEvent, _w, cx| {
                        ctx_copied(this, cx, &path, "json-ctx-path");
                    })),
                );
            // 复制键名：根节点占位名与数组下标不算键名 → 禁用（同原版）
            if has_name {
                panel = panel.child(
                    menu_row("json-ctx-key", "复制键名", &th).on_click(cx.listener(move |this, _: &ClickEvent, _w, cx| {
                        ctx_copied(this, cx, &key, "json-ctx-key");
                    })),
                );
            } else {
                panel = panel.child(menu_row_disabled("json-ctx-key", "复制键名", &th));
            }
            // 复制值：容器没有单值可复制 → 禁用（同原版）
            if is_container {
                panel = panel.child(menu_row_disabled("json-ctx-value", "复制值", &th));
            } else {
                panel = panel.child(
                    menu_row("json-ctx-value", "复制值", &th).on_click(cx.listener(move |this, _: &ClickEvent, _w, cx| {
                        ctx_copied(this, cx, &value, "json-ctx-value");
                    })),
                );
            }
            panel = panel.child(ui::hline(&th));
            if is_root {
                panel = panel.child(menu_row_disabled("json-ctx-delete", "删除此节点", &th));
            } else {
                panel = panel.child(
                    menu_row("json-ctx-delete", "删除此节点", &th).on_click(cx.listener(move |this, _: &ClickEvent, w, cx| {
                        delete_node(this, w, cx, segments.clone());
                    })),
                );
            }
            (at, panel)
        }
        JsonCtxMenu::Row { at, row } => {
            // 原版行号右键菜单：查看整行 JSON / 复制整行 JSON
            let panel = ui::menu_panel(180.0, &th)
                .child(
                    menu_row("json-ctx-row-view", "查看整行 JSON", &th)
                        .on_click(cx.listener(move |this, _: &ClickEvent, _w, cx| open_row_detail(this, cx, row))),
                )
                .child(
                    menu_row("json-ctx-row-copy", "复制整行 JSON", &th).on_click(cx.listener(move |this, _: &ClickEvent, _w, cx| {
                        if let Some(txt) = row_json_text(this, row) {
                            ctx_copied(this, cx, &txt, "json-ctx-row-copy");
                        }
                    })),
                );
            (at, panel)
        }
        JsonCtxMenu::Cell { at, row, col } => {
            // 原版单元格右键菜单：查看完整内容 / 复制此单元格
            let cell_value = app
                .json
                .table
                .as_ref()
                .and_then(|t| t.rows.get(row).and_then(|r| r.get(col)))
                .cloned()
                .unwrap_or_default();
            let cv = cell_value.clone();
            let panel = ui::menu_panel(172.0, &th)
                .child(
                    menu_row("json-ctx-detail", "查看完整内容", &th)
                        .on_click(cx.listener(move |this, _: &ClickEvent, _w, cx| open_cell_detail(this, cx, row, col))),
                )
                .child(
                    menu_row("json-ctx-cell-copy", "复制此单元格", &th).on_click(cx.listener(move |this, _: &ClickEvent, _w, cx| {
                        if !cv.is_empty() {
                            this.copy(&cv, "json-ctx-cell-copy", cx);
                        }
                        this.json.ctx_menu = None;
                        cx.notify();
                    })),
                );
            (at, panel)
        }
    };
    panel = panel
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_mouse_down_out(cx.listener(|this, _: &gpui::MouseDownEvent, _w, cx| {
            this.json.ctx_menu = None;
            cx.notify();
        }));
    deferred(
        anchored()
            .anchor(Anchor::TopLeft)
            .position(at)
            .position_mode(AnchoredPositionMode::Window)
            .snap_to_window()
            .child(panel),
    )
    .into_any_element()
}
