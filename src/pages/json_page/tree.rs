//! 树视图：树数据构建（`json_ext::build_tree`）、展开 / 折叠 / 删除节点、虚拟列表渲染。

use super::*;

// ---------------------------------------------------------------- 树视图数据

pub fn rebuild_tree(app: &mut App, initial: bool) {
    let text = parsed_source(&app.json.last_seen, app.json.unicode);
    if text.trim().is_empty() {
        app.json.tree = None;
        app.json.tree_error = None;
        app.json.tree_rows = Rc::new(Vec::new());
        return;
    }
    match json_ext::build_tree(&text) {
        Ok(data) => {
            let fresh = initial || app.json.tree.is_none();
            if fresh {
                app.json.tree_expanded.clear();
                app.json.tree_expanded.insert(Vec::new());
                if data.node_count <= 300 {
                    for i in 0..data.root.children.len() {
                        app.json.tree_expanded.insert(vec![i]);
                    }
                }
            } else {
                let old: Vec<Vec<usize>> = app.json.tree_expanded.iter().cloned().collect();
                let mut kept: HashSet<Vec<usize>> = HashSet::new();
                kept.insert(Vec::new());
                for s in old {
                    if s.is_empty() || json_ext::tree_node_at(&data.root, &s).is_some() {
                        kept.insert(s);
                    }
                }
                app.json.tree_expanded = kept;
            }
            if let Some(sel) = app.json.tree_selected.clone() {
                if json_ext::tree_node_at(&data.root, &sel).is_none() {
                    app.json.tree_selected = None;
                }
            }
            app.json.tree_error = None;
            app.json.tree = Some(Rc::new(data));
            rebuild_tree_rows(app);
        }
        Err(e) => {
            app.json.tree = None;
            app.json.tree_rows = Rc::new(Vec::new());
            app.json.tree_error = Some(format!("第 {} 行第 {} 列：{}", e.line, e.col, e.message));
        }
    }
}

pub fn walk_tree(node: &TreeNode, depth: usize, expanded: &HashSet<Vec<usize>>, matched: &HashSet<Vec<usize>>, selected: &Option<Vec<usize>>, out: &mut Vec<JsonTreeRow>) {
    if out.len() >= MAX_VISIBLE_TREE_ROWS {
        return;
    }
    let is_exp = node.segments.is_empty() || expanded.contains(&node.segments);
    let has_children = node.has_children();
    out.push(JsonTreeRow {
        key: node.key.clone(),
        path: node.path.clone(),
        ty: node.ty,
        preview: node.preview.clone(),
        value: if node.ty.is_container() { String::new() } else { node.value() },
        segments: node.segments.clone(),
        depth,
        has_children,
        expanded: is_exp && has_children,
        child_count: node.child_count(),
        has_name: node.has_name(),
        is_root: node.is_root(),
        matched: matched.contains(&node.segments),
        selected: selected.as_deref() == Some(node.segments.as_slice()),
    });
    if is_exp {
        for c in &node.children {
            walk_tree(c, depth + 1, expanded, matched, selected, out);
        }
    }
}

pub fn rebuild_tree_rows(app: &mut App) {
    let Some(tree) = app.json.tree.clone() else {
        app.json.tree_rows = Rc::new(Vec::new());
        return;
    };
    let matched: HashSet<Vec<usize>> = app.json.node_matches.iter().cloned().collect();
    let selected = app.json.tree_selected.clone();
    let expanded = app.json.tree_expanded.clone();
    let mut rows = Vec::new();
    walk_tree(&tree.root, 0, &expanded, &matched, &selected, &mut rows);
    app.json.tree_rows = Rc::new(rows);
}

pub fn toggle_expand(app: &mut App, segments: Vec<usize>) {
    if app.json.tree_expanded.contains(&segments) {
        app.json.tree_expanded.remove(&segments);
    } else {
        app.json.tree_expanded.insert(segments);
    }
    rebuild_tree_rows(app);
}

pub fn expand_all(app: &mut App) {
    app.json.tree_expanded.clear();
    app.json.tree_expanded.insert(Vec::new());
    if let Some(tree) = app.json.tree.clone() {
        let mut budget = 4000usize;
        fn collect(node: &TreeNode, out: &mut HashSet<Vec<usize>>, budget: &mut usize) {
            if *budget == 0 {
                return;
            }
            if node.has_children() {
                *budget -= 1;
                out.insert(node.segments.clone());
                for c in &node.children {
                    collect(c, out, budget);
                }
            }
        }
        let mut set = app.json.tree_expanded.clone();
        collect(&tree.root, &mut set, &mut budget);
        app.json.tree_expanded = set;
    }
    rebuild_tree_rows(app);
}

