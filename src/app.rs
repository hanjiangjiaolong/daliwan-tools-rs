//! 应用主体：集中管理全局状态、主题切换、页面导航、弹窗与事件分发。
//!
//! 代码结构：
//! - 上半部分：`PageId` / `NavItem` 导航定义、各页面状态结构体（`HashState` 等）；
//! - 中间部分：`App` 状态与通用方法（主题、复制、计时刷新、导航）；
//! - 下半部分：`Render` 实现，负责把侧栏、顶栏与当前页面组装成窗口根节点；
//! - 外壳（侧栏 / 顶栏）的具体绘制拆在 `app/shell.rs`，页面绘制在 `pages/` 下各自文件。

use crate::core::license::{self, LicenseState};
use crate::core::settings::{self, Settings, THEME_DARK, THEME_LIGHT, THEME_SYSTEM};
use crate::theme::{Theme, ThemeMode};
use crate::ui::textarea::{TaColors, TaOptions, TextArea};
use crate::ui::{self, BtnKind};
use gpui::{
    AnyElement, Context, Entity, IntoElement, ParentElement, Render, SharedString,
    Styled, Subscription, Window, div, prelude::*, px, rgb,
};
use gpui_component::input::EditorState;
use gpui_component::scroll::ScrollableElement;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// 外壳（侧栏 / 顶栏）绘制拆到 `app/shell.rs`，保持本文件聚焦状态与事件。
mod shell;

/// 工具栏页面标识；`Settings` 为独立设置页（不出现在侧栏导航中）。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PageId {
    Json,
    Sql,
    Timestamp,
    Base64,
    Url,
    Unicode,
    Uuid,
    QrCode,
    Diff,
    ImgMeta,
    Ocr,
    Hash,
    Cipher,
    Rsa,
    PdfTools,
    Img2Pdf,
    WinUpdate,
    Settings,
}

pub struct NavItem {
    pub id: PageId,
    pub group: &'static str,
    pub title: &'static str,
    pub subtitle: &'static str,
    pub icon: &'static str,
    /// settings.properties 中 nav.hidden 里的标识
    pub key: &'static str,
}

pub const NAV: &[NavItem] = &[
    NavItem { id: PageId::Json, group: "JSON", title: "JSON 工具", subtitle: "格式化 · 压缩 · 树视图 · 表格", icon: "json", key: "json" },
    NavItem { id: PageId::Sql, group: "SQL", title: "MyBatis SQL", subtitle: "日志拼接 · 自动填参", icon: "sql", key: "sql" },
    NavItem { id: PageId::Timestamp, group: "转换", title: "时间戳", subtitle: "时间与时间戳互转", icon: "timestamp", key: "timestamp" },
    NavItem { id: PageId::Base64, group: "转换", title: "Base64", subtitle: "文本 / 图片 ⇄ Base64", icon: "base64", key: "base64" },
    NavItem { id: PageId::Url, group: "转换", title: "URL 编解码", subtitle: "百分号编码与还原", icon: "url", key: "url" },
    NavItem { id: PageId::Unicode, group: "转换", title: "Unicode", subtitle: "\\uXXXX 转义与还原", icon: "unicode", key: "unicode" },
    NavItem { id: PageId::Uuid, group: "生成", title: "UUID · 随机串", subtitle: "批量生成标识与口令", icon: "uuid", key: "uuid" },
    NavItem { id: PageId::QrCode, group: "工具", title: "二维码", subtitle: "生成 · 识别", icon: "qrcode", key: "qrcode" },
    NavItem { id: PageId::Diff, group: "工具", title: "文本比对", subtitle: "左右分屏 · 行内高亮", icon: "diff", key: "diff" },
    NavItem { id: PageId::ImgMeta, group: "工具", title: "图片信息", subtitle: "EXIF 查看 · 去除元信息", icon: "img-meta", key: "img-meta" },
    NavItem { id: PageId::Ocr, group: "工具", title: "OCR 识别", subtitle: "图片文字提取", icon: "ocr", key: "ocr" },
    NavItem { id: PageId::Hash, group: "摘要", title: "哈希摘要", subtitle: "MD5 · SHA-1/256/384/512", icon: "hash", key: "hash" },
    NavItem { id: PageId::Cipher, group: "加密", title: "对称加密", subtitle: "AES · DES · 3DES", icon: "cipher", key: "cipher" },
    NavItem { id: PageId::Rsa, group: "加密", title: "RSA", subtitle: "密钥生成 · 加解密 · 签名验签", icon: "rsa", key: "rsa" },
    NavItem { id: PageId::PdfTools, group: "文档", title: "PDF 拆分合并", subtitle: "按页提取 · 多文件合并", icon: "pdf-tools", key: "pdf-tools" },
    NavItem { id: PageId::Img2Pdf, group: "文档", title: "图片转 PDF", subtitle: "多图合成一份 PDF", icon: "img2pdf", key: "img2pdf" },
    NavItem { id: PageId::WinUpdate, group: "系统", title: "Windows 更新", subtitle: "阻止 · 恢复自动更新", icon: "shield", key: "winupdate" },
];

pub fn nav_item(id: PageId) -> &'static NavItem {
    NAV.iter().find(|n| n.id == id).unwrap()
}

/// 页面在 settings.properties 中持久化的标识（与 nav.hidden 的 key 一致）。
pub fn page_key(id: PageId) -> &'static str {
    if id == PageId::Settings { "settings" } else { nav_item(id).key }
}

/// 由持久化的页面标识还原 PageId。
pub fn page_from_key(key: &str) -> Option<PageId> {
    NAV.iter().find(|n| n.key == key).map(|n| n.id)
}

/// 第一个未被隐藏的导航页；若全部隐藏则退回哈希摘要，避免落到空白页。
pub fn first_visible_page(settings: &Settings) -> PageId {
    NAV.iter()
        .find(|n| !settings.hidden.iter().any(|h| h == n.key))
        .map(|n| n.id)
        .unwrap_or(PageId::Hash)
}

/// 启动时恢复上次停留的页面；该页已被隐藏、未记录或标识无效时退回第一个可见页。
pub fn startup_page(settings: &Settings) -> PageId {
    if let Some(id) = page_from_key(&settings.last_page) {
        if !settings.hidden.iter().any(|h| h == page_key(id)) {
            return id;
        }
    }
    first_visible_page(settings)
}

#[derive(Clone, PartialEq, Debug)]
pub enum Modal {
    None,
    About,
    License { input: String, error: Option<String>, ok: bool },
    Confirm { title: String, message: String, action: ConfirmAction },
    /// JSON 表格视图里的单元格 / 整行详情弹窗。
    JsonDetail { title: String, subtitle: String, content: String },
}

