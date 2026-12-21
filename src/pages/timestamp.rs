//! 时间戳页：当前时间戳 / 时间戳 → 日期时间 / 日期时间 → 时间戳。
//!
//! 对齐原 JavaFX 版 TimestampPane：三张纵向卡片、共用时区下拉（6 个选项）、
//! 时间戳输入即换算、每行结果均可单独复制、当前时间每秒刷新。

use crate::app::{App, DtResult, MenuId, TsResult};
use crate::theme::Theme;
use crate::ui::{self, BtnKind};
use chrono::{DateTime, Datelike, Duration, FixedOffset, Local, NaiveDate, NaiveDateTime, SecondsFormat, TimeZone, Utc};
use gpui::{AnyElement, Context, FontWeight, IntoElement, ParentElement, SharedString, Styled, Window, div, prelude::*, px, rgb};

const WEEKDAYS: [&str; 7] = ["星期一", "星期二", "星期三", "星期四", "星期五", "星期六", "星期日"];

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ZoneKind {
    System,
    Utc,
    China,
    Tokyo,
    NewYork,
    London,
}

pub const ZONES: [(&str, ZoneKind); 6] = [
    // 第 0 项标签运行时替换为本机实际时区（如「系统默认（Asia/Shanghai）」）。
    ("", ZoneKind::System),
    ("UTC", ZoneKind::Utc),
    ("中国标准时间（UTC+8）", ZoneKind::China),
    ("东京（UTC+9）", ZoneKind::Tokyo),
    ("纽约（America/New_York）", ZoneKind::NewYork),
    ("伦敦（Europe/London）", ZoneKind::London),
];

/// 本机时区标识（IANA 名称，如 Asia/Shanghai；取不到时退回 UTC 偏移）。
pub fn local_zone_id() -> &'static str {
    static ID: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    ID.get_or_init(|| match iana_time_zone::get_timezone() {
        Ok(z) if !z.trim().is_empty() => z,
        _ => {
            let secs = Local::now().offset().local_minus_utc();
            let sign = if secs < 0 { '-' } else { '+' };
            let a = secs.abs();
            format!("UTC{}{:02}:{:02}", sign, a / 3600, (a % 3600) / 60)
        }
    })
}

/// 下拉首项：原版格式「系统默认（Asia/Shanghai）」。
pub fn local_zone_label() -> String {
    format!("系统默认（{}）", local_zone_id())
}

fn zone_label(i: usize) -> SharedString {
    if i == 0 {
        SharedString::from(local_zone_label())
    } else {
        SharedString::from(ZONES[i].0)
    }
}

pub fn zone_of(app: &App) -> ZoneKind {
    ZONES[app.ts.zone.min(ZONES.len() - 1)].1
}

fn fixed(minutes: i32) -> FixedOffset {
    FixedOffset::east_opt(minutes * 60).expect("valid offset")
}

fn nth_sunday(year: i32, month: u32, n: u32) -> NaiveDate {
    let first = NaiveDate::from_ymd_opt(year, month, 1).expect("valid date");
    let first_wd = first.weekday().num_days_from_sunday();
    let day = 1 + ((7 - first_wd) % 7) + (n - 1) * 7;
    NaiveDate::from_ymd_opt(year, month, day).expect("valid nth sunday")
}

fn last_sunday(year: i32, month: u32) -> NaiveDate {
    let next_first = if month == 12 {
        NaiveDate::from_ymd_opt(year + 1, 1, 1).expect("valid date")
    } else {
        NaiveDate::from_ymd_opt(year, month + 1, 1).expect("valid date")
    };
    let last = next_first.pred_opt().expect("valid date");
    let wd = last.weekday().num_days_from_sunday();
    last - Duration::days(wd as i64)
}

/// 纽约夏令时（美东规则：3 月第二个周日 02:00 → 11 月第一个周日 02:00）。
fn ny_is_dst_utc(utc: NaiveDateTime) -> bool {
    let y = utc.year();
    let start = nth_sunday(y, 3, 2).and_hms_opt(7, 0, 0).expect("valid time");
    let end = nth_sunday(y, 11, 1).and_hms_opt(6, 0, 0).expect("valid time");
    utc >= start && utc < end
}

