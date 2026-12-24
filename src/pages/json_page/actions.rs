//! 编辑器与文本级操作：实时校验同步、格式化 / 压缩 / 去转义 / 清空、载入文件、视图切换。

use super::*;

/// 交给解析器的文本：勾选「还原 \u」时先把残留的二次 \uXXXX 还原成中文（编辑框内容保持原样，同原版）。
pub fn parsed_source(raw: &str, unicode: bool) -> String {
    if unicode { json_ext::decode_unicode_escapes(raw) } else { raw.to_string() }
}

pub fn indent_unit(idx: usize) -> &'static str {
    match idx {
        1 => "    ",
        2 => "\t",
        _ => "  ",
    }
}

pub fn current_text(app: &App, cx: &mut Context<App>) -> String {
    app.json.editor.read(cx).text().to_string()
}

pub fn update_cursor(app: &mut App, text: &str, cx: &mut Context<App>) {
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
pub fn sync_now(app: &mut App, cx: &mut Context<App>) {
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

pub fn clear_table(app: &mut App) {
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

pub fn apply_rewrite(app: &mut App, window: &mut Window, cx: &mut Context<App>, new_text: String, status: &'static str, info: Option<&str>) {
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

pub fn do_format(app: &mut App, window: &mut Window, cx: &mut Context<App>) {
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

pub fn do_minify(app: &mut App, window: &mut Window, cx: &mut Context<App>) {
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
pub fn do_unescape(app: &mut App, window: &mut Window, cx: &mut Context<App>) {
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

pub fn do_clear(app: &mut App, window: &mut Window, cx: &mut Context<App>) {
    let ed = app.json.editor.clone();
    ed.update(cx, |st, cx| st.replace_all("", window, cx));
    app.json.live_token = app.json.live_token.wrapping_add(1);
    app.json.ctx_menu = None;
    app.json.export_open = false;
    sync_now(app, cx);
    cx.notify();
}

pub fn load_text(app: &mut App, window: &mut Window, cx: &mut Context<App>, new_text: String, info: &str) {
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

pub fn load_file(app: &mut App, window: &mut Window, cx: &mut Context<App>, path: PathBuf) {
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

pub fn switch_view(app: &mut App, window: &mut Window, cx: &mut Context<App>, mode: usize) {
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
