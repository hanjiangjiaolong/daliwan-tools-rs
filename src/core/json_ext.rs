//! JSON 工具页的树视图、查找、文档删除、表格转换与导出（对应原 JavaFX 版 JsonTreeBuilder / JsonSearch / JsonDocument / JsonTable / UnicodeEscape）。

use super::json_tool::{quote, write_with_indent, JsonError, JsonValue};
use std::path::Path;

pub const MAX_NODES: usize = 200_000;
pub const DEFAULT_MAX_ROWS: usize = 5000;
pub const DEFAULT_MAX_COLUMNS: usize = 200;
pub const VALUE_COLUMN: &str = "value";
const MAX_CANDIDATES: usize = 300;
const COLUMN_SAMPLE: usize = 100;
const PREVIEW_LIMIT: usize = 90;

// ---------------------------------------------------------------- 树节点

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum NodeType {
    Object,
    Array,
    String,
    Number,
    Boolean,
    Null,
}

impl NodeType {
    pub fn label(self) -> &'static str {
        match self {
            NodeType::Object => "对象",
            NodeType::Array => "数组",
            NodeType::String => "字符串",
            NodeType::Number => "数字",
            NodeType::Boolean => "布尔",
            NodeType::Null => "空值",
        }
    }
    pub fn is_container(self) -> bool {
        matches!(self, NodeType::Object | NodeType::Array)
    }
    /// 样式标识（供页面按类型着色）
    pub fn key(self) -> &'static str {
        match self {
            NodeType::Object => "object",
            NodeType::Array => "array",
            NodeType::String => "string",
            NodeType::Number => "number",
            NodeType::Boolean => "boolean",
            NodeType::Null => "null",
        }
    }
}

#[derive(Clone, Debug)]
pub struct TreeNode {
    pub key: String,
    pub path: String,
    pub ty: NodeType,
    pub preview: String,
    /// 未截断、未去引号的原始文本，供「复制值」使用。
    pub raw: String,
    /// 从根到本节点的下标路径（根为空）。
    pub segments: Vec<usize>,
    pub children: Vec<TreeNode>,
}

impl TreeNode {
    /// 复制用的完整值：字符串去掉首尾双引号并还原转义，其余原样。
    pub fn value(&self) -> String {
        if self.ty != NodeType::String {
            return self.raw.clone();
        }
        let t = &self.raw;
        let inner = if t.len() >= 2 && t.starts_with('"') && t.ends_with('"') {
            &t[1..t.len() - 1]
        } else {
            t.as_str()
        };
        unescape_preview(inner)
    }
    pub fn has_name(&self) -> bool {
        !self.key.is_empty() && !self.key.starts_with('[') && self.key != "根节点"
    }
    pub fn is_root(&self) -> bool {
        self.segments.is_empty()
    }
    pub fn has_children(&self) -> bool {
        !self.children.is_empty()
    }
    pub fn child_count(&self) -> usize {
        self.children.len()
    }
}

fn unescape_preview(text: &str) -> String {
    if !text.contains('\\') {
        return text.to_string();
    }
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c != '\\' || i + 1 >= chars.len() {
            out.push(c);
            i += 1;
            continue;
        }
        i += 1;
        let next = chars[i];
        i += 1;
        match next {
            'n' => out.push('\n'),
            't' => out.push('\t'),
            'r' => out.push('\r'),
            'b' => out.push('\u{08}'),
            'f' => out.push('\u{0c}'),
            'u' => {
                if i + 4 <= chars.len() && chars[i..i + 4].iter().all(|c| c.is_ascii_hexdigit()) {
                    let hexs: String = chars[i..i + 4].iter().collect();
                    if let Ok(v) = u16::from_str_radix(&hexs, 16) {
                        out.push(char::from_u32(v as u32).unwrap_or('\u{FFFD}'));
                        i += 4;
                        continue;
                    }
                }
                out.push('\\');
                out.push('u');
            }
            other => out.push(other),
        }
    }
    out
}

fn is_ident(s: &str) -> bool {
    let mut chars = s.chars();
    match chars.next() {
        Some(c) if c.is_ascii_alphabetic() || c == '_' || c == '$' => {}
        _ => return false,
    }
    chars.all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '$')
}

/// 拼一段给人看的字段路径，如 `data.list`、`data['odd key']`。
pub fn join_path(parent: &str, field: &str) -> String {
    if is_ident(field) {
        if parent.is_empty() {
            field.to_string()
        } else if parent.ends_with(']') {
            format!("{}.{}", parent, field)
        } else {
            format!("{}.{}", parent, field)
        }
    } else {
        let seg = format!("['{}']", field.replace('\'', "\\'"));
        if parent.is_empty() {
            seg
        } else if seg.starts_with('[') {
            format!("{}{}", parent, seg)
        } else {
            format!("{}.{}", parent, seg)
        }
    }
}

