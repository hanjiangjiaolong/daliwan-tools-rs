//! 构建脚本：把应用图标与版本信息编译进 Windows 可执行文件资源。
//!
//! 这样资源管理器、任务栏和 Alt+Tab 看到的都是 `assets/app.ico`，而不是默认程序图标。
//! 仅在 Windows 目标生效；其他平台跳过，不影响 `cargo check`。

fn main() {
    #[cfg(windows)]
    {
        println!("cargo:rerun-if-changed=assets/app.rc");
        println!("cargo:rerun-if-changed=assets/app.ico");
        // NONE 表示不额外嵌入清单文件；返回的编译产物路径无需在构建脚本里使用。
        let _ = embed_resource::compile("assets/app.rc", embed_resource::NONE);
    }
}