#[derive(Clone, PartialEq, Debug)]
pub enum ConfirmAction {
    ResetUi,
    ResetAll,
    Activate(String),
    Deactivate,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum MenuId {
    HashAlg,
    UrlRule,
    UrlCharset,
    UuidCount,
    UniScope,
    UniCase,
    SqlDialect,
    JsonIndent,
    JsonSource,
    CipherAlg,
    CipherMode,
    CipherKeyFmt,
    CipherEnc,
    CipherIvFmt,
    RsaBits,
    ImgCompress,
    QrLevel,
    QrScale,
    PageFit,
    TsZone,
    B64Charset,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum TaKind {
    Input,
    Area,
    Output,
    ReadonlyMono,
}

pub fn ta_colors(kind: TaKind, th: &Theme) -> TaColors {
    match kind {
        TaKind::Input => TaColors {
            bg: th.input_bg, bg_focus: th.surface, border: th.border, border_focus: th.accent,
            text: th.text, placeholder: th.text_3, selection: th.accent,
        },
        TaKind::Area => TaColors {
            bg: th.input_bg, bg_focus: th.input_bg, border: th.border, border_focus: th.accent,
            text: th.text, placeholder: th.text_3, selection: th.accent,
        },
        TaKind::Output | TaKind::ReadonlyMono => TaColors {
            bg: th.surface_2, bg_focus: th.surface_2, border: th.border, border_focus: th.accent,
            text: th.text, placeholder: th.text_3, selection: th.accent,
        },
    }
}

// ---------------------------------------------------------------- 各页面状态

pub struct HashState {
    pub tab_file: bool,
    pub algo: usize,
    pub upper: bool,
    pub input: Entity<TextArea>,
    pub result: Option<crate::core::hash::HashResult>,
    pub file_path: Option<PathBuf>,
    pub file_result: Option<crate::core::hash::HashResult>,
    pub file_msg: Option<(String, bool)>,
    pub copied: Option<&'static str>,
}

pub struct TimestampState {
    /// 时区选项索引（同时作用于两个换算卡片）
    pub zone: usize,
    pub ts_in: Entity<TextArea>,
    pub ts_result: Option<TsResult>,
    pub ts_err: Option<String>,
    pub dt_in: Entity<TextArea>,
    pub dt_result: Option<DtResult>,
    pub dt_err: Option<String>,
}

#[derive(Clone)]
pub struct TsResult {
    pub datetime: String,
    pub iso: String,
    pub rfc1123: String,
    pub utc: String,
    pub recognized: String,
}

#[derive(Clone)]
pub struct DtResult {
    pub secs: String,
    pub millis: String,
    pub iso: String,
}

pub struct B64State {
    pub tab_image: bool,
    pub input: Entity<TextArea>,
    pub output: Entity<TextArea>,
    /// 图片模式方向：true = 图片 → Base64，false = Base64 → 图片（对齐原版 ImageBase64Pane 方向切换）
    pub encode: bool,
    /// 文本编码字符集（UTF-8 / GBK / GB18030 / ISO-8859-1）
    pub charset: usize,
    /// URL-safe 字母表且不带填充
    pub url_safe: bool,
    pub msg: Option<(String, bool)>,
    pub img_data_url: bool,
    // 图片 → Base64
    pub img_name: Option<String>,
    pub img_info: Option<String>,
    pub img_data: Option<String>,
    pub img_size: Option<u64>,
    pub img_preview: Option<std::sync::Arc<gpui::RenderImage>>,
    // Base64 → 图片（独立输入与解码结果，避免和文本模式 / 编码侧串用）
    pub dec_input: Entity<TextArea>,
    pub dec_info: Option<String>,
    pub dec_hex: Option<String>,
    pub dec_preview: Option<std::sync::Arc<gpui::RenderImage>>,
}

pub struct UrlState {
    pub input: Entity<TextArea>,
    pub output: Entity<TextArea>,
    pub rule: usize,
    pub charset: usize,
    pub msg: Option<(String, bool)>,
}

pub struct UnicodeState {
    pub input: Entity<TextArea>,
    pub output: Entity<TextArea>,
    pub scope: usize,
    pub case: usize,
}

pub const UUID_COUNTS: [usize; 6] = [1, 5, 10, 20, 50, 100];

pub struct UuidState {
    /// false = UUID 模式，true = 随机字符串模式
    pub string_mode: bool,
    /// 数量选项索引（UUID_COUNTS）
    pub count: usize,
    pub length: Entity<TextArea>,
    pub digits: bool,
    pub lower: bool,
    pub upper: bool,
    pub symbols: bool,
    pub avoid: bool,
    pub hyphen: bool,
    pub upper_hex: bool,
    pub output: Entity<TextArea>,
    pub msg: Option<(String, bool)>,
}

/// 树视图里展开出来的一行（只保存显示与右键菜单需要的字段，避免复制整棵子树）。
#[derive(Clone)]
pub struct JsonTreeRow {
    pub key: String,
    pub path: String,
    pub ty: crate::core::json_ext::NodeType,
    pub preview: String,
    pub value: String,
    pub segments: Vec<usize>,
    pub depth: usize,
    pub has_children: bool,
    pub expanded: bool,
    pub child_count: usize,
    pub has_name: bool,
    pub is_root: bool,
    pub matched: bool,
    pub selected: bool,
}

/// JSON 页当前弹出的右键菜单。
#[derive(Clone)]
pub enum JsonCtxMenu {
    Node {
        at: gpui::Point<gpui::Pixels>,
        key: String,
        path: String,
        value: String,
        segments: Vec<usize>,
        has_name: bool,
        is_root: bool,
        is_container: bool,
    },
    Row {
        at: gpui::Point<gpui::Pixels>,
        row: usize,
    },
    Cell {
        at: gpui::Point<gpui::Pixels>,
        row: usize,
        col: usize,
    },
}

pub struct JsonState {
    /// 带行号与语法高亮的 JSON 代码编辑器（单文本源，格式化 / 压缩 / 还原都原地改写，可 Ctrl+Z 撤销）。
    pub editor: Entity<EditorState>,
    /// 0 文本 · 1 树视图 · 2 表格
    pub mode: usize,
    /// 缩进下拉：0 两空格 · 1 四空格 · 2 制表符
    pub indent: usize,
    /// 还原 \uXXXX（二次转义）
    pub unicode: bool,
    pub msg: Option<(String, bool)>,
    /// 上一次处理过的编辑器文本
    pub last_seen: String,
    pub live_token: u64,
    /// 编辑器输入防抖：到点后由主循环安全地同步（避免在嵌套消息循环里重入借用 App）
    pub sync_due: Option<(Instant, u64)>,
    pub text_len: usize,
    pub cursor_line: usize,
    pub cursor_col: usize,
    pub state_text: &'static str,
    // 树视图
    pub tree: Option<std::rc::Rc<crate::core::json_ext::TreeData>>,
    pub tree_rows: std::rc::Rc<Vec<JsonTreeRow>>,
    pub tree_expanded: std::collections::HashSet<Vec<usize>>,
    pub tree_selected: Option<Vec<usize>>,
    pub tree_error: Option<String>,
    pub tree_scroll: gpui::UniformListScrollHandle,
    // 表格视图
    pub table_doc: Option<std::rc::Rc<crate::core::json_tool::JsonValue>>,
    pub candidates: Vec<crate::core::json_ext::Candidate>,
    pub chosen: i32,
    pub table: Option<crate::core::json_ext::Table>,
    pub table_rows: std::rc::Rc<Vec<Vec<String>>>,
    pub table_cols: std::rc::Rc<Vec<String>>,
    pub table_col_w: std::rc::Rc<Vec<f32>>,
    pub table_source: String,
    pub table_error: Option<String>,
    pub table_msg: Option<(String, bool)>,
    pub table_total: usize,
    pub table_truncated_rows: bool,
    pub table_truncated_columns: bool,
    pub table_hint: String,
    pub table_scroll: gpui::UniformListScrollHandle,
    /// 表格横向滚动句柄（原生 overflow_x_scroll + 手绘水平滚动条，避免 gpui-component
    /// 的 overflow_x_scrollbar 把普通鼠标滚轮纵向增量强行转成横向滚动）
    pub table_x_scroll: gpui::ScrollHandle,
    /// 查找命中的单元格 (行, 数据列)
    pub table_focus: Option<(usize, usize)>,
    // 查找
    pub find_open: bool,
    /// 页面根节点焦点：树视图 / 表格视图里不点输入框也能收到 Ctrl+F / Esc。
    pub focus: gpui::FocusHandle,
    pub find_input: Entity<TextArea>,
    pub find_query: String,
    pub find_case: bool,
    pub find_index: i32,
    pub text_matches: Vec<(usize, usize)>,
    pub node_matches: Vec<Vec<usize>>,
    pub cell_matches: Vec<(usize, usize)>,
    // 右键菜单 / 导出菜单
    pub ctx_menu: Option<JsonCtxMenu>,
    pub export_open: bool,
}

pub struct SqlState {
    pub input: Entity<TextArea>,
    pub output: Entity<EditorState>,
    pub dialect: usize,
    pub uppercase: bool,
    pub pretty: bool,
    pub msg: Option<(String, bool)>,
    pub stmts: usize,
    pub params: usize,
    pub last: u64,
}

pub struct QrState {
    pub input: Entity<TextArea>,
    pub preview: Option<std::sync::Arc<gpui::RenderImage>>,
    pub msg: Option<(String, bool)>,
    pub last: u64,
    pub scale: usize,
    pub level: usize,
    pub fg_dark: bool,
    /// 识别结果写入输入框后，下一帧重新生成二维码时不要用「已生成」覆盖识别状态。
    pub keep_msg_once: bool,
}

pub struct DiffState {
    pub left: Entity<TextArea>,
    pub right: Entity<TextArea>,
    pub ignore_case: bool,
    pub ignore_space: bool,
    pub inline: bool,
    pub result: Option<crate::core::diff::DiffResult>,
    pub last: u64,
    pub msg: Option<(String, bool)>,
    /// 0 = 输入文本，1 = 查看结果
    pub tab: usize,
    /// 拖入文件后显示在栏标题旁的文件名
    pub left_name: Option<String>,
    pub right_name: Option<String>,
}

pub struct ImgMetaState {
    pub path: Option<PathBuf>,
    pub info: Option<crate::core::image_meta::ImageInfo>,
    pub preview: Option<std::sync::Arc<gpui::RenderImage>>,
    pub msg: Option<(String, bool)>,
    pub level: usize,
}

pub struct OcrState {
    pub path: Option<PathBuf>,
    pub info: Option<String>,
    pub preview: Option<std::sync::Arc<gpui::RenderImage>>,
    pub output: Entity<TextArea>,
    pub angle: bool,
    pub msg: Option<(String, bool)>,
    pub busy: bool,
    pub warm_started: bool,
    pub rx: Option<std::sync::mpsc::Receiver<crate::core::ocr::OcrOutcome>>,
    pub warm_rx: Option<std::sync::mpsc::Receiver<Result<(), String>>>,
}

pub struct CipherState {
    pub alg: usize,
    pub mode: usize,
    pub key_fmt: usize,
    pub iv_fmt: usize,
    pub enc: usize,
    pub key: Entity<TextArea>,
    pub iv: Entity<TextArea>,
    pub input: Entity<TextArea>,
    pub output: Entity<TextArea>,
    pub msg: Option<(String, bool)>,
}

pub struct RsaState {
    pub bits: usize,
    pub priv_ta: Entity<TextArea>,
    pub pub_ta: Entity<TextArea>,
    pub input: Entity<TextArea>,
    pub output: Entity<TextArea>,
    pub sig: Entity<TextArea>,
    pub msg: Option<(String, bool)>,
}

pub struct PdfState {
    /// 0 = 按页拆分，1 = 多文件合并
    pub tab: usize,
    pub path: Option<PathBuf>,
    pub info: Option<crate::core::pdf_tool::PdfInfo>,
    pub spec: Entity<TextArea>,
    pub split_msg: Option<(String, bool)>,
    pub merge_files: Vec<PathBuf>,
    pub merge_sel: Option<usize>,
    pub merge_name: Entity<TextArea>,
    pub merge_msg: Option<(String, bool)>,
}

pub struct Img2PdfState {
    pub files: Vec<PathBuf>,
    pub fit: usize,
    pub msg: Option<(String, bool)>,
}

pub struct WinUpdateState {
    pub status: Option<(String, bool)>,
}

pub struct App {
    pub page: PageId,
    pub prev_page: PageId,
    /// 首帧渲染后是否已给原生标题栏套用主题外观。
    pub frame_styled: bool,
    pub settings: Settings,
    pub theme_pref: String,
    pub mode: ThemeMode,
    pub license: LicenseState,
    pub modal: Modal,
    pub open_menu: Option<MenuId>,
    pub show_hidden: bool,
    pub now: chrono::DateTime<chrono::Local>,
    pub subs: Vec<Subscription>,
    /// 侧栏导航滚动位置句柄（供自定义细滚动条绑定）。
    pub nav_scroll: gpui::ScrollHandle,
    pub tas: Vec<(Entity<TextArea>, TaKind)>,
    pub copied_key: Option<&'static str>,
    pub copied_at: Option<Instant>,
    pub status_flash: Option<(String, Instant)>,
    pub sql_text: String,
    pub lic_input: Entity<TextArea>,
    pub hash: HashState,
    pub ts: TimestampState,
    pub b64: B64State,
    pub url: UrlState,
    pub uni: UnicodeState,
    pub uuid: UuidState,
    pub json: JsonState,
    pub sql: SqlState,
    pub qr: QrState,
    pub diff: DiffState,
    pub img_meta: ImgMetaState,
    pub ocr: OcrState,
    pub cipher: CipherState,
    pub rsa: RsaState,
    pub pdf: PdfState,
    pub img2pdf: Img2PdfState,
    pub winup: WinUpdateState,
    /// 设置页“系统集成”区块的反馈信息（文字, 是否错误）。
    pub shell_msg: Option<(String, bool)>,
}

impl App {
    pub fn theme(&self) -> &'static Theme {
        Theme::of(self.mode)
    }

    pub fn resolve_mode(pref: &str) -> ThemeMode {
        match pref {
            THEME_LIGHT => ThemeMode::Light,
            THEME_DARK => ThemeMode::Dark,
            _ => ThemeMode::Dark,
        }
    }

    fn new_ta(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        tag: &'static str,
        kind: TaKind,
        opts: TaOptions,
    ) -> Entity<TextArea> {
        let colors = ta_colors(kind, self.theme());
        let ta = cx.new(|cx| TextArea::new(tag, opts, colors, window, cx));
        self.tas.push((ta.clone(), kind));
        let sub = cx.observe(&ta, |this, entity, cx| {
            let tag = entity.read(cx).tag;
            this.on_text_changed(tag, cx);
            cx.notify();
        });
        self.subs.push(sub);
        ta
    }

    pub fn restyle_all(&mut self, cx: &mut Context<Self>) {
        let th = *self.theme();
        for (ta, kind) in &self.tas {
            let colors = ta_colors(*kind, &th);
            ta.update(cx, |ta, cx| ta.set_colors(colors, cx));
        }
        sync_component_theme(self.mode, cx);
    }

    pub fn copy(&mut self, text: &str, key: &'static str, cx: &mut Context<Self>) {
        cx.write_to_clipboard(gpui::ClipboardItem::new_string(text.to_string()));
        self.copied_key = Some(key);
        self.copied_at = Some(Instant::now());
        // 复制态复位交给主循环定时器统一处理（不在异步任务里直接重入更新视图，避免嵌套消息循环下借用冲突）。
    }

    pub fn copy_btn(&self, id: &'static str, text: &str, label: &'static str, th: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let key = self.copied_key;
        let done = key == Some(id);
        let txt = text.to_string();
        let mut b = ui::btn(SharedString::from(format!("copy-{}", id)), if done { BtnKind::CopyDone } else { BtnKind::Copy }, if done { "已复制" } else { label }, th);
        b = b.on_click(cx.listener(move |this, _: &gpui::ClickEvent, _w, cx| {
            this.copy(&txt, id, cx);
            cx.notify();
        }));
        b.into_any_element()
    }

    pub fn tick(&mut self) {
        self.now = chrono::Local::now();
        self.hash_live_tick();
    }

    // 由各页面文件实现
    fn on_text_changed(&mut self, tag: &'static str, cx: &mut Context<Self>) {
        crate::pages::on_text_changed(self, tag, cx);
    }
    fn hash_live_tick(&mut self) {}

    pub fn theme_icon(&self) -> &'static str {
        match self.theme_pref.as_str() {
            THEME_DARK => "moon",
            THEME_LIGHT => "sun",
            _ => "auto",
        }
    }

