//! 查找条：三种视图各自的匹配计算、跳转与上 / 下一个切换。

use super::*;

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

pub fn match_count(app: &App) -> usize {
    match app.json.mode {
        0 => app.json.text_matches.len(),
        1 => app.json.node_matches.len(),
        2 => app.json.cell_matches.len(),
        _ => 0,
    }
}

pub fn recompute_matches(app: &mut App, _cx: &mut Context<App>) {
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

pub fn jump_to_match(app: &mut App, cx: &mut Context<App>) {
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

pub fn step_match(app: &mut App, cx: &mut Context<App>, delta: i32) {
    let count = match_count(app) as i32;
    if count <= 0 {
        return;
    }
    let cur = app.json.find_index.max(0);
    app.json.find_index = (cur + delta).rem_euclid(count);
    jump_to_match(app, cx);
}

pub fn close_find(app: &mut App, window: &mut Window, cx: &mut Context<App>) {
    app.json.find_open = false;
    if app.json.mode == 0 {
        let ed = app.json.editor.clone();
        ed.update(cx, |st, cx| st.focus(window, cx));
    } else {
        window.focus(&app.json.focus, cx);
    }
    cx.notify();
}

pub fn open_find(app: &mut App, window: &mut Window, cx: &mut Context<App>) {
    app.json.find_open = true;
    app.json.export_open = false;
    app.json.ctx_menu = None;
    let inp = app.json.find_input.clone();
    inp.update(cx, |ta, cx| ta.focus(window, cx));
    cx.notify();
}
