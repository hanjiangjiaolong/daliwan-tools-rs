//! MyBatis SQL 日志拼接：解析 Preparing / Parameters 行，按 ? 占位符填入参数。

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum SqlDialect {
    MySql,
    PostgreSql,
    Oracle,
    SqlServer,
    Standard,
}

impl SqlDialect {
    pub const ALL: [SqlDialect; 5] = [
        SqlDialect::MySql,
        SqlDialect::PostgreSql,
        SqlDialect::Oracle,
        SqlDialect::SqlServer,
        SqlDialect::Standard,
    ];
    pub fn label(&self) -> &'static str {
        match self {
            SqlDialect::MySql => "MySQL",
            SqlDialect::PostgreSql => "PostgreSQL",
            SqlDialect::Oracle => "Oracle",
            SqlDialect::SqlServer => "SQL Server",
            SqlDialect::Standard => "标准 SQL",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum ParamKind {
    Text,
    Number,
    Boolean,
    Null,
}

#[derive(Clone, Debug)]
pub struct ParamValue {
    pub kind: ParamKind,
    pub text: String,
}

const PREPARING: &str = "Preparing:";
const PARAMETERS: &str = "Parameters:";

#[derive(Clone, Debug)]
pub struct Statement {
    pub source: String,
    pub sql: String,
    pub params: Vec<ParamValue>,
}

fn is_plain_number(v: &str) -> bool {
    let bytes = v.as_bytes();
    let mut i = 0;
    if i < bytes.len() && bytes[i] == b'-' { i += 1; }
    let start = i;
    while i < bytes.len() && bytes[i].is_ascii_digit() { i += 1; }
    if i == start { return false; }
    if i < bytes.len() && bytes[i] == b'.' {
        i += 1;
        let fs = i;
        while i < bytes.len() && bytes[i].is_ascii_digit() { i += 1; }
        if i == fs { return false; }
    }
    if i < bytes.len() && (bytes[i] == b'e' || bytes[i] == b'E') {
        i += 1;
        if i < bytes.len() && (bytes[i] == b'+' || bytes[i] == b'-') { i += 1; }
        let es = i;
        while i < bytes.len() && bytes[i].is_ascii_digit() { i += 1; }
        if i == es { return false; }
    }
    i == bytes.len()
}

fn has_leading_zero(v: &str) -> bool {
    let digits = v.strip_prefix('-').unwrap_or(v);
    digits.len() > 1 && digits.as_bytes()[0] == b'0' && digits.as_bytes()[1] != b'.'
}

fn is_truthy(v: &str) -> bool {
    matches!(v.trim().to_lowercase().as_str(), "true" | "1" | "y" | "yes")
}

impl ParamValue {
    pub fn null() -> Self {
        ParamValue { kind: ParamKind::Null, text: String::new() }
    }

    pub fn from_log(raw_value: &str, type_name: Option<&str>) -> Self {
        let value = raw_value.trim();
        if value.eq_ignore_ascii_case("null") {
            return Self::null();
        }
        let t = type_name.unwrap_or("").trim().to_lowercase();
        if t.is_empty() {
            if is_plain_number(value) && !has_leading_zero(value) {
                return ParamValue { kind: ParamKind::Number, text: value.to_string() };
            }
            return ParamValue { kind: ParamKind::Text, text: value.to_string() };
        }
        if t.contains("boolean") || t == "bool" {
            return ParamValue { kind: ParamKind::Boolean, text: if is_truthy(value) { "true".into() } else { "false".into() } };
        }
        if ["int", "long", "short", "byte", "double", "float", "decimal", "number", "numeric"]
            .iter()
            .any(|k| t.contains(k))
            && is_plain_number(value)
        {
            return ParamValue { kind: ParamKind::Number, text: value.to_string() };
        }
        if t.contains("date") || t.contains("time") {
            let trimmed = value.strip_suffix(".0").unwrap_or(value);
            return ParamValue { kind: ParamKind::Text, text: trimmed.to_string() };
        }
        ParamValue { kind: ParamKind::Text, text: value.to_string() }
    }

    pub fn render(&self, dialect: SqlDialect) -> String {
        match self.kind {
            ParamKind::Null => "NULL".into(),
            ParamKind::Number => self.text.clone(),
            ParamKind::Boolean => {
                let t = is_truthy(&self.text);
                if dialect == SqlDialect::SqlServer {
                    if t { "1".into() } else { "0".into() }
                } else if t { "TRUE".into() } else { "FALSE".into() }
            }
            ParamKind::Text => quote(&self.text, dialect),
        }
    }
}

fn quote(value: &str, dialect: SqlDialect) -> String {
    let mut out = String::with_capacity(value.len() + 8);
    out.push('\'');
    for c in value.chars() {
        match c {
            '\'' => out.push_str("''"),
            '\\' => out.push_str(if dialect == SqlDialect::MySql { "\\\\" } else { "\\" }),
            '\n' => out.push_str(if dialect == SqlDialect::MySql { "\\n" } else { "\n" }),
            '\r' => out.push_str(if dialect == SqlDialect::MySql { "\\r" } else { "\r" }),
            '\t' => out.push_str(if dialect == SqlDialect::MySql { "\\t" } else { "\t" }),
            other => out.push(other),
        }
    }
    out.push('\'');
    out
}

fn looks_like_type(t: &str) -> bool {
    let mut chars = t.chars();
    match chars.next() {
        Some(c) if c.is_ascii_alphabetic() || c == '_' || c == '$' => {}
        _ => return false,
    }
    let base: String = t.chars().take_while(|c| *c != '<').collect();
    base.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '$' | '.' | '[' | ']'))
}

