//! SQL 结果框的语法高亮器（移植自原 JavaFX 版 `SqlHighlighter`）。
//!
//! 只做「哪一段是什么」的判定：逐字符扫描，字符串 / 注释 / 引号标识符单独成段，
//! 关键字、字面量、函数、参数占位符、数字、运算符分别着色。样式名交给 gpui-component
//! 的主题解析（keyword / function / string / number / constant / comment / type / operator）。

use gpui::{Context, FontStyle, HighlightStyle, SharedString, Window};
use gpui_component::input::{
    EditorState, FoldRange, HighlightStyleResolver, InputEdit, InputHighlighter, InputHighlighterFactory,
};
use gpui_component::input::Rope;
use std::ops::Range;
use std::rc::Rc;

/// 超过该长度不再着色（与原版 HIGHLIGHT_LIMIT 一致）。
const HIGHLIGHT_LIMIT: usize = 300_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Keyword,
    Function,
    Str,
    Number,
    Literal,
    Comment,
    Quoted,
    Param,
    Operator,
}

impl Kind {
    fn style_name(self) -> &'static str {
        match self {
            Kind::Keyword => "keyword",
            Kind::Function => "function",
            Kind::Str => "string",
            Kind::Number => "number",
            Kind::Literal => "constant",
            Kind::Comment => "comment",
            Kind::Quoted => "type",
            Kind::Param => "number",
            Kind::Operator => "operator",
        }
    }
}

const KEYWORDS: &[&str] = &[
    "SELECT", "FROM", "WHERE", "AND", "OR", "NOT", "IN", "IS", "AS", "ON",
    "JOIN", "INNER", "LEFT", "RIGHT", "FULL", "OUTER", "CROSS", "USING",
    "GROUP", "BY", "ORDER", "HAVING", "LIMIT", "OFFSET", "UNION", "ALL", "DISTINCT",
    "INSERT", "INTO", "VALUES", "UPDATE", "SET", "DELETE", "REPLACE", "MERGE",
    "CREATE", "ALTER", "DROP", "TRUNCATE", "TABLE", "VIEW", "INDEX", "PRIMARY", "KEY",
    "FOREIGN", "REFERENCES", "CONSTRAINT", "UNIQUE", "DEFAULT", "CHECK", "AUTO_INCREMENT",
    "CASE", "WHEN", "THEN", "ELSE", "END", "EXISTS", "BETWEEN", "LIKE", "ILIKE",
    "ASC", "DESC", "WITH", "RECURSIVE", "OVER", "PARTITION", "WINDOW", "RETURNING",
    "INTERVAL", "COALESCE", "IF", "ELSEIF", "BEGIN", "COMMIT", "ROLLBACK",
    "INT", "INTEGER", "BIGINT", "SMALLINT", "TINYINT", "DECIMAL", "NUMERIC",
    "FLOAT", "DOUBLE", "REAL", "CHAR", "VARCHAR", "TEXT", "DATE", "DATETIME",
    "TIMESTAMP", "TIME", "BOOLEAN", "BOOL", "BLOB", "CLOB", "JSON", "BINARY", "VARBINARY",
];

const LITERALS: &[&str] = &["NULL", "TRUE", "FALSE"];

fn is_ws(b: u8) -> bool {
    matches!(b, b' ' | b'\t' | b'\n' | b'\r' | 0x0b | 0x0c)
}
fn is_digit(b: u8) -> bool {
    b.is_ascii_digit()
}
fn is_ident_start(b: u8) -> bool {
    b.is_ascii_alphabetic() || b == b'_' || b == b'@' || b >= 0x80
}
fn is_ident_part(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_' || b == b'$' || b == b'@' || b >= 0x80
}
fn is_operator(b: u8) -> bool {
    matches!(b, b'=' | b'<' | b'>' | b'!' | b'|' | b'+' | b'-' | b'*' | b'/' | b'%' | b'^' | b'~')
}

fn next_nonspace(b: &[u8], from: usize) -> u8 {
    let mut i = from;
    while i < b.len() {
        if !is_ws(b[i]) {
            return b[i];
        }
        i += 1;
    }
    0
}

