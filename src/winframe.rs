//! Windows 原生标题栏外观适配：深色模式 + 标题栏底色/文字色/边框色着色，
//! 让系统标题栏与应用商务风深浅主题保持一致（Win11 生效；旧系统仅忽略着色项）。

pub fn apply(dark: bool, caption: u32, text: u32, border: u32) {
    #[cfg(target_os = "windows")]
    imp::apply(dark, caption, text, border);
    #[cfg(not(target_os = "windows"))]
    let _ = (dark, caption, text, border);
}

/// 是否已经找到主窗口句柄（只有绑定成功后再套用才生效）。
pub fn bound() -> bool {
    #[cfg(target_os = "windows")]
    {
        imp::bound()
    }
    #[cfg(not(target_os = "windows"))]
    {
        true
    }
}

/// 使用 DWM 窗口隐藏（cloak）能力：窗口仍可正常绘制与合成，但屏幕上看不到，
/// 用于"先在后台画好首帧，再一次性显示标题栏与内容"，避免启动时标题栏先亮、客户区空白。
pub fn set_cloaked(cloaked: bool) {
    #[cfg(target_os = "windows")]
    imp::set_cloaked(cloaked);
    #[cfg(not(target_os = "windows"))]
    let _ = cloaked;
}

#[cfg(target_os = "windows")]
mod imp {
    use std::ffi::c_void;
    use std::sync::atomic::{AtomicIsize, Ordering};
    use windows_sys::core::BOOL;
    use windows_sys::Win32::Foundation::{HWND, LPARAM};
    use windows_sys::Win32::Graphics::Dwm::{
        DwmSetWindowAttribute, DWMWA_BORDER_COLOR, DWMWA_CAPTION_COLOR, DWMWA_CLOAK,
        DWMWA_TEXT_COLOR, DWMWA_USE_IMMERSIVE_DARK_MODE,
    };
    use windows_sys::Win32::System::Threading::GetCurrentProcessId;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetWindow, GetWindowTextLengthW, GetWindowThreadProcessId, GW_OWNER,
    };

    static MAIN_HWND: AtomicIsize = AtomicIsize::new(0);

    pub fn bound() -> bool {
        MAIN_HWND.load(Ordering::Relaxed) != 0
    }

    /// 0xRRGGBB → COLORREF(0x00BBGGRR)
    fn colorref(rgb: u32) -> u32 {
        ((rgb & 0x0000FF) << 16) | (rgb & 0x00FF00) | ((rgb & 0xFF0000) >> 16)
    }

    unsafe extern "system" fn enum_proc(hwnd: HWND, lparam: LPARAM) -> BOOL {
        let pid = GetCurrentProcessId();
        let mut win_pid = 0u32;
        unsafe { GetWindowThreadProcessId(hwnd, &mut win_pid) };
        if win_pid == pid
            && unsafe { GetWindow(hwnd, GW_OWNER) }.is_null()
            && unsafe { GetWindowTextLengthW(hwnd) } > 0
        {
            unsafe { *(lparam as *mut isize) = hwnd as isize };
            return 0; // 找到主窗口，停止枚举
        }
        1
    }

    fn find_main_hwnd() -> isize {
        let mut found: isize = 0;
        unsafe { EnumWindows(Some(enum_proc), &mut found as *mut isize as LPARAM) };
        found
    }

    pub fn apply(dark: bool, caption: u32, text: u32, border: u32) {
        let mut hwnd = MAIN_HWND.load(Ordering::Relaxed);
        if hwnd == 0 {
            hwnd = find_main_hwnd();
            if hwnd == 0 {
                return; // 窗口尚未创建，首帧渲染时会再次尝试
            }
            MAIN_HWND.store(hwnd, Ordering::Relaxed);
        }
        let hwnd = hwnd as HWND;
        unsafe {
            let flag: BOOL = if dark { 1 } else { 0 };
            // 深色/浅色标题栏：Win10 1809+ 与 Win11 均支持（不支持的着色项会被系统忽略）
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_USE_IMMERSIVE_DARK_MODE as u32,
                &flag as *const BOOL as *const c_void,
                std::mem::size_of::<BOOL>() as u32,
            );
            // Win11：标题栏底色 / 文字色 / 窗口边框色
            let cap = colorref(caption);
            let txt = colorref(text);
            let brd = colorref(border);
            let size = std::mem::size_of::<u32>() as u32;
            let _ = DwmSetWindowAttribute(hwnd, DWMWA_CAPTION_COLOR as u32, &cap as *const u32 as *const c_void, size);
            let _ = DwmSetWindowAttribute(hwnd, DWMWA_TEXT_COLOR as u32, &txt as *const u32 as *const c_void, size);
            let _ = DwmSetWindowAttribute(hwnd, DWMWA_BORDER_COLOR as u32, &brd as *const u32 as *const c_void, size);
        }
    }

    /// 设置 / 取消 DWM cloak：cloked 为 true 时窗口对合成器隐藏但依然正常收帧绘制。
    pub fn set_cloaked(cloaked: bool) {
        let mut hwnd = MAIN_HWND.load(Ordering::Relaxed);
        if hwnd == 0 {
            hwnd = find_main_hwnd();
            if hwnd == 0 {
                return;
            }
            MAIN_HWND.store(hwnd, Ordering::Relaxed);
        }
        let flag: BOOL = if cloaked { 1 } else { 0 };
        unsafe {
            let _ = DwmSetWindowAttribute(
                hwnd as HWND,
                DWMWA_CLOAK as u32,
                &flag as *const BOOL as *const c_void,
                std::mem::size_of::<BOOL>() as u32,
            );
        }
    }
}