fn truncate_preview(text: &str) -> String {
    let single: String = text.replace('\n', "\\n").replace('\r', "");
    if single.chars().count() <= PREVIEW_LIMIT {
        single
    } else {
        let cut: String = single.chars().take(PREVIEW_LIMIT).collect();
        format!("{}…", cut)
    }
}

fn to_tree_node(v: &JsonValue, key: String, path: String, segments: Vec<usize>, counter: &mut usize) -> Result<TreeNode, JsonError> {
    *counter += 1;
    if *counter > MAX_NODES {
        return Err(JsonError { message: format!("节点数量超过 {}，请使用较小的 JSON", MAX_NODES), line: 1, col: 1 });
    }
    match v {
        JsonValue::Object(entries) => {
            let mut children = Vec::with_capacity(entries.len());
            for (i, (k, val)) in entries.iter().enumerate() {
                let mut s = segments.clone();
                s.push(i);
                children.push(to_tree_node(val, k.clone(), join_path(&path, k), s, counter)?);
            }
            let preview = if children.is_empty() { "（空）".to_string() } else { format!("{} 个字段", children.len()) };
            Ok(TreeNode { key, path, ty: NodeType::Object, raw: preview.clone(), preview, segments, children })
        }
        JsonValue::Array(items) => {
            let mut children = Vec::with_capacity(items.len());
            for (i, val) in items.iter().enumerate() {
                let mut s = segments.clone();
                s.push(i);
                children.push(to_tree_node(val, format!("[{}]", i), format!("{}[{}]", path, i), s, counter)?);
            }
            let preview = if children.is_empty() { "（空）".to_string() } else { format!("{} 个元素", children.len()) };
            Ok(TreeNode { key, path, ty: NodeType::Array, raw: preview.clone(), preview, segments, children })
        }
        JsonValue::String(s) => {
            let raw = format!("\"{}\"", s);
            Ok(TreeNode { key, path, ty: NodeType::String, preview: truncate_preview(&raw), raw, segments, children: Vec::new() })
        }
        JsonValue::Number(n) => Ok(TreeNode { key, path, ty: NodeType::Number, preview: truncate_preview(n), raw: n.clone(), segments, children: Vec::new() }),
        JsonValue::Bool(b) => {
            let raw = if *b { "true".to_string() } else { "false".to_string() };
            Ok(TreeNode { key, path, ty: NodeType::Boolean, preview: raw.clone(), raw, segments, children: Vec::new() })
        }
        JsonValue::Null => Ok(TreeNode { key, path, ty: NodeType::Null, preview: "null".into(), raw: "null".into(), segments, children: Vec::new() }),
    }
}

#[derive(Clone, Debug)]
pub struct TreeData {
    pub root: TreeNode,
    pub node_count: usize,
    pub max_depth: usize,
}

fn depth_of(node: &TreeNode) -> usize {
    let mut deepest = 1;
    for c in &node.children {
        deepest = deepest.max(1 + depth_of(c));
    }
    deepest
}

/// 解析 JSON 文本并构建展示用的树（根节点 path 为 `$`）。
pub fn build_tree(text: &str) -> Result<TreeData, JsonError> {
    let v = super::json_tool::parse(text)?;
    let mut counter = 0usize;
    let root = to_tree_node(&v, "根节点".into(), "$".into(), Vec::new(), &mut counter)?;
    let max_depth = depth_of(&root);
    Ok(TreeData { root, node_count: counter, max_depth })
}

/// 按位置路径取树节点。
pub fn tree_node_at<'a>(root: &'a TreeNode, segments: &[usize]) -> Option<&'a TreeNode> {
    let mut cur = root;
    for &i in segments {
        cur = cur.children.get(i)?;
    }
    Some(cur)
}

// ---------------------------------------------------------------- 查找

/// 在文本里找出所有不重叠的出现位置（UTF-8 字节区间），大小写可选。
/// 文本视图已改用编辑器内置搜索会话着色，本函数目前仅保留作单测与备用实现。
#[allow(dead_code)]
pub fn find_all(text: &str, query: &str, case_sensitive: bool) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    if query.is_empty() || query.len() > text.len() {
        return out;
    }
    if case_sensitive {
        let mut from = 0usize;
        while let Some(pos) = text[from..].find(query) {
            let s = from + pos;
            let e = s + query.len();
            out.push((s, e));
            from = e;
        }
        return out;
    }
    // 大小写不敏感：逐字符小写并记录每个小写字节对应的原文起点
    let mut lower = String::new();
    let mut map: Vec<usize> = Vec::with_capacity(text.len());
    for (bi, ch) in text.char_indices() {
        for lc in ch.to_lowercase() {
            lower.push(lc);
            for _ in 0..lc.len_utf8() {
                map.push(bi);
            }
        }
    }
    let qlower = query.to_lowercase();
    if qlower.is_empty() {
        return out;
    }
    let mut from = 0usize;
    while from <= lower.len() {
        let Some(pos) = lower[from..].find(&qlower) else { break };
        let s = from + pos;
        let e = s + qlower.len();
        let os = map.get(s).copied().unwrap_or(0);
        let oe = if e < map.len() { map[e] } else { text.len() };
        if oe > os {
            out.push((os, oe));
        }
        from = e;
    }
    out
}

