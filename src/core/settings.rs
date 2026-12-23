//! 设置持久化：~/.daliwan/settings.properties（与原 Java 版键名兼容）。

use std::collections::BTreeMap;
use std::path::PathBuf;

pub const THEME_SYSTEM: &str = "system";
pub const THEME_DARK: &str = "dark";
pub const THEME_LIGHT: &str = "light";

#[derive(Clone, Debug)]
pub struct Settings {
    pub hidden: Vec<String>,
    pub theme: String,
    pub theme_explicit: bool,
    pub window_width: Option<f32>,
    pub window_height: Option<f32>,
    pub window_maximized: bool,
    pub image_compress_level: String,
    /// 上次停留的页面标识（nav 项的 key），启动时据此恢复；空表示未记录。
    pub last_page: String,
    /// 其它键值原样保留（外部右键菜单等配置）
    pub extra: BTreeMap<String, String>,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            hidden: vec![],
            theme: THEME_SYSTEM.into(),
            theme_explicit: false,
            window_width: None,
            window_height: None,
            window_maximized: false,
            image_compress_level: "normal".into(),
            last_page: String::new(),
            extra: BTreeMap::new(),
        }
    }
}

pub fn settings_file() -> PathBuf {
    let home = std::env::var("USERPROFILE").or_else(|_| std::env::var("HOME")).unwrap_or_else(|_| ".".into());
    let dir = PathBuf::from(home).join(".daliwan");
    let file = dir.join("settings.properties");
    if !file.exists() {
        let legacy = PathBuf::from(std::env::var("USERPROFILE").unwrap_or_else(|_| ".".into()))
            .join(".dev-toolbox")
            .join("settings.properties");
        if legacy.exists() {
            return legacy;
        }
    }
    file
}

impl Settings {
    pub fn load() -> Self {
        let mut s = Settings::default();
        let path = settings_file();
        let Ok(text) = std::fs::read_to_string(&path) else { return s };
        let mut known_seen = std::collections::HashSet::new();
        for line in text.lines() {
            let t = line.trim();
            if t.is_empty() || t.starts_with('#') || t.starts_with('!') { continue; }
            let Some(i) = t.find(['=', ':']) else { continue };
            let key = t[..i].trim().to_string();
            let value = t[i + 1..].trim().to_string();
            known_seen.insert(key.clone());
            match key.as_str() {
                "nav.hidden" => {
                    s.hidden = value.split(',').map(|x| x.trim().to_string()).filter(|x| !x.is_empty()).collect();
                }
                "ui.theme" => {
                    if matches!(value.as_str(), THEME_SYSTEM | THEME_DARK | THEME_LIGHT) {
                        s.theme = value;
                    }
                }
                "ui.theme.explicit" => s.theme_explicit = value.eq_ignore_ascii_case("true"),
                "window.width" => s.window_width = value.parse().ok(),
                "window.height" => s.window_height = value.parse().ok(),
                "window.maximized" => s.window_maximized = value.eq_ignore_ascii_case("true"),
                "image.compress.level" => s.image_compress_level = value,
                "nav.last" => s.last_page = value,
                _ => {
                    s.extra.insert(key, value);
                }
            }
        }
        s
    }

    pub fn save(&self) {
        let path = settings_file();
        let mut text = String::new();
        let mut map: BTreeMap<String, String> = self.extra.clone();
        map.insert("nav.hidden".into(), self.hidden.join(","));
        map.insert("ui.theme".into(), self.theme.clone());
        map.insert("ui.theme.explicit".into(), self.theme_explicit.to_string());
        if let Some(w) = self.window_width { map.insert("window.width".into(), format!("{:.0}", w)); }
        if let Some(h) = self.window_height { map.insert("window.height".into(), format!("{:.0}", h)); }
        map.insert("window.maximized".into(), self.window_maximized.to_string());
        map.insert("image.compress.level".into(), self.image_compress_level.clone());
        if !self.last_page.is_empty() { map.insert("nav.last".into(), self.last_page.clone()); }
        for (k, v) in map {
            if k == "nav.hidden" && v.is_empty() { continue; }
            text.push_str(&format!("{}={}\n", k, v));
        }
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        if let Some(dir) = path.parent() {
            let target = dir.join("settings.properties");
            let tmp = dir.join("settings.properties.tmp");
            if std::fs::write(&tmp, &text).is_ok() {
                let _ = std::fs::rename(&tmp, &target);
            }
        }
    }
}