/// 跳到引号结束之后（支持连写两个引号与反斜杠转义）。
fn skip_quoted(b: &[u8], start: usize, quote: u8) -> usize {
    let n = b.len();
    let mut i = start + 1;
    while i < n {
        let c = b[i];
        if c == b'\\' && i + 1 < n {
            i += 2;
            continue;
        }
        if c == quote {
            if i + 1 < n && b[i + 1] == quote {
                i += 2;
                continue;
            }
            return i + 1;
        }
        i += 1;
    }
    n
}

fn skip_number(b: &[u8], start: usize) -> usize {
    let n = b.len();
    let mut i = start;
    while i < n && is_digit(b[i]) {
        i += 1;
    }
    if i < n && b[i] == b'.' {
        i += 1;
        while i < n && is_digit(b[i]) {
            i += 1;
        }
    }
    if i < n && (b[i] == b'e' || b[i] == b'E') {
        let mark = i;
        i += 1;
        if i < n && (b[i] == b'+' || b[i] == b'-') {
            i += 1;
        }
        if i < n && is_digit(b[i]) {
            while i < n && is_digit(b[i]) {
                i += 1;
            }
        } else {
            i = mark;
        }
    }
    i
}

fn identifier_kind(text: &str, b: &[u8], start: usize, end: usize) -> Option<Kind> {
    let word = &text[start..end];
    if LITERALS.iter().any(|k| k.eq_ignore_ascii_case(word)) {
        return Some(Kind::Literal);
    }
    if KEYWORDS.iter().any(|k| k.eq_ignore_ascii_case(word)) {
        return Some(Kind::Keyword);
    }
    if next_nonspace(b, end) == b'(' {
        return Some(Kind::Function);
    }
    None
}

/// 扫描一段 SQL，按位置升序返回 token（空白与普通标识符不出现在结果里）。
pub fn scan(text: &str) -> Vec<(usize, usize, Kind)> {
    let b = text.as_bytes();
    let n = b.len();
    let mut out: Vec<(usize, usize, Kind)> = Vec::new();
    if n > HIGHLIGHT_LIMIT {
        return out;
    }
    let mut i = 0usize;
    while i < n {
        let c = b[i];
        if is_ws(c) {
            i += 1;
            continue;
        }
        // 行注释 --
        if c == b'-' && i + 1 < n && b[i + 1] == b'-' {
            let mut end = i;
            while end < n && b[end] != b'\n' {
                end += 1;
            }
            out.push((i, end, Kind::Comment));
            i = end;
            continue;
        }
        // MySQL # 注释：仅在行首或空白之后生效
        if c == b'#' && (i == 0 || is_ws(b[i - 1])) {
            let mut end = i;
            while end < n && b[end] != b'\n' {
                end += 1;
            }
            out.push((i, end, Kind::Comment));
            i = end;
            continue;
        }
        // 块注释 /* ... */
        if c == b'/' && i + 1 < n && b[i + 1] == b'*' {
            let mut end = n;
            let mut j = i + 2;
            while j + 1 < n {
                if b[j] == b'*' && b[j + 1] == b'/' {
                    end = j + 2;
                    break;
                }
                j += 1;
            }
            out.push((i, end, Kind::Comment));
            i = end;
            continue;
        }
        // 单引号字符串
        if c == b'\'' {
            let end = skip_quoted(b, i, b'\'');
            out.push((i, end, Kind::Str));
            i = end;
            continue;
        }
        // 反引号 / 双引号标识符
        if c == b'`' || c == b'"' {
            let end = skip_quoted(b, i, c);
            out.push((i, end, Kind::Quoted));
            i = end;
            continue;
        }
        // 参数占位符
        if c == b'?' {
            out.push((i, i + 1, Kind::Param));
            i += 1;
            continue;
        }
        // 数字
        if is_digit(c) || (c == b'.' && i + 1 < n && is_digit(b[i + 1])) {
            let end = skip_number(b, i);
            out.push((i, end, Kind::Number));
            i = end;
            continue;
        }
        // 标识符 / 关键字 / 函数
        if is_ident_start(c) {
            let mut end = i + 1;
            while end < n && is_ident_part(b[end]) {
                end += 1;
            }
            if let Some(kind) = identifier_kind(text, b, i, end) {
                out.push((i, end, kind));
            }
            i = end;
            continue;
        }
        // 运算符（最多连吃 3 个）
        if is_operator(c) {
            let mut end = i + 1;
            while end < n && is_operator(b[end]) && end - i < 3 {
                end += 1;
            }
            out.push((i, end, Kind::Operator));
            i = end;
            continue;
        }
        i += 1;
    }
    out
}

