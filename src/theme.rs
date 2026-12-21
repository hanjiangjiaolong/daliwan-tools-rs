//! 主题：深色 / 浅色两套语义色板，采用类似 Windows 11 / Argus 的中性灰 + Fluent 蓝配色：
//! 浅色为近白冷灰画布 + 纯白表面，深色为中性炭黑层次，强调色统一使用克制的商务蓝。
//!
//! 约定：
//! - 所有颜色统一使用 `0xRRGGBB`（`scrim` 除外，为 `0xAARRGGBB`），避免透明度换算散落在页面里；
//! - `bg` 是页面画布底色，`surface` 是卡片/输入区/顶栏的浮起层，`surface_2/3` 为次级填充；
//! - 页面只通过 `th.xxx` 取色，切换明暗主题时无需各页面单独判断。

use gpui::Rgba;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ThemeMode {
    Dark,
    Light,
}

impl ThemeMode {
    pub fn as_str(&self) -> &'static str {
        match self {
            ThemeMode::Dark => "dark",
            ThemeMode::Light => "light",
        }
    }
    pub fn from_str(s: &str) -> Self {
        if s.eq_ignore_ascii_case("light") { ThemeMode::Light } else { ThemeMode::Dark }
    }
    pub fn label(&self) -> &'static str {
        match self {
            ThemeMode::Dark => "深色",
            ThemeMode::Light => "浅色",
        }
    }
}

#[derive(Clone, Copy)]
pub struct Theme {
    pub bg: u32,
    pub sidebar: u32,
    pub surface: u32,
    pub surface_2: u32,
    pub surface_3: u32,
    pub hover: u32,
    pub input_bg: u32,
    pub popup: u32,

    pub border: u32,
    pub border_strong: u32,

    pub text: u32,
    pub text_2: u32,
    pub text_3: u32,
    pub icon: u32,

    pub accent: u32,
    pub accent_hover: u32,
    pub accent_soft: u32,
    pub accent_dim: u32,
    pub accent_line: u32,
    pub on_accent: u32,

    pub success: u32,
    pub success_soft: u32,
    pub danger: u32,
    pub warning: u32,

    pub scroll: u32,
    pub scroll_hover: u32,
    pub scroll_track: u32,
    pub switch_off: u32,
    pub scrim: u32, // 0xAARRGGBB

    pub diff_insert: u32,
    pub diff_delete: u32,
    pub diff_del_bg: u32,
    pub diff_del_strong: u32,
    pub diff_ins_bg: u32,
    pub diff_ins_strong: u32,
    pub diff_filler_bg: u32,
    pub diff_line_no: u32,

    pub code_key: u32,
    pub code_string: u32,
    pub code_number: u32,
    pub code_literal: u32,
    pub code_punct: u32,
    pub code_func: u32,
    pub code_quoted: u32,

    pub badge_indigo_bg: u32,
    pub badge_indigo_fg: u32,
    pub badge_blue_bg: u32,
    pub badge_blue_fg: u32,
    pub badge_green_bg: u32,
    pub badge_green_fg: u32,
    pub badge_amber_bg: u32,
    pub badge_amber_fg: u32,
    pub badge_pink_bg: u32,
    pub badge_pink_fg: u32,
}

pub const DARK: Theme = Theme {
    bg: 0x1b1b1f,
    sidebar: 0x202025,
    surface: 0x25252a,
    surface_2: 0x2b2b31,
    surface_3: 0x34343b,
    hover: 0x303037,
    input_bg: 0x222227,
    popup: 0x2a2a30,

    border: 0x34343c,
    border_strong: 0x4a4a55,

    text: 0xf2f3f5,
    text_2: 0xbec3cb,
    text_3: 0x8c929d,
    icon: 0x9aa1ad,

    accent: 0x4a9bff,
    accent_hover: 0x6cb0ff,
    accent_soft: 0x1d3149,
    accent_dim: 0x93bceb,
    accent_line: 0x31567d,
    on_accent: 0xffffff,

    success: 0x6ccb5f,
    success_soft: 0x1b3320,
    danger: 0xff6b6b,
    warning: 0xe6b450,

    scroll: 0x3a3a43,
    scroll_hover: 0x52525e,
    scroll_track: 0x222227,
    switch_off: 0x474751,
    scrim: 0xa6000000,

    diff_insert: 0x6ccb5f,
    diff_delete: 0xff7b7b,
    diff_del_bg: 0x4d2226,
    diff_del_strong: 0x7d343b,
    diff_ins_bg: 0x1c4227,
    diff_ins_strong: 0x286639,
    diff_filler_bg: 0x2b2b32,
    diff_line_no: 0x8c929d,

    code_key: 0x7fb0ff,
    code_string: 0x8fd18a,
    code_number: 0xe2aa72,
    code_literal: 0xc7a0f5,
    code_punct: 0x8a919e,
    code_func: 0x68b8c4,
    code_quoted: 0xe5c07b,

    badge_indigo_bg: 0x29294a,
    badge_indigo_fg: 0xa5b4fc,
    badge_blue_bg: 0x1c314a,
    badge_blue_fg: 0x93c5fd,
    badge_green_bg: 0x1a3323,
    badge_green_fg: 0x86efac,
    badge_amber_bg: 0x3a2e16,
    badge_amber_fg: 0xfcd34d,
    badge_pink_bg: 0x3a1c2c,
    badge_pink_fg: 0xf9a8d4,
};

