//! 文件级转换：资源管理器右键菜单与命令行共用的文件转换入口。
//!
//! # 模块分工
//! - 本文件：命令行参数解析、动作枚举、输出文件命名、分发与日志；
//! - `office`：Office / ODF / RTF → PDF；
//! - `pdf_write`：纯 Rust 生成带中文字体的 PDF（printpdf 封装）；
//! - `pdf_extract`：PDF → Word / Excel / PPT / TXT / PNG / 长图，以及压缩 PDF（hayro + lopdf）；
//! - `images`：AVIF 解码与图片智能压缩；
//! - `data`：CSV → Excel / PDF、SVG / SVGZ → ICO；
//! - `dialog`：命令行 / 右键触发的转换结果摘要与原生消息框。
//!
//! # 命令行约定
//! ```text
//! daliwan-tools.exe <动作参数> [--compress-level high|normal|small] [--no-ui] <文件1> [文件2 ...]
//! ```
//! 所有动作均输出到输入文件所在目录，重名时自动追加 `(1)`、`(2)`，不覆盖原文件。
//! 右键菜单只负责把 `--动作参数 "%1"` 传给程序，实际转换全部走同一套 `parse_cli → run_action`。

pub mod data;
pub mod dialog;
pub mod images;
pub mod office;
pub mod pdf_extract;
pub mod pdf_write;

use crate::core::image_meta::CompressLevel;
use std::path::{Path, PathBuf};

/// 单个文件的转换结果：成功时带输出路径（可能为目录或多个文件），失败时带可读错误。
#[derive(Clone, Debug)]
pub struct Outcome {
    pub input: PathBuf,
    pub output: Option<PathBuf>,
    pub error: Option<String>,
    pub note: Option<String>,
}

impl Outcome {
    pub fn ok(input: &Path, output: &Path) -> Self {
        Self { input: input.to_path_buf(), output: Some(output.to_path_buf()), error: None, note: None }
    }
    pub fn ok_note(input: &Path, output: Option<PathBuf>, note: &str) -> Self {
        Self { input: input.to_path_buf(), output, error: None, note: Some(note.to_string()) }
    }
    pub fn fail(input: &Path, msg: &str) -> Self {
        Self { input: input.to_path_buf(), output: None, error: Some(msg.to_string()), note: None }
    }
    pub fn output_len(&self) -> Option<u64> {
        self.output.as_ref().and_then(|p| std::fs::metadata(p).ok()).map(|m| m.len())
    }
}

/// 压缩档位：同时作用于图片压缩（色彩量化 / JPEG 质量 / 长边上限）与 PDF 内嵌图片重压。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Level {
    High,
    Normal,
    Small,
}

impl Level {
    pub fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "high" => Some(Level::High),
            "normal" => Some(Level::Normal),
            "small" | "compact" | "tiny" => Some(Level::Small),
            _ => None,
        }
    }
    pub fn image_level(self) -> CompressLevel {
        match self {
            Level::High => CompressLevel::High,
            Level::Normal => CompressLevel::Normal,
            Level::Small => CompressLevel::Compact,
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Level::High => "高质量",
            Level::Normal => "标准",
            Level::Small => "小体积",
        }
    }
}

/// 转换动作（与右键菜单项、命令行参数一一对应）。
///
/// 前 4 个负责「进入 PDF/Office」，其后 7 个为 PDF 逆转换与压缩，
/// 最后 4 个处理 AVIF / CSV / SVG / 图片压缩等垂直场景。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Action {
    /// Word / Excel / PPT / ODF / RTF → PDF（按扩展名自动识别，`.csv` 请用 `CsvToPdf`）
    ToPdf,
    /// 一张或多张图片 → 单个 PDF（多张时合并为《图片合集.pdf》）
    ImageToPdf,
    ToDocx,
    ToXlsx,
    ToPptx,
    ToTxt,
    PdfToImage,
    PdfToLongImage,
    CompressPdf,
    AvifToJpg,
    AvifToPng,
    CsvToXlsx,
    CsvToPdf,
    SvgToIco,
    CompressImage,
}