#[derive(Default)]
pub struct SqlHighlighter {
    spans: Vec<(usize, usize, Kind)>,
}

impl InputHighlighter for SqlHighlighter {
    fn language(&self) -> SharedString {
        SharedString::from("sql")
    }

    fn update(
        &mut self,
        _edit: Option<InputEdit>,
        text: &Rope,
        _folding: bool,
        _window: &mut Window,
        cx: &mut Context<EditorState>,
    ) {
        let s = text.to_string();
        self.spans = scan(&s);
        cx.notify();
    }

    fn styles(&self, range: &Range<usize>, resolver: &dyn HighlightStyleResolver) -> Vec<(Range<usize>, HighlightStyle)> {
        let mut out: Vec<(Range<usize>, HighlightStyle)> = Vec::new();
        let start = range.start;
        let end = range.end;
        if end <= start {
            return out;
        }
        let mut cursor = start;
        let resolve = |kind: Kind| -> HighlightStyle {
            let mut st = resolver.style(kind.style_name()).unwrap_or_default();
            if kind == Kind::Comment {
                st.font_style = Some(FontStyle::Italic);
            }
            st
        };
        let idx = self.spans.partition_point(|(_, e, _)| *e <= start);
        for &(s, e, kind) in &self.spans[idx..] {
            if s >= end {
                break;
            }
            let rs = s.max(start);
            let re = e.min(end);
            if rs > cursor {
                out.push((cursor..rs, HighlightStyle::default()));
            }
            if re > rs {
                out.push((rs..re, resolve(kind)));
                cursor = re;
            }
        }
        if cursor < end {
            out.push((cursor..end, HighlightStyle::default()));
        }
        out
    }

    fn fold_ranges(&self, _text: &Rope) -> Vec<FoldRange> {
        Vec::new()
    }

    fn fold_ranges_for_edit(&self, _range: Range<usize>, _text: &Rope) -> Vec<FoldRange> {
        Vec::new()
    }
}

pub fn factory() -> InputHighlighterFactory {
    Rc::new(|lang: &str| -> Option<Box<dyn InputHighlighter>> {
        if lang.eq_ignore_ascii_case("sql") {
            Some(Box::new(SqlHighlighter::default()))
        } else {
            None
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kind_of(text: &str, needle: &str) -> Option<Kind> {
        let pos = text.find(needle).unwrap();
        scan(text)
            .into_iter()
            .find(|(a, b, _)| *a == pos && *b == pos + needle.len())
            .map(|(_, _, k)| k)
    }

    #[test]
    fn lex_sql_tokens() {
        let sql = "SELECT id, COUNT(*) AS n FROM `t_order` WHERE name = 'O''Brien' AND note = 'a\\'b' AND x = ? -- c1\n# c2\n/* c3 */ AND y = 1.5e2 OR z IS NULL AND active = TRUE";
        assert_eq!(kind_of(sql, "SELECT"), Some(Kind::Keyword));
        assert_eq!(kind_of(sql, "COUNT"), Some(Kind::Function));
        assert_eq!(kind_of(sql, "`t_order`"), Some(Kind::Quoted));
        assert_eq!(kind_of(sql, "'O''Brien'"), Some(Kind::Str));
        assert_eq!(kind_of(sql, "'a\\'b'"), Some(Kind::Str));
        assert_eq!(kind_of(sql, "?"), Some(Kind::Param));
        assert_eq!(kind_of(sql, "-- c1"), Some(Kind::Comment));
        assert_eq!(kind_of(sql, "# c2"), Some(Kind::Comment));
        assert_eq!(kind_of(sql, "/* c3 */"), Some(Kind::Comment));
        assert_eq!(kind_of(sql, "1.5e2"), Some(Kind::Number));
        assert_eq!(kind_of(sql, "NULL"), Some(Kind::Literal));
        assert_eq!(kind_of(sql, "TRUE"), Some(Kind::Literal));
        assert_eq!(kind_of(sql, "id"), None);
        // 字符集里 '--' 在字符串内部不能当注释
        let s2 = "SELECT '--not comment' FROM t";
        assert_eq!(scan(s2).iter().filter(|(_, _, k)| *k == Kind::Comment).count(), 0);
    }
}