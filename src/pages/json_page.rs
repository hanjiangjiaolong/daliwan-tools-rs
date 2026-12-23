//! JSON 工具页（复刻原 JavaFX 版 JsonPane 的操作逻辑）：
//! - 文本视图：单文本源 + 行号 + 语法高亮；格式化 / 压缩 / 还原转义原地改写，可 Ctrl+Z 撤销；实时校验。
//! - 树视图：可展开/折叠，类型徽章，选中、右键菜单（复制路径 / 键名 / 值，删除节点），展开全部 / 收起全部。
//! - 表格视图：自动识别（优先对象数组），切换数据源，单元格选中 / 双击详情 / 右键菜单，导出 CSV / Excel。
//! - 查找条：三种视图各自查找并定位（Ctrl+F 打开，Esc 关闭）。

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
use std::time::Duration;

const INDENT_LABELS: [&str; 3] = ["2 个空格", "4 个空格", "制表符"];
const MAX_VISIBLE_TREE_ROWS: usize = 60_000;
/// 原版 TextArea 示例：一组列表数据，加载后直接切到树视图查看结构。
const SAMPLE: &str = r#"{"code":0,"message":"ok","data":{"total":2,"page":1,"list":[{"id":1001,"name":"张三","tags":["admin","dev"],"active":true,"score":98.5,"remark":null},{"id":1002,"name":"李四","tags":[],"active":false,"score":76,"remark":"试用期"}]}}"#;
/// 表格视图里点「示例」用：接口常见的列表包裹结构，自动定位到 data.list。
const SAMPLE_ROWS: &str = r#"{"code":0,"message":"ok","data":{"total":3,"page":1,"list":[{"id":1001,"name":"张三","tags":["admin","dev"],"active":true,"score":98.5},{"id":1002,"name":"李四","tags":[],"active":false,"score":76,"remark":"试用期"},{"id":1003,"name":"王五","active":true,"owner":{"team":"平台组"}}]}}"#;

/// 交给解析器的文本：勾选「还原 \u」时先把残留的二次 \uXXXX 还原成中文（编辑框内容保持原样，同原版）。
fn parsed_source(raw: &str, unicode: bool) -> String {
    if unicode { json_ext::decode_unicode_escapes(raw) } else { raw.to_string() }
}

pub fn indent_unit(idx: usize) -> &'static str {
    match idx {
        1 => "    ",
        2 => "\t",
        _ => "  ",
    }
}

fn current_text(app: &App, cx: &mut Context<App>) -> String {
    app.json.editor.read(cx).text().to_string()
}

fn update_cursor(app: &mut App, text: &str, cx: &mut Context<App>) {
    let range = app.json.editor.read(cx).selected_range();
    let mut off = range.start.min(text.len());
    while off > 0 && !text.is_char_boundary(off) {
        off -= 1;
    }
    let before = &text[..off];
    let line = before.bytes().filter(|b| *b == b'\n').count() + 1;
    let col = before.rsplit('\n').next().map(|s| s.chars().count()).unwrap_or(0) + 1;
    app.json.cursor_line = line;
    app.json.cursor_col = col;
}

/// 编辑器文本变化（防抖 220ms 后校验并刷新树 / 表格）。
pub fn on_editor_changed(app: &mut App, cx: &mut Context<App>) {
    let text = current_text(app, cx);
    update_cursor(app, &text, cx);
    if text == app.json.last_seen {
        return;
    }
    app.json.last_seen = text.clone();
    app.json.text_len = text.chars().count();
    app.json.live_token = app.json.live_token.wrapping_add(1);
    app.json.sync_due = Some((std::time::Instant::now() + std::time::Duration::from_millis(220), app.json.live_token));
}

/// 主循环定时调用：编辑器输入停顿 220ms 后做一次校验、树/表格同步与查找刷新。
pub fn debounce_tick(app: &mut App, cx: &mut Context<App>) -> bool {
    let Some((due, token)) = app.json.sync_due else { return false };
    if std::time::Instant::now() < due {
        return false;
    }
    app.json.sync_due = None;
    if app.json.live_token != token {
        return false;
    }
    sync_now(app, cx);
    true
}

/// 立即按编辑器当前文本同步：校验、状态栏、当前视图数据、查找结果。
fn sync_now(app: &mut App, cx: &mut Context<App>) {
    let text = current_text(app, cx);
    app.json.last_seen = text.clone();
    app.json.text_len = text.chars().count();
    update_cursor(app, &text, cx);
    if text.trim().is_empty() {
        app.json.state_text = "等待输入";
        app.json.msg = None;
        app.json.tree = None;
        app.json.tree_error = None;
        app.json.tree_rows = Rc::new(Vec::new());
        app.json.tree_selected = None;
        app.json.tree_expanded.clear();
        clear_table(app);
        recompute_matches(app, cx);
        return;
    }
    let source = parsed_source(&text, app.json.unicode);
    match json_tool::parse(&source) {
        Ok(_) => {
            app.json.state_text = "JSON 有效";
            app.json.msg = None;
        }
        Err(e) => {
            app.json.state_text = "JSON 有错误";
            app.json.msg = Some((format!("第 {} 行第 {} 列：{}", e.line, e.col, e.message), true));
        }
    }
    if app.json.mode == 1 {
        rebuild_tree(app, false);
    } else if app.json.mode == 2 {
        rebuild_table(app, true);
    }
    recompute_matches(app, cx);
}