/// 伦敦夏令时（欧盟规则：3 月最后一个周日 01:00 UTC → 10 月最后一个周日 01:00 UTC）。
fn london_is_dst_utc(utc: NaiveDateTime) -> bool {
    let y = utc.year();
    let start = last_sunday(y, 3).and_hms_opt(1, 0, 0).expect("valid time");
    let end = last_sunday(y, 10).and_hms_opt(1, 0, 0).expect("valid time");
    utc >= start && utc < end
}

fn zone_offset_minutes(utc: DateTime<Utc>, z: ZoneKind) -> i32 {
    match z {
        ZoneKind::System => Local.offset_from_utc_datetime(&utc.naive_utc()).local_minus_utc() / 60,
        ZoneKind::Utc => 0,
        ZoneKind::China => 480,
        ZoneKind::Tokyo => 540,
        ZoneKind::NewYork => if ny_is_dst_utc(utc.naive_utc()) { -240 } else { -300 },
        ZoneKind::London => if london_is_dst_utc(utc.naive_utc()) { 60 } else { 0 },
    }
}

/// 把 UTC 瞬时转换到所选时区。
pub fn to_zone(utc: DateTime<Utc>, z: ZoneKind) -> DateTime<FixedOffset> {
    if z == ZoneKind::System {
        return utc.with_timezone(&Local).fixed_offset();
    }
    utc.with_timezone(&fixed(zone_offset_minutes(utc, z)))
}

/// 把某时区的本地时间（无时区信息）解析成带偏移的时间。
pub fn local_in_zone(naive: NaiveDateTime, z: ZoneKind) -> DateTime<FixedOffset> {
    if z == ZoneKind::System {
        if let Some(dt) = Local.from_local_datetime(&naive).earliest() {
            return dt.fixed_offset();
        }
        let off = Local.offset_from_utc_datetime(&naive).local_minus_utc() / 60;
        return fixed(off).from_local_datetime(&naive).earliest().unwrap_or_else(|| fixed(off).from_utc_datetime(&naive));
    }
    let minutes = match z {
        ZoneKind::Utc => 0,
        ZoneKind::China => 480,
        ZoneKind::Tokyo => 540,
        ZoneKind::NewYork => {
            let y = naive.year();
            let start = nth_sunday(y, 3, 2).and_hms_opt(2, 0, 0).expect("valid time");
            let end = nth_sunday(y, 11, 1).and_hms_opt(2, 0, 0).expect("valid time");
            if naive >= start && naive < end { -240 } else { -300 }
        }
        ZoneKind::London => {
            let y = naive.year();
            let start = last_sunday(y, 3).and_hms_opt(1, 0, 0).expect("valid time");
            let end = last_sunday(y, 10).and_hms_opt(2, 0, 0).expect("valid time");
            if naive >= start && naive < end { 60 } else { 0 }
        }
        ZoneKind::System => 0,
    };
    let f = fixed(minutes);
    // 夏令时跳变时刻的本地时间可能不存在 / 有歧义：取可用的偏移，保证总能给出换算结果。
    f.from_local_datetime(&naive).earliest().unwrap_or_else(|| {
        let utc_naive = naive - Duration::minutes(minutes as i64);
        f.from_utc_datetime(&utc_naive)
    })
}

fn weekday_of(dt: &DateTime<FixedOffset>) -> &'static str {
    WEEKDAYS[dt.weekday().num_days_from_monday() as usize]
}

