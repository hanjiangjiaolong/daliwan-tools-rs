//! 图标：以 SVG 资产形式提供给 gpui（stroke=currentColor，由 text_color 着色）。
//!
//! 图标全部重绘为统一的 24×24 线性网格：1.7px 描边、圆头圆角、2px 安全边距，
//! 风格偏 Fluent / Argus 的轻量线条，避免旧版 16 网格在侧栏里显得拥挤。

use gpui::{AssetSource, Result, SharedString};
use std::borrow::Cow;

/// (名称, 路径数据)。所有路径使用同一个 viewBox 与描边规范。
pub const ICONS: &[(&str, &str)] = &[
    ("hash", "M10 3L8 21 M16 3l-2 18 M4 9h17 M3 15h17"),
    ("cipher", "M6 10h12a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2v-8a2 2 0 0 1 2-2Z M8 10V7a4 4 0 0 1 8 0v3 M12 14v2 M12 18h.01"),
    ("rsa", "M7.5 3a4.5 4.5 0 1 0 0 9 4.5 4.5 0 1 0 0-9Z M10.7 10.7 20 20 M16.5 16.5l2.5-2.5 M14 14l2-2"),
    ("base64", "M8 4H6a2 2 0 0 0-2 2v12a2 2 0 0 0 2 2h2 M16 4h2a2 2 0 0 1 2 2v12a2 2 0 0 1-2 2h-2 M9 9h6 M9 12h6 M9 15h4"),
    ("url", "M10 13a5 5 0 0 0 7.07 0l2.12-2.12a5 5 0 0 0-7.07-7.07l-1.21 1.21 M14 11a5 5 0 0 0-7.07 0l-2.12 2.12a5 5 0 0 0 7.07 7.07l1.21-1.21"),
    ("unicode", "M6 4v7a6 6 0 0 0 12 0V4 M4 4h4 M16 4h4"),
    ("timestamp", "M12 3a9 9 0 1 0 0 18 9 9 0 1 0 0-18Z M12 7v5l3.5 2"),
    ("qrcode", "M6 4h4a2 2 0 0 1 2 2v4a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2V6a2 2 0 0 1 2-2Z M16 4h2a2 2 0 0 1 2 2v4a2 2 0 0 1-2 2h-2a2 2 0 0 1-2-2V6a2 2 0 0 1 2-2Z M6 14h4a2 2 0 0 1 2 2v2a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2v-2a2 2 0 0 1 2-2Z M14 14h2v2h-2Z M18 14h2 M18 18h2v2h-2Z M14 19h2"),
    ("ocr", "M3 7V5a2 2 0 0 1 2-2h2 M17 3h2a2 2 0 0 1 2 2v2 M21 17v2a2 2 0 0 1-2 2h-2 M7 21H5a2 2 0 0 1-2-2v-2 M7 8h10 M7 12h8 M7 16h6"),
    ("diff", "M4 5h6a1 1 0 0 1 1 1v12a1 1 0 0 1-1 1H4a1 1 0 0 1-1-1V6a1 1 0 0 1 1-1Z M14 5h6a1 1 0 0 1 1 1v12a1 1 0 0 1-1 1h-6a1 1 0 0 1-1-1V6a1 1 0 0 1 1-1Z"),
    ("img-meta", "M5 3h14a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2Z M3 16l5-5a2 2 0 0 1 2.8 0L16 16 M14 14l1.6-1.6a2 2 0 0 1 2.8 0L21 14.6 M9.5 8.5a1.5 1.5 0 1 1-3 0 1.5 1.5 0 0 1 3 0Z"),
    ("json", "M8 3H7a2 2 0 0 0-2 2v4a2 2 0 0 1-2 2 2 2 0 0 1 2 2v4a2 2 0 0 0 2 2h1 M16 3h1a2 2 0 0 1 2 2v4a2 2 0 0 0 2 2 2 2 0 0 0-2 2v4a2 2 0 0 1-2 2h-1"),
    ("sql", "M12 2a8 3 0 1 0 0 6 8 3 0 1 0 0-6Z M4 5v6c0 1.66 3.58 3 8 3s8-1.34 8-3V5 M4 11v6c0 1.66 3.58 3 8 3s8-1.34 8-3v-6"),
    ("uuid", "M4 8a2 2 0 0 1 2-2h12a2 2 0 0 1 2 2v1a3 3 0 0 0 0 6v1a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2v-1a3 3 0 0 0 0-6V8Z M13 7v2 M13 11v2 M13 15v2"),
    ("pdf-tools", "M7 3h7l4 4v13a1 1 0 0 1-1 1H7a1 1 0 0 1-1-1V4a1 1 0 0 1 1-1Z M14 3v4h4 M9 12h6 M9 16h4"),
    ("img2pdf", "M7 3h8l4 4v13a1 1 0 0 1-1 1H7a1 1 0 0 1-1-1V4a1 1 0 0 1 1-1Z M15 3v4h4 M9 18l3-3.5 2 2.2 1.6-1.6L18 18 M10 11.5h.01"),
    ("settings", "M21 4h-7 M10 4H3 M21 12h-9 M8 12H3 M21 20h-5 M12 20H3 M14 2v4 M8 10v4 M16 18v4"),
    ("moon", "M12 3a6 6 0 0 0 9 9 9 9 0 1 1-9-9Z"),
    ("auto", "M4 5h16a1 1 0 0 1 1 1v9a1 1 0 0 1-1 1H4a1 1 0 0 1-1-1V6a1 1 0 0 1 1-1Z M8 20h8 M12 16v4"),
    ("sun", "M12 8a4 4 0 1 0 0 8 4 4 0 1 0 0-8Z M12 2v2 M12 20v2 M4.93 4.93l1.41 1.41 M17.66 17.66l1.41 1.41 M2 12h2 M20 12h2 M4.93 19.07l1.41-1.41 M17.66 6.34l1.41-1.41"),
    ("back", "M19 12H5 M11 6l-6 6 6 6"),
    ("more", "M6 9l6 6 6-6"),
    ("info", "M12 3a9 9 0 1 0 0 18 9 9 0 1 0 0-18Z M12 16v-4 M12 8h.01"),
    ("check", "M20 6 9 17l-5-5"),
    ("close", "M18 6 6 18 M6 6l12 12"),
    ("plus", "M12 5v14 M5 12h14"),
    ("folder", "M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2Z"),
    ("copy", "M9 9h10a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H9a2 2 0 0 1-2-2v-8a2 2 0 0 1 2-2Z M5 15H4a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h8a2 2 0 0 1 2 2v1"),
    ("search", "M11 4a7 7 0 1 0 0 14 7 7 0 1 0 0-14Z M16.2 16.2 21 21"),
    ("swap", "M4 8h15 M15 4l4 4-4 4 M20 16H5 M9 12l-4 4 4 4"),
    ("shield", "M12 2 4 5v6c0 5 3.4 8.7 8 11 4.6-2.3 8-6 8-11V5l-8-3Z M9 12l2 2 4-4"),
];

fn svg_body(name: &str) -> Option<String> {
    let (_, d) = ICONS.iter().find(|(n, _)| *n == name)?;
    Some(format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round"><path d="{}"/></svg>"##,
        d
    ))
}

pub struct Assets;

impl AssetSource for Assets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        let name = path.strip_prefix("icons/").and_then(|p| p.strip_suffix(".svg"));
        if let Some(name) = name {
            if let Some(body) = svg_body(name) {
                return Ok(Some(Cow::Owned(body.into_bytes())));
            }
            return Ok(None);
        }
        Ok(None)
    }

    fn list(&self, _path: &str) -> Result<Vec<SharedString>> {
        Ok(Vec::new())
    }
}