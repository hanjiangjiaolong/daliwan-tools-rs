//! OCR 文字识别核心：内置 PP-OCRv4（检测 + 识别）ONNX 模型。
//!
//! 模型与字典通过 `include_bytes!` / `include_str!` 打进可执行文件，用户机器上
//! 不需要额外安装任何运行时；推理由 oar-ocr 调用 ONNX Runtime（静态链接）完成。
//! 模型只在首次用到时初始化并缓存在进程内，识别串行执行。
//!
//! 「自动纠正方向」：对整图再尝试一次旋转 180° 后的识别，与原方向结果按
//! 「有效字符数 × 置信度」打分择优，倒置的截图 / 扫描件可自动转正。

use oar_ocr::oarocr::{OAROCR, OAROCRBuilder};
use std::sync::{Mutex, OnceLock};
use std::time::Instant;

const DET_MODEL: &[u8] = include_bytes!("../../assets/ocr/ch_PP-OCRv4_det_infer.onnx");
const REC_MODEL: &[u8] = include_bytes!("../../assets/ocr/ch_PP-OCRv4_rec_infer.onnx");
const DICT: &str = include_str!("../../assets/ocr/ppocr_keys_v1.txt");

/// 引擎描述，与界面展示保持一致。
pub const ENGINE_DESC: &str = "RapidOCR · PP-OCRv4（内置，无需安装）";

pub struct OcrOutcome {
    pub text: Result<String, String>,
    pub elapsed_ms: u128,
}

static ENGINE: OnceLock<Mutex<Option<OAROCR>>> = OnceLock::new();

fn engine_slot() -> &'static Mutex<Option<OAROCR>> {
    ENGINE.get_or_init(|| Mutex::new(None))
}

fn build_engine() -> Result<OAROCR, String> {
    OAROCRBuilder::new(DET_MODEL, REC_MODEL, "")
        .character_dict_content(DICT)
        .build()
        .map_err(|e| format!("OCR 引擎加载失败：{e}"))
}

/// 预先加载并缓存检测 + 识别引擎，失败留给正式识别时再提示。
pub fn warmup() -> Result<(), String> {
    let mut guard = engine_slot().lock().unwrap_or_else(|e| e.into_inner());
    if guard.is_none() {
        *guard = Some(build_engine()?);
    }
    Ok(())
}

struct Pass {
    lines: Vec<String>,
    score: f64,
}

fn run_pass(engine: &OAROCR, img: image::RgbImage) -> Result<Pass, String> {
    let results = engine.predict(vec![img]).map_err(|e| format!("识别失败：{e}"))?;
    let mut lines = Vec::new();
    let mut score = 0.0f64;
    for result in &results {
        for region in &result.text_regions {
            if let Some((text, conf)) = region.text_with_confidence() {
                let t = text.trim();
                if !t.is_empty() {
                    let chars = t.chars().count() as f64;
                    score += chars * (conf.max(0.01) as f64);
                    lines.push(t.to_string());
                }
            }
        }
    }
    Ok(Pass { lines, score })
}

fn choose_better(a: Pass, b: Pass) -> Vec<String> {
    if b.score > a.score { b.lines } else { a.lines }
}

/// 识别图片字节中的文字，按文本框顺序以换行拼接。
pub fn recognize(image_bytes: &[u8], detect_angle: bool) -> Result<String, String> {
    let img = image::load_from_memory(image_bytes)
        .map_err(|e| format!("图片无法读取：{e}"))?
        .to_rgb8();

    let mut guard = engine_slot().lock().unwrap_or_else(|e| e.into_inner());
    if guard.is_none() {
        *guard = Some(build_engine()?);
    }
    let engine = guard.as_ref().ok_or_else(|| "OCR 引擎未初始化".to_string())?;

    let first = run_pass(engine, img.clone())?;
    let lines = if detect_angle {
        let rotated = image::imageops::rotate180(&img);
        let second = run_pass(engine, rotated)?;
        choose_better(first, second)
    } else {
        first.lines
    };

    if lines.is_empty() {
        return Err("未识别到文字，试试更清晰的图片，或勾选「自动纠正方向」".to_string());
    }
    Ok(lines.join("\n"))
}

/// 带耗时统计的识别接口（供界面后台线程使用）。
pub fn recognize_timed(image_bytes: &[u8], detect_angle: bool) -> OcrOutcome {
    let t0 = Instant::now();
    let text = recognize(image_bytes, detect_angle);
    OcrOutcome { text, elapsed_ms: t0.elapsed().as_millis() }
}

/// 识别并返回每一个文本框，便于后续扩展按行复制等功能。
#[allow(dead_code)]
pub fn recognize_lines(image_bytes: &[u8], detect_angle: bool) -> Result<Vec<String>, String> {
    recognize(image_bytes, detect_angle).map(|s| {
        s.lines().map(|l| l.trim().to_string()).filter(|l| !l.is_empty()).collect()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_bytes_gives_readable_error() {
        let err = recognize(&[0, 1, 2, 3], false).unwrap_err();
        assert!(err.contains("图片无法读取"), "unexpected: {err}");
    }

    #[test]
    fn engine_builds_and_recognizes_blank_image_as_no_text() {
        // 纯白图：不应 panic，且应提示未识别到文字；同时验证模型已正确内置。
        let img = image::RgbImage::from_pixel(64, 32, image::Rgb([255, 255, 255]));
        let mut png = std::io::Cursor::new(Vec::new());
        image::DynamicImage::ImageRgb8(img)
            .write_to(&mut png, image::ImageFormat::Png)
            .unwrap();
        match recognize(png.get_ref(), false) {
            Ok(_) => panic!("纯白图不应识别出文字"),
            Err(e) => assert!(e.contains("未识别到文字"), "unexpected: {e}"),
        }
    }

    #[test]
    fn recognizes_chinese_and_digits() {
        let sample = include_bytes!("../../assets/ocr/ocr_sample.png");
        let text = recognize(sample, false).expect("OCR 应识别出样图文字");
        assert!(text.contains("OCR"), "text={text}");
        assert!(text.contains("12345"), "text={text}");
        assert!(text.contains("大力丸"), "text={text}");
    }

    #[test]
    fn auto_angle_handles_upside_down_image() {
        let sample = image::load_from_memory(include_bytes!("../../assets/ocr/ocr_sample.png")).unwrap();
        let mut buf = std::io::Cursor::new(Vec::new());
        image::DynamicImage::ImageRgb8(image::imageops::rotate180(&sample.to_rgb8()))
            .write_to(&mut buf, image::ImageFormat::Png)
            .unwrap();
        let text = recognize(buf.get_ref(), true).expect("自动纠正方向应识别出倒置图片文字");
        assert!(text.contains("OCR"), "text={text}");
        assert!(text.contains("12345"), "text={text}");
        assert!(text.contains("大力丸"), "text={text}");
    }
}