fn is_value_boundary(text: &str, index: usize) -> bool {
    let rest = text[index.min(text.len())..].trim_start();
    rest.is_empty() || rest.starts_with(',')
}

fn find_type_open(text: &str, from: usize) -> Option<usize> {
    let bytes = text.as_bytes();
    let mut search = from;
    while let Some(rel) = text[search..].find('(') {
        let index = search + rel;
        if let Some(crel) = text[index..].find(')') {
            let close = index + crel;
            let ty = &text[index + 1..close];
            if looks_like_type(ty.trim()) && is_value_boundary(text, close + 1) {
                return Some(index);
            }
            search = close + 1;
        } else {
            return None;
        }
        if search >= bytes.len() {
            break;
        }
    }
    None
}

fn split_top_level(text: &str) -> Vec<String> {
    let mut parts = Vec::new();
    let mut current = String::new();
    let mut depth = 0i32;
    let mut quote_ch: Option<char> = None;
    for c in text.chars() {
        if let Some(q) = quote_ch {
            current.push(c);
            if c == q {
                quote_ch = None;
            }
            continue;
        }
        match c {
            '\'' | '"' => {
                quote_ch = Some(c);
                current.push(c);
            }
            '(' | '[' | '{' => {
                depth += 1;
                current.push(c);
            }
            ')' | ']' | '}' => {
                depth -= 1;
                current.push(c);
            }
            ',' if depth == 0 => {
                parts.push(current.trim().to_string());
                current.clear();
            }
            other => current.push(other),
        }
    }
    if !current.is_empty() {
        parts.push(current.trim().to_string());
    }
    parts.retain(|s| !s.is_empty());
    parts
}

fn from_value(value: &str, ty: &str) -> Vec<ParamValue> {
    let collection = value.starts_with('[') && value.ends_with(']');
    if collection && !ty.to_lowercase().contains("map") && !value.contains('=') {
        let inner = &value[1..value.len() - 1];
        let items = split_top_level(inner);
        if !items.is_empty() {
            return items
                .into_iter()
                .map(|item| {
                    let v = item.trim();
                    if v.eq_ignore_ascii_case("null") {
                        ParamValue::null()
                    } else {
                        ParamValue::from_log(v, None)
                    }
                })
                .collect();
        }
    }
    vec![ParamValue::from_log(value, Some(ty))]
}

pub fn parse_params(text: &str) -> Vec<ParamValue> {
    let mut params = Vec::new();
    let rest = text.trim();
    let mut i = 0;
    let chars: Vec<char> = rest.chars().collect();
    let byte_index = |ci: usize| -> usize { chars[..ci].iter().map(|c| c.len_utf8()).sum() };
    while i < chars.len() {
        while i < chars.len() && (chars[i].is_whitespace() || chars[i] == ',') {
            i += 1;
        }
        if i >= chars.len() {
            break;
        }
        let bi = byte_index(i);
        let tail = &rest[bi..];
        if tail.len() >= 4 && tail.as_bytes()[..4].eq_ignore_ascii_case(b"null") && is_value_boundary(rest, bi + 4) {
            params.push(ParamValue::null());
            i += 4;
            continue;
        }
        match find_type_open(rest, bi) {
            None => {
                params.push(ParamValue::from_log(tail, None));
                break;
            }
            Some(open) => {
                if let Some(crel) = rest[open..].find(')') {
                    let close = open + crel;
                    let value = rest[bi..open].trim();
                    let ty = rest[open + 1..close].trim();
                    params.extend(from_value(value, ty));
                    // 推进字符下标到 close+1
                    let mut consumed_bytes = 0usize;
                    let mut ci = 0usize;
                    for (idx, c) in chars.iter().enumerate() {
                        consumed_bytes += c.len_utf8();
                        if consumed_bytes >= close + 1 {
                            ci = idx + 1;
                            break;
                        }
                    }
                    i = ci;
                } else {
                    break;
                }
            }
        }
    }
    params
}

