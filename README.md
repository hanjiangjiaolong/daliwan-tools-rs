# 大力丸 · daliwan-tools-rs

用 **Rust + GPUI 0.3** 重写的「大力丸」本地开发者工具箱，功能与交互对齐原 JavaFX 版，界面参照 Windows 11 Fluent / Argus 升级为中性灰 + Fluent 蓝的现代扁平风格（支持深色 / 浅色 / 跟随系统主题）。全部处理在本地完成，不联网。

## 运行

```powershell
cd D:\workspace2\daliwan-tools-rs
cargo run --release
```

或直接运行已编译的 `target\debug\daliwan-tools.exe`（开发构建）。

## 功能页（17 项 + 设置）

| 分组 | 页面 | 说明 |
| --- | --- | --- |
| JSON | JSON 工具 | 格式化 / 压缩 / 树视图 / 表格视图 / 去除转义 |
| SQL | MyBatis SQL | 解析 Preparing / Parameters / Total 日志，自动填参、关键字大写、格式化，多方言 |
| 转换 | 时间戳 | 时间戳 ⇄ 日期时间互转，本地 / UTC / 毫秒 / 相对时间 |
| 转换 | Base64 | 文本 ⇄ Base64、图片 ⇄ Base64（拖入 / 预览 / 保存） |
| 转换 | URL 编解码 | 表单 / RFC 3986 规则、UTF-8 / GBK 字符集 |
| 转换 | Unicode | `\uXXXX` 转义与还原（UTF-16 码元） |
| 生成 | UUID · 随机串 | 批量 UUID / 随机口令 |
| 工具 | 二维码 | 实时生成二维码预览并保存 PNG（尺寸 / 容错 / 反色），支持粘贴图片解码 |
| 工具 | 文本比对 | 左右分屏差异对照 + 行内高亮，忽略大小写 / 空白 |
| 工具 | 图片信息 | 尺寸 / 色彩 / EXIF 查看，压缩图片，去除元信息 |
| 工具 | OCR 识别 | 纯 Rust 离线 OCR 引擎（RapidOCR · PP-OCRv4），支持选择图片 / 拖入识别 |
| 摘要 | 哈希摘要 | MD5 / SHA-1 / SHA-256 / SHA-384 / SHA-512，文本与文件 |
| 加密 | 对称加密 | AES-128/192/256 · DES · 3DES，ECB / CBC，Base64 / Hex |
| 加密 | RSA | 密钥生成、公钥加密 / 私钥解密、私钥签名 / 公钥验签 |
| 文档 | PDF 拆分合并 | 按页提取 / 分段拆分、多文件合并 |
| 文档 | 图片转 PDF | 多图合成一份 PDF（页面适配方式可选） |
| 系统 | Windows 更新 | 通过注册表策略阻止 / 恢复自动更新并查看状态 |
| — | 设置 | 主题切换、侧栏工具显隐、系统集成（资源管理器右键菜单 5 组开关）、重置界面 / 重置全部、离线授权弹窗 |

## 资源管理器右键菜单与命令行

设置页「系统集成」可开启 5 组 HKCU 右键菜单（无需管理员权限，默认关闭；程序移动后启动会自动校准路径）：

| 分组 | 扩展名 | 动作 |
| --- | --- | --- |
| 文档 / 图片工具（转 PDF） | doc/docx/rtf/odt/xls/xlsx/xlsm/xlsb/ods/ppt/pptx/pptm/pps/ppsx/odp、png/jpg/jpeg/bmp/gif/tif/tiff | 转 PDF、图片转 PDF、压缩图片 |
| PDF 工具 | pdf | 转 Word / Excel / PPT / 提取文本 / 转图片 / 转长图 / 压缩 PDF |
| AVIF 转图片 | avif | 转 JPG、转 PNG |
| CSV 转换 | csv | 转 Excel、转 PDF（自动识别 UTF-8 / UTF-16 / GBK） |
| SVG 转 ICO | svg、svgz | 转 ICO（七档尺寸） |