fn contains_query(text: &str, query: &str, case_sensitive: bool) -> bool {
    if query.is_empty() {
        return false;
    }
    if case_sensitive {
        text.contains(query)
    } else {
        text.to_lowercase().contains(&query.to_lowercase())
    }
}

fn collect_nodes(node: &TreeNode, query: &str, case_sensitive: bool, out: &mut Vec<Vec<usize>>) {
    let hit = contains_query(&node.key, query, case_sensitive)
        || (!node.ty.is_container() && contains_query(&node.value(), query, case_sensitive));
    if hit {
        out.push(node.segments.clone());
    }
    for c in &node.children {
        collect_nodes(c, query, case_sensitive, out);
    }
}

/// 在树里找出所有命中的节点（先序遍历），返回各节点的 segments。
pub fn find_nodes(root: &TreeNode, query: &str, case_sensitive: bool) -> Vec<Vec<usize>> {
    let mut out = Vec::new();
    if query.is_empty() {
        return out;
    }
    collect_nodes(root, query, case_sensitive, &mut out);
    out
}

// ---------------------------------------------------------------- 文档修改

pub fn value_node_at<'a>(root: &'a JsonValue, segments: &[usize]) -> Option<&'a JsonValue> {
    let mut cur = root;
    for &i in segments {
        cur = match cur {
            JsonValue::Array(a) => a.get(i)?,
            JsonValue::Object(o) => &o.get(i)?.1,
            _ => return None,
        };
    }
    Some(cur)
}

/// 按下标路径删除节点（根节点不可删）。
pub fn remove_at(root: &mut JsonValue, segments: &[usize]) -> bool {
    let Some((&last, parent_path)) = segments.split_last() else {
        return false;
    };
    let mut cur = root;
    for &i in parent_path {
        cur = match cur {
            JsonValue::Array(a) => match a.get_mut(i) {
                Some(v) => v,
                None => return false,
            },
            JsonValue::Object(o) => match o.get_mut(i) {
                Some((_, v)) => v,
                None => return false,
            },
            _ => return false,
        };
    }
    match cur {
        JsonValue::Array(a) if last < a.len() => {
            a.remove(last);
            true
        }
        JsonValue::Object(o) if last < o.len() => {
            o.remove(last);
            true
        }
        _ => false,
    }
}

/// 从已有文本里猜缩进单位，避免删一个节点就把 4 空格的文件重排成 2 空格。
pub fn detect_indent(text: &str, fallback: &str) -> String {
    for line in text.split('\n').skip(1) {
        let trimmed = line.trim_start_matches([' ', '\t']);
        if trimmed.trim().is_empty() {
            continue;
        }
        let lead: String = line.chars().take_while(|c| *c == ' ' || *c == '\t').collect();
        if lead.starts_with('\t') {
            return "\t".to_string();
        }
        return if lead.len() >= 4 { "    ".to_string() } else { "  ".to_string() };
    }
    fallback.to_string()
}

/// 把文本里二次转义的 `\\uXXXX` 还原为字符（单层的 `\uXXXX` 留给解析器）。
pub fn decode_unicode_escapes(text: &str) -> String {
    if !text.contains('\\') {
        return text.to_string();
    }
    let chars: Vec<char> = text.chars().collect();
    let n = chars.len();
    let mut out = String::with_capacity(text.len());
    let mut pending: Vec<u16> = Vec::new();
    let flush = |pending: &mut Vec<u16>, out: &mut String| {
        if !pending.is_empty() {
            out.push_str(&String::from_utf16_lossy(pending));
            pending.clear();
        }
    };
    let is_hex = |c: char| c.is_ascii_hexdigit();
    let mut i = 0usize;
    while i < n {
        let matched = i + 6 < n
            && chars[i] == '\\'
            && chars[i + 1] == '\\'
            && (chars[i + 2] == 'u' || chars[i + 2] == 'U')
            && is_hex(chars[i + 3])
            && is_hex(chars[i + 4])
            && is_hex(chars[i + 5])
            && is_hex(chars[i + 6]);
        if matched {
            let hexs: String = chars[i + 3..i + 7].iter().collect();
            if let Ok(u) = u16::from_str_radix(&hexs, 16) {
                pending.push(u);
                i += 7;
                continue;
            }
        }
        flush(&mut pending, &mut out);
        out.push(chars[i]);
        i += 1;
    }
    flush(&mut pending, &mut out);
    out
}

// ---------------------------------------------------------------- 表格

#[derive(Clone, Debug, PartialEq)]
pub struct Candidate {
    pub path: String,
    pub segments: Vec<usize>,
    pub rows: usize,
    pub columns: usize,
    pub object_array: bool,
}