fn clear_table(app: &mut App) {
    app.json.table_doc = None;
    app.json.candidates.clear();
    app.json.chosen = -1;
    app.json.table = None;
    app.json.table_rows = Rc::new(Vec::new());
    app.json.table_cols = Rc::new(Vec::new());
    app.json.table_col_w = Rc::new(Vec::new());
    app.json.table_source.clear();
    app.json.table_error = None;
    app.json.table_msg = None;
    app.json.table_total = 0;
    app.json.table_truncated_rows = false;
    app.json.table_truncated_columns = false;
    app.json.table_hint.clear();
    app.json.table_focus = None;
}

fn apply_rewrite(app: &mut App, window: &mut Window, cx: &mut Context<App>, new_text: String, status: &'static str, info: Option<&str>) {
    let text_for_indent = app.json.last_seen.clone();
    let _ = text_for_indent;
    let ed = app.json.editor.clone();
    ed.update(cx, |st, cx| st.replace_all(new_text, window, cx));
    app.json.live_token = app.json.live_token.wrapping_add(1);
    sync_now(app, cx);
    if app.json.msg.is_none() {
        app.json.state_text = status;
    }
    if let Some(info) = info {
        app.json.msg = Some((info.to_string(), false));
    }
    cx.notify();
}

// ---------------------------------------------------------------- 工具栏动作

fn do_format(app: &mut App, window: &mut Window, cx: &mut Context<App>) {
    let text = current_text(app, cx);
    if text.trim().is_empty() {
        app.json.state_text = "等待输入";
        app.json.msg = Some(("请先输入 JSON 内容".into(), true));
        cx.notify();
        return;
    }
    let source = parsed_source(&text, app.json.unicode);
    match json_tool::format(&source, indent_unit(app.json.indent)) {
        Ok(new_text) => {
            let info = format!("已格式化，{} 字符", new_text.chars().count());
            apply_rewrite(app, window, cx, new_text, "已格式化", Some(&info));
        }
        Err(e) => {
            app.json.state_text = "JSON 有错误";
            app.json.msg = Some((format!("第 {} 行第 {} 列：{}", e.line, e.col, e.message), true));
            cx.notify();
        }
    }
}

fn do_minify(app: &mut App, window: &mut Window, cx: &mut Context<App>) {
    let text = current_text(app, cx);
    if text.trim().is_empty() {
        app.json.state_text = "等待输入";
        app.json.msg = Some(("请先输入 JSON 内容".into(), true));
        cx.notify();
        return;
    }
    let source = parsed_source(&text, app.json.unicode);
    match json_tool::parse(&source) {
        Ok(v) => {
            let new_text = json_tool::write_with_indent(&v, None);
            let info = format!("已压缩，{} 字符", new_text.chars().count());
            apply_rewrite(app, window, cx, new_text, "已压缩", Some(&info));
        }
        Err(e) => {
            app.json.state_text = "JSON 有错误";
            app.json.msg = Some((format!("第 {} 行第 {} 列：{}", e.line, e.col, e.message), true));
            cx.notify();
        }
    }
}

/// 去掉多出来的一层转义（原版「去转义」）：日志 / 字符串字段里被二次转义的 JSON 还原成真 JSON。
fn do_unescape(app: &mut App, window: &mut Window, cx: &mut Context<App>) {
    let text = current_text(app, cx);
    if text.trim().is_empty() {
        app.json.state_text = "等待输入";
        app.json.msg = Some(("请先输入 JSON 内容".into(), true));
        cx.notify();
        return;
    }
    let res = json_tool::unescape(&text);
    if !res.changed || res.text == text {
        app.json.msg = Some(("内容里没有需要去除的转义".into(), false));
        cx.notify();
        return;
    }
    let mut info = String::from("已去除转义");
    if res.levels > 1 {
        info.push_str(&format!("（剥了 {} 层）", res.levels));
    }
    let valid = json_tool::parse(&res.text).is_ok();
    info.push_str(if valid { "，可以格式化了" } else { "，还不太对，可再点一次" });
    apply_rewrite(app, window, cx, res.text, if valid { "去转义完成" } else { "已去除转义" }, Some(&info));
}

fn do_clear(app: &mut App, window: &mut Window, cx: &mut Context<App>) {
    let ed = app.json.editor.clone();
    ed.update(cx, |st, cx| st.replace_all("", window, cx));
    app.json.live_token = app.json.live_token.wrapping_add(1);
    app.json.ctx_menu = None;
    app.json.export_open = false;
    sync_now(app, cx);
    cx.notify();
}

fn load_text(app: &mut App, window: &mut Window, cx: &mut Context<App>, new_text: String, info: &str) {
    let ed = app.json.editor.clone();
    ed.update(cx, |st, cx| st.replace_all(new_text, window, cx));
    app.json.live_token = app.json.live_token.wrapping_add(1);
    app.json.tree = None;
    app.json.tree_expanded.clear();
    clear_table(app);
    sync_now(app, cx);
    app.json.msg = Some((info.to_string(), false));
    cx.notify();
}