    pub fn cycle_theme(&mut self, cx: &mut Context<Self>) {
        let next = match self.theme_pref.as_str() {
            THEME_DARK => THEME_LIGHT,
            THEME_LIGHT => THEME_SYSTEM,
            _ => THEME_DARK,
        };
        self.set_theme_pref(next, cx);
    }

    pub fn set_theme_pref(&mut self, pref: &str, cx: &mut Context<Self>) {
        self.theme_pref = pref.to_string();
        self.settings.theme = pref.to_string();
        self.settings.theme_explicit = true;
        self.mode = Self::resolve_mode(pref);
        self.settings.save();
        self.restyle_all(cx);
        cx.notify();
    }

    pub fn navigate(&mut self, page: PageId, cx: &mut Context<Self>) {
        if self.page != PageId::Settings {
            self.prev_page = self.page;
        }
        self.page = page;
        self.open_menu = None;
        // 记住上次停留的页面，下次启动恢复（设置页只是临时入口，不记录）
        if page != PageId::Settings {
            let key = page_key(page);
            if self.settings.last_page != key {
                self.settings.last_page = key.to_string();
                self.settings.save();
            }
        }
        cx.notify();
    }

    fn render_modal(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        match self.modal.clone() {
            Modal::None => None,
            Modal::About => Some(self.render_about_modal(cx)),
            Modal::License { input, error, ok } => Some(self.render_license_modal(input, error, ok, cx)),
            Modal::Confirm { title, message, action } => Some(self.render_confirm_modal(&title, &message, action, cx)),
            Modal::JsonDetail { title, subtitle, content } => Some(self.render_json_detail_modal(&title, &subtitle, &content, cx)),
        }
    }
}

