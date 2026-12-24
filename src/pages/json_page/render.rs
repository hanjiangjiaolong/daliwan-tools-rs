//! 页面组装：工具栏、查找条、主内容区（编辑器 / 树 / 表格）、底部状态栏与浮层。

use super::*;
use crate::pages::{dropdown, status_line};

// ---------------------------------------------------------------- 页面渲染

pub fn render(app: &mut App, window: &mut Window, cx: &mut Context<App>) -> AnyElement {
    let th = *app.theme();
    let weak = cx.entity().downgrade();

    // 首次进入或数据尚未同步：按当前文本补一次同步
    if app.json.last_seen.is_empty() && app.json.text_len == 0 {
        let text = app.json.editor.read(cx).text().to_string();
        if !text.is_empty() {
            app.json.last_seen = text;
        }
    }

    let mut root = div()
        .id("page-json")
        .flex()
        .flex_col()
        .flex_1()
        .min_h(px(0.0))
        .px(px(18.0))
        .py(px(14.0))
        .gap(px(10.0))
        .track_focus(&app.json.focus)
        .on_mouse_down(MouseButton::Left, cx.listener(|this, _: &gpui::MouseDownEvent, _w, cx| {
            if this.json.ctx_menu.is_some() || this.json.export_open {
                this.json.ctx_menu = None;
                this.json.export_open = false;
                cx.notify();
            }
        }))
        .on_key_down(cx.listener(|this, ev: &gpui::KeyDownEvent, window, cx| {
            let ks = &ev.keystroke;
            let ctrl = ks.modifiers.control || ks.modifiers.platform;
            if ctrl && ks.key == "f" {
                open_find(this, window, cx);
                cx.stop_propagation();
            } else if ks.key == "escape" {
                if this.json.ctx_menu.is_some() || this.json.export_open {
                    this.json.ctx_menu = None;
                    this.json.export_open = false;
                    cx.notify();
                    cx.stop_propagation();
                } else if this.json.find_open {
                    close_find(this, window, cx);
                    cx.stop_propagation();
                }
            }
        }))
        .on_drop(cx.listener(|this, paths: &ExternalPaths, window, cx| {
            if let Some(p) = paths.paths().first() {
                load_file(this, window, cx, p.clone());
            }
        }));

    // ============ 第一行：视图页签 + 缩进 + 操作按钮 ============
    let open_indent = app.open_menu == Some(MenuId::JsonIndent);
    let indent_label = INDENT_LABELS[app.json.indent.min(2)];
    let indent_dd = dropdown(
        "json-indent",
        indent_label,
        open_indent,
        112.0,
        INDENT_LABELS.iter().map(|s| SharedString::from(*s)).collect(),
        app.json.indent,
        MenuId::JsonIndent,
        &th,
        cx,
        |this, i| {
            this.json.indent = i;
        },
    );

    let tabs = div()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(2.0))
        .flex_none()
        .child(
            ui::btn("json-tab-text", if app.json.mode == 0 { BtnKind::TabOn } else { BtnKind::Tab }, "文本", &th)
                .px(px(9.0))
                .on_click(cx.listener(|this, _: &ClickEvent, w, cx| switch_view(this, w, cx, 0))),
        )
        .child(
            ui::btn("json-tab-tree", if app.json.mode == 1 { BtnKind::TabOn } else { BtnKind::Tab }, "树视图", &th)
                .px(px(9.0))
                .on_click(cx.listener(|this, _: &ClickEvent, w, cx| switch_view(this, w, cx, 1))),
        )
        .child(
            ui::btn("json-tab-table", if app.json.mode == 2 { BtnKind::TabOn } else { BtnKind::Tab }, "表格", &th)
                .px(px(9.0))
                .on_click(cx.listener(|this, _: &ClickEvent, w, cx| switch_view(this, w, cx, 2))),
        );

    // 原版单行工具栏：左侧一句可压缩的提示，其余控件依次排列，保证 1075 宽窗口里全部能显示出来
    let hint_text = if app.json.mode == 2 { "双击单元格看完整内容 · 点行号看整行 JSON" } else { "粘贴或拖入 JSON" };
    let mut toolbar = div()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(4.0))
        .flex_none()
        .child(div().flex_1().min_w(px(0.0)).overflow_hidden().child(ui::hint(hint_text, &th)))
        .child(tabs)
        .child(ui::vline(&th));
    if app.json.mode == 0 {
        toolbar = toolbar.child(indent_dd);
    }
    toolbar = toolbar
        .child(
            ui::btn("json-format", BtnKind::Primary, "格式化", &th)
                .px(px(13.0))
                .on_click(cx.listener(|this, _: &ClickEvent, w, cx| do_format(this, w, cx))),
        )
        .child(
            ui::btn("json-minify", BtnKind::Subtle, "压缩", &th)
                .px(px(8.0))
                .on_click(cx.listener(|this, _: &ClickEvent, w, cx| do_minify(this, w, cx))),
        )
        .child(
            ui::btn("json-unescape", BtnKind::Subtle, "去转义", &th)
                .px(px(8.0))
                .on_click(cx.listener(|this, _: &ClickEvent, w, cx| do_unescape(this, w, cx))),
        )
        .child(ui::checkbox("json-unicode", app.json.unicode, "还原 \\u", &th).on_click(cx.listener(
            |this, _: &ClickEvent, _w, cx| {
                this.json.unicode = !this.json.unicode;
                sync_now(this, cx);
                cx.notify();
            },
        )));
    if app.json.mode == 1 {
        toolbar = toolbar
            .child(
                ui::btn("json-tree-expand", BtnKind::Subtle, "展开全部", &th)
                    .px(px(7.0))
                    .on_click(cx.listener(|this, _: &ClickEvent, _w, cx| {
                        expand_all(this);
                        let n = this.json.tree.as_ref().map(|t| t.node_count).unwrap_or(0);
                        if n > 2000 {
                            this.json.msg = Some((format!("节点较多，仅展开前三层（共 {} 个节点）", n), false));
                        }
                        cx.notify();
                    })),
            )
            .child(
                ui::btn("json-tree-collapse", BtnKind::Subtle, "折叠全部", &th)
                    .px(px(7.0))
                    .on_click(cx.listener(|this, _: &ClickEvent, _w, cx| {
                        collapse_all(this);
                        cx.notify();
                    })),
            );
    }
    toolbar = toolbar
        .child(
            ui::btn("json-find-btn", if app.json.find_open { BtnKind::ModeOn } else { BtnKind::Subtle }, "查找", &th)
                .px(px(8.0))
                .on_click(cx.listener(|this, _: &ClickEvent, w, cx| {
                    if this.json.find_open {
                        close_find(this, w, cx);
                    } else {
                        open_find(this, w, cx);
                    }
                })),
        )
        .child(
            ui::btn("json-sample", BtnKind::Subtle, "示例", &th)
                .px(px(8.0))
                .on_click(cx.listener(|this, _: &ClickEvent, w, cx| {
                    if this.json.mode == 2 {
                        // 表格视图的示例：对象数组藏在 data.list 里，加载后刷新表格
                        let text = SAMPLE_ROWS.to_string();
                        let ed = this.json.editor.clone();
                        ed.update(cx, |st, cx| st.replace_all(text, w, cx));
                        this.json.live_token = this.json.live_token.wrapping_add(1);
                        this.json.table_error = None;
                        this.json.table_msg = None;
                        sync_now(this, cx);
                        rebuild_table(this, false);
                        this.json.msg = Some(("已加载示例".into(), false));
                        cx.notify();
                    } else {
                        // 原版行为：文本 / 树视图里点示例，加载后直接切到树视图看结构
                        load_text(this, w, cx, SAMPLE.to_string(), "已加载示例");
                        switch_view(this, w, cx, 1);
                    }
                })),
        )
        .child(
            ui::btn("json-clear", BtnKind::Subtle, "清空", &th)
                .px(px(8.0))
                .on_click(cx.listener(|this, _: &ClickEvent, w, cx| do_clear(this, w, cx))),
        );

    root = root.child(toolbar);

    // ============ 第二行：查找条（所有视图统一：点「查找」/ Ctrl+F 打开，关闭按钮 / Esc 收起） ============
    if app.json.find_open {
        let count = match_count(app);
        let idx = app.json.find_index;
        let find_label = if app.json.find_query.is_empty() {
            "输入关键词".to_string()
        } else if count == 0 {
            "无匹配".to_string()
        } else {
            format!("{} / {}", idx.max(0) + 1, count)
        };
        let find_label_color = if !app.json.find_query.is_empty() && count == 0 { th.danger } else { th.text_2 };
        let find_input = app.json.find_input.clone();
        let scope = match app.json.mode {
            1 => "范围：键名与值",
            2 => "范围：表格单元格",
            _ => "范围：全部文本",
        };
        let find_bar = div()
            .id("json-find-bar")
            .flex()
            .flex_row()
            .items_center()
            .gap(px(8.0))
            .flex_none()
            .px(px(10.0))
            .py(px(6.0))
            .rounded(px(8.0))
            .bg(rgb(th.surface_2))
            .border_1()
            .border_color(rgb(th.border))
            .on_key_down(cx.listener(|this, ev: &gpui::KeyDownEvent, _w, cx| {
                // 回车 = 下一个，Shift+回车 = 上一个（同原版）
                if ev.keystroke.key == "enter" {
                    let delta = if ev.keystroke.modifiers.shift { -1 } else { 1 };
                    step_match(this, cx, delta);
                    cx.stop_propagation();
                }
            }))
            .child(ui::icon("search", 14.0, th.text_3))
            .child(div().w(px(240.0)).child(find_input))
            .child(div().min_w(px(58.0)).text_size(px(11.5)).text_color(rgb(find_label_color)).child(find_label))
            .child(
                ui::btn("json-find-prev", BtnKind::Subtle, "上一个", &th)
                    .px(px(8.0))
                    .on_click(cx.listener(|this, _: &ClickEvent, _w, cx| step_match(this, cx, -1))),
            )
            .child(
                ui::btn("json-find-next", BtnKind::Subtle, "下一个", &th)
                    .px(px(8.0))
                    .on_click(cx.listener(|this, _: &ClickEvent, _w, cx| step_match(this, cx, 1))),
            )
            .child(
                ui::checkbox("json-find-case", app.json.find_case, "区分大小写", &th).on_click(cx.listener(
                    |this, _: &ClickEvent, _w, cx| {
                        this.json.find_case = !this.json.find_case;
                        this.json.find_index = if this.json.find_query.is_empty() { -1 } else { 0 };
                        recompute_matches(this, cx);
                        jump_to_match(this, cx);
                    },
                )),
            )
            .child(div().flex_1())
            .child(ui::hint(scope, &th))
            .child(
                ui::icon_btn("json-find-close", "close", &th)
                    .on_click(cx.listener(|this, _: &ClickEvent, w, cx| close_find(this, w, cx))),
            );
        root = root.child(find_bar);
    }

    // ============ 主内容区 ============
    match app.json.mode {
        0 => {
            let editor = app.json.editor.clone();
            let empty = app.json.last_seen.trim().is_empty();
            let mut box_el = div()
                .id("json-editor-box")
                .relative()
                .flex()
                .flex_col()
                .flex_1()
                .min_h(px(0.0))
                .rounded(px(8.0))
                .bg(rgb(th.input_bg))
                .border_1()
                .border_color(rgb(th.border))
                .overflow_hidden()
                .child(
                    Editor::new(&editor)
                        .h(relative(1.0))
                        .bordered(false)
                        .font_family(ui::MONO_FONT)
                        .text_size(px(13.0)),
                );
            if empty {
                box_el = box_el.child(
                    div()
                        .absolute()
                        .top(px(10.0))
                        .left(px(64.0))
                        .text_size(px(12.5))
                        .text_color(rgb(th.text_3))
                        .child("在此粘贴 JSON 文本，或把 .json 文件拖入窗口…"),
                );
            }
            root = root.child(box_el);
        }
        1 => {
            let tree_box = render_tree_view(app, &th, &weak, cx);
            root = root.child(tree_box);
        }
        _ => {
            let table_box = render_table_view(app, &th, &weak, cx);
            root = root.child(table_box);
        }
    }

    // ============ 底部状态栏 ============
    let state_color = match app.json.state_text {
        "JSON 有错误" => th.danger,
        "JSON 有效" => th.success,
        _ => th.text_3,
    };
    let mut status = div()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(8.0))
        .flex_none()
        .min_h(px(26.0))
        .pt(px(1.0))
        .child(div().flex_none().text_size(px(11.5)).text_color(rgb(state_color)).child(app.json.state_text));
    if app.json.mode == 2 {
        // 原版表格状态栏：状态信息（可压缩） + 数据源下拉 + 导出▾ + 复制 JSON
        let mut info_text = String::new();
        let mut info_color = th.text_3;
        if let Some((m, err)) = &app.json.table_msg {
            info_text = m.clone();
            info_color = if *err { th.danger } else { th.success };
        } else if let Some(err) = &app.json.table_error {
            info_text = err.clone();
            info_color = th.danger;
        } else if !app.json.table_hint.is_empty() {
            info_text = app.json.table_hint.clone();
        }
        status = status.child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .overflow_hidden()
                .whitespace_nowrap()
                .text_size(px(11.5))
                .text_color(rgb(info_color))
                .child(info_text),
        );
        if app.json.candidates.len() > 1 {
            let open_src = app.open_menu == Some(MenuId::JsonSource);
            let sel = app.json.chosen.max(0) as usize;
            let chosen_label = app
                .json
                .candidates
                .get(sel)
                .map(|c| c.label())
                .unwrap_or_else(|| "（无候选）".to_string());
            let mut dd = div()
                .relative()
                .flex_none()
                .w(px(196.0))
                .child(
                    ui::select_trigger("json-source", chosen_label, open_src, Some(196.0), &th).on_click(cx.listener(
                        |this, _: &ClickEvent, _w, cx| {
                            this.open_menu = if this.open_menu == Some(MenuId::JsonSource) { None } else { Some(MenuId::JsonSource) };
                            this.json.export_open = false;
                            cx.notify();
                        },
                    )),
                )
                .child(ui::track_bounds("json-source"));
            if open_src {
                let mut menu = ui::menu_panel(320.0, &th);
                for (i, cand) in app.json.candidates.iter().enumerate() {
                    menu = menu.child(
                        ui::menu_item(SharedString::from(format!("json-source-opt-{}", i)), cand.label(), i == sel, &th).on_click(
                            cx.listener(move |this, _: &ClickEvent, _w, cx| {
                                choose_source(this, cx, i);
                                this.open_menu = None;
                                cx.notify();
                            }),
                        ),
                    );
                }
                dd = dd.child(ui::anchored_popup_for("json-source", 4.0, menu));
            }
            status = status.child(ui::field_label("数据源", &th)).child(dd);
        }
        // 导出按钮：菜单向上弹（按钮在窗口最底部）
        let mut export_area = div()
            .relative()
            .flex_none()
            .child(
                ui::btn("json-export", BtnKind::Copy, "导出", &th)
                    .child(ui::icon("more", 12.0, th.text_2))
                    .on_click(cx.listener(|this, _: &ClickEvent, _w, cx| {
                        this.json.export_open = !this.json.export_open;
                        this.open_menu = None;
                        cx.notify();
                    })),
            )
            .child(ui::track_bounds("json-export"));
        if app.json.export_open {
            let menu = ui::menu_panel(188.0, &th)
                .child(
                    menu_row("json-export-xlsx", "Excel 工作簿（.xlsx）", &th)
                        .on_click(cx.listener(|this, _: &ClickEvent, w, cx| export_table(this, w, cx, true))),
                )
                .child(
                    menu_row("json-export-csv", "CSV 文件（.csv）", &th)
                        .on_click(cx.listener(|this, _: &ClickEvent, w, cx| export_table(this, w, cx, false))),
                );
            export_area = export_area.child(ui::anchored_popup_above_for("json-export", 4.0, menu));
        }
        status = status.child(export_area);
        let copied = app.copied_key == Some("json-copy-all");
        status = status.child(
            ui::btn(
                "json-copy-all",
                if copied { BtnKind::CopyDone } else { BtnKind::Copy },
                if copied { "已复制 JSON" } else { "复制 JSON" },
                &th,
            )
            .on_click(cx.listener(|this, _: &ClickEvent, _w, cx| {
                // 点击时才读取当前文本：避免每帧 render 都克隆整份 JSON
                let raw = this.json.last_seen.clone();
                this.copy(&raw, "json-copy-all", cx);
                cx.notify();
            })),
        );
    } else {
        if app.json.mode == 1 {
            if let Some(t) = &app.json.tree {
                status = status.child(
                    div()
                        .flex_none()
                        .text_size(px(11.5))
                        .text_color(rgb(th.text_3))
                        .child(format!("共 {} 个节点，最大深度 {}", t.node_count, t.max_depth)),
                );
            }
        }
        status = status.child(div().flex_1().min_w(px(0.0)).child(status_line(&app.json.msg, &th)));
        status = status.child(div().flex_none().text_size(px(11.0)).text_color(rgb(th.text_3)).child(format!("{} 字符", app.json.text_len)));
        if app.json.mode == 0 {
            status = status.child(
                div()
                    .flex_none()
                    .text_size(px(11.0))
                    .text_color(rgb(th.text_3))
                    .child(format!("第 {} 行，第 {} 列", app.json.cursor_line, app.json.cursor_col)),
            );
        }
    }
    root = root.child(status);

    // ============ 浮层：右键菜单 ============
    if let Some(menu) = app.json.ctx_menu.clone() {
        root = root.child(deferred(render_ctx_menu(app, menu, &th, cx)));
    }

    let _ = window;
    root.into_any_element()
}