pub fn collapse_all(app: &mut App) {
    app.json.tree_expanded.clear();
    app.json.tree_expanded.insert(Vec::new());
    rebuild_tree_rows(app);
}

pub fn delete_node(app: &mut App, window: &mut Window, cx: &mut Context<App>, segments: Vec<usize>) {
    if segments.is_empty() {
        app.json.msg = Some(("根节点不能删除".into(), true));
        app.json.ctx_menu = None;
        cx.notify();
        return;
    }
    let raw = current_text(app, cx);
    let text = parsed_source(&raw, app.json.unicode);
    match json_tool::parse(&text) {
        Err(e) => {
            app.json.msg = Some((format!("第 {} 行第 {} 列：{}，无法删除节点", e.line, e.col, e.message), true));
        }
        Ok(mut v) => {
            if !json_ext::remove_at(&mut v, &segments) {
                app.json.msg = Some(("未找到要删除的节点（文本可能已变化）".into(), true));
            } else {
                let unit = json_ext::detect_indent(&text, indent_unit(app.json.indent));
                let new_text = json_tool::write_with_indent(&v, Some(&unit));
                app.json.tree_expanded.retain(|s| !s.starts_with(&segments));
                app.json.tree_selected = None;
                app.json.ctx_menu = None;
                let ed = app.json.editor.clone();
                ed.update(cx, |st, cx| st.replace_all(new_text, window, cx));
                // 把焦点还给编辑框，这样在树视图删完节点也能直接 Ctrl+Z 撤销（同原版）。
                app.json.editor.update(cx, |st, cx| st.focus(window, cx));
                app.json.live_token = app.json.live_token.wrapping_add(1);
                sync_now(app, cx);
                if app.json.msg.is_none() {
                    app.json.state_text = "已删除节点";
                }
                app.json.msg = Some(("已删除节点（Ctrl+Z 可撤销）".into(), false));
            }
        }
    }
    cx.notify();
}

// ---------------------------------------------------------------- 树视图渲染

pub fn render_tree_view(app: &mut App, th: &Theme, weak: &WeakEntity<App>, cx: &mut Context<App>) -> AnyElement {
    let th = *th;
    if let Some(err) = &app.json.tree_error {
        return div()
            .flex_1()
            .min_h(px(0.0))
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(px(8.0))
            .rounded(px(8.0))
            .bg(rgb(th.surface_2))
            .border_1()
            .border_color(rgb(th.border))
            .child(div().text_size(px(13.0)).font_weight(FontWeight::SEMIBOLD).text_color(rgb(th.danger)).child("无法解析为 JSON，树视图暂不可用"))
            .child(div().text_size(px(12.0)).text_color(rgb(th.text_2)).child(err.clone()))
            .child(ui::hint("切回「文本」视图修正后，树视图会自动刷新。", &th))
            .into_any_element();
    }
    if app.json.tree.is_none() {
        let empty = app.json.last_seen.trim().is_empty();
        return div()
            .flex_1()
            .min_h(px(0.0))
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(px(6.0))
            .rounded(px(8.0))
            .bg(rgb(th.surface_2))
            .border_1()
            .border_color(rgb(th.border))
            .child(ui::icon("json", 26.0, th.text_3))
            .child(
                div()
                    .text_size(px(12.5))
                    .text_color(rgb(th.text_2))
                    .child(if empty { "JSON 文本为空，先在「文本」视图输入或粘贴 JSON" } else { "等待解析…" }),
            )
            .into_any_element();
    }
    let rows: Rc<Vec<JsonTreeRow>> = app.json.tree_rows.clone();
    let row_count = rows.len();
    let scroll = app.json.tree_scroll.clone();
    let weak_for_list = weak.clone();
    let list = uniform_list("json-tree-list", row_count, move |range, _w, cx| {
        let mut out: Vec<AnyElement> = Vec::with_capacity(range.len());
        for ix in range {
            if let Some(row) = rows.get(ix) {
                out.push(build_tree_row(row, ix, th, &weak_for_list));
            }
        }
        let _ = cx;
        out
    })
    .track_scroll(&scroll)
    .w_full()
    .h_full()
    .px(px(4.0))
    .py(px(4.0));

    let mut container = div()
        .id("json-tree-box")
        .flex()
        .flex_col()
        .flex_1()
        .min_h(px(0.0))
        .rounded(px(8.0))
        .bg(rgb(th.input_bg))
        .border_1()
        .border_color(rgb(th.border))
        .overflow_hidden()
        .child(list);
    if row_count >= MAX_VISIBLE_TREE_ROWS {
        container = container.child(
            div()
                .flex_none()
                .px(px(10.0))
                .py(px(4.0))
                .border_t_1()
                .border_color(rgb(th.border))
                .text_size(px(11.0))
                .text_color(rgb(th.text_3))
                .child(format!("节点过多，仅展示前 {} 行；可折叠节点或使用「查找」定位", MAX_VISIBLE_TREE_ROWS)),
        );
    }
    let _ = cx;
    container.into_any_element()
}