impl Render for App {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let th = *self.theme();
        // 窗口句柄拿到之前（首帧前窗口尚未显示）apply 会跳过，这里每帧兜底直到绑定成功。
        if !self.frame_styled || !crate::winframe::bound() {
            crate::winframe::apply(self.mode == ThemeMode::Dark, th.surface, th.text, th.border);
            self.frame_styled = crate::winframe::bound();
        }
        let page_el: AnyElement = match self.page {
            PageId::Settings => crate::pages::settings::render(self, cx),
            PageId::Hash => crate::pages::hash::render(self, window, cx),
            PageId::Timestamp => crate::pages::timestamp::render(self, window, cx),
            PageId::Url => crate::pages::url::render(self, window, cx),
            PageId::Unicode => crate::pages::unicode::render(self, window, cx),
            PageId::Uuid => crate::pages::uuid::render(self, window, cx),
            PageId::Base64 => crate::pages::base64_page::render(self, window, cx),
            PageId::Json => crate::pages::json_page::render(self, window, cx),
            PageId::Sql => crate::pages::sql_page::render(self, window, cx),
            PageId::QrCode => crate::pages::qrcode_page::render(self, window, cx),
            PageId::Diff => crate::pages::diff_page::render(self, window, cx),
            PageId::ImgMeta => crate::pages::imgmeta_page::render(self, window, cx),
            PageId::Ocr => crate::pages::ocr_page::render(self, window, cx),
            PageId::Cipher => crate::pages::cipher_page::render(self, window, cx),
            PageId::Rsa => crate::pages::rsa_page::render(self, window, cx),
            PageId::PdfTools => crate::pages::pdf_page::render(self, window, cx),
            PageId::Img2Pdf => crate::pages::img2pdf_page::render(self, window, cx),
            PageId::WinUpdate => crate::pages::winupdate_page::render(self, window, cx),
        };

        let mut root = div()
            .relative()
            .flex()
            .flex_row()
            .size_full()
            .bg(rgb(th.bg))
            .font_family(ui::UI_FONT)
            .text_size(px(13.0))
            .text_color(rgb(th.text))
            .child(self.render_sidebar(cx))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w(px(0.0))
                    .h_full()
                    .child(self.render_header(cx))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_h(px(0.0))
                            // 所有页面统一使用冷灰画布底色，白色卡片 / 输入区浮在画布之上，
                            // 与顶栏、侧栏形成清晰的三级层次（浅色与深色主题共用同一结构）。
                            .bg(rgb(th.bg))
                            .child(page_el),
                    ),
            );
        if self.open_menu.is_some() || self.json.export_open {
            // 任意下拉菜单展开时铺一层透明点击捕获层：点菜单外关闭，且不会误触下层控件。
            // 菜单本身以 deferred 高优先级绘制，始终位于这层之上。
            let dismiss = div()
                .id("menu-dismiss")
                .absolute()
                .top_0()
                .left_0()
                .size_full()
                .occlude()
                .on_mouse_down(gpui::MouseButton::Left, cx.listener(|this, _: &gpui::MouseDownEvent, _w, cx| {
                    this.open_menu = None;
                    this.json.export_open = false;
                    cx.notify();
                }));
            root = root.child(dismiss);
        }
        if let Some(modal) = self.render_modal(cx) {
            root = root.child(modal);
        }
        root
    }
}