fn load_file(app: &mut App, window: &mut Window, cx: &mut Context<App>, path: PathBuf) {
    let name = path.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| path.display().to_string());
    match std::fs::read_to_string(&path) {
        Ok(text) => {
            let len = text.chars().count();
            let info = format!("已加载 {} · {} 字符", name, len);
            if app.json.mode == 0 {
                load_text(app, window, cx, text, &info);
            } else {
                load_text(app, window, cx, text, &info);
            }
        }
        Err(e) => {
            app.json.msg = Some((format!("读取文件失败：{}", e), true));
            cx.notify();
        }
    }
}

fn switch_view(app: &mut App, window: &mut Window, cx: &mut Context<App>, mode: usize) {
    if app.json.mode == mode {
        return;
    }
    app.json.mode = mode;
    app.json.ctx_menu = None;
    app.json.export_open = false;
    // 树 / 表格视图没有输入框，把焦点放到页面根上，Ctrl+F、Esc 才能生效
    if mode != 0 {
        window.focus(&app.json.focus, cx);
    }
    let raw = app.json.last_seen.clone();
    if app.json.mode == 1 {
        if raw.trim().is_empty() {
            app.json.tree = None;
            app.json.tree_error = None;
            app.json.tree_rows = Rc::new(Vec::new());
        } else {
            // 每次切回树视图都按当前文本重建（文本视图里改过内容时不能沿用旧树），保留已展开的路径
            rebuild_tree(app, false);
        }
    } else if app.json.mode == 2 {
        if raw.trim().is_empty() {
            clear_table(app);
        } else {
            rebuild_table(app, true);
        }
    }
    recompute_matches(app, cx);
    if app.json.find_open && !app.json.find_query.is_empty() {
        jump_to_match(app, cx);
    }
    cx.notify();
}

// ---------------------------------------------------------------- 树视图数据

