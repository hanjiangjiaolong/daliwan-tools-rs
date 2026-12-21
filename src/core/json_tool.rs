//! JSON 解析、格式化、压缩、去转义、树/表格数据构建。

use serde_json::Value;

#[derive(Clone, Debug)]
pub struct JsonError {
    pub message: String,
    pub line: usize,
    pub col: usize,
}

impl std::fmt::Display for JsonError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "第 {} 行第 {} 列：{}", self.line, self.col, self.message)
    }
}

/// 保序、保留数字字面量、保留重复键的 JSON 值。
#[derive(Clone, Debug, PartialEq)]
pub enum JsonValue {
    Null,
    Bool(bool),
    Number(String),
    String(String),
    Array(Vec<JsonValue>),
    Object(Vec<(String, JsonValue)>),
}

impl JsonValue {
    pub fn type_name(&self) -> &'static str {
        match self {
            JsonValue::Null => "null",
            JsonValue::Bool(_) => "boolean",
            JsonValue::Number(_) => "number",
            JsonValue::String(_) => "string",
            JsonValue::Array(_) => "array",
            JsonValue::Object(_) => "object",
        }
    }
    pub fn type_label(&self) -> &'static str {
        match self {
            JsonValue::Null => "null",
            JsonValue::Bool(_) => "布尔",
            JsonValue::Number(_) => "数字",
            JsonValue::String(_) => "字符串",
            JsonValue::Array(_) => "数组",
            JsonValue::Object(_) => "对象",
        }
    }
    pub fn child_count(&self) -> usize {
        match self {
            JsonValue::Array(a) => a.len(),
            JsonValue::Object(o) => o.len(),
            _ => 0,
        }
    }
    /// 单行紧凑预览（用于表格单元格与树节点预览）
    pub fn compact(&self) -> String {
        let mut out = String::new();
        self.write_compact(&mut out);
        out
    }
    fn write_compact(&self, out: &mut String) {
        match self {
            JsonValue::Null => out.push_str("null"),
            JsonValue::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
            JsonValue::Number(n) => out.push_str(n),
            JsonValue::String(s) => out.push_str(&quote(s)),
            JsonValue::Array(arr) => {
                out.push('[');
                for (i, v) in arr.iter().enumerate() {
                    if i > 0 { out.push(','); }
                    v.write_compact(out);
                }
                out.push(']');
            }
            JsonValue::Object(obj) => {
                out.push('{');
                for (i, (k, v)) in obj.iter().enumerate() {
                    if i > 0 { out.push(','); }
                    out.push_str(&quote(k));
                    out.push(':');
                    v.write_compact(out);
                }
                out.push('}');
            }
        }
    }
    /// 转成 serde_json::Value（重复键后者覆盖，仅用于需要标准语义的场景）。
    pub fn to_serde(&self) -> Value {
        match self {
            JsonValue::Null => Value::Null,
            JsonValue::Bool(b) => Value::Bool(*b),
            JsonValue::Number(n) => serde_json::from_str(n).unwrap_or(Value::Null),
            JsonValue::String(s) => Value::String(s.clone()),
            JsonValue::Array(a) => Value::Array(a.iter().map(|v| v.to_serde()).collect()),
            JsonValue::Object(o) => {
                let mut map = serde_json::Map::new();
                for (k, v) in o {
                    map.insert(k.clone(), v.to_serde());
                }
                Value::Object(map)
            }
        }
    }
}

