//! Windows 更新页：通过注册表策略阻止 / 恢复自动更新，并查看当前状态。

use crate::app::App;
use crate::pages::{page_root, status_line};
use crate::ui::{self, BtnKind};
use gpui::{AnyElement, Context, IntoElement, ParentElement, Styled, Window, div, prelude::*, px, rgb};
use std::os::windows::process::CommandExt;
use std::process::Command;

const AU_KEY: &str = r"HKLM\SOFTWARE\Policies\Microsoft\Windows\WindowsUpdate\AU";

fn run_reg(args: &[&str]) -> (bool, String) {
    let out = Command::new("reg").args(args).creation_flags(0x08000000).output();
    match out {
        Ok(o) => {
            let merged = [o.stdout, o.stderr].concat();
            let (text, _, _) = encoding_rs::GBK.decode(&merged);
            (o.status.success(), text.trim().to_string())
        }
        Err(e) => (false, format!("无法调用 reg.exe：{}", e)),
    }
}

fn query_status() -> (bool, String) {
    let (ok, text) = run_reg(&["query", AU_KEY]);
    if !ok {
        // 键不存在：自动更新处于默认（未阻止）状态
        return (false, "未检测到阻止策略：Windows 自动更新处于系统默认状态（开启）。".into());
    }
    let no_auto = text.lines().any(|l| l.contains("NoAutoUpdate") && l.contains("0x1"));
    let no_reboot = text.lines().any(|l| l.contains("NoAutoRebootWithLoggedOnUsers") && l.contains("0x1"));
    if no_auto {
        (true, format!("已阻止自动更新：NoAutoUpdate = 1{}。\n当前策略：\n{}", if no_reboot { "，NoAutoRebootWithLoggedOnUsers = 1" } else { "" }, text))
    } else {
        (false, format!("策略键存在，但 NoAutoUpdate 未启用：自动更新仍会运行。\n当前策略：\n{}", text))
    }
}

pub fn render(app: &mut App, _window: &mut Window, cx: &mut Context<App>) -> AnyElement {
    let th = *app.theme();
    let (blocked, _) = query_status();

    let status_card = div()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(10.0))
        .px(px(14.0))
        .py(px(12.0))
        .rounded(px(10.0))
        .bg(rgb(if blocked { th.success_soft } else { th.surface_2 }))
        .border_1()
        .border_color(rgb(if blocked { th.success } else { th.border }))
        .child(ui::icon(if blocked { "shield" } else { "info" }, 20.0, if blocked { th.success } else { th.text_3 }))
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(2.0))
                .child(div().text_size(px(13.0)).font_weight(gpui::FontWeight::BOLD).text_color(rgb(th.text)).child(if blocked { "自动更新已阻止" } else { "自动更新未阻止" }))
                .child(div().text_size(px(11.5)).text_color(rgb(th.text_2)).child(if blocked { "系统策略已生效：Windows 不会自动下载并安装更新，仍可手动检查更新。" } else { "Windows 自动更新处于系统默认状态，会在后台自动下载并安装更新。" })),
        );

    let toolbar = div()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(8.0))
        .child(
            ui::btn("winup-check", BtnKind::Ghost, "查看状态", &th).on_click(cx.listener(|this, _: &gpui::ClickEvent, _w, cx| {
                let (blocked, detail) = query_status();
                this.winup.status = Some((detail, false));
                let _ = blocked;
                cx.notify();
            })),
        )
        .child(
            ui::btn("winup-block", BtnKind::Primary, "阻止自动更新", &th).on_click(cx.listener(|this, _: &gpui::ClickEvent, _w, cx| {
                let (ok1, t1) = run_reg(&["add", AU_KEY, "/v", "NoAutoUpdate", "/t", "REG_DWORD", "/d", "1", "/f"]);
                let (ok2, t2) = run_reg(&["add", AU_KEY, "/v", "NoAutoRebootWithLoggedOnUsers", "/t", "REG_DWORD", "/d", "1", "/f"]);
                if ok1 && ok2 {
                    this.winup.status = Some(("✓ 已写入策略：NoAutoUpdate = 1、NoAutoRebootWithLoggedOnUsers = 1。\n提示：需要管理员权限；部分系统还需重启「Windows Update」服务后生效。".into(), false));
                } else {
                    this.winup.status = Some((format!("✗ 写入策略失败（请以管理员身份运行本程序）：\n{}\n{}", t1, t2), true));
                }
                cx.notify();
            })),
        )
        .child(
            ui::btn("winup-restore", BtnKind::Danger, "恢复自动更新", &th).on_click(cx.listener(|this, _: &gpui::ClickEvent, _w, cx| {
                let (ok, text) = run_reg(&["delete", AU_KEY, "/f"]);
                if ok {
                    this.winup.status = Some(("✓ 已删除阻止策略，Windows 自动更新恢复为系统默认。".into(), false));
                } else {
                    this.winup.status = Some((format!("✗ 恢复失败（可能本就未设置策略，或需要管理员权限）：\n{}", text), true));
                }
                cx.notify();
            })),
        );

    let detail = app.winup.status.clone().map(|(t, e)| {
        div()
            .id("winup-log")
            .flex()
            .flex_col()
            .px(px(14.0))
            .py(px(10.0))
            .rounded(px(8.0))
            .bg(rgb(th.surface_2))
            .border_1()
            .border_color(rgb(th.border))
            .font_family(ui::MONO_FONT)
            .text_size(px(11.5))
            .text_color(rgb(if e { th.danger } else { th.text_2 }))
            .child(t)
            .into_any_element()
    });

    page_root("page-winupdate")
        .child(status_card)
        .child(toolbar)
        .when_some(detail, |d, el| d.child(el))
        .child(status_line(&None, &th))
        .child(ui::hint(
            "原理：写入注册表策略 HKLM\\SOFTWARE\\Policies\\Microsoft\\Windows\\WindowsUpdate\\AU 中的 NoAutoUpdate 与 NoAutoRebootWithLoggedOnUsers。修改系统策略需要管理员权限；本页不修改任何其他系统配置。",
            &th,
        ))
        .into_any_element()
}