pub fn build_tree_row(row: &JsonTreeRow, row_index: usize, th: Theme, weak: &WeakEntity<App>) -> AnyElement {
    let selected = row.selected;
    let matched = row.matched;
    let has_children = row.has_children;
    let expanded = row.expanded;
    let segments = row.segments.clone();
    let is_container = row.ty.is_container();
    let has_name = row.has_name;
    let is_root = row.is_root;

    // 箭头
    let chevron: AnyElement = if has_children {
        let weak_c = weak.clone();
        let seg_c = segments.clone();
        div()
            .id(SharedString::from(format!("jtr-chev-{}", row_index)))
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .size(px(16.0))
            .rounded(px(4.0))
            .cursor_pointer()
            .hover(|s| s.bg(rgb(th.hover)))
            .text_size(px(10.0))
            .text_color(rgb(if expanded { th.text_2 } else { th.text_3 }))
            .child(if expanded { "▾" } else { "▸" })
            .on_click(move |_ev, _w, cx| {
                let _ = weak_c.update(cx, |app, cx| {
                    toggle_expand(app, seg_c.clone());
                    cx.notify();
                });
            })
            .into_any_element()
    } else {
        div().size(px(16.0)).flex_none().into_any_element()
    };

    // 键名
    let key_color = if has_name { th.code_key } else { th.text_3 };
    let key_text = row.key.clone();
    let key_el = div()
        .flex_none()
        .font_family(ui::MONO_FONT)
        .text_size(px(12.0))
        .text_color(rgb(key_color))
        .whitespace_nowrap()
        .child(key_text);

    // 预览
    let preview_color = if row.ty.is_container() { th.text_3 } else { th.text_2 };
    let preview_el = div()
        .flex_1()
        .min_w(px(0.0))
        .font_family(ui::MONO_FONT)
        .text_size(px(12.0))
        .text_color(rgb(preview_color))
        .whitespace_nowrap()
        .overflow_hidden()
        .child(row.preview.clone());

    let weak_c = weak.clone();
    let seg_click = segments.clone();
    let weak_r = weak.clone();
    let seg_right = segments.clone();
    let seg_right_row = segments.clone();
    let key_right = row.key.clone();
    let path_right = row.path.clone();
    let value_right = row.value.clone();

    div()
        .id(SharedString::from(format!("jtr-row-{}", row_index)))
        .flex()
        .flex_row()
        .items_center()
        .gap(px(8.0))
        .h(px(26.0))
        .w_full()
        .pl(px(6.0 + row.depth as f32 * 16.0))
        .pr(px(10.0))
        .rounded(px(5.0))
        .cursor_pointer()
        .when(selected, |d| d.bg(rgb(th.accent_soft)))
        .when(matched && !selected, |d| d.bg(gpui::rgba((th.warning << 8) | 0x1e)))
        .hover(move |s| s.bg(rgb(th.hover)))
        .on_click(move |_ev, _w, cx| {
            let _ = weak_c.update(cx, |app, cx| {
                app.json.tree_selected = Some(seg_click.clone());
                app.json.ctx_menu = None;
                rebuild_tree_rows(app);
                cx.notify();
            });
        })
        .on_mouse_down(MouseButton::Right, move |ev: &gpui::MouseDownEvent, _w, cx| {
            let _ = weak_r.update(cx, |app, cx| {
                app.json.tree_selected = Some(seg_right_row.clone());
                rebuild_tree_rows(app);
                app.json.ctx_menu = Some(JsonCtxMenu::Node {
                    at: ev.position,
                    key: key_right.clone(),
                    path: path_right.clone(),
                    value: value_right.clone(),
                    segments: seg_right.clone(),
                    has_name,
                    is_root,
                    is_container,
                });
                cx.notify();
            });
        })
        .child(chevron)
        .child(key_el)
        .child(badge(row.ty, &th))
        .child(preview_el)
        .into_any_element()
}
