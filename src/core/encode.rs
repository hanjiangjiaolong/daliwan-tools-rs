//! 编码类工具：Base64、URL 百分号编码、Unicode 转义。

use base64::{Engine as _, engine::general_purpose::{STANDARD as B64, URL_SAFE_NO_PAD}};

// ---------------------------------------------------------------- Base64

pub fn b64_encode(data: &[u8]) -> String {
    B64.encode(data)
}

/// URL-safe 字母表（`-` `_` 且无 `=` 填充）。
pub fn b64_encode_url_safe_no_pad(data: &[u8]) -> String {
    URL_SAFE_NO_PAD.encode(data)
}

/// 按字符集把文本编码成字节再转 Base64，返回 (结果, 字节数)。
pub fn b64_encode_with(text: &str, charset: Charset, url_safe: bool) -> (String, usize) {
    let bytes = charset.encode(text);
    let encoded = if url_safe { b64_encode_url_safe_no_pad(&bytes) } else { b64_encode(&bytes) };
    (encoded, bytes.len())
}

/// 解码 Base64 并按字符集还原为文本，返回 (文本, 解码后的字节数)。
pub fn b64_decode_with(text: &str, charset: Charset) -> Result<(String, usize), String> {
    let bytes = b64_decode(text)?;
    let n = bytes.len();
    Ok((charset.decode(&bytes), n))
}

/// 宽容解码：忽略空白、兼容 URL-safe 字符与缺失的 `=` 填充。
fn b64_decode(text: &str) -> Result<Vec<u8>, String> {
    let cleaned: String = text.chars().filter(|c| !c.is_whitespace()).collect();
    if cleaned.is_empty() {
        return Ok(Vec::new());
    }
    let normalized: String = cleaned
        .chars()
        .map(|c| match c {
            '-' => '+',
            '_' => '/',
            other => other,
        })
        .collect();
    let mut engine = base64::engine::GeneralPurpose::new(
        &base64::alphabet::STANDARD,
        base64::engine::GeneralPurposeConfig::new()
            .with_decode_allow_trailing_bits(true)
            .with_decode_padding_mode(base64::engine::DecodePaddingMode::Indifferent),
    );
    engine.decode(normalized.as_bytes()).map_err(|_| "不是合法的 Base64：检查是否含非法字符或填充错误".to_string())
}

pub fn b64_decode_to_bytes(text: &str) -> Result<Vec<u8>, String> {
    b64_decode(text)
}

/// 把 Base64 文本解成 UTF-8 字符串（非法 UTF-8 报错）。
pub fn b64_decode_text(text: &str) -> Result<String, String> {
    let bytes = b64_decode(text)?;
    String::from_utf8(bytes).map_err(|_| "解码结果不是合法的 UTF-8 文本".to_string())
}

// ---------------------------------------------------------------- URL

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum UrlRule {
    Form,
    Rfc3986,
}

impl UrlRule {
    pub fn display(&self) -> &'static str {
        match self {
            UrlRule::Form => "表单编码（空格 → +）",
            UrlRule::Rfc3986 => "RFC 3986（空格 → %20）",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Charset {
    Utf8,
    Gbk,
    Gb18030,
    Iso88591,
}

impl Charset {
    /// URL 编码页可选的字符集（与原版 UrlCodecPane 一致）。
    pub const ALL: [Charset; 3] = [Charset::Utf8, Charset::Gbk, Charset::Gb18030];
    /// Base64 文本模式可选的字符集（与原版 Base64Pane 一致，额外支持 ISO-8859-1）。
    pub const B64_ALL: [Charset; 4] = [Charset::Utf8, Charset::Gbk, Charset::Gb18030, Charset::Iso88591];
    pub fn display(&self) -> &'static str {
        match self {
            Charset::Utf8 => "UTF-8",
            Charset::Gbk => "GBK",
            Charset::Gb18030 => "GB18030",
            Charset::Iso88591 => "ISO-8859-1",
        }
    }
    fn encoding(&self) -> &'static encoding_rs::Encoding {
        match self {
            Charset::Utf8 => encoding_rs::UTF_8,
            Charset::Gbk => encoding_rs::GBK,
            Charset::Gb18030 => encoding_rs::GB18030,
            Charset::Iso88591 => encoding_rs::WINDOWS_1252, // 仅占位；ISO-8859-1 走下面的手工分支
        }
    }
    fn encode(&self, s: &str) -> Vec<u8> {
        match self {
            Charset::Utf8 => s.as_bytes().to_vec(),
            Charset::Iso88591 => s.chars().map(|c| if (c as u32) <= 0xFF { c as u8 } else { b'?' }).collect(),
            other => {
                let (bytes, _, _) = other.encoding().encode(s);
                bytes.into_owned()
            }
        }
    }
    fn decode(&self, bytes: &[u8]) -> String {
        match self {
            Charset::Utf8 => String::from_utf8_lossy(bytes).into_owned(),
            Charset::Iso88591 => bytes.iter().map(|&b| b as char).collect(),
            other => {
                let (text, _, _) = other.encoding().decode(bytes);
                text.into_owned()
            }
        }
    }
}

