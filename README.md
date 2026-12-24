# 大力丸 · daliwan-tools

用 **Rust + GPUI** 重写的「大力丸」本地开发者工具箱（Windows 桌面应用）。功能与交互对齐原 JavaFX 版，界面参照 Windows 11 Fluent 升级为中性灰 + 明亮商务蓝的现代扁平风格，支持深色 / 浅色 / 跟随系统主题。

**所有处理都在本地完成，不联网、不上传任何数据**——哈希、加解密、编解码、图片 / PDF / Office 转换、OCR 等全部在进程内完成。

- 语言 / 框架：Rust（edition 2024）+ GPUI 0.3 + gpui-component
- 平台：Windows 10 / 11（x64）
- 分发：单文件 exe，无控制台窗口，内嵌应用图标

## 界面预览

浅色主题（主界面 · 哈希摘要）：

![大力丸主界面](docs/screenshot-main.png)

---

## 功能一览（17 个工具页 + 设置）

| 分组 | 页面 | 说明 |
| --- | --- | --- |
| JSON | JSON 工具 | 格式化 / 压缩 / 树视图 / 表格视图 / 去除转义，语法高亮与实时校验 |
| SQL | MyBatis SQL | 解析 Preparing / Parameters / Total 日志，自动填参、关键字大写、格式化，多方言 |
| 转换 | 时间戳 | 时间戳 ⇄ 日期时间互转，本地 / UTC / 毫秒 / 相对时间 |
| 转换 | Base64 | 文本 ⇄ Base64、图片 ⇄ Base64（拖入 / 预览 / 保存） |
| 转换 | URL 编解码 | 表单 / RFC 3986 规则，UTF-8 / GBK 字符集 |
| 转换 | Unicode | `\uXXXX` 转义与还原（UTF-16 码元） |
| 生成 | UUID · 随机串 | 批量 UUID / 随机口令 |
| 工具 | 二维码 | 实时生成二维码并保存 PNG（尺寸 / 容错 / 反色），支持粘贴图片解码 |
| 工具 | 文本比对 | 输入 / 结果双页签：左右分栏输入（支持拖入 .txt 文件），全屏差异对照 + 行内高亮，忽略大小写 / 空白 |
| 工具 | 图片信息 | 尺寸 / 色彩 / EXIF 查看，压缩图片，去除元信息 |
| 工具 | OCR 识别 | 纯 Rust 离线 OCR（RapidOCR · PP-OCRv4），选择 / 拖入图片识别 |
| 摘要 | 哈希摘要 | MD5 / SHA-1 / SHA-256 / SHA-384 / SHA-512，文本与文件 |
| 加密 | 对称加密 | AES-128/192/256 · DES · 3DES，ECB / CBC，Base64 / Hex |
| 加密 | RSA | 密钥生成、公钥加密 / 私钥解密、私钥签名 / 公钥验签 |
| 文档 | PDF 拆分合并 | 按页提取 / 分段拆分、多文件合并 |
| 文档 | 图片转 PDF | 多图合成一份 PDF（页面适配方式可选） |
| 系统 | Windows 更新 | 通过注册表策略阻止 / 恢复自动更新并查看状态 |
| — | 设置 | 主题切换、侧栏工具显隐、系统集成（右键菜单 5 组开关）、重置界面 / 重置全部、离线授权弹窗 |

---

## 环境要求

| 依赖 | 说明 |
| --- | --- |
| Windows 10 / 11 x64 | 目标平台 |
| Rust 工具链 | edition 2024，建议 **Rust 1.95+**（本项目实测 1.100.1） |
| MSVC 工具链 | Visual Studio 2022 Build Tools（含 MSVC v14x 与 Windows SDK） |
| NASM 2.16.03 | **构建必需**，用于 `rav1d`（AVIF/AV1 解码）的 x86 SIMD 汇编 |

---

## 快速开始

```bash
git clone https://gitee.com/hanjiangjiaolong/daliwan-tools-rs.git
cd daliwan-tools-rs
cargo run --release
```

开发调试可直接 `cargo run`（debug 版，体积较大、含调试信息，仅用于开发）。

### 构建前置：NASM

`rav1d` 构建脚本需要 NASM，否则报错 `NASM build failed`。