impl Action {
    pub fn flag(self) -> &'static str {
        match self {
            Action::ToPdf => "--to-pdf",
            Action::ImageToPdf => "--image-to-pdf",
            Action::ToDocx => "--to-docx",
            Action::ToXlsx => "--to-xlsx",
            Action::ToPptx => "--to-pptx",
            Action::ToTxt => "--to-txt",
            Action::PdfToImage => "--to-image",
            Action::PdfToLongImage => "--to-long-image",
            Action::CompressPdf => "--compress-pdf",
            Action::AvifToJpg => "--avif-to-jpg",
            Action::AvifToPng => "--avif-to-png",
            Action::CsvToXlsx => "--csv-to-xlsx",
            Action::CsvToPdf => "--csv-to-pdf",
            Action::SvgToIco => "--svg-to-ico",
            Action::CompressImage => "--compress-image",
        }
    }

    pub fn from_flag(s: &str) -> Option<Self> {
        let l = s.trim().to_ascii_lowercase();
        Some(match l.as_str() {
            "--to-pdf" => Action::ToPdf,
            "--image-to-pdf" => Action::ImageToPdf,
            "--to-docx" => Action::ToDocx,
            "--to-xlsx" => Action::ToXlsx,
            "--to-pptx" => Action::ToPptx,
            "--to-txt" => Action::ToTxt,
            "--to-image" => Action::PdfToImage,
            "--to-long-image" => Action::PdfToLongImage,
            "--compress-pdf" => Action::CompressPdf,
            "--avif-to-jpg" => Action::AvifToJpg,
            "--avif-to-png" => Action::AvifToPng,
            "--csv-to-xlsx" => Action::CsvToXlsx,
            "--csv-to-pdf" => Action::CsvToPdf,
            "--svg-to-ico" => Action::SvgToIco,
            "--compress-image" => Action::CompressImage,
            _ => return None,
        })
    }
}

/// 从命令行参数里解析转换动作、压缩级别与待处理文件。
///
/// 返回 `None` 表示当前参数不是文件转换命令（例如双击启动 GUI、或参数里没有任何动作开关）。
/// 返回值中的 `no_ui` 为 true 时忽略结果弹窗，适用于脚本 / 自动化调用。
/// 支持 `--compress-level small` 与 `--compress-level=small` 两种写法（`--pdf-level` 等价）。
pub fn parse_cli(args: &[String]) -> Option<(Action, Level, Vec<PathBuf>, bool)> {
    let mut action: Option<Action> = None;
    let mut level: Option<Level> = None;
    let mut files: Vec<PathBuf> = Vec::new();
    let mut no_ui = false;
    let mut i = 0;
    while i < args.len() {
        let a = &args[i];
        let low = a.trim().to_ascii_lowercase();
        if low == "--no-ui" {
            no_ui = true;
        } else if let Some(act) = Action::from_flag(&low) {
            if action.is_none() {
                action = Some(act);
            }
        } else if low == "--compress-level" || low == "--pdf-level" {
            if i + 1 < args.len() {
                if let Some(l) = Level::parse(&args[i + 1]) {
                    level = Some(l);
                }
                i += 1;
            }
        } else if let Some(v) = low.strip_prefix("--compress-level=").or_else(|| low.strip_prefix("--pdf-level=")) {
            if let Some(l) = Level::parse(v) {
                level = Some(l);
            }
        } else if a.starts_with("--") {
            // 忽略不认识的选项（原版启动器对未知参数也会放行）
        } else {
            files.push(PathBuf::from(a));
        }
        i += 1;
    }
    action.map(|a| (a, level.unwrap_or(Level::Normal), files, no_ui))
}

/// `目录/name.ext` 重名时追加 `(1)`、`(2)`，绝不覆盖已有文件。
pub fn unique_path(dir: &Path, file_name: &str) -> PathBuf {
    let first = dir.join(file_name);
    if !first.exists() {
        return first;
    }
    let (base, ext) = split_name(file_name);
    for index in 1..=999 {
        let cand = dir.join(format!("{}({}){}", base, index, ext));
        if !cand.exists() {
            return cand;
        }
    }
    first
}

