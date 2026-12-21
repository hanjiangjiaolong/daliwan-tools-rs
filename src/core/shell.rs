//! Windows 资源管理器右键菜单注册（仅写 HKCU，无需管理员权限）。
//!
//! # 注册表结构
//! 每个扩展名挂在 `HKCU\Software\Classes\SystemFileAssociations\<ext>\shell\` 下：
//!
//! ```text
//! # 单动作（平铺）
//! shell\DaliwanToPdf\            默认值 = "大力丸 · 转 PDF"，MUIVerb / Icon / MultiSelectModel
//!   └─ command\                  默认值 = "\"<exe>\" --to-pdf \"%1\""
//!
//! # 多动作（级联二级菜单）
//! shell\Daliwan\                 MUIVerb = "大力丸"，SubCommands = ""，Icon
//!   └─ Shell\DaliwanImageToPdf\  默认值 = "图片转 PDF"
//!        └─ command\             默认值 = "\"<exe>\" --image-to-pdf \"%1\""
//! ```
//!
//! # 为什么用 PowerShell 而非逐条 `reg add`
//! 每组菜单涉及几十个键值，如果逐条调用注册表命令界面会卡顿数秒。
//! 这里把整组操作生成一段使用 `.NET RegistryKey` API 的脚本（UTF-8 BOM），
//! 单次 `powershell.exe` 调用内完成全部写入，最后调用 `SHChangeNotify` 通知资源管理器刷新。

use crate::core::settings::Settings;

#[derive(Clone, Copy, Debug)]
pub struct MenuVerb {
    pub key: &'static str,
    pub text: &'static str,
    pub flag: &'static str,
    pub exts: &'static [&'static str],
}

pub const TO_PDF: MenuVerb = MenuVerb {
    key: "DaliwanToPdf",
    text: "转 PDF",
    flag: "--to-pdf",
    exts: &[
        ".doc", ".docx", ".rtf", ".odt", ".xls", ".xlsx", ".xlsm", ".xlsb", ".ods", ".ppt", ".pptx", ".pptm",
        ".pps", ".ppsx", ".odp",
    ],
};
const IMAGE_TO_PDF: MenuVerb = MenuVerb {
    key: "DaliwanImageToPdf",
    text: "图片转 PDF",
    flag: "--image-to-pdf",
    exts: &[".png", ".jpg", ".jpeg", ".bmp", ".gif", ".tif", ".tiff"],
};
const IMAGE_COMPRESS: MenuVerb = MenuVerb {
    key: "DaliwanImageCompress",
    text: "压缩图片",
    flag: "--compress-image",
    exts: &[".png", ".jpg", ".jpeg", ".bmp", ".tif", ".tiff"],
};

const PDF_TO_WORD: MenuVerb = MenuVerb { key: "DaliwanPdfToWord", text: "转 Word", flag: "--to-docx", exts: &[".pdf"] };
const PDF_TO_EXCEL: MenuVerb = MenuVerb { key: "DaliwanPdfToExcel", text: "转 Excel", flag: "--to-xlsx", exts: &[".pdf"] };
const PDF_TO_SLIDES: MenuVerb = MenuVerb { key: "DaliwanPdfToSlides", text: "转 PPT", flag: "--to-pptx", exts: &[".pdf"] };
const PDF_TO_TEXT: MenuVerb = MenuVerb { key: "DaliwanPdfToText", text: "提取文本", flag: "--to-txt", exts: &[".pdf"] };
const PDF_TO_IMAGE: MenuVerb = MenuVerb { key: "DaliwanPdfToImage", text: "转图片", flag: "--to-image", exts: &[".pdf"] };
const PDF_TO_LONG: MenuVerb = MenuVerb { key: "DaliwanPdfToLongImage", text: "转长图", flag: "--to-long-image", exts: &[".pdf"] };
const PDF_COMPRESS: MenuVerb = MenuVerb { key: "DaliwanPdfCompress", text: "压缩 PDF", flag: "--compress-pdf", exts: &[".pdf"] };

const AVIF_JPG: MenuVerb = MenuVerb { key: "DaliwanAvifToJpg", text: "转 JPG", flag: "--avif-to-jpg", exts: &[".avif"] };
const AVIF_PNG: MenuVerb = MenuVerb { key: "DaliwanAvifToPng", text: "转 PNG", flag: "--avif-to-png", exts: &[".avif"] };

