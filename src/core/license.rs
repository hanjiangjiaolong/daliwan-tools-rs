//! 离线授权：机器码（MachineGuid + 系统盘卷序列号 → MD5）、注册码（机器码两遍 MD5）、30 天试用。
//! 状态文件：~/.daliwan/license.properties

use chrono::{Local, NaiveDate};
use md5::{Digest, Md5};
use std::path::PathBuf;

pub const TRIAL_DAYS: i64 = 30;
pub const CODE_LENGTH: usize = 32;

pub fn md5_hex(data: &[u8]) -> String {
    hex::encode(Md5::digest(data))
}

fn run_cmd(cmd: &str, args: &[&str]) -> String {
    use std::process::{Command, Stdio};
    use std::time::{Duration, Instant};
    #[cfg(windows)]
    use std::os::windows::process::CommandExt;
    let mut c = Command::new(cmd);
    c.args(args).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null());
    #[cfg(windows)]
    c.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    let mut child = match c.spawn() {
        Ok(ch) => ch,
        Err(_) => return String::new(),
    };
    let start = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) => {
                if start.elapsed() > Duration::from_secs(2) {
                    let _ = child.kill();
                    return String::new();
                }
                std::thread::sleep(Duration::from_millis(30));
            }
            Err(_) => return String::new(),
        }
    }
    match child.wait_with_output() {
        Ok(o) => String::from_utf8_lossy(&o.stdout).into_owned(),
        Err(_) => String::new(),
    }
}

fn query_machine_guid() -> String {
    let out = run_cmd("reg", &["query", r"HKLM\SOFTWARE\Microsoft\Cryptography", "/v", "MachineGuid"]);
    for line in out.lines() {
        if let Some(idx) = line.find("REG_SZ") {
            return line[idx + 6..].trim().to_string();
        }
    }
    String::new()
}

fn query_volume_serial() -> String {
    let drive = std::env::var("SystemDrive").unwrap_or_else(|_| "C:".into());
    let out = run_cmd("cmd", &["/c", "vol", &drive]);
    // 形如 XXXX-XXXX
    let bytes: Vec<char> = out.chars().collect();
    let mut found = String::new();
    let mut i = 0;
    while i + 8 < bytes.len() {
        let seg = &bytes[i..i + 9];
        let ok = seg[4] == '-'
            && seg.iter().enumerate().all(|(k, c)| k == 4 || c.is_ascii_hexdigit());
        if ok {
            // 前后不能紧挨着其他 hex 字符，避免误截取
            let before_ok = i == 0 || !bytes[i - 1].is_ascii_hexdigit();
            let after_ok = i + 9 >= bytes.len() || !bytes[i + 9].is_ascii_hexdigit();
            if before_ok && after_ok {
                found = seg.iter().collect();
                break;
            }
        }
        i += 1;
    }
    found
}

/// 本机机器码：32 位大写十六进制。
pub fn machine_code() -> String {
    let guid = query_machine_guid();
    let vol = query_volume_serial();
    let mut raw = format!("guid={};vol={}", guid, vol);
    if guid.trim().is_empty() && vol.trim().is_empty() {
        let name = std::env::var("COMPUTERNAME").unwrap_or_default();
        let user = std::env::var("USERNAME").unwrap_or_default();
        raw.push_str(&format!(";name={};user={};os=Windows;arch={}", name, user, std::env::consts::ARCH));
    }
    md5_hex(raw.as_bytes()).to_uppercase()
}

/// 规整 32 位码：允许连字符、空格、全角减号，统一大写；不合法返回 None。
pub fn normalize_code(input: &str) -> Option<String> {
    let mut cleaned = String::with_capacity(CODE_LENGTH);
    for c in input.chars() {
        if c.is_ascii_hexdigit() {
            cleaned.push(c.to_ascii_uppercase());
        } else if c == '-' || c == '－' || c.is_whitespace() {
            continue;
        } else {
            return None;
        }
    }
    if cleaned.len() == CODE_LENGTH { Some(cleaned) } else { None }
}

/// 由机器码计算注册码：md5(小写) 再 md5(大写)。
pub fn code_for_machine(machine: &str) -> Option<String> {
    let normalized = normalize_code(machine)?;
    let first = md5_hex(normalized.as_bytes());
    Some(md5_hex(first.as_bytes()).to_uppercase())
}

pub fn is_valid_for(code: &str, machine: &str) -> bool {
    match (code_for_machine(machine), normalize_code(code)) {
        (Some(exp), Some(act)) => exp == act,
        _ => false,
    }
}

pub fn license_file() -> PathBuf {
    let home = std::env::var("USERPROFILE").or_else(|_| std::env::var("HOME")).unwrap_or_else(|_| ".".into());
    PathBuf::from(home).join(".daliwan").join("license.properties")
}

#[derive(Clone, Debug)]
pub enum LicenseState {
    Activated { code: String, machine: String, activated_at: String },
    Trial { machine: String, start: String, days_left: i64 },
    Expired { machine: String, start: String, expired_days: i64 },
}

impl LicenseState {
    pub fn is_activated(&self) -> bool {
        matches!(self, LicenseState::Activated { .. })
    }
}

fn parse_props(text: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for line in text.lines() {
        let t = line.trim();
        if t.is_empty() || t.starts_with('#') || t.starts_with('!') { continue; }
        if let Some(i) = t.find('=') {
            out.push((t[..i].trim().to_string(), t[i + 1..].trim().to_string()));
        }
    }
    out
}