/// 为多页 PDF 转图片创建不重名的输出目录（`三页样本`、`三页样本(1)`…）。
pub fn unique_dir(dir: &Path, name: &str) -> PathBuf {
    let first = dir.join(name);
    if !first.exists() {
        return first;
    }
    for index in 1..=999 {
        let cand = dir.join(format!("{}({})", name, index));
        if !cand.exists() {
            return cand;
        }
    }
    first
}

/// 拆分文件名为主干与小写扩展名（扩展名带点，如 `.PDF` → `.pdf`）。
pub fn split_name(name: &str) -> (String, String) {
    match name.rfind('.') {
        Some(i) if i > 0 => (name[..i].to_string(), name[i..].to_ascii_lowercase()),
        _ => (name.to_string(), String::new()),
    }
}

/// 取文件主干名；异常路径回退为 `output`，保证输出文件名永不为空。
pub fn file_stem(path: &Path) -> String {
    path.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| "output".into())
}

/// 取输入文件所在目录；没有父目录时退化为当前目录。
pub fn parent_dir(path: &Path) -> PathBuf {
    path.parent().map(|p| p.to_path_buf()).unwrap_or_else(|| PathBuf::from("."))
}

/// 取带点的小写扩展名（如 `.Docx` → `.docx`）。
pub fn ext_lower(path: &Path) -> String {
    path.extension().map(|s| format!(".{}", s.to_string_lossy().to_ascii_lowercase())).unwrap_or_default()
}

/// 追加一行转换日志到 `~/.daliwan/convert.log`（失败静默，不影响主流程）。
pub fn log_line(line: &str) {
    let home = std::env::var("USERPROFILE").or_else(|_| std::env::var("HOME")).unwrap_or_else(|_| ".".into());
    let dir = PathBuf::from(home).join(".daliwan");
    let _ = std::fs::create_dir_all(&dir);
    let file = dir.join("convert.log");
    use std::io::Write;
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(&file) {
        let now = chrono::Local::now().format("%Y-%m-%d %H:%M:%S");
        let _ = writeln!(f, "[{}] {}", now, line.replace('\n', " "));
    }
}

/// 单文件转换的公共批处理循环：统一处理文件存在性校验、耗时统计、日志记录与结果封装。
///
/// 闭包 `f` 只需要返回 `Ok((输出文件列表, 提示信息))` 或 `Err(错误文本)`；
/// 输出列表为空视为「跳过」（例如压缩后体积未变小）。
fn run_one<F>(action: Action, files: &[PathBuf], f: F) -> Vec<Outcome>
where
    F: Fn(&Path, Action) -> Result<(Vec<PathBuf>, Option<String>), String>,
{
    let mut outcomes = Vec::new();
    for file in files {
        let started = std::time::Instant::now();
        if !file.is_file() {
            let msg = "文件不存在或已被移动".to_string();
            log_line(&format!("[fail] {} : {}", file.display(), msg));
            outcomes.push(Outcome::fail(file, &msg));
            continue;
        }
        match f(file, action) {
            Ok((outs, note)) => {
                let first = outs.first().cloned();
                if let Some(o) = &first {
                    let extra = if outs.len() > 1 { format!(" 等 {} 个文件", outs.len()) } else { String::new() };
                    log_line(&format!(
                        "[ok] {} -> {}{} ({}, {} ms)",
                        file.display(),
                        o.display(),
                        extra,
                        action.flag(),
                        started.elapsed().as_millis()
                    ));
                } else {
                    log_line(&format!("[skip] {} ({}, {} ms)", file.display(), action.flag(), started.elapsed().as_millis()));
                }
                outcomes.push(Outcome::ok_note(file, first, note.as_deref().unwrap_or(if outs.is_empty() { "已跳过：压缩后体积未减小" } else { "" })));
            }
            Err(e) => {
                log_line(&format!("[fail] {} : {}", file.display(), e));
                outcomes.push(Outcome::fail(file, &e));
            }
        }
    }
    outcomes
}

