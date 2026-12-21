//! 业务核心层（纯逻辑，不依赖 GPUI）。
//!
//! 页面只负责收集输入与展示结果，所有算法、编解码、文件处理和系统集成都集中在这里，
//! 因而可以直接用 `cargo test` 做单元测试，也方便在命令行 / 右键菜单中复用。
//!
//! # 模块地图
//! - `hash` / `cipher` / `rsa_tool`：哈希摘要、对称加密、RSA 加解密与签名；
//! - `encode` / `qr_code` / `random`：URL / Base64 / Unicode、二维码生成识别、UUID 与随机串；
//! - `json_tool` / `json_ext` / `sql` / `sql_format`：JSON 解析与表格化、MyBatis 日志拼接、SQL 格式化；
//! - `image_meta` / `ocr` / `pdf_tool`：图片元信息与压缩、离线 OCR、PDF 拆分合并；
//! - `convert`：资源管理器右键 / 命令行共用的 17 个文件转换动作；
//! - `shell`：Windows 右键菜单注册表集成；
//! - `settings` / `license`：本地配置与离线授权。

pub mod cipher;
pub mod convert;
pub mod diff;
pub mod encode;
pub mod hash;
pub mod image_meta;
pub mod json_ext;
pub mod json_tool;
pub mod license;
pub mod ocr;
pub mod pdf_tool;
pub mod qr_code;
pub mod random;
pub mod rsa_tool;
pub mod settings;
pub mod shell;
pub mod sql;
pub mod sql_format;