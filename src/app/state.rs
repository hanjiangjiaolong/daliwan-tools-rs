//! 全局状态定义：页面标识与导航、弹窗 / 菜单枚举、各页面状态结构体与 `App` 结构体。

use crate::core::license::LicenseState;
use crate::core::settings::Settings;
use crate::theme::{Theme, ThemeMode};
use crate::ui::textarea::{TaColors, TextArea};
use gpui::{Entity, Subscription};
use gpui_component::input::EditorState;
use std::path::PathBuf;
use std::time::Instant;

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