fn strip_brackets(text: &str) -> String {
    let mut s = text.trim();
    while s.starts_with('[') {
        if let Some(close) = s.find(']') {
            s = s[close + 1..].trim();
        } else {
            break;
        }
    }
    s.to_string()
}

fn looks_like_logger(head: &str) -> bool {
    if head.is_empty() {
        return false;
    }
    let (name, rest) = match head.rfind('(') {
        Some(i) if head.ends_with(')') => (&head[..i], &head[i + 1..head.len() - 1]),
        _ => (head, ""),
    };
    if !rest.is_empty() && !rest.chars().all(|c| c.is_ascii_digit()) {
        return false;
    }
    name.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '$' | '.' | '[' | ']'))
}

fn strip_log_prefix(line: &str) -> String {
    let text = strip_brackets(line);
    if let Some(dash) = text.find(" - ") {
        let head = text[..dash].trim();
        let tail = text[dash + 3..].trim();
        if tail.starts_with("==>") || tail.starts_with("<==") || looks_like_logger(head) {
            return tail.to_string();
        }
    }
    text
}

fn source_of(before: &str) -> String {
    let text = strip_brackets(before);
    let dash = text.rfind(" - ").or_else(|| text.rfind(" : "));
    match dash {
        Some(i) if i > 0 => text[..i].trim().to_string(),
        _ => text.trim().to_string(),
    }
}

pub fn parse_log(log: &str) -> Vec<Statement> {
    let mut statements: Vec<Statement> = Vec::new();
    let mut sql = String::new();
    let mut params: Vec<ParamValue> = Vec::new();
    let mut source = String::new();
    let mut collecting = false;

    let flush = |statements: &mut Vec<Statement>, sql: &mut String, params: &mut Vec<ParamValue>, source: &mut String, collecting: &mut bool| {
        let text = sql.trim().to_string();
        if !text.is_empty() {
            statements.push(Statement { source: source.clone(), sql: text, params: std::mem::take(params) });
        }
        sql.clear();
        params.clear();
        source.clear();
        *collecting = false;
    };

    for raw_line in log.lines() {
        if raw_line.trim().is_empty() {
            continue;
        }
        if let Some(at) = raw_line.find(PREPARING) {
            flush(&mut statements, &mut sql, &mut params, &mut source, &mut collecting);
            source = source_of(&raw_line[..at]);
            sql.push_str(raw_line[at + PREPARING.len()..].trim());
            collecting = true;
            continue;
        }
        if let Some(at) = raw_line.find(PARAMETERS) {
            if collecting {
                params = parse_params(&raw_line[at + PARAMETERS.len()..]);
                collecting = false;
            }
            continue;
        }
        let message = strip_log_prefix(raw_line);
        if message.is_empty() || message.starts_with("<==>") {
            continue;
        }
        if message.starts_with("==>") || message.starts_with("<==") {
            collecting = false;
            continue;
        }
        if collecting {
            if !sql.is_empty() {
                sql.push(' ');
            }
            sql.push_str(&message);
        }
    }
    flush(&mut statements, &mut sql, &mut params, &mut source, &mut collecting);
    statements
}

pub struct Fill {
    pub sql: String,
    pub filled: usize,
    pub missing: usize,
    pub unused: usize,
}