// ---------------------------------------------------------------- 初始状态与公共入口

/// 窗口初始尺寸规则（与原 JavaFX 版一致）。
pub const WINDOW_MIN_W: f32 = 880.0;
pub const WINDOW_MIN_H: f32 = 600.0;
pub const WINDOW_MAX_W: f32 = 1600.0;
pub const WINDOW_MAX_H: f32 = 900.0;
/// 与屏幕可用区域至少留出的边距。
pub const WINDOW_SCREEN_MARGIN: f32 = 80.0;

/// 计算启动时的普通态窗口尺寸。
/// - 记过尺寸（`window.width` / `window.height` > 0）：沿用并夹进当前屏幕，换小屏也不会起出屏外；
/// - 没记过：屏幕可用区域的 70% × 86%，限制在 [880, 1600] × [600, 900]，再收进屏幕。
pub const WINDOW_W_RATIO: f32 = 0.70;
pub const WINDOW_H_RATIO: f32 = 0.86;

pub fn initial_window_size(settings: &Settings, screen_w: f32, screen_h: f32) -> (f32, f32) {
    let fit_w = (screen_w - WINDOW_SCREEN_MARGIN).max(360.0);
    let fit_h = (screen_h - WINDOW_SCREEN_MARGIN).max(280.0);
    let (w, h) = match (settings.window_width, settings.window_height) {
        (Some(pw), Some(ph)) if pw > 0.0 && ph > 0.0 => (
            pw.clamp(WINDOW_MIN_W.min(fit_w), fit_w),
            ph.clamp(WINDOW_MIN_H.min(fit_h), fit_h),
        ),
        _ => {
            let w = (screen_w * WINDOW_W_RATIO).clamp(WINDOW_MIN_W, WINDOW_MAX_W).min(fit_w);
            let h = (screen_h * WINDOW_H_RATIO).clamp(WINDOW_MIN_H, WINDOW_MAX_H).min(fit_h);
            (w, h)
        }
    };
    (w.round(), h.round())
}

/// 初始化期间占位实体：先建后由 new_ta 替换为带真实配置的文本域。
fn dummy(window: &mut Window, cx: &mut Context<App>, colors: TaColors) -> Entity<TextArea> {
    cx.new(|cx| TextArea::new("_", TaOptions::default(), colors, window, cx))
}

/// 把本应用的商务风色板同步给 gpui-component 的全局主题，
/// 使组件库控件（文本域的文字 / 占位符 / 选区 / 光标 / 聚焦描边）跟随深浅主题。
pub fn sync_component_theme(mode: ThemeMode, cx: &mut gpui::App) {
    use gpui_component::Theme as GTheme;
    let th = *Theme::of(mode);
    let gmode = if mode == ThemeMode::Dark {
        gpui_component::ThemeMode::Dark
    } else {
        gpui_component::ThemeMode::Light
    };
    GTheme::change(gmode, None, cx);
    GTheme::update(cx, |t| {
        t.font_family = ui::UI_FONT.into();
        t.mono_font_family = ui::MONO_FONT.into();
        t.radius = px(6.0);
        t.radius_lg = px(8.0);
        t.ring = rgb(th.accent).into();
        t.focus_ring = false;
        t.foreground = rgb(th.text).into();
        t.background = rgb(th.surface).into();
        t.border = rgb(th.border).into();
        t.input = rgb(th.border).into();
        t.muted_foreground = rgb(th.text_3).into();
        t.caret = rgb(th.text).into();
        t.selection = gpui::rgba((th.accent << 8) | 0x66).into();
        // 编辑器底色 / 行号栏 / 光标行 / JSON 语法配色，全部对齐本应用色板。
        {
            let hl = Arc::make_mut(&mut t.highlight_theme);
            let style = &mut hl.style;
            style.editor_background = Some(gpui::rgba(0x00000000).into());
            style.editor_foreground = Some(rgb(th.text).into());
            style.editor_line_number = Some(rgb(th.text_3).into());
            style.editor_active_line_number = Some(rgb(th.text_2).into());
            style.editor_active_line = Some(gpui::rgba(0x00000000).into());
            style.editor_gutter_background = Some(rgb(th.input_bg).into());
            style.editor_invisible = Some(rgb(th.text_3).into());
            // 以默认主题已有的语法样式为模板（ThemeStyle 为 non_exhaustive，不能直接构造）
            let tmpl = style.syntax.string.clone().or_else(|| style.syntax.property.clone());
            if let Some(base) = tmpl {
                let mk = |c: u32| {
                    let mut ts = base.clone();
                    ts.color = Some(rgb(c).into());
                    Some(ts)
                };
                style.syntax.property = mk(th.code_key);
                style.syntax.string = mk(th.code_string);
                style.syntax.number = mk(th.code_number);
                style.syntax.boolean = mk(th.code_literal);
                style.syntax.constant = mk(th.code_literal);
                style.syntax.punctuation = mk(th.code_punct);
                style.syntax.punctuation_delimiter = mk(th.code_punct);
                style.syntax.punctuation_bracket = mk(th.code_punct);
                // SQL 高亮：关键字 / 函数 / 注释 / 运算符 / 引号标识符（对齐原版 sql-* 样式）
                style.syntax.keyword = mk(th.code_key);
                style.syntax.function = mk(th.code_func);
                style.syntax.comment = mk(th.code_punct);
                style.syntax.operator = mk(th.code_punct);
                style.syntax.type_ = mk(th.code_quoted);
                style.syntax.variable = mk(th.code_quoted);
            }
        }
    });
    // 原生标题栏同步深浅外观（窗口未创建时内部会跳过，首帧渲染后再套用）。
    crate::winframe::apply(mode == ThemeMode::Dark, th.surface, th.text, th.border);
}