impl Candidate {
    /// 下拉里显示的一行，如 `data.list · 3 行 × 7 列`。
    pub fn label(&self) -> String {
        let where_ = if self.path.is_empty() { "顶层" } else { &self.path };
        format!("{} · {} 行 × {} 列", where_, self.rows, self.columns)
    }
}

#[derive(Clone, Debug, Default)]
pub struct Table {
    pub columns: Vec<String>,
    pub rows: Vec<Vec<String>>,
    pub total_rows: usize,
    pub truncated_rows: bool,
    pub truncated_columns: bool,
}

impl Table {
    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }
}

#[derive(Clone, Debug)]
pub struct AutoResult {
    pub table: Table,
    pub candidates: Vec<Candidate>,
    pub chosen: i32,
}

impl AutoResult {
    pub fn selected(&self) -> Option<&Candidate> {
        if self.chosen < 0 {
            None
        } else {
            self.candidates.get(self.chosen as usize)
        }
    }
    pub fn source_path(&self) -> String {
        self.selected().map(|c| c.path.clone()).unwrap_or_default()
    }
}

fn cell_text(v: &JsonValue) -> String {
    match v {
        JsonValue::Null => "null".to_string(),
        JsonValue::String(s) => s.clone(),
        other => other.compact(),
    }
}

/// 顶层值 → 二维表（顶层数组逐项成行；顶层对象当一行）。
pub fn table_of_value(v: &JsonValue, max_rows: usize, max_columns: usize) -> Result<Table, JsonError> {
    let mut columns: Vec<String> = Vec::new();
    let mut records: Vec<Vec<(String, String)>> = Vec::new();
    let mut total = 0usize;
    let mut truncated_rows = false;
    let mut truncated_columns = false;

    let mut add_object = |entries: &[(String, JsonValue)], columns: &mut Vec<String>, records: &mut Vec<Vec<(String, String)>>, truncated_columns: &mut bool| {
        let mut record: Vec<(String, String)> = Vec::new();
        for (k, val) in entries {
            if columns.iter().any(|c| c == k) {
                record.push((k.clone(), cell_text(val)));
            } else if columns.len() < max_columns {
                columns.push(k.clone());
                record.push((k.clone(), cell_text(val)));
            } else {
                *truncated_columns = true;
            }
        }
        records.push(record);
    };

    match v {
        JsonValue::Array(items) => {
            for item in items {
                total += 1;
                if records.len() >= max_rows {
                    truncated_rows = true;
                    continue;
                }
                match item {
                    JsonValue::Object(entries) => {
                        add_object(entries, &mut columns, &mut records, &mut truncated_columns);
                    }
                    other => {
                        if !columns.iter().any(|c| c == VALUE_COLUMN) {
                            if columns.len() < max_columns {
                                columns.push(VALUE_COLUMN.to_string());
                            } else {
                                truncated_columns = true;
                            }
                        }
                        records.push(vec![(VALUE_COLUMN.to_string(), cell_text(other))]);
                    }
                }
            }
        }
        JsonValue::Object(entries) => {
            total = 1;
            add_object(entries, &mut columns, &mut records, &mut truncated_columns);
        }
        JsonValue::Null => {
            return Err(JsonError { message: "顶层是 null，没有可以列出的内容".into(), line: 1, col: 1 });
        }
        _ => {
            return Err(JsonError { message: "顶层需要是数组或对象，当前是一个标量".into(), line: 1, col: 1 });
        }
    }

    let rows: Vec<Vec<String>> = records
        .into_iter()
        .map(|rec| {
            columns
                .iter()
                .map(|col| rec.iter().find(|(k, _)| k == col).map(|(_, v)| v.clone()).unwrap_or_default())
                .collect()
        })
        .collect();
    Ok(Table { columns, rows, total_rows: total, truncated_rows, truncated_columns })
}

struct Scored {
    cand: Candidate,
    depth: usize,
}

fn evaluate_candidate(node: &JsonValue, path: &str, segments: &[usize]) -> Candidate {
    let items = match node {
        JsonValue::Array(a) => a,
        _ => return Candidate { path: path.to_string(), segments: segments.to_vec(), rows: 0, columns: 1, object_array: false },
    };
    let rows = items.len();
    let mut objects = 0usize;
    let mut keys: Vec<String> = Vec::new();
    let sample = rows.min(COLUMN_SAMPLE);
    for item in items.iter().take(sample) {
        if let JsonValue::Object(entries) = item {
            objects += 1;
            for (k, _) in entries {
                if !keys.iter().any(|x| x == k) {
                    keys.push(k.clone());
                }
            }
        }
    }
    let object_array = objects > 0;
    Candidate {
        path: path.to_string(),
        segments: segments.to_vec(),
        rows,
        columns: if object_array { keys.len() } else { 1 },
        object_array,
    }
}