fn rebuild_tree(app: &mut App, initial: bool) {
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

fn walk_tree(node: &TreeNode, depth: usize, expanded: &HashSet<Vec<usize>>, matched: &HashSet<Vec<usize>>, selected: &Option<Vec<usize>>, out: &mut Vec<JsonTreeRow>) {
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

fn rebuild_tree_rows(app: &mut App) {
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

fn toggle_expand(app: &mut App, segments: Vec<usize>) {
    if app.json.tree_expanded.contains(&segments) {
        app.json.tree_expanded.remove(&segments);
    } else {
        app.json.tree_expanded.insert(segments);
    }
    rebuild_tree_rows(app);
}

fn expand_all(app: &mut App) {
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

fn collapse_all(app: &mut App) {
    app.json.tree_expanded.clear();
    app.json.tree_expanded.insert(Vec::new());
    rebuild_tree_rows(app);
}

fn delete_node(app: &mut App, window: &mut Window, cx: &mut Context<App>, segments: Vec<usize>) {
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

// ---------------------------------------------------------------- 表格视图数据

fn rebuild_table(app: &mut App, keep_source: bool) {
    let text = parsed_source(&app.json.last_seen, app.json.unicode);
    if text.trim().is_empty() {
        clear_table(app);
        return;
    }
    let prev_path = if keep_source && app.json.chosen >= 0 {
        app.json.candidates.get(app.json.chosen as usize).map(|c| c.path.clone())
    } else {
        None
    };
    match json_tool::parse(&text) {
        Err(e) => {
            app.json.table = None;
            app.json.table_error = Some(format!("第 {} 行第 {} 列：{}", e.line, e.col, e.message));
            app.json.candidates.clear();
            app.json.chosen = -1;
            app.json.table_doc = None;
            app.json.table_source.clear();
            sync_table_cache(app);
        }
        Ok(v) => {
            let root = Rc::new(v);
            match json_ext::build_auto(&root, DEFAULT_MAX_ROWS, DEFAULT_MAX_COLUMNS) {
                Ok(auto) => {
                    let mut chosen = auto.chosen;
                    if let Some(p) = prev_path.clone() {
                        if let Some(pos) = auto.candidates.iter().position(|c| c.path == p) {
                            if pos as i32 != chosen {
                                if let Ok(t) = json_ext::build_at(&root, &auto.candidates[pos], DEFAULT_MAX_ROWS, DEFAULT_MAX_COLUMNS) {
                                    app.json.table = Some(t);
                                    chosen = pos as i32;
                                }
                            }
                        }
                    }
                    if app.json.table.is_none() || !keep_source {
                        app.json.table = Some(auto.table.clone());
                    }
                    if prev_path.is_none() || chosen == auto.chosen {
                        app.json.table = Some(auto.table.clone());
                    }
                    app.json.table_source = auto.candidates.get(chosen.max(0) as usize).map(|c| c.path.clone()).unwrap_or_default();
                    app.json.candidates = auto.candidates;
                    app.json.chosen = chosen;
                    app.json.table_doc = Some(root);
                    app.json.table_error = None;
                    sync_table_cache(app);
                }
                Err(e) => {
                    app.json.table = None;
                    app.json.table_error = Some(e.message);
                    app.json.candidates.clear();
                    app.json.chosen = -1;
                    app.json.table_doc = Some(root);
                    app.json.table_source.clear();
                    sync_table_cache(app);
                }
            }
        }
    }
}

fn display_width(s: &str) -> usize {
    s.chars().map(|c| if (c as u32) > 0x2E80 { 2 } else { 1 }).sum::<usize>().min(80)
}

fn sync_table_cache(app: &mut App) {
    let Some(table) = app.json.table.clone() else {
        app.json.table_rows = Rc::new(Vec::new());
        app.json.table_cols = Rc::new(Vec::new());
        app.json.table_col_w = Rc::new(Vec::new());
        app.json.table_total = 0;
        app.json.table_truncated_rows = false;
        app.json.table_truncated_columns = false;
        app.json.table_hint.clear();
        return;
    };
    let mut widths = Vec::with_capacity(table.columns.len());
    for (ci, col) in table.columns.iter().enumerate() {
        let mut w = display_width(col);
        for row in &table.rows {
            if let Some(cell) = row.get(ci) {
                let cw = display_width(cell);
                if cw > w {
                    w = cw;
                }
            }
        }
        let px_w = (w as f32 * 7.2 + 26.0).clamp(88.0, 260.0);
        widths.push(px_w);
    }
    let mut hint = format!("共 {} 行 × {} 列", table.total_rows, table.columns.len());
    if table.truncated_rows {
        hint.push_str(&format!(" · 仅展示前 {} 行，导出包含全部", table.rows.len()));
    }
    if table.truncated_columns {
        hint.push_str(&format!(" · 列数超过 {}，超出部分未展示", DEFAULT_MAX_COLUMNS));
    }
    if let Some((r, c)) = app.json.table_focus {
        let bad = r >= table.rows.len() || c >= table.columns.len();
        if bad {
            app.json.table_focus = None;
        }
    }
    app.json.table_rows = Rc::new(table.rows.clone());
    app.json.table_cols = Rc::new(table.columns.clone());
    app.json.table_col_w = Rc::new(widths);
    app.json.table_total = table.total_rows;
    app.json.table_truncated_rows = table.truncated_rows;
    app.json.table_truncated_columns = table.truncated_columns;
    app.json.table_hint = hint;
}

fn choose_source(app: &mut App, cx: &mut Context<App>, idx: usize) {
    let Some(cand) = app.json.candidates.get(idx).cloned() else { return };
    let Some(root) = app.json.table_doc.clone() else { return };
    match json_ext::build_at(&root, &cand, DEFAULT_MAX_ROWS, DEFAULT_MAX_COLUMNS) {
        Ok(t) => {
            app.json.table = Some(t);
            app.json.chosen = idx as i32;
            app.json.table_source = cand.path.clone();
            app.json.table_error = None;
            app.json.table_msg = None;
        }
        Err(e) => {
            app.json.table_msg = Some((e.message, true));
        }
    }
    app.json.table_focus = None;
    app.json.table_scroll = gpui::UniformListScrollHandle::new();
    app.json.table_x_scroll = gpui::ScrollHandle::new();
    sync_table_cache(app);
    recompute_matches(app, cx);
    if app.json.find_open && !app.json.find_query.is_empty() {
        jump_to_match(app, cx);
    }
    cx.notify();
}

fn row_json_text(app: &App, row: usize) -> Option<String> {
    let root = app.json.table_doc.as_ref()?;
    let cand: Option<&Candidate> = if app.json.chosen >= 0 { app.json.candidates.get(app.json.chosen as usize) } else { None };
    json_ext::row_json(root, cand, row)
}

fn open_cell_detail(app: &mut App, cx: &mut Context<App>, row: usize, col: usize) {
    let Some(table) = app.json.table.clone() else { return };
    let Some(cell) = table.rows.get(row).and_then(|r| r.get(col)).cloned() else { return };
    let col_name = table.columns.get(col).cloned().unwrap_or_default();
    let trimmed = cell.trim();
    let content = if (trimmed.starts_with('{') || trimmed.starts_with('[')) && json_tool::parse(trimmed).is_ok() {
        json_tool::format(trimmed, "  ").unwrap_or_else(|_| cell.clone())
    } else {
        cell.clone()
    };
    let title = format!("单元格详情 · {}", if col_name.is_empty() { "列" } else { &col_name });
    let subtitle = format!("第 {} 行 · {} 字符", row + 1, cell.chars().count());
    app.json.ctx_menu = None;
    app.modal = Modal::JsonDetail { title, subtitle, content };
    cx.notify();
}

/// 点击行号 / 右键「查看整行 JSON」：弹出这一行的完整 JSON（同原版）。
fn open_row_detail(app: &mut App, cx: &mut Context<App>, row: usize) {
    let Some(text) = row_json_text(app, row) else {
        app.json.msg = Some(("找不到这一行的原始数据，重新转换一次表格再试".into(), true));
        cx.notify();
        return;
    };
    let source = if app.json.table_source.is_empty() { "顶层".to_string() } else { app.json.table_source.clone() };
    let title = format!("整行 JSON · 第 {} 行", row + 1);
    let subtitle = format!("数据源：{} · {} 字符", source, text.chars().count());
    app.json.ctx_menu = None;
    app.modal = Modal::JsonDetail { title, subtitle, content: text };
    cx.notify();
}

fn export_table(app: &mut App, window: &mut Window, cx: &mut Context<App>, xlsx: bool) {
    app.json.export_open = false;
    cx.notify();
    let Some(table) = app.json.table.clone() else { return };
    let base = json_ext::export_base_name(&app.json.table_source);
    if xlsx {
        let file_name = format!("{}.xlsx", base);
        let sheet = if app.json.table_source.is_empty() { "数据".to_string() } else { base.clone() };
        spawn_dialog_task(
            window,
            cx,
            move || {
                rfd::FileDialog::new()
                    .set_file_name(file_name)
                    .add_filter("Excel 工作簿", &["xlsx"])
                    .save_file()
            },
            move |app, _w, cx, path| {
                if let Some(path) = path {
                    match json_ext::write_xlsx(&path, &sheet, &table) {
                        Ok(()) => {
                            app.json.table_msg = Some((format!("已导出 Excel：{}", path.display()), false));
                            app.status_flash = Some((format!("已导出 {}", path.display()), std::time::Instant::now()));
                        }
                        Err(e) => app.json.table_msg = Some((e, true)),
                    }
                    cx.notify();
                }
            },
        );
    } else {
        let file_name = format!("{}.csv", base);
        spawn_dialog_task(
            window,
            cx,
            move || {
                rfd::FileDialog::new()
                    .set_file_name(file_name)
                    .add_filter("CSV 文件", &["csv"])
                    .save_file()
            },
            move |app, _w, cx, path| {
                if let Some(path) = path {
                    let mut bytes = vec![0xEFu8, 0xBB, 0xBF];
                    bytes.extend_from_slice(json_ext::to_csv(&table).as_bytes());
                    match std::fs::write(&path, bytes) {
                        Ok(()) => {
                            app.json.table_msg = Some((format!("已导出 CSV：{}", path.display()), false));
                            app.status_flash = Some((format!("已导出 {}", path.display()), std::time::Instant::now()));
                        }
                        Err(e) => app.json.table_msg = Some((format!("写入文件失败：{}", e), true)),
                    }
                    cx.notify();
                }
            },
        );
    }
}

// ---------------------------------------------------------------- 查找

pub fn on_find_changed(app: &mut App, cx: &mut Context<App>) {
    let q = app.json.find_input.read(cx).content().to_string();
    if q == app.json.find_query {
        return;
    }
    app.json.find_query = q;
    app.json.find_index = if app.json.find_query.is_empty() { -1 } else { 0 };
    recompute_matches(app, cx);
    jump_to_match(app, cx);
}

fn match_count(app: &App) -> usize {
    match app.json.mode {
        0 => app.json.text_matches.len(),
        1 => app.json.node_matches.len(),
        2 => app.json.cell_matches.len(),
        _ => 0,
    }
}

fn recompute_matches(app: &mut App, _cx: &mut Context<App>) {
    let q = app.json.find_query.clone();
    let cs = app.json.find_case;
    app.json.text_matches.clear();
    app.json.node_matches.clear();
    app.json.cell_matches.clear();
    if q.is_empty() {
        app.json.find_index = -1;
        if app.json.mode == 1 {
            rebuild_tree_rows(app);
        }
        return;
    }
    match app.json.mode {
        0 => {
            let text = app.json.last_seen.clone();
            app.json.text_matches = json_ext::find_all(&text, &q, cs);
        }
        1 => {
            if let Some(tree) = app.json.tree.clone() {
                app.json.node_matches = json_ext::find_nodes(&tree.root, &q, cs);
            }
        }
        2 => {
            let rows = app.json.table_rows.clone();
            let ql = q.to_lowercase();
            let mut hits = Vec::new();
            for (ri, row) in rows.iter().enumerate() {
                for (ci, cell) in row.iter().enumerate() {
                    let hit = if cs { cell.contains(&q) } else { cell.to_lowercase().contains(&ql) };
                    if hit {
                        hits.push((ri, ci));
                    }
                }
            }
            app.json.cell_matches = hits;
        }
        _ => {}
    }
    let count = match_count(app);
    if count == 0 {
        app.json.find_index = -1;
    } else if app.json.find_index < 0 || app.json.find_index as usize >= count {
        app.json.find_index = 0;
    }
    if app.json.mode == 1 {
        rebuild_tree_rows(app);
    }
}

fn jump_to_match(app: &mut App, cx: &mut Context<App>) {
    let idx = app.json.find_index;
    if idx < 0 {
        cx.notify();
        return;
    }
    let i = idx as usize;
    match app.json.mode {
        0 => {
            if let Some(&(s, e)) = app.json.text_matches.get(i) {
                let ed = app.json.editor.clone();
                ed.update(cx, |st, cx| {
                    st.set_selected_range(s..e, cx);
                });
            }
        }
        1 => {
            if let Some(seg) = app.json.node_matches.get(i).cloned() {
                for cut in 0..seg.len() {
                    app.json.tree_expanded.insert(seg[..cut].to_vec());
                }
                app.json.tree_selected = Some(seg.clone());
                rebuild_tree_rows(app);
                if let Some(pos) = app.json.tree_rows.iter().position(|r| r.segments == seg) {
                    app.json.tree_scroll.scroll_to_item(pos, ScrollStrategy::Center);
                }
            }
        }
        2 => {
            if let Some(&(r, c)) = app.json.cell_matches.get(i) {
                app.json.table_focus = Some((r, c));
                app.json.table_scroll.scroll_to_item(r, ScrollStrategy::Center);
            }
        }
        _ => {}
    }
    cx.notify();
}

fn step_match(app: &mut App, cx: &mut Context<App>, delta: i32) {
    let count = match_count(app) as i32;
    if count <= 0 {
        return;
    }
    let cur = app.json.find_index.max(0);
    app.json.find_index = (cur + delta).rem_euclid(count);
    jump_to_match(app, cx);
}

fn close_find(app: &mut App, window: &mut Window, cx: &mut Context<App>) {
    app.json.find_open = false;
    if app.json.mode == 0 {
        let ed = app.json.editor.clone();
        ed.update(cx, |st, cx| st.focus(window, cx));
    } else {
        window.focus(&app.json.focus, cx);
    }
    cx.notify();
}

fn open_find(app: &mut App, window: &mut Window, cx: &mut Context<App>) {
    app.json.find_open = true;
    app.json.export_open = false;
    app.json.ctx_menu = None;
    let inp = app.json.find_input.clone();
    inp.update(cx, |ta, cx| ta.focus(window, cx));
    cx.notify();
}

// ---------------------------------------------------------------- 右键菜单动作

fn ctx_copied(app: &mut App, cx: &mut Context<App>, text: &str, key: &'static str) {
    app.copy(text, key, cx);
    app.json.ctx_menu = None;
    cx.notify();
}

// ---------------------------------------------------------------- 渲染辅助

fn type_color(ty: NodeType, th: &Theme) -> u32 {
    match ty {
        NodeType::Object => th.accent,
        NodeType::Array => th.code_func,
        NodeType::String => th.code_string,
        NodeType::Number => th.code_number,
        NodeType::Boolean => th.code_literal,
        NodeType::Null => th.text_3,
    }
}

fn badge(ty: NodeType, th: &Theme) -> impl IntoElement {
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
    let indent_dd = super::dropdown(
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
            let items: Vec<(String, String)> = app.json.candidates.iter().map(|c| (c.path.clone(), c.label())).collect();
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
                for (i, (path, label)) in items.iter().enumerate() {
                    let _ = path;
                    menu = menu.child(
                        ui::menu_item(SharedString::from(format!("json-source-opt-{}", i)), label.clone(), i == sel, &th).on_click(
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
        let raw_copy = app.json.last_seen.clone();
        status = status.child(
            ui::btn(
                "json-copy-all",
                if copied { BtnKind::CopyDone } else { BtnKind::Copy },
                if copied { "已复制 JSON" } else { "复制 JSON" },
                &th,
            )
            .on_click(cx.listener(move |this, _: &ClickEvent, _w, cx| {
                this.copy(&raw_copy, "json-copy-all", cx);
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
        status = status.child(div().flex_1().min_w(px(0.0)).child(super::status_line(&app.json.msg, &th)));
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

// ---------------------------------------------------------------- 树视图渲染

fn render_tree_view(app: &mut App, th: &Theme, weak: &WeakEntity<App>, cx: &mut Context<App>) -> AnyElement {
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
                out.push(build_tree_row(row.clone(), ix, th, &weak_for_list));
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

fn build_tree_row(row: JsonTreeRow, row_index: usize, th: Theme, weak: &WeakEntity<App>) -> AnyElement {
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

// ---------------------------------------------------------------- 表格视图渲染

fn render_table_view(app: &mut App, th: &Theme, weak: &WeakEntity<App>, cx: &mut Context<App>) -> AnyElement {
    let th = *th;
    let _ = cx;
    // 数据源、导出、复制 JSON 都在底部状态栏（同原版）；这里只负责表格本体
    let mut area = div().flex().flex_col().flex_1().min_h(px(0.0)).gap(px(6.0));

    if let Some(err) = app.json.table_error.clone() {
        area = area.child(
            div()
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
                .child(div().text_size(px(13.0)).font_weight(FontWeight::SEMIBOLD).text_color(rgb(th.danger)).child("无法转换为表格"))
                .child(div().text_size(px(12.0)).text_color(rgb(th.text_2)).child(err))
                .child(ui::hint("修正 JSON 文本后切回表格视图会自动刷新。", &th)),
        );
        return area.into_any_element();
    }
    let Some(table) = app.json.table.clone() else {
        area = area.child(
            div()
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
                .child(div().text_size(px(12.5)).text_color(rgb(th.text_2)).child("JSON 文本为空，先在「文本」视图输入或粘贴 JSON")),
        );
        return area.into_any_element();
    };

    let cols: Rc<Vec<String>> = app.json.table_cols.clone();
    let widths: Rc<Vec<f32>> = app.json.table_col_w.clone();
    let rows: Rc<Vec<Vec<String>>> = app.json.table_rows.clone();
    let rownum_w = 46.0f32;
    let total_w: f32 = rownum_w + widths.iter().sum::<f32>() + 16.0;

    // 表头
    let mut header = div()
        .flex()
        .flex_row()
        .items_center()
        .h(px(28.0))
        .flex_none()
        .bg(rgb(th.surface_2))
        .border_b_1()
        .border_color(rgb(th.border))
        .child(
            div()
                .flex()
                .flex_none()
                .items_center()
                .justify_center()
                .w(px(rownum_w))
                .h_full()
                .border_r_1()
                .border_color(rgb(th.border))
                .text_size(px(10.5))
                .text_color(rgb(th.text_3))
                .child("#"),
        );
    for (ci, col) in cols.iter().enumerate() {
        header = header.child(
            div()
                .flex()
                .flex_none()
                .items_center()
                .w(px(widths.get(ci).copied().unwrap_or(120.0)))
                .h_full()
                .px(px(8.0))
                .border_r_1()
                .border_color(rgb(th.border))
                .text_size(px(11.5))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(rgb(th.text_2))
                .whitespace_nowrap()
                .overflow_hidden()
                .child(col.clone()),
        );
    }

    let row_count = rows.len();
    let scroll = app.json.table_scroll.clone();
    let x_scroll = app.json.table_x_scroll.clone();
    let focus = app.json.table_focus;
    let weak_list = weak.clone();
    let widths_list = widths.clone();
    let cols_list = cols.clone();
    let weak_for_rows = weak.clone();
    let table_for_rows = Rc::new(table.clone());
    let rows_for_list = rows.clone();
    let list = uniform_list("json-table-list", row_count, move |range, _w, cx| {
        let mut out: Vec<AnyElement> = Vec::with_capacity(range.len());
        for ix in range {
            if let Some(row) = rows_for_list.get(ix) {
                out.push(build_table_row(
                    ix,
                    row,
                    &cols_list,
                    &widths_list,
                    rownum_w,
                    focus,
                    &table_for_rows,
                    th,
                    &weak_for_rows,
                ));
            }
        }
        let _ = cx;
        out
    })
    .track_scroll(&scroll)
    .w(px(total_w))
    .h_full();

    let body = if row_count == 0 {
        div()
            .flex()
            .flex_1()
            .items_center()
            .justify_center()
            .child(ui::hint("没有数据行", &th))
            .into_any_element()
    } else {
        list.into_any_element()
    };

    let table_content = div()
        .flex()
        .flex_col()
        .w(px(total_w))
        .h_full()
        .child(header)
        .child(div().flex().flex_col().flex_1().min_h(px(0.0)).child(body));

    // 内层：横向滚动。这里用原生 overflow_x_scroll + restrict_scroll_to_axis，而不用
    // overflow_x_scrollbar：后者的水平滚动遮罩会在 capture 阶段把普通鼠标滚轮的纵向增量
    // 转成横向滚动并拦截事件，导致内层列表收不到滚轮、无法上下滚动。
    let scroller = div()
        .id("json-table-x")
        .flex()
        .flex_col()
        .flex_1()
        .min_h(px(0.0))
        .w_full()
        .overflow_x_scroll()
        .restrict_scroll_to_axis()
        .track_scroll(&x_scroll)
        .child(table_content);

    // 外层：圆角/边框/背景，右侧/底部叠加纵向与横向滚动条（视口取外层布局尺寸，
    // 保证内容比视口宽、横向滚动时纵向滑块仍贴在可视区右缘）
    let thumb = rgb(th.scroll);
    let thumb_hover = rgb(th.scroll_hover);
    let thumb_h = rgb(th.scroll);
    let thumb_h_hover = rgb(th.scroll_hover);
    let scroller = div()
        .id("json-table-box")
        .relative()
        .flex()
        .flex_col()
        .flex_1()
        .min_h(px(0.0))
        .overflow_hidden()
        .rounded(px(8.0))
        .bg(rgb(th.input_bg))
        .border_1()
        .border_color(rgb(th.border))
        .child(scroller)
        .child(
            Scrollbar::vertical(&scroll)
                .id("json-table-v-scrollbar")
                .mode(ScrollbarMode::Hover)
                .viewport_from_layout()
                .styles(move |styles| {
                    styles
                        .track(|s| s.bg(transparent_black()).width(px(8.0)))
                        .track_hover(|s| s.bg(transparent_black()).width(px(8.0)))
                        .track_active(|s| s.bg(transparent_black()).width(px(8.0)))
                        .thumb(|s| s.bg(thumb).width(px(4.0)).inset(px(2.0)).radius(px(2.0)).min_length(px(28.0)))
                        .thumb_hover(|s| s.bg(thumb_hover).width(px(5.0)).inset(px(1.5)).radius(px(2.5)))
                        .thumb_active(|s| s.bg(thumb_hover).width(px(5.0)).inset(px(1.5)).radius(px(2.5)))
                }),
        )
        .child(
            Scrollbar::horizontal(&x_scroll)
                .id("json-table-h-scrollbar")
                .mode(ScrollbarMode::Hover)
                .viewport_from_layout()
                .styles(move |styles| {
                    styles
                        .track(|s| s.bg(transparent_black()).width(px(8.0)))
                        .track_hover(|s| s.bg(transparent_black()).width(px(8.0)))
                        .track_active(|s| s.bg(transparent_black()).width(px(8.0)))
                        .thumb(|s| s.bg(thumb_h).width(px(4.0)).inset(px(2.0)).radius(px(2.0)).min_length(px(28.0)))
                        .thumb_hover(|s| s.bg(thumb_h_hover).width(px(5.0)).inset(px(1.5)).radius(px(2.5)))
                        .thumb_active(|s| s.bg(thumb_h_hover).width(px(5.0)).inset(px(1.5)).radius(px(2.5)))
                }),
        );

    let _ = (weak_list, cx);
    area = area.child(scroller);
    area.into_any_element()
}

fn build_table_row(
    row_index: usize,
    row: &[String],
    cols: &Rc<Vec<String>>,
    widths: &Rc<Vec<f32>>,
    rownum_w: f32,
    focus: Option<(usize, usize)>,
    table: &Rc<json_ext::Table>,
    th: Theme,
    weak: &WeakEntity<App>,
) -> AnyElement {
    let weak_num_click = weak.clone();
    let weak_num_rt = weak.clone();
    let weak_num = weak.clone();
    let num_cell = div()
        .id(SharedString::from(format!("jtr-num-{}", row_index)))
        .flex()
        .flex_none()
        .items_center()
        .justify_end()
        .w(px(rownum_w))
        .h_full()
        .pr(px(8.0))
        .pl(px(4.0))
        .bg(rgb(th.surface_2))
        .border_r_1()
        .border_color(rgb(th.border))
        .font_family(ui::MONO_FONT)
        .text_size(px(10.5))
        .text_color(rgb(th.text_3))
        .cursor_pointer()
        .child(format!("{}", row_index + 1))
        .on_click(move |_ev, _w, cx| {
            let _ = weak_num_click.update(cx, |app, cx| {
                // 原版：点行号（单击）直接看这一行的完整 JSON
                open_row_detail(app, cx, row_index);
            });
        })
        .on_mouse_down(MouseButton::Right, move |ev: &gpui::MouseDownEvent, _w, cx| {
            let _ = weak_num_rt.update(cx, |app, cx| {
                app.json.ctx_menu = Some(JsonCtxMenu::Row { at: ev.position, row: row_index });
                cx.notify();
            });
        });
    let _ = weak_num;

    let mut el = div()
        .id(SharedString::from(format!("jtr-trow-{}", row_index)))
        .flex()
        .flex_row()
        .items_center()
        .h(px(28.0))
        .w(px(rownum_w + widths.iter().sum::<f32>() + 16.0))
        .border_b_1()
        .border_color(rgb(th.border))
        .child(num_cell);

    let col_count = cols.len();
    for ci in 0..col_count {
        let cell = row.get(ci).cloned().unwrap_or_default();
        let w = widths.get(ci).copied().unwrap_or(120.0);
        let focused = focus == Some((row_index, ci));
        let text_color = if cell.is_empty() || cell == "null" { th.text_3 } else { th.text };
        let cell_text = cell.clone();
        let weak_c = weak.clone();
        let weak_r = weak.clone();
        let is_last = ci + 1 == col_count;
        el = el.child(
            div()
                .id(SharedString::from(format!("jtr-cell-{}-{}", row_index, ci)))
                .flex()
                .flex_none()
                .items_center()
                .w(px(w))
                .h_full()
                .px(px(8.0))
                .when(!is_last, |d| d.border_r_1().border_color(rgb(th.border)))
                .cursor_pointer()
                .whitespace_nowrap()
                .overflow_hidden()
                .font_family(ui::MONO_FONT)
                .text_size(px(11.5))
                .text_color(rgb(text_color))
                .when(focused, move |d| d.bg(rgb(th.accent_soft)))
                .hover(move |s| s.bg(rgb(th.hover)))
                .child(cell_text)
                .on_click(move |ev, _w, cx| {
                    let dbl = match ev {
                        ClickEvent::Mouse(m) => m.up.click_count >= 2,
                        _ => false,
                    };
                    let _ = weak_c.update(cx, |app, cx| {
                        if dbl {
                            open_cell_detail(app, cx, row_index, ci);
                        } else {
                            app.json.table_focus = Some((row_index, ci));
                            app.json.ctx_menu = None;
                            cx.notify();
                        }
                    });
                })
                .on_mouse_down(MouseButton::Right, move |ev: &gpui::MouseDownEvent, _w, cx| {
                    let _ = weak_r.update(cx, |app, cx| {
                        app.json.ctx_menu = Some(JsonCtxMenu::Cell { at: ev.position, row: row_index, col: ci });
                        cx.notify();
                    });
                }),
        );
    }
    let _ = table;
    el.into_any_element()
}

// ---------------------------------------------------------------- 右键菜单与导出菜单

fn menu_row(id: &str, label: &str, th: &Theme) -> gpui::Stateful<gpui::Div> {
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

fn menu_row_disabled(id: &str, label: &str, th: &Theme) -> gpui::Stateful<gpui::Div> {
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

fn render_ctx_menu(app: &mut App, menu: JsonCtxMenu, th: &Theme, cx: &mut Context<App>) -> AnyElement {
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