/// 按 JSON 规范转义字符串内容（含引号）。
pub fn quote(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    out.push('"');
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\u{08}' => out.push_str("\\b"),
            '\u{0c}' => out.push_str("\\f"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

struct Parser<'a> {
    chars: Vec<char>,
    pos: usize,
    _src: &'a str,
}

impl<'a> Parser<'a> {
    fn new(src: &'a str) -> Self {
        Self { chars: src.chars().collect(), pos: 0, _src: src }
    }

    fn line_col(&self, pos: usize) -> (usize, usize) {
        let mut line = 1;
        let mut col = 1;
        for i in 0..pos.min(self.chars.len()) {
            if self.chars[i] == '\n' {
                line += 1;
                col = 1;
            } else {
                col += 1;
            }
        }
        (line, col)
    }

    fn err<T>(&self, msg: &str) -> Result<T, JsonError> {
        let (line, col) = self.line_col(self.pos);
        Err(JsonError { message: msg.to_string(), line, col })
    }

    fn err_at<T>(&self, pos: usize, msg: &str) -> Result<T, JsonError> {
        let (line, col) = self.line_col(pos);
        Err(JsonError { message: msg.to_string(), line, col })
    }

    fn skip_ws(&mut self) {
        while self.pos < self.chars.len() && matches!(self.chars[self.pos], ' ' | '\t' | '\n' | '\r') {
            self.pos += 1;
        }
    }

    fn peek(&self) -> Option<char> {
        self.chars.get(self.pos).copied()
    }

    fn parse_value(&mut self, depth: usize) -> Result<JsonValue, JsonError> {
        if depth > 2000 {
            return self.err("嵌套层级过深");
        }
        self.skip_ws();
        match self.peek() {
            None => self.err("内容意外结束"),
            Some('{') => self.parse_object(depth),
            Some('[') => self.parse_array(depth),
            Some('"') => Ok(JsonValue::String(self.parse_string()?)),
            Some('t') => self.parse_literal("true", JsonValue::Bool(true)),
            Some('f') => self.parse_literal("false", JsonValue::Bool(false)),
            Some('n') => self.parse_literal("null", JsonValue::Null),
            Some(c) if c == '-' || c.is_ascii_digit() => self.parse_number(),
            Some(c) => self.err(&format!("意外的字符 '{}'", c)),
        }
    }

    fn parse_literal(&mut self, lit: &str, val: JsonValue) -> Result<JsonValue, JsonError> {
        let l: Vec<char> = lit.chars().collect();
        if self.pos + l.len() <= self.chars.len() && self.chars[self.pos..self.pos + l.len()] == l[..] {
            self.pos += l.len();
            Ok(val)
        } else {
            self.err("意外的字符")
        }
    }

    fn parse_number(&mut self) -> Result<JsonValue, JsonError> {
        let start = self.pos;
        if self.peek() == Some('-') { self.pos += 1; }
        let digits_start = self.pos;
        while matches!(self.peek(), Some(c) if c.is_ascii_digit()) { self.pos += 1; }
        if self.pos == digits_start {
            return self.err_at(start, "数字格式不正确");
        }
        if self.peek() == Some('.') {
            self.pos += 1;
            let frac_start = self.pos;
            while matches!(self.peek(), Some(c) if c.is_ascii_digit()) { self.pos += 1; }
            if self.pos == frac_start {
                return self.err("数字格式不正确");
            }
        }
        if matches!(self.peek(), Some('e') | Some('E')) {
            self.pos += 1;
            if matches!(self.peek(), Some('+') | Some('-')) { self.pos += 1; }
            let exp_start = self.pos;
            while matches!(self.peek(), Some(c) if c.is_ascii_digit()) { self.pos += 1; }
            if self.pos == exp_start {
                return self.err("数字格式不正确");
            }
        }
        Ok(JsonValue::Number(self.chars[start..self.pos].iter().collect()))
    }

    fn parse_string(&mut self) -> Result<String, JsonError> {
        let open = self.pos;
        self.pos += 1; // skip "
        let mut out = String::new();
        loop {
            let c = match self.peek() {
                None => return self.err_at(open, "内容意外结束：字符串没有闭合"),
                Some(c) => c,
            };
            self.pos += 1;
            match c {
                '"' => return Ok(out),
                '\\' => {
                    let esc = match self.peek() {
                        None => return self.err("内容意外结束"),
                        Some(e) => e,
                    };
                    self.pos += 1;
                    match esc {
                        '"' => out.push('"'),
                        '\\' => out.push('\\'),
                        '/' => out.push('/'),
                        'b' => out.push('\u{08}'),
                        'f' => out.push('\u{0c}'),
                        'n' => out.push('\n'),
                        'r' => out.push('\r'),
                        't' => out.push('\t'),
                        'u' => {
                            let unit = self.read_hex4()?;
                            if (0xD800..0xDC00).contains(&unit) {
                                // 期待代理对
                                if self.peek() == Some('\\') && self.chars.get(self.pos + 1) == Some(&'u') {
                                    let save = self.pos;
                                    self.pos += 2;
                                    match self.read_hex4() {
                                        Ok(low) if (0xDC00..0xE000).contains(&low) => {
                                            let cp = 0x10000 + (((unit as u32) - 0xD800) << 10) + ((low as u32) - 0xDC00);
                                            out.push(char::from_u32(cp).unwrap_or('\u{FFFD}'));
                                        }
                                        _ => {
                                            self.pos = save;
                                            out.push('\u{FFFD}');
                                        }
                                    }
                                } else {
                                    out.push('\u{FFFD}');
                                }
                            } else {
                                out.push(char::from_u32(unit as u32).unwrap_or('\u{FFFD}'));
                            }
                        }
                        other => return self.err(&format!("非法的转义字符 \\{}", other)),
                    }
                }
                c if (c as u32) < 0x20 => return self.err("字符串内出现未转义的控制字符"),
                c => out.push(c),
            }
        }
    }

    fn read_hex4(&mut self) -> Result<u16, JsonError> {
        if self.pos + 4 > self.chars.len() {
            return self.err("非法的 \\u 转义：需要 4 位十六进制");
        }
        let hexs: String = self.chars[self.pos..self.pos + 4].iter().collect();
        match u16::from_str_radix(&hexs, 16) {
            Ok(v) => {
                self.pos += 4;
                Ok(v)
            }
            Err(_) => self.err("非法的 \\u 转义：需要 4 位十六进制"),
        }
    }

    fn parse_array(&mut self, depth: usize) -> Result<JsonValue, JsonError> {
        self.pos += 1; // [
        let mut items = Vec::new();
        self.skip_ws();
        if self.peek() == Some(']') {
            self.pos += 1;
            return Ok(JsonValue::Array(items));
        }
        loop {
            let v = self.parse_value(depth + 1)?;
            items.push(v);
            self.skip_ws();
            match self.peek() {
                Some(',') => {
                    self.pos += 1;
                    self.skip_ws();
                    if self.peek() == Some(']') {
                        return self.err("数组末尾多了一个逗号");
                    }
                }
                Some(']') => {
                    self.pos += 1;
                    return Ok(JsonValue::Array(items));
                }
                Some(c) => return self.err(&format!("意外的字符 '{}'，此处应为 ',' 或 ']'", c)),
                None => return self.err("内容意外结束：数组没有闭合"),
            }
        }
    }

    fn parse_object(&mut self, depth: usize) -> Result<JsonValue, JsonError> {
        self.pos += 1; // {
        let mut entries = Vec::new();
        self.skip_ws();
        if self.peek() == Some('}') {
            self.pos += 1;
            return Ok(JsonValue::Object(entries));
        }
        loop {
            self.skip_ws();
            match self.peek() {
                Some('"') => {}
                Some(c) => return self.err(&format!("意外的字符 '{}'，此处应为字段名", c)),
                None => return self.err("内容意外结束：对象没有闭合"),
            }
            let key = self.parse_string()?;
            self.skip_ws();
            if self.peek() != Some(':') {
                return self.err("此处应为 ':'");
            }
            self.pos += 1;
            let v = self.parse_value(depth + 1)?;
            entries.push((key, v));
            self.skip_ws();
            match self.peek() {
                Some(',') => {
                    self.pos += 1;
                    self.skip_ws();
                    if self.peek() == Some('}') {
                        return self.err("对象末尾多了一个逗号");
                    }
                }
                Some('}') => {
                    self.pos += 1;
                    return Ok(JsonValue::Object(entries));
                }
                Some(c) => return self.err(&format!("意外的字符 '{}'，此处应为 ',' 或 '}}'", c)),
                None => return self.err("内容意外结束：对象没有闭合"),
            }
        }
    }
}

pub fn parse(text: &str) -> Result<JsonValue, JsonError> {
    let mut p = Parser::new(text);
    p.skip_ws();
    if p.pos >= p.chars.len() {
        return Err(JsonError { message: "内容为空".into(), line: 1, col: 1 });
    }
    let v = p.parse_value(0)?;
    p.skip_ws();
    if p.pos < p.chars.len() {
        return p.err("只允许一个顶层 JSON 值");
    }
    Ok(v)
}

pub fn validate(text: &str) -> Result<(), JsonError> {
    parse(text).map(|_| ())
}

fn write_pretty(v: &JsonValue, indent: Option<&str>, depth: usize, out: &mut String) {
    match v {
        JsonValue::Array(items) => {
            if items.is_empty() {
                out.push_str("[]");
                return;
            }
            out.push('[');
            for (i, item) in items.iter().enumerate() {
                if i > 0 { out.push(','); }
                if let Some(unit) = indent {
                    out.push('\n');
                    for _ in 0..=depth { out.push_str(unit); }
                }
                write_pretty(item, indent, depth + 1, out);
            }
            if let Some(unit) = indent {
                out.push('\n');
                for _ in 0..depth { out.push_str(unit); }
            }
            out.push(']');
        }
        JsonValue::Object(entries) => {
            if entries.is_empty() {
                out.push_str("{}");
                return;
            }
            out.push('{');
            for (i, (k, val)) in entries.iter().enumerate() {
                if i > 0 { out.push(','); }
                if let Some(unit) = indent {
                    out.push('\n');
                    for _ in 0..=depth { out.push_str(unit); }
                }
                out.push_str(&quote(k));
                out.push(':');
                if indent.is_some() { out.push(' '); }
                write_pretty(val, indent, depth + 1, out);
            }
            if let Some(unit) = indent {
                out.push('\n');
                for _ in 0..depth { out.push_str(unit); }
            }
            out.push('}');
        }
        other => other.write_compact(out),
    }
}

/// 按指定缩进（或单行）把已解析的值写回文本。
/// `indent` 为 `None` 时输出紧凑单行；数字字面量与重复键原样保留。
pub fn write_with_indent(v: &JsonValue, indent: Option<&str>) -> String {
    let mut out = String::new();
    write_pretty(v, indent, 0, &mut out);
    out
}

pub fn format(text: &str, indent_unit: &str) -> Result<String, JsonError> {
    let v = parse(text)?;
    Ok(write_with_indent(&v, Some(indent_unit)))
}

pub fn minify(text: &str) -> Result<String, JsonError> {
    let v = parse(text)?;
    Ok(v.compact())
}

// ---------------------------------------------------------------- 去转义

pub struct UnescapeResult {
    pub text: String,
    pub levels: usize,
    pub changed: bool,
}

fn is_quoted_literal(text: &str) -> bool {
    let chars: Vec<char> = text.chars().collect();
    if chars.len() < 2 || chars[0] != '"' || chars[chars.len() - 1] != '"' {
        return false;
    }
    let mut escaped = false;
    for &c in &chars[1..chars.len() - 1] {
        if escaped {
            escaped = false;
        } else if c == '\\' {
            escaped = true;
        } else if c == '"' {
            return false;
        }
    }
    !escaped
}

fn decode_escapes(text: &str) -> String {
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
            '"' => out.push('"'),
            '\\' => out.push('\\'),
            '/' => out.push('/'),
            'b' => out.push('\u{08}'),
            'f' => out.push('\u{0c}'),
            'n' => out.push('\n'),
            'r' => out.push('\r'),
            't' => out.push('\t'),
            'u' => {
                if i + 4 <= chars.len() && chars[i..i + 4].iter().all(|c| c.is_ascii_hexdigit()) {
                    let hexs: String = chars[i..i + 4].iter().collect();
                    let unit = u16::from_str_radix(&hexs, 16).unwrap_or(0);
                    i += 4;
                    // 处理代理对
                    if (0xD800..0xDC00).contains(&unit)
                        && i + 6 <= chars.len()
                        && chars[i] == '\\'
                        && chars[i + 1] == 'u'
                        && chars[i + 2..i + 6].iter().all(|c| c.is_ascii_hexdigit())
                    {
                        let low_hex: String = chars[i + 2..i + 6].iter().collect();
                        let low = u16::from_str_radix(&low_hex, 16).unwrap_or(0);
                        if (0xDC00..0xE000).contains(&low) {
                            i += 6;
                            let cp = 0x10000 + (((unit as u32) - 0xD800) << 10) + ((low as u32) - 0xDC00);
                            out.push(char::from_u32(cp).unwrap_or('\u{FFFD}'));
                            continue;
                        }
                    }
                    out.push(char::from_u32(unit as u32).unwrap_or('\u{FFFD}'));
                } else {
                    out.push('\\');
                    out.push('u');
                }
            }
            other => {
                out.push('\\');
                out.push(other);
            }
        }
    }
    out
}