fn collect_candidates(node: &JsonValue, path: &str, segments: &[usize], depth: usize, out: &mut Vec<Scored>) {
    if out.len() >= MAX_CANDIDATES {
        return;
    }
    match node {
        JsonValue::Array(_) => {
            out.push(Scored { cand: evaluate_candidate(node, path, segments), depth });
        }
        JsonValue::Object(entries) => {
            for (i, (k, val)) in entries.iter().enumerate() {
                let mut s = segments.to_vec();
                s.push(i);
                collect_candidates(val, &join_path(path, k), &s, depth + 1, out);
            }
        }
        _ => {}
    }
}

/// 自动寻找最像表格的数据：顶层数组直接用；否则沿对象链向下找数组，对象数组优先、列多优先、行多优先、层级浅优先。
pub fn build_auto(root: &JsonValue, max_rows: usize, max_columns: usize) -> Result<AutoResult, JsonError> {
    let mut found: Vec<Scored> = Vec::new();
    collect_candidates(root, "", &[], 0, &mut found);
    if found.is_empty() {
        let table = table_of_value(root, max_rows, max_columns)?;
        return Ok(AutoResult { table, candidates: Vec::new(), chosen: -1 });
    }
    found.sort_by(|a, b| {
        (!a.cand.object_array)
            .cmp(&(!b.cand.object_array))
            .then_with(|| b.cand.columns.cmp(&a.cand.columns))
            .then_with(|| b.cand.rows.cmp(&a.cand.rows))
            .then_with(|| a.depth.cmp(&b.depth))
            .then_with(|| a.cand.path.cmp(&b.cand.path))
    });
    let candidates: Vec<Candidate> = found.into_iter().map(|s| s.cand).collect();
    let first = candidates[0].clone();
    let node = value_node_at(root, &first.segments).cloned().unwrap_or(JsonValue::Null);
    let table = table_of_value(&node, max_rows, max_columns)?;
    Ok(AutoResult { table, candidates, chosen: 0 })
}

/// 按候选数据源切换表格。
pub fn build_at(root: &JsonValue, candidate: &Candidate, max_rows: usize, max_columns: usize) -> Result<Table, JsonError> {
    match value_node_at(root, &candidate.segments) {
        Some(JsonValue::Array(_)) => {}
        _ => return Err(JsonError { message: "这个位置已经不是数组了，请重新解析".into(), line: 1, col: 1 }),
    }
    let node = value_node_at(root, &candidate.segments).unwrap().clone();
    table_of_value(&node, max_rows, max_columns)
}

/// 第 index 行（0 起）对应的整行 JSON（按 2 空格缩进）。`candidate` 为 None 表示顶层对象当一行。
pub fn row_json(root: &JsonValue, candidate: Option<&Candidate>, index: usize) -> Option<String> {
    let node: &JsonValue = match candidate {
        None => {
            if index == 0 {
                root
            } else {
                return None;
            }
        }
        Some(c) => {
            let arr = value_node_at(root, &c.segments)?;
            match arr {
                JsonValue::Array(a) => a.get(index)?,
                _ => return None,
            }
        }
    };
    Some(write_with_indent(node, Some("  ")))
}

/// RFC 4180 CSV 文本（不含 BOM，写文件时再加）。
pub fn to_csv(table: &Table) -> String {
    let mut out = String::new();
    let mut push_row = |cells: &[String]| {
        for (i, cell) in cells.iter().enumerate() {
            if i > 0 {
                out.push(',');
            }
            let needs_quote = cell.contains(',') || cell.contains('"') || cell.contains('\n') || cell.contains('\r');
            if needs_quote {
                out.push('"');
                out.push_str(&cell.replace('"', "\"\""));
                out.push('"');
            } else {
                out.push_str(cell);
            }
        }
        out.push_str("\r\n");
    };
    push_row(&table.columns);
    for row in &table.rows {
        push_row(row);
    }
    out
}

/// 安全的工作表名：去掉非法字符并截断到 31 字符。
pub fn safe_sheet_name(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .map(|c| if matches!(c, '[' | ']' | ':' | '*' | '?' | '/' | '\\') { '_' } else { c })
        .collect();
    let trimmed = cleaned.trim_matches('\'').trim();
    let cut: String = trimmed.chars().take(31).collect();
    if cut.is_empty() { "数据".to_string() } else { cut }
}

/// 导出文件名字建议：取数据源路径最后一段（`data.list` → `list`）。
pub fn export_base_name(source_path: &str) -> String {
    if source_path.is_empty() {
        return "table".to_string();
    }
    let last = source_path.rsplit('.').next().unwrap_or(source_path);
    let cleaned: String = last
        .chars()
        .map(|c| if matches!(c, '\\' | '/' | ':' | '*' | '?' | '"' | '<' | '>' | '|' | '[' | ']') { '_' } else { c })
        .collect();
    let t = cleaned.trim().to_string();
    if t.is_empty() { "table".to_string() } else { t }
}

// ---------------------------------------------------------------- XLSX 导出

fn xml_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            c if (c as u32) < 0x20 && c != '\n' && c != '\r' && c != '\t' => {}
            c => out.push(c),
        }
    }
    out
}