const CSV_XLSX: MenuVerb = MenuVerb { key: "DaliwanCsvToXlsx", text: "转 Excel", flag: "--csv-to-xlsx", exts: &[".csv"] };
const CSV_PDF: MenuVerb = MenuVerb { key: "DaliwanCsvToPdf", text: "转 PDF", flag: "--csv-to-pdf", exts: &[".csv"] };

const SVG_ICO: MenuVerb = MenuVerb { key: "DaliwanSvgToIco", text: "转 ICO", flag: "--svg-to-ico", exts: &[".svg", ".svgz"] };

const TO_PDF_ACTIONS: &[MenuVerb] = &[TO_PDF, IMAGE_TO_PDF, IMAGE_COMPRESS];
const PDF_ACTIONS: &[MenuVerb] = &[
    PDF_TO_WORD, PDF_TO_EXCEL, PDF_TO_SLIDES, PDF_TO_TEXT, PDF_TO_IMAGE, PDF_TO_LONG, PDF_COMPRESS,
];
const AVIF_ACTIONS: &[MenuVerb] = &[AVIF_JPG, AVIF_PNG];
const CSV_ACTIONS: &[MenuVerb] = &[CSV_XLSX, CSV_PDF];
const SVG_ACTIONS: &[MenuVerb] = &[SVG_ICO];

const ALL_VERBS: &[MenuVerb] = &[
    TO_PDF, IMAGE_TO_PDF, IMAGE_COMPRESS, PDF_TO_WORD, PDF_TO_EXCEL, PDF_TO_SLIDES, PDF_TO_TEXT, PDF_TO_IMAGE,
    PDF_TO_LONG, PDF_COMPRESS, AVIF_JPG, AVIF_PNG, CSV_XLSX, CSV_PDF, SVG_ICO,
];

pub struct ShellGroup {
    pub id: &'static str,
    pub title: &'static str,
    pub desc: &'static str,
    pub verbs: &'static [MenuVerb],
}

/// 顺序与设置页展示顺序一致。
pub const GROUPS: &[ShellGroup] = &[
    ShellGroup {
        id: "pdf",
        title: "文档 / 图片工具（转 PDF）",
        desc: "Word / Excel / PPT / ODT → PDF；图片转 PDF、压缩图片",
        verbs: TO_PDF_ACTIONS,
    },
    ShellGroup {
        id: "office",
        title: "PDF 工具（PDF 转 Office / 图片）",
        desc: "PDF → Word / Excel / PPT / TXT / PNG / 长图，以及压缩 PDF",
        verbs: PDF_ACTIONS,
    },
    ShellGroup { id: "avif", title: "AVIF 转图片", desc: "AVIF → JPG / PNG", verbs: AVIF_ACTIONS },
    ShellGroup { id: "csv", title: "CSV 转换", desc: "CSV → Excel / PDF", verbs: CSV_ACTIONS },
    ShellGroup { id: "svg", title: "SVG 转 ICO", desc: "SVG / SVGZ → 七档尺寸 ICO 图标", verbs: SVG_ACTIONS },
];

pub fn group(id: &str) -> Option<&'static ShellGroup> {
    GROUPS.iter().find(|g| g.id == id)
}

fn menu_key(id: &str) -> String {
    format!("shell.{}.menu", id)
}
fn command_key(id: &str) -> String {
    format!("shell.{}.menu.command", id)
}
fn verbs_key(id: &str) -> String {
    format!("shell.{}.menu.verbs", id)
}

pub fn is_enabled(settings: &Settings, id: &str) -> bool {
    settings.extra.get(&menu_key(id)).is_some_and(|v| v.eq_ignore_ascii_case("true"))
}

fn exe_spec() -> Result<(String, String), String> {
    let exe = std::env::current_exe().map_err(|e| format!("无法确定程序路径：{}", e))?;
    let exe_str = exe.to_string_lossy().to_string();
    Ok((exe_str.clone(), format!("\"{}\"", exe_str)))
}

fn command_value(group: &ShellGroup, quoted_prefix: &str) -> String {
    let verb = group.verbs.first().expect("group has verbs");
    format!("{} {} \"%1\"", quoted_prefix, verb.flag)
}

fn ps_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "''"))
}

fn normalize_ext(ext: &str) -> String {
    let e = ext.trim().to_lowercase();
    if e.starts_with('.') { e } else { format!(".{}", e) }
}