pub const LIGHT: Theme = Theme {
    bg: 0xf5f6f8,
    sidebar: 0xffffff,
    surface: 0xffffff,
    surface_2: 0xf7f8fa,
    surface_3: 0xeff1f5,
    hover: 0xf1f3f6,
    input_bg: 0xffffff,
    popup: 0xffffff,

    border: 0xe5e8ed,
    border_strong: 0xd3d9e1,

    text: 0x1b1f24,
    text_2: 0x4e5866,
    text_3: 0x7d8794,
    icon: 0x5f6b7a,

    accent: 0x1f7fe6,
    accent_hover: 0x166cc9,
    accent_soft: 0xeaf4fd,
    accent_dim: 0x5d93cf,
    accent_line: 0xb9d9f8,
    on_accent: 0xffffff,

    success: 0x0e700e,
    success_soft: 0xe8f5e8,
    danger: 0xc42b1c,
    warning: 0x9d5d00,

    scroll: 0xc9d0da,
    scroll_hover: 0x9ba6b4,
    scroll_track: 0xeef1f5,
    switch_off: 0xc5ccd6,
    scrim: 0x57191d24,

    diff_insert: 0x0e700e,
    diff_delete: 0xc42b1c,
    diff_del_bg: 0xf8d6da,
    diff_del_strong: 0xea9aa3,
    diff_ins_bg: 0xc7e9d1,
    diff_ins_strong: 0x8bd2a4,
    diff_filler_bg: 0xeef0f4,
    diff_line_no: 0x8a929e,

    code_key: 0x0f6cbd,
    code_string: 0x0e700e,
    code_number: 0x9d5d00,
    code_literal: 0x7c3aed,
    code_punct: 0x6e7783,
    code_func: 0x0e7490,
    code_quoted: 0xa16207,

    badge_indigo_bg: 0xe6e9ff,
    badge_indigo_fg: 0x3730a3,
    badge_blue_bg: 0xe3f0fc,
    badge_blue_fg: 0x0f548f,
    badge_green_bg: 0xe3f4e3,
    badge_green_fg: 0x166534,
    badge_amber_bg: 0xfdf1d2,
    badge_amber_fg: 0x92400e,
    badge_pink_bg: 0xfce7f3,
    badge_pink_fg: 0x9d174d,
};

impl Theme {
    pub fn of(mode: ThemeMode) -> &'static Theme {
        match mode {
            ThemeMode::Dark => &DARK,
            ThemeMode::Light => &LIGHT,
        }
    }
}

/// 0xRRGGBB -> gpui Rgba
pub fn c(hex: u32) -> Rgba {
    Rgba {
        r: ((hex >> 16) & 0xff) as f32 / 255.0,
        g: ((hex >> 8) & 0xff) as f32 / 255.0,
        b: (hex & 0xff) as f32 / 255.0,
        a: 1.0,
    }
}

/// 0xAARRGGBB -> gpui Rgba
pub fn ca(argb: u32) -> Rgba {
    Rgba {
        r: ((argb >> 16) & 0xff) as f32 / 255.0,
        g: ((argb >> 8) & 0xff) as f32 / 255.0,
        b: (argb & 0xff) as f32 / 255.0,
        a: ((argb >> 24) & 0xff) as f32 / 255.0,
    }
}