/// 解析时间戳文本：返回 (UTC 时间, 是否为毫秒)。空文本返回 Err("")。
pub fn parse_timestamp(raw: &str) -> Result<(DateTime<Utc>, bool), String> {
    let t = raw.trim();
    if t.is_empty() {
        return Err(String::new());
    }
    let digits = t.strip_prefix('-').unwrap_or(t);
    if digits.is_empty() || !digits.chars().all(|c| c.is_ascii_digit()) {
        return Err("✗ 请输入纯数字时间戳".into());
    }
    if digits.len() > 14 {
        return Err("✗ 时间戳位数过长，应为 10 位（秒）或 13 位（毫秒）".into());
    }
    let n: i64 = t.parse().map_err(|_| "✗ 时间戳数值过大".to_string())?;
    let millis = digits.len() >= 13;
    let utc = if millis {
        Utc.timestamp_millis_opt(n).single()
    } else {
        Utc.timestamp_opt(n, 0).single()
    };
    let utc = utc.ok_or_else(|| "✗ 时间戳超出可表示范围".to_string())?;
    Ok((utc, millis))
}

pub fn convert_ts(app: &mut App, cx: &mut Context<App>) {
    let raw = app.ts.ts_in.read(cx).content().to_string();
    let z = zone_of(app);
    match parse_timestamp(&raw) {
        Ok((utc, millis)) => {
            let dt = to_zone(utc, z);
            let dt_utc = to_zone(utc, ZoneKind::Utc);
            app.ts.ts_result = Some(TsResult {
                datetime: format!("{} {}", dt.format("%Y-%m-%d %H:%M:%S"), weekday_of(&dt)),
                iso: dt.to_rfc3339_opts(SecondsFormat::AutoSi, false),
                rfc1123: rfc1123(&dt),
                utc: dt_utc.format("%Y-%m-%d %H:%M:%S").to_string(),
                recognized: if millis { "毫秒（13 位）".into() } else { "秒（10 位）".into() },
            });
            app.ts.ts_err = None;
        }
        Err(e) => {
            app.ts.ts_result = None;
            app.ts.ts_err = if e.is_empty() { None } else { Some(e) };
        }
    }
    cx.notify();
}

fn rfc1123(dt: &DateTime<FixedOffset>) -> String {
    if dt.offset().local_minus_utc() == 0 {
        dt.format("%a, %d %b %Y %H:%M:%S GMT").to_string()
    } else {
        dt.format("%a, %d %b %Y %H:%M:%S %z").to_string()
    }
}

pub fn on_input(app: &mut App, cx: &mut Context<App>) {
    convert_ts(app, cx);
}

fn parse_datetime(raw: &str, z: ZoneKind) -> Result<DateTime<FixedOffset>, String> {
    let t = raw.trim();
    if t.is_empty() {
        return Err(String::new());
    }
    // ISO 8601 带偏移：取本地部分，再按所选时区解释（对齐原版 ZonedDateTime.parse(raw).toLocalDateTime().atZone(zone)）。
    if let Ok(d) = DateTime::parse_from_rfc3339(t) {
        return Ok(local_in_zone(d.naive_local(), z));
    }
    let normalized = t.replace('T', " ");
    let time_formats = [
        "%Y-%m-%d %H:%M:%S%.f",
        "%Y-%m-%d %H:%M:%S",
        "%Y-%m-%d %H:%M",
        "%Y/%m/%d %H:%M:%S",
        "%Y/%m/%d %H:%M",
        "%Y.%m.%d %H:%M:%S",
        "%Y.%m.%d %H:%M",
        "%Y%m%d%H%M%S",
        "%Y%m%d%H%M",
    ];
    for f in time_formats {
        if let Ok(naive) = NaiveDateTime::parse_from_str(&normalized, f) {
            return Ok(local_in_zone(naive, z));
        }
    }
    let date_formats = ["%Y-%m-%d", "%Y/%m/%d", "%Y.%m.%d", "%Y%m%d"];
    for f in date_formats {
        if let Ok(d) = NaiveDate::parse_from_str(&normalized, f) {
            return Ok(local_in_zone(d.and_hms_opt(0, 0, 0).expect("midnight"), z));
        }
    }
    Err("✗ 无法识别该日期格式，建议使用 yyyy-MM-dd HH:mm:ss".into())
}