const UNRESERVED: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-._~";

pub fn url_encode(text: &str, rule: UrlRule, charset: Charset) -> String {
    match rule {
        UrlRule::Rfc3986 => {
            let mut out = String::with_capacity(text.len() * 2);
            for b in charset.encode(text) {
                if b.is_ascii_alphanumeric() || UNRESERVED.contains(&b) {
                    out.push(b as char);
                } else {
                    out.push_str(&format!("%{:02X}", b));
                }
            }
            out
        }
        UrlRule::Form => {
            // 与 java.net.URLEncoder 一致：字母数字与 - _ . * 保留，空格 → +
            let mut out = String::with_capacity(text.len() * 2);
            for b in charset.encode(text) {
                if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'*') {
                    out.push(b as char);
                } else if b == b' ' {
                    out.push('+');
                } else {
                    out.push_str(&format!("%{:02X}", b));
                }
            }
            out
        }
    }
}

pub fn url_decode(text: &str, rule: UrlRule, charset: Charset) -> Result<String, String> {
    let plus_is_space = rule == UrlRule::Form;
    let src = text.as_bytes();
    let mut bytes: Vec<u8> = Vec::with_capacity(src.len());
    let mut i = 0;
    while i < src.len() {
        let b = src[i];
        if b == b'%' {
            if i + 2 >= src.len() {
                return Err("存在非法的百分号转义序列（如 %ZZ）".into());
            }
            let hi = (src[i + 1] as char).to_digit(16);
            let lo = (src[i + 2] as char).to_digit(16);
            match (hi, lo) {
                (Some(h), Some(l)) => {
                    bytes.push(((h << 4) | l) as u8);
                    i += 3;
                }
                _ => return Err("存在非法的百分号转义序列（如 %ZZ）".into()),
            }
        } else if b == b'+' && plus_is_space {
            bytes.push(b' ');
            i += 1;
        } else {
            // 非百分号部分按原字符（多字节 UTF-8 原样保留）
            let ch_len = utf8_char_len(b);
            let end = (i + ch_len).min(src.len());
            bytes.extend_from_slice(&src[i..end]);
            i = end;
        }
    }
    Ok(charset.decode(&bytes))
}

fn utf8_char_len(b: u8) -> usize {
    if b < 0x80 { 1 } else if b >> 5 == 0b110 { 2 } else if b >> 4 == 0b1110 { 3 } else if b >> 3 == 0b11110 { 4 } else { 1 }
}

// ---------------------------------------------------------------- Unicode

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum UnicodeScope {
    NonAscii,
    All,
}

impl UnicodeScope {
    pub fn display(&self) -> &'static str {
        match self {
            UnicodeScope::NonAscii => "仅非 ASCII",
            UnicodeScope::All => "全部字符",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum LetterCase {
    Lower,
    Upper,
}

impl LetterCase {
    pub fn display(&self) -> &'static str {
        match self {
            LetterCase::Lower => "小写 \\u4e2d",
            LetterCase::Upper => "大写 \\u4E2D",
        }
    }
}

/// 转义为 \uXXXX（按 UTF-16 码元，emoji 输出代理对）。
pub fn unicode_escape(text: &str, scope: UnicodeScope, case: LetterCase) -> String {
    let mut out = String::with_capacity(text.len() * 2);
    for u in text.encode_utf16() {
        let needs = scope == UnicodeScope::All || u > 0x7F;
        if needs {
            match case {
                LetterCase::Lower => out.push_str(&format!("\\u{:04x}", u)),
                LetterCase::Upper => out.push_str(&format!("\\u{:04X}", u)),
            }
        } else {
            out.push(u as u8 as char);
        }
    }
    out
}

/// 还原 \uXXXX；非法或残缺序列原样保留。
pub fn unicode_unescape(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut units: Vec<u16> = Vec::new();
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '\\'
            && i + 5 < chars.len()
            && chars[i + 1] == 'u'
            && chars[i + 2..i + 6].iter().all(|c| c.is_ascii_hexdigit())
        {
            let hexs: String = chars[i + 2..i + 6].iter().collect();
            units.push(u16::from_str_radix(&hexs, 16).unwrap_or(0));
            i += 6;
        } else {
            if !units.is_empty() {
                out.push_str(&String::from_utf16_lossy(&units));
                units.clear();
            }
            out.push(chars[i]);
            i += 1;
        }
    }
    if !units.is_empty() {
        out.push_str(&String::from_utf16_lossy(&units));
    }
    out
}