fn verbs_by_ext(group: &ShellGroup) -> Vec<(String, Vec<MenuVerb>)> {
    let mut exts: Vec<String> = Vec::new();
    for v in group.verbs {
        for e in v.exts {
            let ne = normalize_ext(e);
            if !exts.contains(&ne) {
                exts.push(ne);
            }
        }
    }
    exts.into_iter()
        .map(|ext| {
            let list: Vec<MenuVerb> = group.verbs.iter().copied().filter(|v| v.exts.iter().any(|e| normalize_ext(e) == ext)).collect();
            (ext, list)
        })
        .collect()
}

#[cfg(windows)]
fn run_powershell(script: &str) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    use std::process::Command;
    let dir = std::env::temp_dir();
    let name = format!("daliwan-shell-{}-{}.ps1", std::process::id(), std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0));
    let path = dir.join(name);
    // Windows PowerShell 5.1 需要 UTF-8 BOM 才能正确读取中文脚本
    let mut content = Vec::with_capacity(script.len() + 3);
    content.extend_from_slice(&[0xEF, 0xBB, 0xBF]);
    content.extend_from_slice(script.as_bytes());
    std::fs::write(&path, content).map_err(|e| format!("写入注册脚本失败：{}", e))?;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let output = Command::new("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-File"])
        .arg(&path)
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|e| {
            let _ = std::fs::remove_file(&path);
            format!("调用 PowerShell 失败：{}", e)
        })?;
    let _ = std::fs::remove_file(&path);
    if !output.status.success() {
        let err = String::from_utf8_lossy(&output.stderr).trim().to_string();
        let msg = if err.is_empty() { format!("退出码 {:?}", output.status.code()) } else { err };
        return Err(format!("写入右键菜单失败：{}", msg));
    }
    Ok(())
}

#[cfg(not(windows))]
fn run_powershell(_script: &str) -> Result<(), String> {
    Err("右键菜单集成仅支持 Windows".into())
}

fn ps_header() -> &'static str {
    "$ErrorActionPreference = 'Stop'\r\n\
     $root = [Microsoft.Win32.Registry]::CurrentUser\r\n\
     function Set-KeyValue([string]$path, [string]$name, [string]$value) {\r\n\
       $k = $root.CreateSubKey($path)\r\n\
       $k.SetValue($name, $value, [Microsoft.Win32.RegistryValueKind]::String)\r\n\
       $k.Close()\r\n\
     }\r\n\
     function Remove-RegKey([string]$path) {\r\n\
       $i = $path.LastIndexOf('\\')\r\n\
       if ($i -lt 0) { return }\r\n\
       $parent = $root.OpenSubKey($path.Substring(0, $i), $true)\r\n\
       if ($parent -ne $null) { $parent.DeleteSubKeyTree($path.Substring($i + 1), $false); $parent.Close() }\r\n\
     }\r\n"
}

fn notify_snippet() -> &'static str {
    "$sig = '[DllImport(\"shell32.dll\")] public static extern void SHChangeNotify(int e, int f, IntPtr a, IntPtr b);'\r\n\
     Add-Type -MemberDefinition $sig -Name Shell32 -Namespace Win32 -ErrorAction SilentlyContinue\r\n\
     [Win32.Shell32]::SHChangeNotify(0x08000000, 0, [IntPtr]::Zero, [IntPtr]::Zero)\r\n"
}

fn set_value(script: &mut String, path: &str, name: &str, value: &str) {
    script.push_str(&format!(
        "Set-KeyValue {} {} {}\r\n",
        ps_quote(path),
        ps_quote(name),
        ps_quote(value)
    ));
}

fn remove_key(script: &mut String, path: &str) {
    script.push_str(&format!("Remove-RegKey {}\r\n", ps_quote(path)));
}

fn shell_root(ext: &str) -> String {
    format!("Software\\Classes\\SystemFileAssociations\\{}\\shell", ext)
}

/// 清理该扩展名下的所有旧动作键与级联入口（分组按扩展名互不重叠）。
fn cleanup_ext(script: &mut String, ext: &str) {
    let root = shell_root(ext);
    remove_key(script, &format!("{}\\Daliwan", root));
    for old in ALL_VERBS {
        remove_key(script, &format!("{}\\{}", root, old.key));
    }
    remove_key(script, &format!("Software\\Classes\\DaliwanMenu\\{}", ext));
}

