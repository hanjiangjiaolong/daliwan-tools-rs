//! 大力丸 · 本地开发者工具箱（Rust + GPUI 版）。
//!
//! 应用有两种启动形态：
//! 1. **命令行 / 右键转换模式**：`main` 先把参数交给 `handle_cli_mode`，命中动作就直接转换并退出，不创建窗口；
//! 2. **图形界面模式**：加载设置、校准已开启的右键菜单，然后初始化 GPUI 与主窗口。
//!
//! 全部工具逻辑在本地完成，不联网。
#![cfg_attr(not(test), windows_subsystem = "windows")]

mod app;
mod core;
mod icons;
mod pages;
mod theme;
mod ui;
mod winframe;

use gpui::{App, Bounds, TitlebarOptions, WindowBounds, WindowOptions, prelude::*, px, size};
use gpui_platform::application;

pub const APP_VERSION: &str = "1.0.0";

/// 若命令行包含转换动作（例如 `--to-pdf a.docx` 或右键菜单传入的参数），
/// 则无窗口执行转换并直接结束进程；否则立即返回，进入图形界面流程。
fn handle_cli_mode() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some((action, level, files, no_ui)) = core::convert::parse_cli(&args) else {
        return;
    };
    let outcomes = core::convert::run_action(action, &files, level);
    core::convert::dialog::show_result_dialog(&outcomes, no_ui);
    let failed = outcomes.iter().any(|o| o.error.is_some());
    std::process::exit(if failed { 1 } else { 0 });
}

/// 把 panic 信息追加写入 `~/.daliwan/panic.log`，便于排查 release 版（panic=abort）闪退。
/// 记录后仍走默认 hook 输出（若 stderr 可用）。
fn install_panic_logger() {
    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        use std::io::Write;
        if let Ok(home) = std::env::var("USERPROFILE") {
            let dir = std::path::PathBuf::from(home).join(".daliwan");
            let _ = std::fs::create_dir_all(&dir);
            if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(dir.join("panic.log")) {
                let _ = writeln!(f, "[{}] {}", chrono::Local::now().format("%Y-%m-%d %H:%M:%S"), info);
                let _ = f.flush();
            }
        }
        default_hook(info);
    }));
}

fn main() {
    install_panic_logger();
    handle_cli_mode();

    let mut settings = core::settings::Settings::load();
    // 绿色版移动目录后，启动时自动把已开启的右键菜单命令路径校准为当前 exe。
    core::shell::restore_on_startup(&mut settings);

    application()
        .with_assets(icons::Assets)
        .run(move |cx: &mut App| {
            // 初始化 gpui-component：主题、全局状态、文本输入动作及其快捷键。
            gpui_component::init(cx);
            // 组件库内置文案（输入框/编辑器右键菜单等）切换为简体中文。
            gpui_component::set_locale("zh-CN");

            // 初始窗口尺寸沿用原 JavaFX 版规则：上次记过尺寸就沿用（夹进当前屏幕），
            // 否则取屏幕可用区域的 70% × 86%（880~1600 × 600~900），并与屏幕边缘留 80px。
            let (screen_w, screen_h) = match cx.primary_display() {
                Some(display) => {
                    let area = display.visible_bounds();
                    (f32::from(area.size.width), f32::from(area.size.height))
                }
                None => (1280.0, 800.0),
            };
            let (win_w, win_h) = app::initial_window_size(&settings, screen_w, screen_h);
            let bounds = Bounds::centered(None, size(px(win_w), px(win_h)), cx);
            // 只有上次确实是最大化才最大化；默认以合适大小居中打开。
            let window_bounds = if settings.window_maximized {
                WindowBounds::Maximized(bounds)
            } else {
                WindowBounds::Windowed(bounds)
            };
            let min_size = size(
                px(app::WINDOW_MIN_W.min(screen_w - 40.0)),
                px(app::WINDOW_MIN_H.min(screen_h - 40.0)),
            );
            // 标题栏 / 任务栏应用图标（沿用原版 256px 图标，嵌入二进制）。
            let icon = image::load_from_memory(include_bytes!("../assets/app-icon.png"))
                .ok()
                .map(|img| std::sync::Arc::new(img.to_rgba8()));
            cx.open_window(
                WindowOptions {
                    window_bounds: Some(window_bounds),
                    window_min_size: Some(min_size),
                    icon,
                    titlebar: Some(TitlebarOptions {
                        title: Some("大力丸".into()),
                        appears_transparent: false,
                        traffic_light_position: None,
                    }),
                    // 先隐藏创建：等 App 全部文本域/编辑器初始化完成、首屏场景绘制好后再显示，
                    // 避免原生标题栏先出现而客户区空白一小段时间。
                    show: false,
                    ..Default::default()
                },
                |window, cx| cx.new(|cx| app::new_app(cx, window)),
            )
            .detach_and_log_err(cx);
            cx.activate(true);
        });
}