pub fn new_app(cx: &mut Context<App>, window: &mut Window) -> App {
    // 先构造一个最小 App 以便复用 new_ta（需要 &mut self）
    let settings = Settings::load();
    let pref = settings.theme.clone();
    let mode = if pref == THEME_SYSTEM {
        ThemeMode::Dark
    } else {
        App::resolve_mode(&pref)
    };
    let license = license::load_state();
    // 与原版一致：试用已结束且未激活时，打开主界面后提示一次授权弹窗；可直接关闭继续使用，不拦任何功能。
    let startup_modal = if matches!(&license, LicenseState::Expired { .. }) {
        Modal::License { input: String::new(), error: None, ok: false }
    } else {
        Modal::None
    };
    sync_component_theme(mode, cx);

    // JSON 代码编辑器：行号 + 轻量 JSON 高亮（单文本源，格式化为原地改写，支持撤销）
    let json_editor = cx.new(|cx| {
        EditorState::new(window, cx)
            .language("json")
            .line_number(true)
            .folding(false)
            .auto_close(false)
            .smart_indent(true)
            // 关闭组件库内置查找面板：Ctrl+F 统一交由 JSON 页自己的查找条处理，
            // 由它负责文本 / 树 / 表格三种视图的查找，避免同时弹出两个搜索框。
            .searchable(false)
    });
    json_editor.update(cx, |st, cx| st.set_highlighter_factory(crate::ui::json_editor::factory(), cx));
    // SQL 结果框：行号 + SQL 语法高亮（只读，可选中复制）
    let sql_editor = cx.new(|cx| {
        EditorState::new(window, cx)
            .language("sql")
            .line_number(true)
            .folding(false)
            .auto_close(false)
            .smart_indent(false)
    });
    sql_editor.update(cx, |st, cx| st.set_highlighter_factory(crate::ui::sql_editor::factory(), cx));

    let start_page = startup_page(&settings);
    let mut app = App {
        page: start_page,
        prev_page: start_page,
        frame_styled: false,
        theme_pref: pref,
        settings,
        mode,
        license,
        modal: startup_modal,
        open_menu: None,
        show_hidden: false,
        now: chrono::Local::now(),
        subs: Vec::new(),
        nav_scroll: gpui::ScrollHandle::new(),
        tas: Vec::new(),
        copied_key: None,
        copied_at: None,
        status_flash: None,
        sql_text: String::new(),
        lic_input: dummy(window, cx, ta_colors(TaKind::Input, Theme::of(mode))),
        hash: HashState {
            tab_file: false, algo: 0, upper: false,
            input: dummy(window, cx, ta_colors(TaKind::Area, Theme::of(mode))),
            result: None, file_path: None, file_result: None, file_msg: None, copied: None,
        },
        ts: TimestampState {
            zone: 0,
            ts_in: dummy(window, cx, ta_colors(TaKind::Input, Theme::of(mode))),
            ts_result: None, ts_err: None,
            dt_in: dummy(window, cx, ta_colors(TaKind::Input, Theme::of(mode))),
            dt_result: None, dt_err: None,
        },
        b64: B64State {
            tab_image: false, encode: true, charset: 0, url_safe: false, msg: None, img_data_url: false,
            img_name: None, img_info: None, img_data: None, img_size: None, img_preview: None,
            dec_input: dummy(window, cx, ta_colors(TaKind::Area, Theme::of(mode))),
            dec_info: None, dec_hex: None, dec_preview: None,
            input: dummy(window, cx, ta_colors(TaKind::Area, Theme::of(mode))),
            output: dummy(window, cx, ta_colors(TaKind::Area, Theme::of(mode))),
        },
        url: UrlState {
            rule: 0, charset: 0, msg: None,
            input: dummy(window, cx, ta_colors(TaKind::Area, Theme::of(mode))),
            output: dummy(window, cx, ta_colors(TaKind::Area, Theme::of(mode))),
        },
        uni: UnicodeState {
            scope: 0, case: 0,
            input: dummy(window, cx, ta_colors(TaKind::Area, Theme::of(mode))),
            output: dummy(window, cx, ta_colors(TaKind::Area, Theme::of(mode))),
        },
        uuid: UuidState {
            string_mode: false, count: 2,
            digits: true, lower: true, upper: true, symbols: false, avoid: false, hyphen: true, upper_hex: false, msg: None,
            length: dummy(window, cx, ta_colors(TaKind::Input, Theme::of(mode))),
            output: dummy(window, cx, ta_colors(TaKind::ReadonlyMono, Theme::of(mode))),
        },
        json: JsonState {
            editor: json_editor,
            mode: 0,
            indent: 0,
            unicode: true,
            msg: None,
            last_seen: String::new(),
            live_token: 0,
            sync_due: None,
            text_len: 0,
            cursor_line: 0,
            cursor_col: 0,
            state_text: "等待输入",
            tree: None,
            tree_rows: std::rc::Rc::new(Vec::new()),
            tree_expanded: std::collections::HashSet::new(),
            tree_selected: None,
            tree_error: None,
            tree_scroll: gpui::UniformListScrollHandle::new(),
            table_doc: None,
            candidates: Vec::new(),
            chosen: -1,
            table: None,
            table_rows: std::rc::Rc::new(Vec::new()),
            table_cols: std::rc::Rc::new(Vec::new()),
            table_col_w: std::rc::Rc::new(Vec::new()),
            table_source: String::new(),
            table_error: None,
            table_msg: None,
            table_total: 0,
            table_truncated_rows: false,
            table_truncated_columns: false,
            table_hint: String::new(),
            table_scroll: gpui::UniformListScrollHandle::new(),
            table_x_scroll: gpui::ScrollHandle::new(),
            table_focus: None,
            find_open: false,
            focus: cx.focus_handle(),
            find_input: dummy(window, cx, ta_colors(TaKind::Input, Theme::of(mode))),
            find_query: String::new(),
            find_case: false,
            find_index: -1,
            text_matches: Vec::new(),
            node_matches: Vec::new(),
            cell_matches: Vec::new(),
            ctx_menu: None,
            export_open: false,
        },
        sql: SqlState { dialect: 0, uppercase: true, pretty: true, msg: None, stmts: 0, params: 0, last: 0,
            input: dummy(window, cx, ta_colors(TaKind::Area, Theme::of(mode))),
            output: sql_editor,
        },
        qr: QrState { preview: None, msg: None, last: 0, scale: 2, level: 1, fg_dark: true, keep_msg_once: false,
            input: dummy(window, cx, ta_colors(TaKind::Area, Theme::of(mode))),
        },
        diff: DiffState { ignore_case: false, ignore_space: false, inline: true, result: None, last: 0, msg: None, tab: 0, left_name: None, right_name: None,
            left: dummy(window, cx, ta_colors(TaKind::Area, Theme::of(mode))),
            right: dummy(window, cx, ta_colors(TaKind::Area, Theme::of(mode))),
        },
        img_meta: ImgMetaState { path: None, info: None, preview: None, msg: None, level: 1 },
        ocr: OcrState { path: None, info: None, preview: None, angle: false, msg: None,
            busy: false, warm_started: false, rx: None, warm_rx: None,
            output: dummy(window, cx, ta_colors(TaKind::Output, Theme::of(mode))),
        },
        cipher: CipherState { alg: 0, mode: 1, key_fmt: 0, iv_fmt: 0, enc: 0, msg: None,
            key: dummy(window, cx, ta_colors(TaKind::Input, Theme::of(mode))),
            iv: dummy(window, cx, ta_colors(TaKind::Input, Theme::of(mode))),
            input: dummy(window, cx, ta_colors(TaKind::Area, Theme::of(mode))),
            output: dummy(window, cx, ta_colors(TaKind::Output, Theme::of(mode))),
        },
        rsa: RsaState { bits: 0, msg: None,
            priv_ta: dummy(window, cx, ta_colors(TaKind::Area, Theme::of(mode))),
            pub_ta: dummy(window, cx, ta_colors(TaKind::Area, Theme::of(mode))),
            input: dummy(window, cx, ta_colors(TaKind::Area, Theme::of(mode))),
            output: dummy(window, cx, ta_colors(TaKind::Output, Theme::of(mode))),
            sig: dummy(window, cx, ta_colors(TaKind::Area, Theme::of(mode))),
        },
        pdf: PdfState { tab: 0, path: None, info: None, merge_files: Vec::new(), merge_sel: None, split_msg: None, merge_msg: None,
            spec: dummy(window, cx, ta_colors(TaKind::Input, Theme::of(mode))),
            merge_name: dummy(window, cx, ta_colors(TaKind::Input, Theme::of(mode))),
        },
        img2pdf: Img2PdfState { files: Vec::new(), fit: 0, msg: None },
        winup: WinUpdateState { status: None },
        shell_msg: None,
    };
    let th = *app.theme();
    let _ = th;

    // 哈希页
    let input = app.new_ta(window, cx, "hash-input", TaKind::Area, TaOptions {
        tag: "hash-input", placeholder: "输入要计算哈希的文本…", multiline: true, rows: 6, ..Default::default()
    });
    app.hash.input = input;
    app.tas.retain(|(ta, _)| ta.read_with(cx, |t, _| t.tag != "_"));
    // 时间戳页
    let ts_in = app.new_ta(window, cx, "ts-input", TaKind::Input, TaOptions {
        tag: "ts-input", placeholder: "10 位秒 / 13 位毫秒", ..Default::default()
    });
    let dt_in = app.new_ta(window, cx, "dt-input", TaKind::Input, TaOptions {
        tag: "dt-input", placeholder: "例如 2026-10-20 23:05:12，也支持 ISO 格式", ..Default::default()
    });
    app.ts.ts_in = ts_in;
    app.ts.dt_in = dt_in;
    // URL 页
    let url_in = app.new_ta(window, cx, "url-input", TaKind::Area, TaOptions {
        tag: "url-input", placeholder: "输入要编码或解码的文本 / URL…", multiline: true, rows: 7, ..Default::default()
    });
    let url_out = app.new_ta(window, cx, "url-output", TaKind::Output, TaOptions {
        tag: "url-output", multiline: true, rows: 7, readonly: true, ..Default::default()
    });
    app.url.input = url_in;
    app.url.output = url_out;
    // Unicode 页
    let uni_in = app.new_ta(window, cx, "uni-input", TaKind::Area, TaOptions {
        tag: "uni-input", placeholder: "输入要转义或还原的文本…", multiline: true, rows: 7, ..Default::default()
    });
    let uni_out = app.new_ta(window, cx, "uni-output", TaKind::Output, TaOptions {
        tag: "uni-output", multiline: true, rows: 7, readonly: true, ..Default::default()
    });
    app.uni.input = uni_in;
    app.uni.output = uni_out;
    // UUID 页
    let len = app.new_ta(window, cx, "uuid-length", TaKind::Input, TaOptions {
        tag: "uuid-length", placeholder: "长度（1-4096）", ..Default::default()
    });
    let uout = app.new_ta(window, cx, "uuid-output", TaKind::ReadonlyMono, TaOptions {
        tag: "uuid-output", multiline: true, rows: 10, readonly: true, mono: true, font_size: 12.5, ..Default::default()
    });
    app.uuid.length = len;
    app.uuid.length.update(cx, |ta, cx| ta.set_content("16", window, cx));
    app.uuid.output = uout;
    // 与原版一致：首次进入即展示 10 个默认 UUID
    let initial_uuids = crate::core::random::uuids(UUID_COUNTS[app.uuid.count], true, false).join("\n");
    app.uuid.output.update(cx, |ta, cx| ta.set_content(initial_uuids, window, cx));
    app.uuid.msg = Some((format!("✓ 已生成 {} 个 UUID", UUID_COUNTS[app.uuid.count]), false));
    // Base64 页
    let b_in = app.new_ta(window, cx, "b64-input", TaKind::Area, TaOptions {
        tag: "b64-input", placeholder: "输入要编码的文本…", multiline: true, rows: 7, ..Default::default()
    });
    let b_out = app.new_ta(window, cx, "b64-output", TaKind::Output, TaOptions {
        tag: "b64-output", multiline: true, rows: 7, readonly: true, ..Default::default()
    });
    app.b64.input = b_in;
    app.b64.output = b_out;
    let b_dec = app.new_ta(window, cx, "b64-dec-input", TaKind::Area, TaOptions {
        // Base64 图片内容通常很长：固定 7 行高度、内部滚动；超过 32K 字符直接收进内存缓存只显示摘要。
        tag: "b64-dec-input", placeholder: "粘贴 Data URI 或纯 Base64，可带换行…", multiline: true, rows: 7, max_rows: 7, large_paste_limit: 32_768, ..Default::default()
    });
    app.b64.dec_input = b_dec;
    // 授权弹窗输入框
    let lic = app.new_ta(window, cx, "lic-input", TaKind::Input, TaOptions {
        tag: "lic-input", placeholder: "粘贴 32 位注册码（可带连字符）", ..Default::default()
    });
    app.lic_input = lic;

    // JSON 页：登记编辑器观察 + 查找框
    let ed = app.json.editor.clone();
    let ed_sub = cx.observe(&ed, |this: &mut App, _, cx| {
        crate::pages::json_page::on_editor_changed(this, cx);
        cx.notify();
    });
    app.subs.push(ed_sub);
    let j_find = app.new_ta(window, cx, "json-find", TaKind::Input, TaOptions {
        tag: "json-find", placeholder: "查找字符串…", ..Default::default()
    });
    app.json.find_input = j_find;
    // SQL 页
    let s_in = app.new_ta(window, cx, "sql-input", TaKind::Area, TaOptions { tag: "sql-input", placeholder: "粘贴 MyBatis 日志（Preparing / Parameters / Total），或直接输入 SQL…", multiline: true, rows: 8, ..Default::default() });
    app.sql.input = s_in;
    // 二维码页
    let q_in = app.new_ta(window, cx, "qr-input", TaKind::Area, TaOptions { tag: "qr-input", placeholder: "输入要生成二维码的文本或链接，支持中文…", multiline: true, rows: 7, ..Default::default() });
    app.qr.input = q_in;
    // 文本比对页
    let d_l = app.new_ta(window, cx, "diff-left", TaKind::Area, TaOptions { tag: "diff-left", placeholder: "粘贴原始文本，或将 .txt 文件拖到这里…", multiline: true, rows: 5, fill: true, ..Default::default() });
    let d_r = app.new_ta(window, cx, "diff-right", TaKind::Area, TaOptions { tag: "diff-right", placeholder: "粘贴修改后的文本，或将 .txt 文件拖到这里…", multiline: true, rows: 5, fill: true, ..Default::default() });
    app.diff.left = d_l;
    app.diff.right = d_r;
    // OCR 页
    let ocr_out = app.new_ta(window, cx, "ocr-output", TaKind::Output, TaOptions { tag: "ocr-output", placeholder: "识别结果将显示在这里，可直接编辑", multiline: true, rows: 13, ..Default::default() });
    app.ocr.output = ocr_out;
    // 对称加密页
    let c_key = app.new_ta(window, cx, "cipher-key", TaKind::Input, TaOptions { tag: "cipher-key", placeholder: "密钥（AES-128 需 16 字节，AES-256 需 32 字节；DES 需 8 字节）", mono: true, font_size: 12.5, ..Default::default() });
    let c_iv = app.new_ta(window, cx, "cipher-iv", TaKind::Input, TaOptions { tag: "cipher-iv", placeholder: "初始向量 IV（CBC 模式需要，长度 = 分组大小）", mono: true, font_size: 12.5, ..Default::default() });
    let c_in = app.new_ta(window, cx, "cipher-input", TaKind::Area, TaOptions { tag: "cipher-input", placeholder: "输入明文（加密）或密文（解密）…", multiline: true, rows: 6, ..Default::default() });
    let c_out = app.new_ta(window, cx, "cipher-output", TaKind::Output, TaOptions { tag: "cipher-output", multiline: true, rows: 6, readonly: true, mono: true, font_size: 12.5, ..Default::default() });
    app.cipher.key = c_key;
    app.cipher.iv = c_iv;
    app.cipher.input = c_in;
    app.cipher.output = c_out;
    // RSA 页
    let r_priv = app.new_ta(window, cx, "rsa-priv", TaKind::Area, TaOptions { tag: "rsa-priv", placeholder: "PKCS#8 私钥（-----BEGIN PRIVATE KEY-----）", multiline: true, rows: 5, mono: true, font_size: 11.5, ..Default::default() });
    let r_pub = app.new_ta(window, cx, "rsa-pub", TaKind::Area, TaOptions { tag: "rsa-pub", placeholder: "PKIX 公钥（-----BEGIN PUBLIC KEY-----）", multiline: true, rows: 5, mono: true, font_size: 11.5, ..Default::default() });
    let r_in = app.new_ta(window, cx, "rsa-input", TaKind::Area, TaOptions { tag: "rsa-input", placeholder: "输入待加密 / 解密的文本，或待签名的文本…", multiline: true, rows: 5, ..Default::default() });
    let r_out = app.new_ta(window, cx, "rsa-output", TaKind::Output, TaOptions { tag: "rsa-output", multiline: true, rows: 5, readonly: true, mono: true, font_size: 12.0, ..Default::default() });
    let r_sig = app.new_ta(window, cx, "rsa-sig", TaKind::Input, TaOptions { tag: "rsa-sig", placeholder: "验签时填入签名值；点击「私钥签名」会自动生成（Base64）", mono: true, font_size: 11.5, ..Default::default() });
    app.rsa.priv_ta = r_priv;
    app.rsa.pub_ta = r_pub;
    app.rsa.input = r_in;
    app.rsa.output = r_out;
    app.rsa.sig = r_sig;
    // PDF 页
    let p_spec = app.new_ta(window, cx, "pdf-spec", TaKind::Input, TaOptions { tag: "pdf-spec", placeholder: "例如 1-3,5,7-9；留空则每页拆成一个文件", ..Default::default() });
    app.pdf.spec = p_spec;
    let p_mname = app.new_ta(window, cx, "pdf-merge-name", TaKind::Input, TaOptions { tag: "pdf-merge-name", placeholder: "合并结果.pdf", ..Default::default() });
    p_mname.update(cx, |ta, cx| ta.set_content("合并结果.pdf", window, cx));
    app.pdf.merge_name = p_mname;

    // 主循环：每 250ms 驱动当前时间、复制态复位、JSON 输入防抖与体积提醒。
    // 用 spawn_in + cx.update（内部 try_borrow_mut）：若正好处于嵌套消息循环（文件对话框 / 输入法候选）
    // 导致 App 被占用，本轮直接跳过、下个周期重试，不会 panic。
    cx.spawn_in(window, async move |this, cx| {
        loop {
            cx.background_executor().timer(Duration::from_millis(250)).await;
            let res = cx.update(|window, cx| {
                this.update(cx, |this, cx| {
                    let mut dirty = false;
                    if this.now.timestamp() != chrono::Local::now().timestamp() {
                        this.tick();
                        dirty = true;
                    }
                    if let Some(t) = this.copied_at {
                        if t.elapsed().as_millis() >= 1200 {
                            this.copied_at = None;
                            this.copied_key = None;
                            dirty = true;
                        }
                    }
                    if crate::pages::json_page::debounce_tick(this, cx) {
                        dirty = true;
                    }
                    if crate::pages::ocr_page::poll(this, window, cx) {
                        dirty = true;
                    }
                    if dirty {
                        cx.notify();
                    }
                })
            });
            match res {
                // App 暂时被嵌套循环占用：等下一个周期再试
                Err(_) => continue,
                // 根视图已释放：退出
                Ok(Err(_)) => break,
                Ok(Ok(())) => {}
            }
        }
    })
    .detach();

    // 持续记住普通态窗口尺寸与最大化状态（对应原 JavaFX 版的退出保存窗口状态）。
    let bounds_sub = cx.observe_window_bounds(window, |this: &mut App, window, _cx| {
        let maximized = window.is_maximized();
        let b = window.bounds();
        let w = f32::from(b.size.width).round();
        let h = f32::from(b.size.height).round();
        let mut changed = false;
        if this.settings.window_maximized != maximized {
            this.settings.window_maximized = maximized;
            changed = true;
        }
        // 最大化期间窗口尺寸是整个工作区，不覆盖普通态尺寸。
        if !maximized && w >= 360.0 && h >= 280.0 {
            if this.settings.window_width.map(|v| v.round()) != Some(w)
                || this.settings.window_height.map(|v| v.round()) != Some(h)
            {
                this.settings.window_width = Some(w);
                this.settings.window_height = Some(h);
                changed = true;
            }
        }
        if changed {
            this.settings.save();
        }
    });
    app.subs.push(bounds_sub);

    // 首帧渲染时窗口可能还没显示（EnumWindows 找不到可见主窗口），
    // 这里定时重试套用标题栏外观，直到绑定到窗口句柄为止（例如启动即深色主题的场景）。
    cx.spawn_in(window, async move |this, cx| {
        for _ in 0..50 {
            cx.background_executor().timer(Duration::from_millis(80)).await;
            let res = cx.update(|_window, cx| {
                this.update(cx, |this, _cx| {
                    let th = *this.theme();
                    crate::winframe::apply(this.mode == ThemeMode::Dark, th.surface, th.text, th.border);
                    crate::winframe::bound()
                })
            });
            match res {
                Err(_) => continue,
                Ok(Err(_)) => break,
                Ok(Ok(true)) => break,
                Ok(Ok(false)) => {}
            }
        }
    })
    .detach();

    // 先隐藏创建（WindowOptions.show = false），等 App 状态与首屏场景都构建完成后再显示：
    // 1. 用 DWM cloak 让窗口对合成器不可见，但系统仍视其为可见窗口，能够正常收帧绘制；
    // 2. 激活显示（被 cloak，屏幕仍看不到）；
    // 3. 第一帧真正绘制并呈现后，在下一帧回调里取消 cloak，让标题栏与内容同帧出现。
    window.defer(cx, |window, _cx| {
        crate::winframe::set_cloaked(true);
        window.activate_window();
        window.on_next_frame(|window, _cx| {
            window.on_next_frame(|_window, _cx| crate::winframe::set_cloaked(false));
        });
    });
    // 兜底：任何异常情况下最多 600ms 后解除隐藏，保证窗口一定可见。
    cx.spawn_in(window, async move |_, cx| {
        cx.background_executor().timer(Duration::from_millis(600)).await;
        let _ = cx.update(|_window, _cx| crate::winframe::set_cloaked(false));
    })
    .detach();

    app
}