fn get<'a>(props: &'a [(String, String)], key: &str) -> &'a str {
    props.iter().find(|(k, _)| k == key).map(|(_, v)| v.as_str()).unwrap_or("")
}

fn trial_check(start: &str, last_seen: &str, machine: &str) -> String {
    md5_hex(format!("daliwan-trial|{}|{}|{}", start, last_seen, machine).as_bytes())
}

/// 读取授权状态；首次运行时写入试用起点。
pub fn load_state() -> LicenseState {
    let machine = machine_code();
    let file = license_file();
    let props = std::fs::read_to_string(&file).map(|t| parse_props(&t)).unwrap_or_default();

    let saved_code = get(&props, "license.code").to_string();
    if !saved_code.is_empty() && is_valid_for(&saved_code, &machine) {
        return LicenseState::Activated {
            code: normalize_code(&saved_code).unwrap_or(saved_code),
            machine,
            activated_at: get(&props, "license.activatedAt").to_string(),
        };
    }

    let today = Local::now().date_naive();
    let start_s = get(&props, "trial.start").to_string();
    let last_s = get(&props, "trial.lastSeen").to_string();
    let check_s = get(&props, "trial.check").to_string();
    let valid = !start_s.is_empty()
        && !last_s.is_empty()
        && trial_check(&start_s, &last_s, &machine) == check_s;
    let start_date = NaiveDate::parse_from_str(&start_s, "%Y-%m-%d").ok();
    let last_date = NaiveDate::parse_from_str(&last_s, "%Y-%m-%d").ok();
    let consistent = valid
        && start_date.is_some()
        && last_date.is_some()
        && last_date >= start_date
        && last_date <= Some(today);
    let (start, last) = if consistent {
        (start_date.unwrap(), last_date.unwrap())
    } else {
        (today, today)
    };
    let used = (last - start).num_days();
    let _ = save_trial(&start, &today, &machine);
    let left = TRIAL_DAYS - used;
    if left > 0 {
        LicenseState::Trial { machine, start: start.format("%Y-%m-%d").to_string(), days_left: left }
    } else {
        LicenseState::Expired { machine, start: start.format("%Y-%m-%d").to_string(), expired_days: -left }
    }
}

fn write_props(file: &PathBuf, props: &[(String, String)]) {
    if let Some(dir) = file.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let mut text = String::new();
    for (k, v) in props {
        text.push_str(&format!("{}={}\n", k, v));
    }
    let tmp = file.with_extension("properties.tmp");
    if std::fs::write(&tmp, text).is_ok() {
        let _ = std::fs::rename(&tmp, file);
    }
}

fn save_trial(start: &NaiveDate, last: &NaiveDate, machine: &str) -> std::io::Result<()> {
    let file = license_file();
    let old = std::fs::read_to_string(&file).unwrap_or_default();
    let mut props: Vec<(String, String)> = parse_props(&old)
        .into_iter()
        .filter(|(k, _)| matches!(k.as_str(), "license.code" | "license.activatedAt"))
        .collect();
    let s = start.format("%Y-%m-%d").to_string();
    let l = last.format("%Y-%m-%d").to_string();
    let check = trial_check(&s, &l, machine);
    props.push(("trial.start".into(), s));
    props.push(("trial.lastSeen".into(), l));
    props.push(("trial.check".into(), check));
    write_props(&file, &props);
    Ok(())
}

/// 激活：校验注册码是否匹配本机机器码。
pub fn activate(code: &str) -> Result<LicenseState, String> {
    let machine = machine_code();
    if normalize_code(code).is_none() {
        return Err("注册码应为 32 位十六进制字符".into());
    }
    if !is_valid_for(code, &machine) {
        return Err("注册码与本机机器码不匹配".into());
    }
    let normalized = normalize_code(code).unwrap();
    let file = license_file();
    let old = std::fs::read_to_string(&file).unwrap_or_default();
    let mut props: Vec<(String, String)> = parse_props(&old)
        .into_iter()
        .filter(|(k, _)| k.starts_with("trial."))
        .collect();
    let now = Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
    props.push(("license.code".into(), normalized.clone()));
    props.push(("license.activatedAt".into(), now.clone()));
    write_props(&file, &props);
    Ok(LicenseState::Activated { code: normalized, machine, activated_at: now })
}

/// 移除本机授权：只删除文件里的 `license.*` 键，保留原有试用记录，
/// 因此移除后会回到激活前的试用状态（通常已到期）。
pub fn deactivate() -> Result<LicenseState, String> {
    let file = license_file();
    let old = std::fs::read_to_string(&file).map_err(|_| "未找到授权文件".to_string())?;
    let parsed = parse_props(&old);
    if !parsed.iter().any(|(k, _)| k.starts_with("license.")) {
        return Err("当前未激活，无需移除".into());
    }
    let props: Vec<(String, String)> = parsed.into_iter().filter(|(k, _)| !k.starts_with("license.")).collect();
    write_props(&file, &props);
    Ok(load_state())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn code_algo() {
        let m = "0123456789ABCDEF0123456789ABCDEF";
        let c = code_for_machine(m).unwrap();
        assert!(is_valid_for(&c, "01234567-89ab-cdef-0123-456789abcdef"));
    }
}