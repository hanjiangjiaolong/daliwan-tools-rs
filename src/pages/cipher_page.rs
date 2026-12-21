//! 对称加密页：AES / DES / 3DES，ECB / CBC，Base64 / Hex 密文，密钥与 IV 各用独立格式。
//! 布局对齐原版 SymmetricCipherPane：顶部配置栏 + 密钥 / IV 两行参数网格 + 输入 / 结果 + 底部操作栏。

use crate::app::{App, MenuId};
use crate::core::cipher::{self, Algorithm, Encoding, KeyFormat, Mode};
use crate::pages::{dropdown, page_root};
use crate::ui::{self, BtnKind};
use gpui::{AnyElement, Context, Div, FontWeight, IntoElement, ParentElement, SharedString, Styled, Window, div, prelude::*, px, rgb};

pub const ALGS: [Algorithm; 5] = [Algorithm::Aes128, Algorithm::Aes192, Algorithm::Aes256, Algorithm::Des, Algorithm::TripleDes];
pub const MODES: [Mode; 2] = [Mode::Ecb, Mode::Cbc];
pub const KEY_FMTS: [KeyFormat; 2] = [KeyFormat::Text, KeyFormat::Hex];
pub const ENCS: [Encoding; 2] = [Encoding::Base64, Encoding::Hex];

fn key_material(app: &App, cx: &mut Context<App>) -> Result<Vec<u8>, String> {
    let text = app.cipher.key.read(cx).content().to_string();
    if text.is_empty() {
        return Err("请填写密钥".into());
    }
    cipher::parse_key_material(&text, KEY_FMTS[app.cipher.key_fmt.min(1)])
}

fn iv_material(app: &App, cx: &mut Context<App>) -> Result<Option<Vec<u8>>, String> {
    let mode = MODES[app.cipher.mode.min(1)];
    if !mode.needs_iv() {
        return Ok(None);
    }
    let text = app.cipher.iv.read(cx).content().to_string();
    if text.is_empty() {
        return Err("CBC 模式需要填写初始向量 IV".into());
    }
    Ok(Some(cipher::parse_key_material(&text, KEY_FMTS[app.cipher.iv_fmt.min(1)])?))
}

fn hint_text(_th: crate::theme::Theme, text: String, color: u32) -> Div {
    div().flex_none().w(px(168.0)).text_size(px(11.0)).text_color(rgb(color)).whitespace_nowrap().child(text)
}

fn param_label(text: &str, th: &crate::theme::Theme) -> Div {
    div().w(px(72.0)).flex_none().text_size(px(11.5)).text_color(rgb(th.text_3)).child(text.to_string())
}