fn install_script(group: &ShellGroup, quoted_prefix: &str, exe: &str) -> String {
    let icon = format!("{},0", exe);
    let mut s = String::from(ps_header());
    for (ext, items) in verbs_by_ext(group) {
        cleanup_ext(&mut s, &ext);
        let root = shell_root(&ext);
        if items.len() == 1 {
            // 平铺：单动作直接挂在扩展名菜单下
            let verb = &items[0];
            let item = format!("{}\\{}", root, verb.key);
            let text = format!("大力丸 · {}", verb.text);
            set_value(&mut s, &item, "", &text);
            set_value(&mut s, &item, "MUIVerb", &text);
            set_value(&mut s, &item, "MultiSelectModel", "Document");
            set_value(&mut s, &item, "Icon", &icon);
            set_value(&mut s, &format!("{}\\command", item), "", &format!("{} {} \"%1\"", quoted_prefix, verb.flag));
        } else {
            // 级联：一级「大力丸」+ 二级 Shell\<verb>
            let base = format!("{}\\Daliwan", root);
            set_value(&mut s, &base, "MUIVerb", "大力丸");
            set_value(&mut s, &base, "SubCommands", "");
            set_value(&mut s, &base, "MultiSelectModel", "Document");
            set_value(&mut s, &base, "Icon", &icon);
            for verb in &items {
                let item = format!("{}\\Shell\\{}", base, verb.key);
                set_value(&mut s, &item, "", verb.text);
                set_value(&mut s, &item, "MultiSelectModel", "Document");
                set_value(&mut s, &item, "Icon", &icon);
                set_value(&mut s, &format!("{}\\command", item), "", &format!("{} {} \"%1\"", quoted_prefix, verb.flag));
            }
        }
    }
    s.push_str(notify_snippet());
    s
}

fn uninstall_script(group: &ShellGroup) -> String {
    let mut s = String::from(ps_header());
    for (ext, _) in verbs_by_ext(group) {
        cleanup_ext(&mut s, &ext);
    }
    remove_key(&mut s, "Software\\Classes\\DaliwanMenu");
    s.push_str(notify_snippet());
    s
}

/// 打开/关闭一组右键菜单，并同步写入设置。
pub fn set_group_enabled(settings: &mut Settings, id: &str, enabled: bool) -> Result<(), String> {
    let Some(g) = group(id) else { return Err(format!("未知的菜单分组：{}", id)) };
    if enabled {
        let (exe, prefix) = exe_spec()?;
        let script = install_script(g, &prefix, &exe);
        run_powershell(&script)?;
        settings.extra.insert(menu_key(id), "true".into());
        settings.extra.insert(command_key(id), command_value(g, &prefix));
        settings.extra.insert(verbs_key(id), g.verbs.iter().map(|v| v.key).collect::<Vec<_>>().join(","));
    } else {
        let script = uninstall_script(g);
        run_powershell(&script)?;
        settings.extra.insert(menu_key(id), "false".into());
        settings.extra.remove(&command_key(id));
        settings.extra.remove(&verbs_key(id));
    }
    settings.save();
    Ok(())
}

/// 启动时校准：程序目录移动后，把已开启的菜单命令路径重新写一遍。
pub fn restore_on_startup(settings: &mut Settings) {
    #[cfg(not(windows))]
    {
        let _ = settings;
        return;
    }
    let Ok((exe, prefix)) = exe_spec() else { return };
    let mut changed = false;
    for g in GROUPS {
        if !is_enabled(settings, g.id) {
            continue;
        }
        let desired = command_value(g, &prefix);
        let current = settings.extra.get(&command_key(g.id)).map(|s| s.as_str()).unwrap_or("");
        if current == desired {
            continue;
        }
        let script = install_script(g, &prefix, &exe);
        match run_powershell(&script) {
            Ok(()) => {
                settings.extra.insert(menu_key(g.id), "true".into());
                settings.extra.insert(command_key(g.id), desired);
                changed = true;
            }
            Err(e) => crate::core::convert::log_line(&format!("shell restore failed [{}]: {}", g.id, e)),
        }
    }
    if changed {
        settings.save();
    }
}

/// 供测试/排查：判断一个路径是否是已支持的文件类型。
pub fn is_supported_extension(ext: &str) -> bool {
    let ne = normalize_ext(ext);
    ALL_VERBS.iter().any(|v| v.exts.iter().any(|e| normalize_ext(e) == ne))
}

