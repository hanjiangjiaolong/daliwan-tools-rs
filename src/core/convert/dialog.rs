//! 命令行 / 右键转换结束后的结果提示。
//!
//! 提示策略：若当前进程有父控制台（例如从 PowerShell / cmd 直接调用），
//! 说明调用方看得到退出码与日志，不再弹窗；若由资源管理器右键直接启动（无控制台），
//! 则用原生 `MessageBoxW` 展示成功 / 失败摘要，避免转换结果石沉大海。

use super::Outcome;
use std::path::Path;

pub fn summarize(outcomes: &[Outcome]) -> String {
    let mut lines: Vec<String> = Vec::new();
    let ok = outcomes.iter().filter(|o| o.error.is_none()).count();
    let fail = outcomes.len() - ok;
    lines.push(format!("成功 {} 个{}", ok, if fail > 0 { format!("，失败 {} 个", fail) } else { String::new() }));
    lines.push(String::new());
    for o in outcomes.iter().take(12) {
        let name = o.input.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
        if let Some(err) = &o.error {
            lines.push(format!("✗ {}：{}", name, err));
        } else if let Some(out) = &o.output {
            let out_name = out.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
            let mut line = format!("✓ {} → {}", name, out_name);
            if let Some(len) = o.output_len() {
                line.push_str(&format!("（{}）", super::format_size(len)));
            }
            if let Some(note) = o.note.as_deref().filter(|n| !n.trim().is_empty()) {
                line.push_str(&format!("  {}", note));
            }
            lines.push(line);
        } else {
            lines.push(format!("- {}：{}", name, o.note.clone().unwrap_or_else(|| "已跳过".into())));
        }
    }
    if outcomes.len() > 12 {
        lines.push(format!("… 其余 {} 个结果已写入 convert.log", outcomes.len() - 12));
    }
    let _ = Path::new("");
    lines.join("\n")
}

#[cfg(windows)]
fn has_parent_console() -> bool {
    use windows_sys::Win32::System::Console::{ATTACH_PARENT_PROCESS, AttachConsole, GetConsoleWindow};
    unsafe {
        if !GetConsoleWindow().is_null() {
            return true;
        }
        AttachConsole(ATTACH_PARENT_PROCESS) != 0
    }
}

#[cfg(not(windows))]
fn has_parent_console() -> bool {
    true
}

/// 从资源管理器右键启动（无父控制台）时弹一个原生消息框，避免处理完没有任何反馈。
pub fn show_result_dialog(outcomes: &[Outcome], no_ui: bool) {
    if outcomes.is_empty() || no_ui {
        return;
    }
    if has_parent_console() {
        return;
    }
    #[cfg(windows)]
    {
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            MB_ICONERROR, MB_ICONINFORMATION, MB_OK, MB_SETFOREGROUND, MessageBoxW,
        };
        let body = summarize(outcomes);
        let title: Vec<u16> = "大力丸 · 转换结果".encode_utf16().chain(std::iter::once(0)).collect();
        let body16: Vec<u16> = body.encode_utf16().chain(std::iter::once(0)).collect();
        let has_error = outcomes.iter().any(|o| o.error.is_some());
        let icon = if has_error { MB_ICONERROR } else { MB_ICONINFORMATION };
        unsafe {
            MessageBoxW(std::ptr::null_mut(), body16.as_ptr(), title.as_ptr(), MB_OK | icon | MB_SETFOREGROUND);
        }
    }
}