pub fn render(app: &mut App, window: &mut Window, cx: &mut Context<App>) -> AnyElement {
    let th = *app.theme();
    let alg = ALGS[app.cipher.alg.min(ALGS.len() - 1)];
    let mode = MODES[app.cipher.mode.min(1)];
    let key_fmt = KEY_FMTS[app.cipher.key_fmt.min(1)];
    let iv_fmt = KEY_FMTS[app.cipher.iv_fmt.min(1)];
    let enc = ENCS[app.cipher.enc.min(1)];
    let copied = app.copied_key == Some("cipher-copy");
    let _ = window;

    // 密钥 / IV 实时长度提示（按各自格式解析；切换算法、模式、格式立即更新）
    let key_raw = app.cipher.key.read(cx).content().to_string();
    let key_hint = if key_raw.trim().is_empty() {
        hint_text(th, format!("需要 {} 字节", alg.key_bytes()), th.text_3)
    } else {
        let n = cipher::byte_length(&key_raw, key_fmt);
        if n == alg.key_bytes() {
            hint_text(th, format!("✓ 当前 {} / {} 字节", n, alg.key_bytes()), th.success)
        } else {
            hint_text(th, format!("需要 {} 字节 · 当前 {}", alg.key_bytes(), n), th.danger)
        }
    };

    let iv_hint = if !mode.needs_iv() {
        hint_text(th, "ECB 模式不需要 IV".into(), th.text_3)
    } else {
        let iv_raw = app.cipher.iv.read(cx).content().to_string();
        if iv_raw.trim().is_empty() {
            hint_text(th, format!("需要 {} 字节", alg.block_bytes()), th.text_3)
        } else {
            let n = cipher::byte_length(&iv_raw, iv_fmt);
            if n == alg.block_bytes() {
                hint_text(th, format!("✓ 当前 {} / {} 字节", n, alg.block_bytes()), th.success)
            } else {
                hint_text(th, format!("需要 {} 字节 · 当前 {}", alg.block_bytes(), n), th.danger)
            }
        }
    };

    let toolbar = div()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(8.0))
        .child(ui::hint("AES / DES / 3DES 对称加解密", &th))
        .child(div().flex_1())
        .child(ui::field_label("算法", &th))
        .child(dropdown("cipher-alg", alg.display(), app.open_menu == Some(MenuId::CipherAlg), 196.0, ALGS.iter().map(|a| SharedString::from(a.display())).collect(), app.cipher.alg, MenuId::CipherAlg, &th, cx, |this, i| this.cipher.alg = i))
        .child(ui::field_label("模式", &th))
        .child(dropdown("cipher-mode", mode.display(), app.open_menu == Some(MenuId::CipherMode), 92.0, MODES.iter().map(|m| SharedString::from(m.display())).collect(), app.cipher.mode, MenuId::CipherMode, &th, cx, |this, i| this.cipher.mode = i))
        .child(ui::field_label("密文编码", &th))
        .child(dropdown("cipher-enc", enc.display(), app.open_menu == Some(MenuId::CipherEnc), 96.0, ENCS.iter().map(|e| SharedString::from(e.display())).collect(), app.cipher.enc, MenuId::CipherEnc, &th, cx, |this, i| this.cipher.enc = i));

    // 密钥行：标签 + 输入 + 格式下拉 + 实时提示
    let key_row = div()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(8.0))
        .child(param_label("密钥", &th))
        .child(div().flex_1().min_w(px(0.0)).child(app.cipher.key.clone()))
        .child(dropdown("cipher-keyfmt", key_fmt.display(), app.open_menu == Some(MenuId::CipherKeyFmt), 96.0, KEY_FMTS.iter().map(|f| SharedString::from(f.display())).collect(), app.cipher.key_fmt, MenuId::CipherKeyFmt, &th, cx, |this, i| this.cipher.key_fmt = i))
        .child(key_hint);

    // IV 行：ECB 下置灰并显示“不需要”
    let iv_input = div().flex_1().min_w(px(0.0)).when(!mode.needs_iv(), |d| d.opacity(0.45)).child(app.cipher.iv.clone());
    let iv_row = div()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(8.0))
        .child(param_label("初始向量 IV", &th))
        .child(iv_input)
        .child(dropdown("cipher-ivfmt", iv_fmt.display(), app.open_menu == Some(MenuId::CipherIvFmt), 96.0, KEY_FMTS.iter().map(|f| SharedString::from(f.display())).collect(), app.cipher.iv_fmt, MenuId::CipherIvFmt, &th, cx, |this, i| this.cipher.iv_fmt = i))
        .child(iv_hint);

    let status = app.cipher.msg.clone().map(|(m, err)| {
        div().text_size(px(11.5)).text_color(rgb(if err { th.danger } else { th.text_3 })).child(m).into_any_element()
    });

    page_root("page-cipher")
        .child(toolbar)
        .child(ui::card(&th).child(key_row).child(iv_row))
        .child(ui::section_label("输入", &th))
        .child(app.cipher.input.clone())
        .child(ui::section_label("结果", &th))
        .child(app.cipher.output.clone())
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(8.0))
                .child(ui::btn("cipher-encrypt", BtnKind::Primary, "加密 →", &th).on_click(cx.listener(|this, _: &gpui::ClickEvent, w, cx| {
                    let input = this.cipher.input.read(cx).content().to_string();
                    if input.is_empty() {
                        this.cipher.msg = Some(("请填写待加密的明文".into(), true));
                        cx.notify();
                        return;
                    }
                    let res = key_material(this, cx).and_then(|k| {
                        let iv = iv_material(this, cx)?;
                        cipher::encrypt(&input, ALGS[this.cipher.alg.min(ALGS.len() - 1)], MODES[this.cipher.mode.min(1)], &k, iv.as_deref(), ENCS[this.cipher.enc.min(1)])
                    });
                    match res {
                        Ok(out) => {
                            let n = out.chars().count();
                            this.cipher.output.update(cx, |ta, cx| ta.set_content(out, w, cx));
                            this.cipher.msg = Some((format!("✓ 加密完成 · 输出 {} 字符", n), false));
                        }
                        Err(e) => this.cipher.msg = Some((format!("✗ {}", e), true)),
                    }
                    cx.notify();
                })))
                .child(ui::btn("cipher-decrypt", BtnKind::Ghost, "← 解密", &th).on_click(cx.listener(|this, _: &gpui::ClickEvent, w, cx| {
                    let input = this.cipher.input.read(cx).content().to_string();
                    if input.is_empty() {
                        this.cipher.msg = Some(("请填写待解密的密文".into(), true));
                        cx.notify();
                        return;
                    }
                    let res = key_material(this, cx).and_then(|k| {
                        let iv = iv_material(this, cx)?;
                        cipher::decrypt(&input, ALGS[this.cipher.alg.min(ALGS.len() - 1)], MODES[this.cipher.mode.min(1)], &k, iv.as_deref(), ENCS[this.cipher.enc.min(1)])
                    });
                    match res {
                        Ok(out) => {
                            let n = out.chars().count();
                            this.cipher.output.update(cx, |ta, cx| ta.set_content(out, w, cx));
                            this.cipher.msg = Some((format!("✓ 解密完成 · 输出 {} 字符", n), false));
                        }
                        Err(e) => {
                            this.cipher.output.update(cx, |ta, cx| ta.clear(w, cx));
                            this.cipher.msg = Some((format!("✗ {}", e), true));
                        }
                    }
                    cx.notify();
                })))
                .when_some(status, |d, s| d.child(s))
                .child(div().flex_1())
                .child(
                    ui::btn("cipher-copy", if copied { BtnKind::CopyDone } else { BtnKind::Copy }, if copied { "已复制" } else { "复制结果" }, &th).on_click(cx.listener(|this, _: &gpui::ClickEvent, _w, cx| {
                        let text = this.cipher.output.read(cx).content().to_string();
                        if !text.is_empty() {
                            this.copy(&text, "cipher-copy", cx);
                        }
                        cx.notify();
                    })),
                ),
        )
        .child(
            div()
                .text_size(px(11.0))
                .text_color(rgb(th.text_3))
                .font_weight(FontWeight::NORMAL)
                .child("密钥与 IV 只在本机内存中使用，不会保存或上传。IV 需等于分组大小（AES 16 字节，DES/3DES 8 字节）；文本格式按 UTF-8 字节计，十六进制按 2 字符/字节。"),
        )
        .into_any_element()
}