同一套动作也支持命令行直接调用（无窗口执行，`--no-ui` 可跳过结果弹窗）：

```powershell
daliwan-tools.exe --to-pdf "合同.docx" "表格.xlsx"
daliwan-tools.exe --image-to-pdf "a.png" "b.jpg"
daliwan-tools.exe --to-docx "报告.pdf"      # 另有 --to-xlsx --to-pptx --to-txt --to-image --to-long-image --compress-pdf
daliwan-tools.exe --avif-to-jpg "a.avif"     # 另有 --avif-to-png
daliwan-tools.exe --csv-to-xlsx "报价.csv"   # 另有 --csv-to-pdf
daliwan-tools.exe --svg-to-ico "logo.svg"
daliwan-tools.exe --compress-image "大图.png" --compress-level small   # high / normal / small
```

> 转换引擎为纯 Rust 实现，不依赖 Java / Office / LibreOffice：Word/PPT/表格转 PDF 保留段落、表格与文字排版，PDF 转 Office 为文字与表格重组；旧版二进制 `.doc/.ppt/.pps` 仅做文本提取。转换日志写入 `~/.daliwan/convert.log`。

## 目录结构

- `src/core/`：纯逻辑层（哈希、编码、加解密、RSA、JSON、SQL、Diff、图片元数据、PDF、授权、设置），带 15 个单元测试：`cargo test`；`core/convert/` 为右键菜单 / 命令行共用的 17 个文件转换动作
- `src/theme.rs`：中性灰 + 明亮商务蓝的 Fluent 风格深 / 浅色语义色板（画布、卡片、强调色、状态色统一收敛为少量语义变量）
- `src/icons.rs`：内嵌 24×24 线性 SVG 图标资产（1.7px 圆头描边、`currentColor` 着色）
- `src/ui/`：通用组件（按钮、复选框、开关、下拉、菜单、浮动层）；`textarea.rs` 是 `gpui-component` 文本域（`Input` / `Textarea`）的薄封装，保留原 `TextArea` 实体接口并把商务风色板同步给组件库主题
- `src/app.rs`：应用状态、主渲染、弹窗、主题与导航；`src/app/shell.rs` 单独负责侧栏与顶栏绘制（品牌区、分组导航与透明轨道悬浮细滚动条、页头、主题 / 授权 / 离线状态按钮）
- `src/winframe.rs`：Windows 原生标题栏深色模式与底色 / 文字色 / 边框色着色（DWM），标题栏跟随应用深浅主题

## 打包

```powershell
cargo build --release          # 产物：target\release\daliwan-tools.exe（单文件、无控制台窗口、内嵌图标）
```

Release 体积优化配置：`opt-level = "z"`、`lto = "fat"`、`codegen-units = 1`、`strip = true`、`panic = "abort"`，并在 `.cargo/config.toml` 中为 MSVC 链接器启用 `/FILEALIGN:512` 与 `/OPT:ICF=1`；
`main.rs` 使用 `windows_subsystem = "windows"`（GUI 子系统，双击不弹黑窗）。
发布目录 `dist\daliwan-tools-1.0.0-win-x64\`（exe + README）及同名 zip 为打包产物。

启动窗口：默认屏幕可用区域的 70% × 86%（限制 880~1600 × 600~900，并与屏幕边缘留 80px），
之后记忆上次普通态尺寸与最大化状态（`window.width` / `window.height` / `window.maximized`）。
- `docs/ui-spec.md`：从原版提炼的界面规范速查

## 配置与授权兼容

- 配置：`~/.daliwan/settings.properties`（兼容旧路径 `~/.dev-toolbox/settings.properties`）
- 授权：`~/.daliwan/license.properties`，30 天试用；机器码与注册码算法与原版一致（MD5 设备指纹 + 二次 MD5）