pub fn fill(sql: &str, params: &[ParamValue], dialect: SqlDialect) -> Fill {
    let chars: Vec<char> = sql.chars().collect();
    let mut out = String::with_capacity(sql.len() + params.len() * 16);
    let mut used = 0usize;
    let mut missing = 0usize;
    let mut single = false;
    let mut double_q = false;
    let mut backtick = false;
    let mut bracket = false;
    let mut line_comment = false;
    let mut block_comment = false;
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        let next = if i + 1 < chars.len() { chars[i + 1] } else { '\0' };
        if line_comment {
            out.push(c);
            if c == '\n' { line_comment = false; }
            i += 1;
            continue;
        }
        if block_comment {
            out.push(c);
            if c == '*' && next == '/' {
                out.push(next);
                i += 2;
                block_comment = false;
            } else {
                i += 1;
            }
            continue;
        }
        if single {
            out.push(c);
            if c == '\\' && dialect == SqlDialect::MySql && next != '\0' {
                out.push(next);
                i += 2;
                continue;
            }
            if c == '\'' {
                if next == '\'' {
                    out.push(next);
                    i += 2;
                    continue;
                }
                single = false;
            }
            i += 1;
            continue;
        }
        if double_q {
            out.push(c);
            if c == '"' {
                if next == '"' { out.push(next); i += 2; continue; }
                double_q = false;
            }
            i += 1;
            continue;
        }
        if backtick {
            out.push(c);
            if c == '`' { backtick = false; }
            i += 1;
            continue;
        }
        if bracket {
            out.push(c);
            if c == ']' { bracket = false; }
            i += 1;
            continue;
        }
        if c == '-' && next == '-' {
            line_comment = true;
            out.push(c); out.push(next);
            i += 2;
            continue;
        }
        if c == '/' && next == '*' {
            block_comment = true;
            out.push(c); out.push(next);
            i += 2;
            continue;
        }
        if c == '#' && dialect == SqlDialect::MySql {
            line_comment = true;
            out.push(c);
            i += 1;
            continue;
        }
        match c {
            '\'' => { single = true; out.push(c); i += 1; continue; }
            '"' => { double_q = true; out.push(c); i += 1; continue; }
            '`' => { backtick = true; out.push(c); i += 1; continue; }
            '[' if dialect == SqlDialect::SqlServer => { bracket = true; out.push(c); i += 1; continue; }
            '?' => {
                if used < params.len() {
                    out.push_str(&params[used].render(dialect));
                    used += 1;
                } else {
                    out.push('?');
                    missing += 1;
                }
                i += 1;
                continue;
            }
            _ => {}
        }
        out.push(c);
        i += 1;
    }
    Fill { sql: out, filled: used, missing, unused: params.len() - used }
}

pub struct AssembleResult {
    pub text: String,
    pub statements: usize,
    pub parameters: usize,
    pub sources: Vec<String>,
    pub warnings: Vec<String>,
}

pub fn assemble(log: &str, dialect: SqlDialect, uppercase: bool, pretty: bool) -> AssembleResult {
    let parsed = parse_log(log);
    if parsed.is_empty() {
        return AssembleResult {
            text: String::new(),
            statements: 0,
            parameters: 0,
            sources: vec![],
            warnings: vec!["没有识别到 MyBatis 的 Preparing / Parameters 行".into()],
        };
    }
    let mut warnings = Vec::new();
    let mut sources = Vec::new();
    let mut text = String::new();
    let mut filled_total = 0usize;
    let multiple = parsed.len() > 1;
    for (index, st) in parsed.iter().enumerate() {
        let f = fill(&st.sql, &st.params, dialect);
        filled_total += f.filled;
        let label = if multiple { format!("第 {} 条语句", index + 1) } else { "这条语句".to_string() };
        if f.missing > 0 {
            warnings.push(format!("{}有 {} 个 ? 没有对应参数，已原样保留", label, f.missing));
        }
        if f.unused > 0 {
            warnings.push(format!("{}多出 {} 个参数没有用上", label, f.unused));
        }
        let mut sql = if pretty {
            crate::core::sql_format::format_sql(&f.sql, dialect, uppercase)
        } else {
            f.sql
        };
        if multiple {
            let trimmed = sql.trim();
            if !trimmed.ends_with(';') {
                sql = format!("{};", trimmed);
            }
        }
        if !text.is_empty() {
            text.push_str("\n\n");
        }
        text.push_str(&sql);
        if !st.source.trim().is_empty() {
            sources.push(st.source.clone());
        }
    }
    AssembleResult { text: text.trim().to_string(), statements: parsed.len(), parameters: filled_total, sources, warnings }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn assemble_one() {
        let log = "[2026-01-01 10:00:00] [DEBUG] c.d.m.UserMapper.selectById - ==>  Preparing: select * from t_user where id = ? and name = ? and status = ?\n[2026-01-01 10:00:00] [DEBUG] c.d.m.UserMapper.selectById - ==> Parameters: 42(Long), 张三(String), 01(String)";
        let r = assemble(log, SqlDialect::MySql, true, false);
        assert_eq!(r.statements, 1);
        assert_eq!(r.parameters, 3);
        assert_eq!(r.text, "select * from t_user where id = 42 and name = '张三' and status = '01'");
        assert_eq!(r.text, "select * from t_user where id = 42 and name = '张三' and status = '01'");
    }
    #[test]
    fn assemble_collection_and_null() {
        let log = "==>  Preparing: select * from t where id in (?, ?) and x = ?\n==> Parameters: [1, 2](ArrayList), null";
        let r = assemble(log, SqlDialect::MySql, true, false);
        assert_eq!(r.text, "select * from t where id in (1, 2) and x = NULL");
    }
}