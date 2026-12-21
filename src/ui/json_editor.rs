//! JSON 代码编辑器的高亮器与状态封装。
//!
//! gpui-component 1.0 默认不带语法高亮后端（syntect / tree-sitter 是可选特性，会明显增大体积），
//! 这里实现一个轻量 JSON 词法高亮器，直接把样式名交给组件库的主题解析：
//! property（键）、string、number、boolean、constant（null）、punctuation。

use gpui::{Context, HighlightStyle, SharedString, Window};
use gpui_component::input::{
    EditorState, FoldRange, HighlightStyleResolver, InputEdit, InputHighlighter, InputHighlighterFactory,
};
use gpui_component::input::Rope;
use std::ops::Range;
use std::rc::Rc;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tok {
    Property,
    Str,
    Number,
    Boolean,
    Constant,
    Punct,
}

impl Tok {
    fn name(self) -> &'static str {
        match self {
            Tok::Property => "property",
            Tok::Str => "string",
            Tok::Number => "number",
            Tok::Boolean => "boolean",
            Tok::Constant => "constant",
            Tok::Punct => "punctuation",
        }
    }
}

#[derive(Default)]
pub struct JsonHighlighter {
    spans: Vec<(usize, usize, Tok)>,
}

fn is_ws(b: u8) -> bool {
    matches!(b, b' ' | b'\t' | b'\n' | b'\r')
}

fn lex(text: &str) -> Vec<(usize, usize, Tok)> {
    let b = text.as_bytes();
    let n = b.len();
    let mut out = Vec::new();
    let mut i = 0usize;
    while i < n {
        let c = b[i];
        if is_ws(c) {
            i += 1;
            continue;
        }
        if c == b'"' {
            let start = i;
            i += 1;
            while i < n {
                if b[i] == b'\\' {
                    i += 2;
                } else if b[i] == b'"' {
                    i += 1;
                    break;
                } else {
                    i += 1;
                }
            }
            let end = i.min(n);
            // 键：字符串后面（跳过空白）紧跟冒号
            let mut j = end;
            while j < n && is_ws(b[j]) {
                j += 1;
            }
            let tok = if j < n && b[j] == b':' { Tok::Property } else { Tok::Str };
            out.push((start, end, tok));
            continue;
        }
        if c == b'-' || c.is_ascii_digit() {
            let start = i;
            if c == b'-' {
                i += 1;
            }
            while i < n && b[i].is_ascii_digit() {
                i += 1;
            }
            if i < n && b[i] == b'.' {
                i += 1;
                while i < n && b[i].is_ascii_digit() {
                    i += 1;
                }
            }
            if i < n && (b[i] == b'e' || b[i] == b'E') {
                i += 1;
                if i < n && (b[i] == b'+' || b[i] == b'-') {
                    i += 1;
                }
                while i < n && b[i].is_ascii_digit() {
                    i += 1;
                }
            }
            out.push((start, i, Tok::Number));
            continue;
        }
        if text[i..].starts_with("true") || text[i..].starts_with("false") {
            let tok = Tok::Boolean;
            let end = i + if text[i..].starts_with("true") { 4 } else { 5 };
            out.push((i, end, tok));
            i = end;
            continue;
        }
        if text[i..].starts_with("null") {
            out.push((i, i + 4, Tok::Constant));
            i += 4;
            continue;
        }
        if matches!(c, b'{' | b'}' | b'[' | b']' | b',' | b':') {
            out.push((i, i + 1, Tok::Punct));
            i += 1;
            continue;
        }
        // 其余字符（UTF-8 多字节或非法字符）：跳过一个完整字符
        let ch_len = text[i..].chars().next().map(|ch| ch.len_utf8()).unwrap_or(1);
        i += ch_len;
    }
    out
}

impl InputHighlighter for JsonHighlighter {
    fn language(&self) -> SharedString {
        SharedString::from("json")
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
        self.spans = lex(&s);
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
        let mut resolve = |tok: Tok| -> HighlightStyle {
            let mut st = resolver.style(tok.name()).unwrap_or_default();
            if tok == Tok::Punct {
                // 标点弱化一点，避免干扰主体内容
                st.color = None;
            }
            st
        };
        // spans 有序；二分找到第一个结束位置大于 start 的段
        let idx = self.spans.partition_point(|(_, e, _)| *e <= start);
        for &(s, e, tok) in &self.spans[idx..] {
            if s >= end {
                break;
            }
            let rs = s.max(start);
            let re = e.min(end);
            if rs > cursor {
                out.push((cursor..rs, HighlightStyle::default()));
            }
            if re > rs {
                out.push((rs..re, resolve(tok)));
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
        if lang.eq_ignore_ascii_case("json") || lang.eq_ignore_ascii_case("jsonc") {
            Some(Box::new(JsonHighlighter::default()))
        } else {
            None
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lex_json_priorities() {
        let s = r#"{"a":1,"b":"x:y","c":true,"d":null,"e":[1.5e3,-2]}"#;
        let spans = lex(s);
        let find = |needle: &str| {
            let pos = s.find(needle).unwrap();
            spans.iter().find(|(a, b, _)| *a == pos && *b == pos + needle.len()).map(|(_, _, t)| *t)
        };
        assert_eq!(find("\"a\""), Some(Tok::Property));
        assert_eq!(find("\"x:y\""), Some(Tok::Str));
        assert_eq!(find("1"), Some(Tok::Number));
        assert_eq!(find("true"), Some(Tok::Boolean));
        assert_eq!(find("null"), Some(Tok::Constant));
        assert_eq!(find("1.5e3"), Some(Tok::Number));
        assert_eq!(find("-2"), Some(Tok::Number));
        // 每个字节都被完整覆盖（空白除外）
        let mut covered = 0usize;
        for (a, b, _) in &spans {
            assert!(*b > *a);
            if *a >= covered {
                covered = *b;
            }
        }
        assert_eq!(covered, s.len());
    }
}