/// 还原二次转义的 `\\uXXXX`（JSON 文本里残留的反斜杠-u）。
pub fn double_escaped_unicode_decode(text: &str) -> String {
    if !text.contains('\\') {
        return text.to_string();
    }
    let b: Vec<char> = text.chars().collect();
    let mut units: Vec<u16> = Vec::new();
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    while i < b.len() {
        let is_unit = i + 6 < b.len()
            && b[i] == '\\'
            && b[i + 1] == '\\'
            && (b[i + 2] == 'u' || b[i + 2] == 'U')
            && b[i + 3..i + 7].iter().all(|c| c.is_ascii_hexdigit());
        if is_unit {
            let hexs: String = b[i + 3..i + 7].iter().collect();
            units.push(u16::from_str_radix(&hexs, 16).unwrap_or(0));
            i += 7;
            continue;
        }
        if !units.is_empty() {
            out.push_str(&String::from_utf16_lossy(&units));
            units.clear();
        }
        out.push(b[i]);
        i += 1;
    }
    if !units.is_empty() {
        out.push_str(&String::from_utf16_lossy(&units));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_roundtrip() {
        let enc = b64_encode("你好, 大力丸".as_bytes());
        assert_eq!(b64_decode_text(&enc).unwrap(), "你好, 大力丸");
        assert_eq!(b64_decode_text("aGVsbG8").unwrap(), "hello");
    }

    #[test]
    fn base64_charset_and_url_safe() {
        // UTF-8 与 GBK 对同一中文产生不同字节与 Base64
        let (u8_out, n1) = b64_encode_with("中文", Charset::Utf8, false);
        assert_eq!(n1, 6);
        assert_eq!(u8_out, b64_encode("中文".as_bytes()));
        let (gbk_out, _) = b64_encode_with("中文", Charset::Gbk, false);
        assert_ne!(u8_out, gbk_out);
        assert_eq!(b64_decode_with(&gbk_out, Charset::Gbk).unwrap().0, "中文");
        // ISO-8859-1 单字节
        let (latin, n) = b64_encode_with("café", Charset::Iso88591, false);
        assert_eq!(n, 4);
        assert_eq!(b64_decode_with(&latin, Charset::Iso88591).unwrap().0, "café");
        // URL-safe：-_ 且无填充
        let (safe, _) = b64_encode_with("\u{00ff}\u{00fe}?", Charset::Iso88591, true);
        assert!(!safe.contains('+') && !safe.contains('/') && !safe.contains('='));
        assert_eq!(b64_decode_with(&safe, Charset::Iso88591).unwrap().0, "\u{00ff}\u{00fe}?");
        assert!(b64_decode_with("!!!", Charset::Utf8).unwrap_err().contains("不是合法的 Base64"));
    }

    #[test]
    fn url_roundtrip() {
        let enc = url_encode("a b/中文", UrlRule::Rfc3986, Charset::Utf8);
        assert_eq!(enc, "a%20b%2F%E4%B8%AD%E6%96%87");
        assert_eq!(url_decode(&enc, UrlRule::Rfc3986, Charset::Utf8).unwrap(), "a b/中文");
        let form = url_encode("a b", UrlRule::Form, Charset::Utf8);
        assert_eq!(form, "a+b");
        assert_eq!(url_decode("a+b", UrlRule::Form, Charset::Utf8).unwrap(), "a b");
        assert_eq!(url_decode("a+b", UrlRule::Rfc3986, Charset::Utf8).unwrap(), "a+b");
    }

    #[test]
    fn unicode_roundtrip() {
        let e = unicode_escape("中a", UnicodeScope::NonAscii, LetterCase::Lower);
        assert_eq!(e, "\\u4e2da");
        assert_eq!(unicode_unescape(&e), "中a");
        let emoji = unicode_escape("😀", UnicodeScope::All, LetterCase::Upper);
        assert_eq!(unicode_unescape(&emoji), "😀");
    }

    #[test]
    fn double_escape() {
        assert_eq!(double_escaped_unicode_decode("a\\\\u4f70b"), "a佰b");
    }
}