pub fn convert_dt(app: &mut App, cx: &mut Context<App>) {
    let raw = app.ts.dt_in.read(cx).content().to_string();
    let z = zone_of(app);
    match parse_datetime(&raw, z) {
        Ok(dt) => {
            let utc = dt.with_timezone(&Utc);
            app.ts.dt_result = Some(DtResult {
                secs: utc.timestamp().to_string(),
                millis: utc.timestamp_millis().to_string(),
                iso: dt.to_rfc3339_opts(SecondsFormat::AutoSi, false),
            });
            app.ts.dt_err = None;
        }
        Err(e) => {
            app.ts.dt_result = None;
            app.ts.dt_err = if e.is_empty() { None } else { Some(e) };
        }
    }
    cx.notify();
}

fn copy_btn(app: &mut App, id: &'static str, text: &str, th: &Theme, cx: &mut Context<App>) -> impl IntoElement {
    let done = app.copied_key == Some(id);
    let txt = text.to_string();
    ui::btn(SharedString::from(format!("{}-b", id)), if done { BtnKind::CopyDone } else { BtnKind::Copy }, if done { "已复制" } else { "复制" }, th).on_click(
        cx.listener(move |this, _: &gpui::ClickEvent, _w, cx| {
            this.copy(&txt, id, cx);
            cx.notify();
        }),
    )
}

fn result_row(app: &mut App, id: &'static str, label: &str, value: &str, th: &Theme, cx: &mut Context<App>) -> impl IntoElement {
    div()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(10.0))
        .child(div().w(px(84.0)).flex_none().text_size(px(11.5)).text_color(rgb(th.text_3)).child(label.to_string()))
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .font_family(ui::MONO_FONT)
                .text_size(px(12.5))
                .text_color(rgb(th.text))
                .whitespace_nowrap()
                .overflow_hidden()
                .child(value.to_string()),
        )
        .child(copy_btn(app, id, value, th, cx))
}

fn card_title(text: &str, th: &Theme) -> impl IntoElement {
    div().text_size(px(12.5)).font_weight(FontWeight::SEMIBOLD).text_color(rgb(th.text)).child(text.to_string())
}