/// 执行一次转换动作，返回每个输入文件的结果。
pub fn run_action(action: Action, files: &[PathBuf], level: Level) -> Vec<Outcome> {
    if files.is_empty() {
        return Vec::new();
    }
    match action {
        Action::ImageToPdf => {
            // 图片 → PDF：单张同名，多张合成「图片合集.pdf」，放在第一张所在目录。
            let mut valid: Vec<PathBuf> = Vec::new();
            let mut outcomes = Vec::new();
            for f in files {
                if f.is_file() {
                    valid.push(f.clone());
                } else {
                    outcomes.push(Outcome::fail(f, "文件不存在或已被移动"));
                }
            }
            if valid.is_empty() {
                return outcomes;
            }
            let started = std::time::Instant::now();
            let dir = parent_dir(&valid[0]);
            let name = if valid.len() == 1 {
                format!("{}.pdf", file_stem(&valid[0]))
            } else {
                "图片合集.pdf".to_string()
            };
            let out = unique_path(&dir, &name);
            match crate::core::pdf_tool::images_to_pdf(&valid, &out, crate::core::pdf_tool::PageFit::ImageSize) {
                Ok(n) => {
                    log_line(&format!(
                        "[ok] image-to-pdf -> {} ({} 页, {} ms)",
                        out.display(),
                        n,
                        started.elapsed().as_millis()
                    ));
                    // 多张时把所有输入都标成该输出；单张按原样
                    if valid.len() == 1 {
                        outcomes.push(Outcome::ok(&valid[0], &out));
                    } else {
                        for v in &valid {
                            outcomes.push(Outcome::ok_note(v, Some(out.clone()), "已合并到图片合集.pdf"));
                        }
                    }
                }
                Err(e) => {
                    log_line(&format!("[fail] image-to-pdf : {}", e));
                    for v in &valid {
                        outcomes.push(Outcome::fail(v, &e));
                    }
                }
            }
            outcomes
        }
        Action::ToPdf => run_one(action, files, |p, _| {
            let out = office::convert_to_pdf(p)?;
            Ok((vec![out], None))
        }),
        Action::ToDocx | Action::ToXlsx | Action::ToPptx | Action::ToTxt => run_one(action, files, |p, a| {
            let out = pdf_extract::pdf_to_office(p, a)?;
            Ok((vec![out], None))
        }),
        Action::PdfToImage => run_one(action, files, |p, _| {
            let outs = pdf_extract::pdf_to_png(p)?;
            Ok((outs, None))
        }),
        Action::PdfToLongImage => run_one(action, files, |p, _| {
            let outs = pdf_extract::pdf_to_long_image(p)?;
            Ok((outs, None))
        }),
        Action::CompressPdf => run_one(action, files, |p, _| {
            match pdf_extract::compress_pdf(p, level)? {
                Some((out, note)) => Ok((vec![out], Some(note))),
                None => Ok((vec![], Some("已跳过：压缩后体积未减小或文档内没有可压缩图片".into()))),
            }
        }),
        Action::AvifToJpg | Action::AvifToPng => run_one(action, files, |p, a| {
            let out = images::avif_to_image(p, a == Action::AvifToPng)?;
            Ok((vec![out], None))
        }),
        Action::CsvToXlsx => run_one(action, files, |p, _| {
            let out = data::csv_to_xlsx(p)?;
            Ok((vec![out], None))
        }),
        Action::CsvToPdf => run_one(action, files, |p, _| {
            let out = data::csv_to_pdf(p)?;
            Ok((vec![out], None))
        }),
        Action::SvgToIco => run_one(action, files, |p, _| {
            let out = data::svg_to_ico(p)?;
            Ok((vec![out], None))
        }),
        Action::CompressImage => run_one(action, files, |p, _| {
            match images::compress_image_file(p, level)? {
                Some((out, note)) => Ok((vec![out], Some(note))),
                None => Ok((vec![], Some("已跳过：压缩后体积未减小".into()))),
            }
        }),
    }
}

pub fn format_size(n: u64) -> String {
    if n >= 1024 * 1024 {
        format!("{:.2} MB", n as f64 / 1024.0 / 1024.0)
    } else if n >= 1024 {
        format!("{:.1} KB", n as f64 / 1024.0)
    } else {
        format!("{} B", n)
    }
}