fn col_name(mut idx: usize) -> String {
    // 0 -> A, 25 -> Z, 26 -> AA
    let mut buf = Vec::new();
    loop {
        buf.push(b'A' + (idx % 26) as u8);
        if idx < 26 {
            break;
        }
        idx = idx / 26 - 1;
    }
    buf.reverse();
    String::from_utf8(buf).unwrap()
}

/// 能放进 15 位有效数字的数值写成数值，其余（长 ID、前导 0 等）写文本。
fn as_excel_number(s: &str) -> Option<&str> {
    let t = s.trim();
    if t.is_empty() || t.len() != s.len() {
        return None;
    }
    let digits_only = |x: &str| {
        let x = x.strip_prefix('-').unwrap_or(x);
        !x.is_empty() && x.chars().all(|c| c.is_ascii_digit())
    };
    if digits_only(t) && t.len() <= 15 {
        // 前导 0 的编号保留为文本
        let body = t.strip_prefix('-').unwrap_or(t);
        if body.len() > 1 && body.starts_with('0') {
            return None;
        }
        return Some(t);
    }
    if t.parse::<f64>().ok().filter(|v| v.is_finite()).is_some() {
        let sig: String = t.chars().filter(|c| c.is_ascii_digit()).collect();
        let trimmed = sig.trim_start_matches('0');
        if trimmed.len() <= 15 && (t.contains('.') || t.contains('e') || t.contains('E')) {
            return Some(t);
        }
    }
    None
}

fn sheet_xml(columns: &[String], rows: &[Vec<String>]) -> String {
    let mut xml = String::new();
    xml.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n");
    xml.push_str("<worksheet xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\"><sheetData>");
    let mut write_row = |r: usize, cells: &[String], header: bool, xml: &mut String| {
        xml.push_str(&format!("<row r=\"{}\">", r + 1));
        for (ci, cell) in cells.iter().enumerate() {
            let r = format!("{}{}", col_name(ci), r + 1);
            if header {
                xml.push_str(&format!("<c r=\"{}\" s=\"1\" t=\"inlineStr\"><is><t xml:space=\"preserve\">{}</t></is></c>", r, xml_escape(cell)));
            } else if let Some(num) = as_excel_number(cell) {
                xml.push_str(&format!("<c r=\"{}\"><v>{}</v></c>", r, num));
            } else {
                xml.push_str(&format!("<c r=\"{}\" t=\"inlineStr\"><is><t xml:space=\"preserve\">{}</t></is></c>", r, xml_escape(cell)));
            }
        }
        xml.push_str("</row>");
    };
    write_row(0, columns, true, &mut xml);
    for (i, row) in rows.iter().enumerate() {
        write_row(i + 1, row, false, &mut xml);
    }
    xml.push_str("</sheetData></worksheet>");
    xml
}

fn crc32(data: &[u8]) -> u32 {
    let mut table = [0u32; 256];
    for i in 0..256u32 {
        let mut c = i;
        for _ in 0..8 {
            c = if c & 1 != 0 { 0xEDB88320 ^ (c >> 1) } else { c >> 1 };
        }
        table[i as usize] = c;
    }
    let mut crc = 0xFFFFFFFFu32;
    for &b in data {
        crc = table[((crc ^ b as u32) & 0xFF) as usize] ^ (crc >> 8);
    }
    crc ^ 0xFFFFFFFF
}