pub fn render(app: &mut App, _window: &mut Window, cx: &mut Context<App>) -> AnyElement {
    let th = *app.theme();
    let now = app.now;
    let secs = now.timestamp().to_string();
    let millis = now.timestamp_millis().to_string();
    let readable = format!(
        "{} · {}",
        now.format("%Y-%m-%d %H:%M:%S"),
        WEEKDAYS[now.weekday().num_days_from_monday() as usize]
    );

    // ---------------- 当前时间戳 ----------------
    let mut now_card = ui::card(&th).child(card_title("当前时间戳", &th));
    let sec_col = div()
        .flex()
        .flex_col()
        .gap(px(4.0))
        .child(div().text_size(px(11.0)).text_color(rgb(th.text_3)).child("秒"))
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(10.0))
                .child(div().font_family(ui::MONO_FONT).text_size(px(20.0)).font_weight(FontWeight::SEMIBOLD).text_color(rgb(th.text)).child(secs.clone()))
                .child(copy_btn(app, "ts-now-sec", &secs, &th, cx)),
        );
    let ms_col = div()
        .flex()
        .flex_col()
        .gap(px(4.0))
        .child(div().text_size(px(11.0)).text_color(rgb(th.text_3)).child("毫秒"))
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(10.0))
                .child(div().font_family(ui::MONO_FONT).text_size(px(20.0)).font_weight(FontWeight::SEMIBOLD).text_color(rgb(th.text)).child(millis.clone()))
                .child(copy_btn(app, "ts-now-ms", &millis, &th, cx)),
        );
    now_card = now_card
        .child(div().flex().flex_row().items_center().gap(px(28.0)).child(sec_col).child(ms_col))
        .child(div().text_size(px(11.5)).text_color(rgb(th.text_3)).child(readable));
    // 当前时间戳的时区换算在 tick 驱动下每帧刷新，无需额外状态。

    // ---------------- 时间戳 → 日期时间 ----------------
    let zone_idx = app.ts.zone.min(ZONES.len() - 1);
    let zone_labels: Vec<SharedString> = (0..ZONES.len()).map(zone_label).collect();
    // 按最长时区标签自动定宽，避免较长的本机时区名（如 America/Argentina/Buenos_Aires）被裁切。
    let zone_w = zone_labels
        .iter()
        .map(|l| ui::estimate_text_w(l.as_ref(), 12.0) + 50.0)
        .fold(236.0_f32, f32::max);
    let open_zone = app.open_menu == Some(MenuId::TsZone);
    let mut zone_select = div()
        .relative()
        .w(px(zone_w))
        .flex_none()
        .child(
            ui::select_trigger("ts-zone", zone_labels[zone_idx].clone(), open_zone, Some(zone_w), &th).on_click(cx.listener(|this, _: &gpui::ClickEvent, _w, cx| {
                this.open_menu = if this.open_menu == Some(MenuId::TsZone) { None } else { Some(MenuId::TsZone) };
                cx.notify();
            })),
        )
        .child(ui::track_bounds("ts-zone"));
    if open_zone {
        let mut menu = ui::menu_panel(zone_w, &th);
        for (i, label) in zone_labels.iter().enumerate() {
            menu = menu.child(ui::menu_item(SharedString::from(format!("ts-zone-opt-{}", i)), label.clone(), i == zone_idx, &th).on_click(
                cx.listener(move |this, _: &gpui::ClickEvent, _w, cx| {
                    this.ts.zone = i;
                    this.open_menu = None;
                    convert_ts(this, cx);
                    cx.notify();
                }),
            ));
        }
        zone_select = zone_select.child(ui::anchored_popup_for("ts-zone", 4.0, menu));
    }

    let mut ts_card = ui::card(&th).child(card_title("时间戳 → 日期时间", &th)).child(
        div()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(8.0))
            .child(div().w(px(260.0)).flex_none().child(app.ts.ts_in.clone()))
            .child(
                ui::btn("ts-now-btn", BtnKind::Ghost, "填入当前", &th).on_click(cx.listener(|this, _: &gpui::ClickEvent, w, cx| {
                    let s = chrono::Local::now().timestamp().to_string();
                    this.ts.ts_in.update(cx, |ta, cx| ta.set_content(s, w, cx));
                    convert_ts(this, cx);
                })),
            )
            .child(zone_select),
    );
    if let Some(e) = &app.ts.ts_err {
        ts_card = ts_card.child(div().text_size(px(11.5)).text_color(rgb(th.danger)).child(e.clone()));
    }
    if let Some(r) = app.ts.ts_result.clone() {
        ts_card = ts_card
            .child(result_row(app, "ts-r-dt", "日期时间", &r.datetime, &th, cx))
            .child(result_row(app, "ts-r-iso", "ISO 8601", &r.iso, &th, cx))
            .child(result_row(app, "ts-r-rfc", "RFC 1123", &r.rfc1123, &th, cx))
            .child(result_row(app, "ts-r-utc", "UTC", &r.utc, &th, cx))
            .child(result_row(app, "ts-r-rec", "识别为", &r.recognized, &th, cx));
    }

    // ---------------- 日期时间 → 时间戳 ----------------
    let mut dt_card = ui::card(&th).child(card_title("日期时间 → 时间戳", &th)).child(
        div()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(8.0))
            .child(div().w(px(370.0)).flex_none().child(app.ts.dt_in.clone()))
            .child(ui::btn("dt-convert", BtnKind::Primary, "转换", &th).on_click(cx.listener(|this, _: &gpui::ClickEvent, _w, cx| convert_dt(this, cx)))),
    );
    if let Some(e) = &app.ts.dt_err {
        dt_card = dt_card.child(div().text_size(px(11.5)).text_color(rgb(th.danger)).child(e.clone()));
    }
    if let Some(r) = app.ts.dt_result.clone() {
        dt_card = dt_card
            .child(result_row(app, "dt-r-sec", "秒", &r.secs, &th, cx))
            .child(result_row(app, "dt-r-ms", "毫秒", &r.millis, &th, cx))
            .child(result_row(app, "dt-r-iso", "ISO 8601", &r.iso, &th, cx));
    }

    div()
        .id("page-ts")
        .flex()
        .flex_col()
        .flex_1()
        .min_h(px(0.0))
        .overflow_y_scroll()
        .px(px(18.0))
        .py(px(18.0))
        .gap(px(12.0))
        .child(now_card)
        .child(ts_card)
        .child(dt_card)
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_seconds_and_millis() {
        let (dt, ms) = parse_timestamp("1700000000").unwrap();
        assert!(!ms);
        assert_eq!(dt.timestamp(), 1700000000);
        let (dt2, ms2) = parse_timestamp("1700000000123").unwrap();
        assert!(ms2);
        assert_eq!(dt2.timestamp_millis(), 1700000000123);
        assert!(parse_timestamp("abc").unwrap_err().contains("纯数字"));
        assert_eq!(parse_timestamp("  ").unwrap_err(), "");
    }

    #[test]
    fn converts_zones_with_dst() {
        // 2024-07-01 12:00:00 UTC：纽约 UTC-4，伦敦 UTC+1
        let utc = Utc.with_ymd_and_hms(2024, 7, 1, 12, 0, 0).unwrap();
        assert_eq!(to_zone(utc, ZoneKind::NewYork).format("%Y-%m-%d %H:%M:%S").to_string(), "2024-07-01 08:00:00");
        assert_eq!(to_zone(utc, ZoneKind::London).format("%Y-%m-%d %H:%M:%S").to_string(), "2024-07-01 13:00:00");
        assert_eq!(to_zone(utc, ZoneKind::China).format("%Y-%m-%d %H:%M:%S").to_string(), "2024-07-01 20:00:00");
        // 冬季纽约 UTC-5，伦敦 UTC+0
        let win = Utc.with_ymd_and_hms(2024, 1, 15, 12, 0, 0).unwrap();
        assert_eq!(to_zone(win, ZoneKind::NewYork).format("%Y-%m-%d %H:%M:%S").to_string(), "2024-01-15 07:00:00");
        assert_eq!(to_zone(win, ZoneKind::London).format("%Y-%m-%d %H:%M:%S").to_string(), "2024-01-15 12:00:00");
    }

    #[test]
    fn parses_local_datetime_in_zone() {
        let dt = parse_datetime("2023-11-14 22:13:20", ZoneKind::China).unwrap();
        assert_eq!(dt.timestamp(), 1699971200);
        let iso = parse_datetime("2023-11-14T22:13:20+08:00", ZoneKind::China).unwrap();
        assert_eq!(iso.timestamp(), 1699971200);
        // 1700000000 = 2023-11-15 06:13:20（中国标准时间）
        let known = parse_datetime("2023-11-15 06:13:20", ZoneKind::China).unwrap();
        assert_eq!(known.timestamp(), 1700000000);
        // 日期按当天 00:00:00
        let day = parse_datetime("2023-11-14", ZoneKind::Utc).unwrap();
        assert_eq!(day.format("%Y-%m-%d %H:%M:%S").to_string(), "2023-11-14 00:00:00");
        assert!(parse_datetime("not-a-date", ZoneKind::Utc).unwrap_err().contains("无法识别"));
    }

    #[test]
    fn formats_rfc1123() {
        let dt = to_zone(Utc.with_ymd_and_hms(2023, 11, 14, 14, 13, 20).unwrap(), ZoneKind::China);
        assert_eq!(rfc1123(&dt), "Tue, 14 Nov 2023 22:13:20 +0800");
        let gmt = to_zone(Utc.with_ymd_and_hms(2023, 11, 14, 14, 13, 20).unwrap(), ZoneKind::Utc);
        assert_eq!(rfc1123(&gmt), "Tue, 14 Nov 2023 14:13:20 GMT");
    }

    #[test]
    fn local_zone_label_shows_real_zone() {
        let label = local_zone_label();
        assert!(label.starts_with("系统默认（") && label.ends_with('）'), "unexpected label: {label}");
        assert!(!label.contains("本机时区"), "should show real timezone id: {label}");
        assert!(!local_zone_id().trim().is_empty());
        assert_eq!(zone_label(0), SharedString::from(label));
        assert_eq!(zone_label(2), SharedString::from("中国标准时间（UTC+8）"));
    }
}