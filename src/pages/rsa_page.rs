//! RSA 页：密钥生成、公钥加密 / 私钥解密、私钥签名 / 公钥验签。
//! 布局对齐原版 RsaPane 并做商务风整理：顶部密钥工具栏 + 公/私钥双栏卡片 + 签名值单行 + 输入/输出分栏 + 底部操作栏。

use crate::app::{App, MenuId};
use crate::core::rsa_tool;
use crate::pages::{dropdown, page_root, status_line};
use crate::ui::{self, BtnKind};
use gpui::{AnyElement, Context, IntoElement, ParentElement, SharedString, Styled, Window, div, prelude::*, px, rgb};

pub const BITS: [usize; 3] = [2048, 3072, 4096];

pub fn render(app: &mut App, window: &mut Window, cx: &mut Context<App>) -> AnyElement {
    let th = *app.theme();
    let open_bits = app.open_menu == Some(MenuId::RsaBits);
    let _ = window;
    let copied = app.copied_key;

    // ---- 顶部工具栏：密钥长度、生成、清空密钥，右侧说明算法 ----
    let toolbar = ui::card(&th).child(
        div()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(8.0))
            .child(ui::field_label("密钥长度", &th))
            .child(dropdown("rsa-bits", format!("{} 位", BITS[app.rsa.bits.min(BITS.len() - 1)]), open_bits, 118.0, BITS.iter().map(|b| SharedString::from(format!("{} 位", b))).collect(), app.rsa.bits.min(BITS.len() - 1), MenuId::RsaBits, &th, cx, |this, i| this.rsa.bits = i))
            .child(ui::btn("rsa-gen", BtnKind::Primary, "生成密钥对", &th).on_click(cx.listener(|this, _: &gpui::ClickEvent, w, cx| {
                let bits = BITS[this.rsa.bits.min(BITS.len() - 1)];
                this.rsa.msg = Some((format!("正在生成 {} 位 RSA 密钥对…", bits), false));
                cx.notify();
                match rsa_tool::generate_key_pair(bits) {
                    Ok(kp) => {
                        this.rsa.priv_ta.update(cx, |ta, cx| ta.set_content(kp.private_pem.clone(), w, cx));
                        this.rsa.pub_ta.update(cx, |ta, cx| ta.set_content(kp.public_pem.clone(), w, cx));
                        this.rsa.msg = Some((format!("✓ 已生成 {} 位 RSA 密钥对（PKCS#8 私钥 / PKIX 公钥）", bits), false));
                    }
                    Err(e) => this.rsa.msg = Some((format!("✗ {}", e), true)),
                }
                cx.notify();
            })))
            .child(ui::btn("rsa-clear-keys", BtnKind::Ghost, "清空密钥", &th).on_click(cx.listener(|this, _: &gpui::ClickEvent, w, cx| {
                this.rsa.priv_ta.update(cx, |ta, cx| ta.clear(w, cx));
                this.rsa.pub_ta.update(cx, |ta, cx| ta.clear(w, cx));
                this.rsa.msg = Some(("已清空公钥与私钥".into(), false));
                cx.notify();
            })))
            .child(div().flex_1())
            .child(ui::hint("PKCS#1 v1.5 加密 · SHA256withRSA 签名", &th)),
    );

    // ---- 公钥 / 私钥双栏卡片 ----
    let pub_copy = copy_btn("rsa-copy-pub", "复制", if copied == Some("rsa-copy-pub") { BtnKind::CopyDone } else { BtnKind::Copy }, &th, cx, |app, cx| app.rsa.pub_ta.read(cx).content().to_string());
    let priv_copy = copy_btn("rsa-copy-priv", "复制", if copied == Some("rsa-copy-priv") { BtnKind::CopyDone } else { BtnKind::Copy }, &th, cx, |app, cx| app.rsa.priv_ta.read(cx).content().to_string());
    let keys = div()
        .flex()
        .flex_row()
        .gap(px(14.0))
        .items_stretch()
        .child(key_panel("私钥（PKCS#8 / PKCS#1 · PEM）", app.rsa.priv_ta.clone(), priv_copy, &th))
        .child(key_panel("公钥（PKIX / SPKI · PEM）", app.rsa.pub_ta.clone(), pub_copy, &th));

    // ---- 签名值（单行输入 + 复制） ----
    let sig_copy = copy_btn("rsa-copy-sig", "复制签名", if copied == Some("rsa-copy-sig") { BtnKind::CopyDone } else { BtnKind::Copy }, &th, cx, |app, cx| app.rsa.sig.read(cx).content().to_string());
    let sig_row = ui::card(&th).child(
        div()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(8.0))
            .child(ui::field_label("签名值", &th).flex_none())
            .child(div().flex_1().min_w(px(0.0)).child(app.rsa.sig.clone()))
            .child(sig_copy),
    );

    // ---- 输入 / 输出 双栏 ----
    let out_copy = copy_btn("rsa-copy-out", "复制输出", if copied == Some("rsa-copy-out") { BtnKind::CopyDone } else { BtnKind::Copy }, &th, cx, |app, cx| app.rsa.output.read(cx).content().to_string());
    let input_panel = ui::panel(&th)
        .flex_1()
        .min_w(px(0.0))
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(8.0))
                .child(ui::section_label("输入（加密 / 解密的文本，或待签名 / 验签的原文）", &th))
                .child(div().flex_1())
                .child(ui::hint("UTF-8 文本", &th)),
        )
        .child(app.rsa.input.clone());
    let output_panel = ui::panel(&th)
        .flex_1()
        .min_w(px(0.0))
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(8.0))
                .child(ui::section_label("输出（Base64 密文 / 解密明文 / 验签结果）", &th))
                .child(div().flex_1())
                .child(out_copy),
        )
        .child(app.rsa.output.clone());
    let data_row = div().flex().flex_row().gap(px(14.0)).items_stretch().child(input_panel).child(output_panel);

    // ---- 底部操作栏 ----
    let actions = div()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(8.0))
        .child(ui::btn("rsa-encrypt", BtnKind::Primary, "公钥加密", &th).on_click(cx.listener(|this, _: &gpui::ClickEvent, w, cx| {
            let input = this.rsa.input.read(cx).content().to_string();
            let key = this.rsa.pub_ta.read(cx).content().to_string();
            match rsa_tool::encrypt(&input, &key) {
                Ok(out) => {
                    let n = out.chars().count();
                    this.rsa.output.update(cx, |ta, cx| ta.set_content(out, w, cx));
                    this.rsa.msg = Some((format!("✓ 加密完成（RSA PKCS#1 v1.5）· 输出 {} 字符", n), false));
                }
                Err(e) => {
                    this.rsa.output.update(cx, |ta, cx| ta.clear(w, cx));
                    this.rsa.msg = Some((format!("✗ {}", e), true));
                }
            }
            cx.notify();
        })))
        .child(ui::btn("rsa-decrypt", BtnKind::Ghost, "私钥解密", &th).on_click(cx.listener(|this, _: &gpui::ClickEvent, w, cx| {
            let input = this.rsa.input.read(cx).content().to_string();
            let key = this.rsa.priv_ta.read(cx).content().to_string();
            match rsa_tool::decrypt(&input, &key) {
                Ok(out) => {
                    let n = out.chars().count();
                    this.rsa.output.update(cx, |ta, cx| ta.set_content(out, w, cx));
                    this.rsa.msg = Some((format!("✓ 解密完成 · 输出 {} 字符", n), false));
                }
                Err(e) => {
                    this.rsa.output.update(cx, |ta, cx| ta.clear(w, cx));
                    this.rsa.msg = Some((format!("✗ {}", e), true));
                }
            }
            cx.notify();
        })))
        .child(ui::btn("rsa-sign", BtnKind::Primary, "私钥签名", &th).on_click(cx.listener(|this, _: &gpui::ClickEvent, w, cx| {
            let input = this.rsa.input.read(cx).content().to_string();
            let key = this.rsa.priv_ta.read(cx).content().to_string();
            match rsa_tool::sign(&input, &key) {
                Ok(sig) => {
                    this.rsa.sig.update(cx, |ta, cx| ta.set_content(sig, w, cx));
                    this.rsa.output.update(cx, |ta, cx| ta.set_content("签名完成，签名值已填入上方「签名值」输入框。", w, cx));
                    this.rsa.msg = Some(("✓ 签名完成（SHA256withRSA，Base64）· 签名值已填入上方输入框".into(), false));
                }
                Err(e) => this.rsa.msg = Some((format!("✗ {}", e), true)),
            }
            cx.notify();
        })))
        .child(ui::btn("rsa-verify", BtnKind::Ghost, "公钥验签", &th).on_click(cx.listener(|this, _: &gpui::ClickEvent, w, cx| {
            let input = this.rsa.input.read(cx).content().to_string();
            let mut sig = this.rsa.sig.read(cx).content().to_string();
            if sig.trim().is_empty() {
                // 兼容原版：签名值留空时，尝试使用「输出」里的内容作为签名。
                sig = this.rsa.output.read(cx).content().to_string();
            }
            let key = this.rsa.pub_ta.read(cx).content().to_string();
            match rsa_tool::verify(&input, &sig, &key) {
                Ok(true) => {
                    this.rsa.output.update(cx, |ta, cx| ta.set_content("验签通过：签名与公钥匹配", w, cx));
                    this.rsa.msg = Some(("✓ 验签通过：签名与文本、公钥匹配".into(), false));
                }
                Ok(false) => {
                    this.rsa.output.update(cx, |ta, cx| ta.set_content("验签失败：签名不匹配或内容已被修改", w, cx));
                    this.rsa.msg = Some(("✗ 验签失败：签名不匹配或内容已被修改".into(), true));
                }
                Err(e) => {
                    this.rsa.output.update(cx, |ta, cx| ta.clear(w, cx));
                    this.rsa.msg = Some((format!("✗ {}", e), true));
                }
            }
            cx.notify();
        })))
        .child(ui::btn("rsa-clear-data", BtnKind::Subtle, "清空数据", &th).on_click(cx.listener(|this, _: &gpui::ClickEvent, w, cx| {
            this.rsa.input.update(cx, |ta, cx| ta.clear(w, cx));
            this.rsa.output.update(cx, |ta, cx| ta.clear(w, cx));
            this.rsa.sig.update(cx, |ta, cx| ta.clear(w, cx));
            this.rsa.msg = None;
            cx.notify();
        })))
        .child(div().flex_1())
        .child(status_line(&app.rsa.msg, &th));

    page_root("page-rsa")
        .child(toolbar)
        .child(keys)
        .child(sig_row)
        .child(data_row)
        .child(actions)
        .child(ui::hint("可粘贴已有 PEM 密钥直接使用；公钥加密采用 RSA PKCS#1 v1.5（长文本自动分段），签名为 SHA256withRSA，签名值为 Base64。", &th))
        .into_any_element()
}

fn key_panel(label: &str, area: gpui::Entity<crate::ui::textarea::TextArea>, copy: AnyElement, th: &crate::theme::Theme) -> AnyElement {
    ui::panel(th)
        .flex_1()
        .min_w(px(0.0))
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(8.0))
                .child(ui::section_label(label, th))
                .child(div().flex_1())
                .child(copy),
        )
        .child(area)
        .into_any_element()
}

fn copy_btn(
    id: &'static str,
    label: &'static str,
    kind: BtnKind,
    th: &crate::theme::Theme,
    cx: &mut Context<App>,
    get: fn(&App, &mut Context<App>) -> String,
) -> AnyElement {
    ui::btn(SharedString::from(format!("{}-btn", id)), kind, label, th)
        .on_click(cx.listener(move |this, _: &gpui::ClickEvent, _w, cx| {
            let text = get(this, cx);
            if !text.is_empty() {
                this.copy(&text, id, cx);
            }
            cx.notify();
        }))
        .into_any_element()
}