1. 下载 [NASM 2.16.03 (win64)](https://www.nasm.us/pub/nasm/releasebuilds/2.16.03/win64/nasm-2.16.03-win64.zip)；
2. 解压到 `tools/nasm/`，使 `tools/nasm/nasm-2.16.03/nasm.exe` 存在；
3. 在 `.cargo/config.toml` 的 `[env]` 中把 `NASM` 指向该 exe 的**绝对路径**（或将 nasm 加入系统 `PATH`，并删除该 `[env]` 覆盖）。该文件里的 `NASM` 值与本机路径相关，克隆后需按自己的目录调整。

---

## 构建与打包

```bash
# 发布构建：单文件、无控制台窗口、内嵌图标
cargo build --release
# 产物：target/release/daliwan-tools.exe（约 65 MB）
```

Release 优化策略（见 `Cargo.toml`）：`opt-level = "z"`、`lto = "thin"`、`codegen-units = 16`、`strip = true`、`panic = "abort"`；并在 `.cargo/config.toml` 中为 MSVC 链接器启用 `/FILEALIGN:512` 与 `/OPT:ICF=1`。thin LTO 相比 fat LTO 把二次构建从 ~5.5 分钟压到 ~3 分钟（体积 +6 MB）。`main.rs` 使用 `windows_subsystem = "windows"`（GUI 子系统，双击不弹黑窗）。

> ⚠️ **运行期依赖**：OCR 使用的 ONNX Runtime 需要 `DirectML.dll` 与 exe 同目录。首次构建后可从 `%LOCALAPPDATA%\ort.pyke.io\dfbin\x86_64-pc-windows-msvc\<hash>\DirectML.dll` 复制到 exe 同级目录。

---

## 资源管理器右键菜单与命令行

设置页「系统集成」可开启 5 组 HKCU 右键菜单（**无需管理员权限**，默认关闭；程序移动后启动会自动校准路径）：

| 分组 | 扩展名 | 动作 |
| --- | --- | --- |
| 文档 / 图片工具（转 PDF） | doc/docx/rtf/odt/xls/xlsx/xlsm/xlsb/ods/ppt/pptx/pptm/pps/ppsx/odp、png/jpg/jpeg/bmp/gif/tif/tiff | 转 PDF、图片转 PDF、压缩图片 |
| PDF 工具 | pdf | 转 Word / Excel / PPT / 提取文本 / 转图片 / 转长图 / 压缩 PDF |
| AVIF 转图片 | avif | 转 JPG、转 PNG |
| CSV 转换 | csv | 转 Excel、转 PDF（自动识别 UTF-8 / UTF-16 / GBK） |
| SVG 转 ICO | svg、svgz | 转 ICO（七档尺寸） |

同一套动作也支持命令行直接调用（无窗口执行，`--no-ui` 可跳过结果弹窗）：

```bash
daliwan-tools.exe --to-pdf "合同.docx" "表格.xlsx"
daliwan-tools.exe --image-to-pdf "a.png" "b.jpg"
daliwan-tools.exe --to-docx "报告.pdf"      # 另有 --to-xlsx --to-pptx --to-txt --to-image --to-long-image --compress-pdf
daliwan-tools.exe --avif-to-jpg "a.avif"     # 另有 --avif-to-png
daliwan-tools.exe --csv-to-xlsx "报价.csv"   # 另有 --csv-to-pdf
daliwan-tools.exe --svg-to-ico "logo.svg"
daliwan-tools.exe --compress-image "大图.png" --compress-level small   # high / normal / small
```

> 转换引擎为纯 Rust 实现，不依赖 Java / Office / LibreOffice：Word/PPT/表格转 PDF 保留段落、表格与文字排版，PDF 转 Office 为文字与表格重组；旧版二进制 `.doc/.ppt/.pps` 仅做文本提取。转换日志写入 `~/.daliwan/convert.log`。

---

## 目录结构

```
src/
├─ main.rs            # 入口：GUI 子系统、命令行分发
├─ app.rs             # 应用模块入口（声明 app/ 下子模块并对外再导出）
├─ app/state.rs       # 页面标识与导航、弹窗 / 菜单枚举、各页面状态结构体与 App
├─ app/init.rs        # 窗口初始尺寸、组件库主题同步、new_app 初始化
├─ app/methods.rs     # App 通用方法（主题、复制、文本域登记、计时、导航、弹窗分发）
├─ app/render.rs      # Render 实现：侧栏 / 顶栏 / 当前页面 / 浮层与弹窗组装
├─ app/shell.rs       # 侧栏 / 顶栏绘制（品牌区、分组导航、页头、状态按钮）
├─ theme.rs           # Fluent 风格深 / 浅色语义色板
├─ icons.rs           # 内嵌 24×24 线性 SVG 图标资产
├─ winframe.rs        # Windows 原生标题栏深色模式与着色（DWM）
├─ ui/                # 通用组件（按钮 / 复选框 / 开关 / 下拉 / 菜单 / 文本域封装）
├─ pages/             # 各功能页（仅负责本页状态初始化与 render）
│   └─ json_page/     # JSON 页按职责拆分：actions / render / tree / table / find / ctx_menu
└─ core/              # 纯逻辑层：哈希、编码、加解密、RSA、JSON、SQL、Diff、
                      # 图片元数据、PDF、授权、设置，带单元测试（cargo test）
   └─ convert/        # 右键菜单 / 命令行共用的文件转换动作
```

- `docs/ui-spec.md`：从原版提炼的界面规范速查
- 逻辑层单元测试可运行 `cargo test`（当前 44 个用例）

---

## 配置与授权兼容

- 配置：`~/.daliwan/settings.properties`（兼容旧路径 `~/.dev-toolbox/settings.properties`）
- 授权：`~/.daliwan/license.properties`，30 天试用；机器码与注册码算法与原版一致（MD5 设备指纹 + 二次 MD5）
- 窗口：默认屏幕可用区域的 70% × 86%（限制 880~1600 × 600~900，并与屏幕边缘留 80px），之后记忆上次普通态尺寸与最大化状态

---

## 常见问题（构建排障）

- **`NASM build failed` / `Unable to run ... nasm.exe`**：未安装 NASM 或路径不对，见「构建前置：NASM」。
- **`ort-sys` 构建脚本 panic：`fs::copy ... Os { code: 3, NotFound }`（`dynamic_link.rs`）**：部分较新版本 Cargo 采用 `target/<profile>/build/<pkg>/<hash>/out` 的构建目录布局，与 `ort-sys` 的目录推断不兼容。构建前手动创建对应目录即可：
  ```bash
  # debug
  mkdir -p target/debug/build/examples target/debug/build/deps
  # release
  mkdir -p target/release/build/examples target/release/build/deps
  ```
- **运行 OCR 报缺少 `DirectML.dll`**：将该 dll 复制到 exe 同级目录，见「构建与打包」的运行期依赖说明。

---

## 许可证

本项目基于 **Apache License 2.0** 开源，协议全文见仓库根目录的 [LICENSE](LICENSE) 文件（另有 Apache 官方链接：<https://www.apache.org/licenses/LICENSE-2.0>）。