/// 极简 ZIP 写入（store 方式，不压缩），足够生成合法的 .xlsx（本质是 zip 包）。
fn write_zip(entries: &[(&str, Vec<u8>)]) -> Vec<u8> {
    let mut out: Vec<u8> = Vec::new();
    let mut central: Vec<u8> = Vec::new();
    let mut offsets: Vec<u32> = Vec::new();
    // 固定时间 2026-01-01 00:00:00
    let dos_time: u16 = 0;
    let dos_date: u16 = ((2026 - 1980) << 9) | (1 << 5) | 1;
    for (name, data) in entries {
        let off = out.len() as u32;
        offsets.push(off);
        let crc = crc32(data);
        let name_bytes = name.as_bytes();
        out.extend_from_slice(&0x04034b50u32.to_le_bytes());
        out.extend_from_slice(&20u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes()); // method: store
        out.extend_from_slice(&dos_time.to_le_bytes());
        out.extend_from_slice(&dos_date.to_le_bytes());
        out.extend_from_slice(&crc.to_le_bytes());
        out.extend_from_slice(&(data.len() as u32).to_le_bytes());
        out.extend_from_slice(&(data.len() as u32).to_le_bytes());
        out.extend_from_slice(&(name_bytes.len() as u16).to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(name_bytes);
        out.extend_from_slice(data);
    }
    let cd_start = out.len() as u32;
    for (i, (name, data)) in entries.iter().enumerate() {
        let name_bytes = name.as_bytes();
        let crc = crc32(data);
        central.extend_from_slice(&0x02014b50u32.to_le_bytes());
        central.extend_from_slice(&20u16.to_le_bytes());
        central.extend_from_slice(&20u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&dos_time.to_le_bytes());
        central.extend_from_slice(&dos_date.to_le_bytes());
        central.extend_from_slice(&crc.to_le_bytes());
        central.extend_from_slice(&(data.len() as u32).to_le_bytes());
        central.extend_from_slice(&(data.len() as u32).to_le_bytes());
        central.extend_from_slice(&(name_bytes.len() as u16).to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u32.to_le_bytes());
        central.extend_from_slice(&offsets[i].to_le_bytes());
        central.extend_from_slice(name_bytes);
    }
    let cd_size = central.len() as u32;
    out.extend_from_slice(&central);
    out.extend_from_slice(&0x06054b50u32.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&(entries.len() as u16).to_le_bytes());
    out.extend_from_slice(&(entries.len() as u16).to_le_bytes());
    out.extend_from_slice(&cd_size.to_le_bytes());
    out.extend_from_slice(&cd_start.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out
}

pub fn write_xlsx(path: &Path, sheet_name: &str, table: &Table) -> Result<(), String> {
    let sheet = safe_sheet_name(sheet_name);
    let sheet_esc = xml_escape(&sheet);
    let content_types = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">
<Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>
<Default Extension="xml" ContentType="application/xml"/>
<Override PartName="/xl/workbook.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml"/>
<Override PartName="/xl/worksheets/sheet1.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/>
<Override PartName="/xl/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.styles+xml"/>
</Types>"#
        .to_string();
    let rels = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
<Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="xl/workbook.xml"/>
</Relationships>"#
        .to_string();
    let workbook = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">
<sheets><sheet name="{}" sheetId="1" r:id="rId1"/></sheets></workbook>"#,
        sheet_esc
    );
    let workbook_rels = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
<Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet1.xml"/>
<Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles" Target="styles.xml"/>
</Relationships>"#
        .to_string();
    let styles = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<styleSheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">
<fonts count="2"><font><sz val="11"/><name val="Calibri"/></font><font><b/><sz val="11"/><name val="Calibri"/></font></fonts>
<fills count="2"><fill><patternFill patternType="none"/></fill><fill><patternFill patternType="gray125"/></fill></fills>
<borders count="1"><border><left/><right/><top/><bottom/><diagonal/></border></borders>
<cellStyleXfs count="1"><xf numFmtId="0" fontId="0" fillId="0" borderId="0"/></cellStyleXfs>
<cellXfs count="2"><xf numFmtId="0" fontId="0" fillId="0" borderId="0" xfId="0"/><xf numFmtId="0" fontId="1" fillId="0" borderId="0" xfId="0" applyFont="1"/></cellXfs>
</styleSheet>"#
        .to_string();
    // 列宽：按内容估算（中文按 2 宽），8~60 字符
    let mut widths: Vec<usize> = table.columns.iter().map(|c| c.chars().map(|ch| if ch as u32 > 0x2E80 { 2 } else { 1 }).sum()).collect();
    for row in &table.rows {
        for (i, cell) in row.iter().enumerate() {
            if i < widths.len() {
                let w: usize = cell.chars().map(|ch| if ch as u32 > 0x2E80 { 2 } else { 1 }).sum();
                if w > widths[i] {
                    widths[i] = w;
                }
            }
        }
    }
    let cols_xml: String = widths
        .iter()
        .enumerate()
        .map(|(i, w)| {
            let chars = (*w + 2).max(8).min(60);
            format!("<col min=\"{}\" max=\"{}\" width=\"{}\" customWidth=\"1\"/>", i + 1, i + 1, chars)
        })
        .collect();
    let mut sheet = sheet_xml(&table.columns, &table.rows);
    if !cols_xml.is_empty() {
        sheet = sheet.replace("<sheetData>", &format!("<cols>{}</cols><sheetData>", cols_xml));
    }
    let entries: Vec<(&str, Vec<u8>)> = vec![
        ("[Content_Types].xml", content_types.into_bytes()),
        ("_rels/.rels", rels.into_bytes()),
        ("xl/workbook.xml", workbook.into_bytes()),
        ("xl/_rels/workbook.xml.rels", workbook_rels.into_bytes()),
        ("xl/styles.xml", styles.into_bytes()),
        ("xl/worksheets/sheet1.xml", sheet.into_bytes()),
    ];
    let zip = write_zip(&entries);
    std::fs::write(path, zip).map_err(|e| format!("写出 Excel 失败：{}", e))
}

/// 供页面渲染用的引号别名。
pub fn quoted(s: &str) -> String {
    quote(s)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::json_tool::parse;

    #[test]
    fn tree_builds_with_paths_and_previews() {
        let src = r#"{"code":0,"data":{"list":[{"id":1,"name":"张三"},{"id":2}]}}"#;
        let t = build_tree(src).unwrap();
        assert_eq!(t.root.path, "$");
        assert_eq!(t.root.children.len(), 2);
        let data = &t.root.children[1];
        assert_eq!(data.path, "$.data");
        let list = &data.children[0];
        assert_eq!(list.path, "$.data.list");
        assert_eq!(list.ty, NodeType::Array);
        assert_eq!(list.children[0].key, "[0]");
        assert_eq!(list.children[0].path, "$.data.list[0]");
        let name = &list.children[0].children[1];
        assert_eq!(name.preview, "\"张三\"");
        assert_eq!(name.value(), "张三");
        assert!(name.has_name());
        assert!(!list.children[0].has_name());
        assert!(t.node_count > 8 && t.max_depth >= 5);
    }

    #[test]
    fn search_text_and_tree() {
        let text = r#"{"name":"张三","admin":true,"note":"Admin"}"#;
        assert_eq!(find_all(text, "admin", false).len(), 2);
        assert_eq!(find_all(text, "admin", true).len(), 1);
        let r = build_tree(text).unwrap();
        let hits = find_nodes(&r.root, "张三", false);
        assert_eq!(hits.len(), 1);
        let node = tree_node_at(&r.root, &hits[0]).unwrap();
        assert_eq!(node.key, "name");
        let admin_hits = find_nodes(&r.root, "admin", false);
        assert_eq!(admin_hits.len(), 2);
    }

    #[test]
    fn document_remove_keeps_duplicates_and_literals() {
        let mut v = parse(r#"{"a":1.10,"b":[10,20,30],"a":2}"#).unwrap();
        assert!(remove_at(&mut v, &[1, 1]));
        let out = write_with_indent(&v, None);
        assert_eq!(out, r#"{"a":1.10,"b":[10,30],"a":2}"#);
        assert!(!remove_at(&mut v, &[]));
        assert!(!remove_at(&mut v, &[9]));
    }

    #[test]
    fn unicode_double_escape_decode() {
        let s = r#"{"name":"\\u5f20\\u4e09"}"#;
        let d = decode_unicode_escapes(s);
        assert_eq!(d, r#"{"name":"张三"}"#);
        // 单层转义不动
        assert_eq!(decode_unicode_escapes(r#""\u5f20""#), r#""\u5f20""#);
        // 表情代理对
        assert_eq!(decode_unicode_escapes(r#"\\uD83D\\uDE00"#), "😀");
    }

    #[test]
    fn detect_indent_rules() {
        assert_eq!(detect_indent("{\n\t\"a\": 1\n}", "  "), "\t");
        assert_eq!(detect_indent("{\n    \"a\": 1\n}", "  "), "    ");
        assert_eq!(detect_indent("{\n  \"a\": 1\n}", "    "), "  ");
        assert_eq!(detect_indent("{\"a\":1}", "    "), "    ");
    }

    #[test]
    fn table_auto_prefers_object_array() {
        let v = parse(r#"{"code":0,"data":{"total":2,"tags":["a","b"],"list":[{"id":1,"name":"张三","owner":{"t":"x"}},{"id":2,"extra":true}]}}"#).unwrap();
        let r = build_auto(&v, DEFAULT_MAX_ROWS, DEFAULT_MAX_COLUMNS).unwrap();
        assert_eq!(r.source_path(), "data.list");
        assert_eq!(r.table.columns, vec!["id", "name", "owner", "extra"]);
        assert_eq!(r.table.rows.len(), 2);
        assert_eq!(r.table.rows[1][3], "true");
        assert_eq!(r.table.rows[0][2], r#"{"t":"x"}"#);
        assert!(r.candidates.len() >= 2);
        // 切换候选：标量数组变成单列 value
        let scalar = r.candidates.iter().find(|c| c.path == "data.tags").unwrap();
        let t = build_at(&v, scalar, DEFAULT_MAX_ROWS, DEFAULT_MAX_COLUMNS).unwrap();
        assert_eq!(t.columns, vec!["value"]);
        assert_eq!(t.rows[1][0], "b");
        // 行 JSON 可还原
        let row = row_json(&v, r.selected(), 0).unwrap();
        assert!(row.contains("\"id\": 1"));
    }

    #[test]
    fn csv_and_xlsx() {
        let v = parse(r#"{"list":[{"id":1,"name":"a,b"},{"id":2,"name":"说\"引号\""}]}"#).unwrap();
        let r = build_auto(&v, DEFAULT_MAX_ROWS, DEFAULT_MAX_COLUMNS).unwrap();
        let csv = to_csv(&r.table);
        assert_eq!(csv, "id,name\r\n1,\"a,b\"\r\n2,\"说\"\"引号\"\"\"\r\n");
        let p = std::env::temp_dir().join("daliwan_test_export.xlsx");
        write_xlsx(&p, "data.list", &r.table).unwrap();
        let bytes = std::fs::read(&p).unwrap();
        assert_eq!(&bytes[0..2], b"PK");
        assert!(bytes.len() > 500);
        let _ = std::fs::remove_file(&p);
    }
}