pub fn unescape(text: &str) -> UnescapeResult {
    let original = text;
    let mut current = text.trim().to_string();
    let mut levels = 0usize;
    while levels < 5 && is_quoted_literal(&current) {
        let chars: Vec<char> = current.chars().collect();
        let inner_str: String = chars[1..chars.len() - 1].iter().collect();
        let inner = decode_escapes(&inner_str).trim().to_string();
        if inner.is_empty() || inner == current {
            break;
        }
        current = inner;
        levels += 1;
    }
    if validate(&current).is_err() {
        let decoded = decode_escapes(&current).trim().to_string();
        if decoded != current {
            current = decoded;
            if levels == 0 {
                levels = 1;
            }
        }
    }
    UnescapeResult { changed: current != original, text: current, levels }
}

// ---------------------------------------------------------------- 表格

#[derive(Clone, Debug)]
pub struct Table {
    pub columns: Vec<String>,
    /// 每行按 columns 对齐的单元格文本
    pub rows: Vec<Vec<String>>,
    /// 每行原始 JSON（紧凑）
    pub raw_rows: Vec<String>,
}

#[derive(Clone, Debug)]
pub struct Candidate {
    /// 展示名称：顶层 或 data.list 之类
    pub path: String,
    pub len: usize,
}

fn collect_candidates<'a>(v: &'a JsonValue, path: &str, out: &mut Vec<(String, &'a Vec<JsonValue>)>) {
    match v {
        JsonValue::Object(entries) => {
            for (k, val) in entries {
                let child = if path.is_empty() { k.clone() } else { format!("{}.{}", path, k) };
                collect_candidates(val, &child, out);
            }
        }
        JsonValue::Array(items) => {
            let looks_table = !items.is_empty() && items.iter().all(|x| matches!(x, JsonValue::Object(_)));
            if looks_table {
                out.push((if path.is_empty() { "(顶层)".to_string() } else { path.to_string() }, items));
            }
            for (i, item) in items.iter().enumerate() {
                let child = format!("{}[{}]", path, i);
                if matches!(item, JsonValue::Object(_)) {
                    // 数组里的对象继续向下找嵌套数组
                    collect_candidates(item, &child, out);
                }
            }
        }
        _ => {}
    }
}

