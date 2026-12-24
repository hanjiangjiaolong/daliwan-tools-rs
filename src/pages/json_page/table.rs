//! 表格视图：表格数据重建、列宽计算、数据源切换、导出 CSV / Excel、虚拟列表渲染。

use super::*;

// ---------------------------------------------------------------- 表格视图数据

pub fn rebuild_table(app: &mut App, keep_source: bool) {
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

pub fn display_width(s: &str) -> usize {
    s.chars().map(|c| if (c as u32) > 0x2E80 { 2 } else { 1 }).sum::<usize>().min(80)
}

pub fn sync_table_cache(app: &mut App) {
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

pub fn choose_source(app: &mut App, cx: &mut Context<App>, idx: usize) {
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

pub fn row_json_text(app: &App, row: usize) -> Option<String> {
    let root = app.json.table_doc.as_ref()?;
    let cand: Option<&Candidate> = if app.json.chosen >= 0 { app.json.candidates.get(app.json.chosen as usize) } else { None };
    json_ext::row_json(root, cand, row)
}

pub fn open_cell_detail(app: &mut App, cx: &mut Context<App>, row: usize, col: usize) {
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
pub fn open_row_detail(app: &mut App, cx: &mut Context<App>, row: usize) {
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

pub fn export_table(app: &mut App, window: &mut Window, cx: &mut Context<App>, xlsx: bool) {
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

// ---------------------------------------------------------------- 表格视图渲染

pub fn render_table_view(app: &mut App, th: &Theme, weak: &WeakEntity<App>, cx: &mut Context<App>) -> AnyElement {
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
    if app.json.table.is_none() {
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
    }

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

pub fn build_table_row(
    row_index: usize,
    row: &[String],
    cols: &Rc<Vec<String>>,
    widths: &Rc<Vec<f32>>,
    rownum_w: f32,
    focus: Option<(usize, usize)>,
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
    el.into_any_element()
}