pub fn table_candidates(v: &JsonValue) -> Vec<Candidate> {
    let mut found: Vec<(String, &Vec<JsonValue>)> = Vec::new();
    collect_candidates(v, "", &mut found);
    found.sort_by(|a, b| b.1.len().cmp(&a.1.len()));
    found
        .into_iter()
        .map(|(path, items)| Candidate { path, len: items.len() })
        .collect()
}

pub fn build_table(items: &[JsonValue]) -> Table {
    let mut columns: Vec<String> = Vec::new();
    for item in items {
        if let JsonValue::Object(entries) = item {
            for (k, _) in entries {
                if !columns.contains(k) {
                    columns.push(k.clone());
                }
            }
        }
    }
    let mut rows = Vec::with_capacity(items.len());
    let mut raw_rows = Vec::with_capacity(items.len());
    for item in items {
        let mut row = Vec::with_capacity(columns.len());
        for col in &columns {
            let cell = match item {
                JsonValue::Object(entries) => entries
                    .iter()
                    .find(|(k, _)| k == col)
                    .map(|(_, v)| match v {
                        JsonValue::String(s) => s.clone(),
                        other => other.compact(),
                    })
                    .unwrap_or_default(),
                other => other.compact(),
            };
            row.push(cell);
        }
        rows.push(row);
        raw_rows.push(item.compact());
    }
    Table { columns, rows, raw_rows }
}

/// 在 JSON 值中查找所有匹配（按序列化后的文本匹配，不区分大小写可选），返回命中节点的路径描述。
pub fn search_value(root: &JsonValue, needle: &str, case_sensitive: bool) -> usize {
    if needle.is_empty() {
        return 0;
    }
    let needle_cmp = if case_sensitive { needle.to_string() } else { needle.to_lowercase() };
    let mut count = 0usize;
    fn walk(v: &JsonValue, needle: &str, case_sensitive: bool, count: &mut usize) {
        match v {
            JsonValue::String(s) => {
                let hay = if case_sensitive { s.clone() } else { s.to_lowercase() };
                if hay.contains(needle) { *count += 1; }
            }
            JsonValue::Number(n) => {
                if n.contains(needle) { *count += 1; }
            }
            JsonValue::Bool(b) => {
                if (if *b { "true" } else { "false" }).contains(needle) { *count += 1; }
            }
            JsonValue::Null => {
                if "null".contains(needle) { *count += 1; }
            }
            JsonValue::Array(items) => {
                for it in items { walk(it, needle, case_sensitive, count); }
            }
            JsonValue::Object(entries) => {
                for (k, val) in entries {
                    let key_hay = if case_sensitive { k.clone() } else { k.to_lowercase() };
                    if key_hay.contains(needle) { *count += 1; }
                    walk(val, needle, case_sensitive, count);
                }
            }
        }
    }
    walk(root, &needle_cmp, case_sensitive, &mut count);
    count
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn format_and_minify() {
        let src = r#"{"a":1,"b":[1,2,{"c":"中文"}],"a":2}"#;
        let pretty = format(src, "  ").unwrap();
        assert!(pretty.contains("\n  \"a\": 1,"));
        assert_eq!(minify(&pretty).unwrap(), src);
        assert!(format("{", "  ").is_err());
        assert!(format("{\"a\":1,}", "  ").is_err());
    }
    #[test]
    fn unescape_flow() {
        let r = unescape(r#""{\"id\":1}""#);
        assert_eq!(r.text, r#"{"id":1}"#);
        assert!(r.changed);
        let r2 = unescape(r#"[{\"id\":1}]"#);
        assert_eq!(r2.text, r#"[{"id":1}]"#);
        let ok = r#"{"a":"he said \"hi\""}"#;
        assert_eq!(unescape(ok).text, ok);
    }
    #[test]
    fn table_pick() {
        let v = parse(r#"{"data":{"list":[{"a":1,"b":2},{"a":3,"c":4}]}}"#).unwrap();
        let c = table_candidates(&v);
        assert_eq!(c[0].path, "data.list");
        let items = if let JsonValue::Object(o) = &v {
            let data = &o[0].1;
            if let JsonValue::Object(d) = data {
                if let JsonValue::Array(a) = &d[0].1 { a.clone() } else { vec![] }
            } else { vec![] }
        } else { vec![] };
        let t = build_table(&items);
        assert_eq!(t.columns, vec!["a", "b", "c"]);
        assert_eq!(t.rows[1], vec!["3", "", "4"]);
    }
}