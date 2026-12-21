# 原版界面规范速查（从 app.css / MainView.java / theme-*.css 提炼）

## 当前实现界面截图

![大力丸主界面 · 浅色主题 · 哈希摘要页](screenshot-main.png)

> 上图由本地运行 `target/release/daliwan-tools.exe`（浅色主题，默认哈希摘要页）实际截取，文件位于 `docs/screenshot-main.png`。

## 窗口
- 标题「大力丸」；默认最大化；最小宽度约 1080、最小高度约 700（原版常量 MIN_WIDTH/MIN_HEIGHT）。
- 字体：界面 Microsoft YaHei UI（回退 Segoe UI）；等宽 Cascadia Mono（回退 Consolas）。
- 基础字号 13px。

## 骨架
- 根背景 bg；侧栏 202px 宽，bg sidebar，右侧 1px border，padding 12 8 10 8。
  - 品牌区 padding 4 8 14 8：「大力丸」14 bold text；「大力出奇迹」10.5 text3（行距 2）。
  - 分组标题：10px text3，padding 10 8 4 10。
  - 导航项：圆角 7，padding 6 10，图标 16px + 间距 10 + 右侧两行（标题 12.5 text2；副标题 10 text3，行距 1）。
    - hover: bg hover；选中: bg accent_soft，标题 accent 加粗，副标题 accent_dim，图标 stroke accent（未选中 icon 色）。
  - 底部「更多（N）」：icon "more" 16 + 文字 12 text3，padding 6 10，圆角 7，最大宽；有隐藏项才显示；展开后文字「收起」，多出分组「已隐藏」。
  - 最底「本地运行 · 不联网」10px text3，padding 8 8 2 8。
- 右侧顶栏（高 62，bg surface，底边 1px border，padding 12 18 12 20，space-between）：
  - 左：标题 15.5 bold + 副标题 11.5 text3（行距 1）。
  - 右（间距 6）：[返回 ghost + back 图标 14，仅设置页] 、主题 icon-button（图标 16：deep=at 深色 moon/浅色 sun/跟随系统 auto，点击循环 dark→light→system）、授权 ghost-button（rsa 图标 14 + 文字「授权/已授权」）、关于 icon-button(info 16)、设置 icon-button(settings 16)。分隔线 1x22 border 在文字与按钮组之间（gap 14）。
  - icon-button: 透明，圆角 7，padding 6，hover bg hover。
- 内容区：bg surface，页面根 VBox padding 18 spacing 12。

## 通用控件
- primary-button：bg accent，圆角 7，padding 6 18，字号 12.5，字色 on_accent；hover accent_hover；disabled 透明度 0.4。
- ghost-button：透明，1px border_strong，圆角 7，padding 5 14，字号 12，字色 text2；hover bg hover + border accent + 字色 text。
- copy-button / export-button：bg surface_3，圆角 6，padding 5 11，字号 11.5，字色 text2；hover bg hover 字色 text；复制成功态 bg success_soft 字色 success，文案「已复制」，1.2s 后还原。
- mode-toggle（文本/树视图/表格）：bg surface_3，圆角 6，padding 5 13，字号 12 text2；hover text；选中 bg accent_soft、字 accent、1px border accent_line、加粗。
- text-field / json-input-field：bg input_bg，圆角 7（json-input-field 6），1px border，padding 6 10（json-input-field 等宽 12.5）；focus 边框 accent（text-field 背景变 surface）；占位色 text3。
- input-area / json-area：等宽 12.5~13，bg input_bg，圆角 8，1px border；focus 边框 accent；输出区 bg surface_2。
- combo/indent-box：bg input_bg，圆角 7，1px border_strong，字号 12，高约 28，左 padding 5/8/5/10，右侧下拉箭头 text2；hover border text3；focus border accent。弹出：bg popup，1px border，圆角 8，padding 4，项圆角 5 padding 6 10 字色 text2，hover bg hover 字 text，选中 bg accent_soft 字 accent。
- checkbox：方框 14 圆角 4，bg input_bg，border_strong；选中 bg accent border accent，白色对勾；标签 12 text2。
- 标签：section-label 10.5 text3；hint 11.5 text3；field-label 12 text2；status 11.5 text3（error=danger, warn=warning）；counter 11 text3；footer 10.5 text3。
- card：bg surface_2，1px border，圆角 10，padding 12 16 14 16；card-title 12 bold text。
- result-panel：bg surface_2，border，圆角 10，padding 12 14。
- tabs：tab 圆角 7 padding 5 16 字号 12.5 text2；hover bg hover；选中 bg accent_soft 字 accent 加粗。
- list-view：bg input_bg，1px border，圆角 8；cell padding 7 10 字色 text2；hover bg hover；选中 bg accent_soft 字 text。
- split 分割线 2px border。
- 页签/查找条 find-bar：bg surface_3，圆角 8，border，padding 6 10；find-field 宽 260。
- 拖拽/图片预览区：bg surface_2，虚线 border_strong（圆角 10/12）；激活 accent_soft + accent。
- 设置页：bg bg；滚动体 padding 16 22 18 22；分组名 10.5 text3（上边距 12，左 8）；卡片 bg surface 圆角 10 border；行 padding 10 16 10 14，title 12.5 text，hint 10.5 text3，分隔线 border-top；底部条 padding 12 24 14 24 bg surface border-top；路径 10 text3。
- 确认层：遮罩 scrim；卡片 bg surface 圆角 12 border 宽约 408 padding 16 18 14 18；标题 13.5 bold；正文 11.5 text2；按钮右对齐。
- 关于弹窗：应用名 19 bold；版本 11.5 text3；kv key 11.5 text3 / value 11.5 text；链接 accent。
- ToggleSwitch：轨道宽约 38 高约 22 圆角 11，关=switch_off，开=accent，白色圆钮。

## 17 个导航项（id / 分组 / 标题 / 副标题）
json JSON JSON 工具 格式化 · 压缩 · 树视图 · 表格
sql SQL MyBatis SQL 日志拼接 · 自动填参
timestamp 转换 时间戳 时间与时间戳互转
base64 转换 Base64 文本 / 图片 ⇄ Base64
url 转换 URL 编解码 百分号编码与还原
unicode 转换 Unicode \uXXXX 转义与还原
uuid 生成 UUID · 随机串 批量生成标识与口令
qrcode 工具 二维码 生成 · 识别
diff 工具 文本比对 左右分屏 · 行内高亮
img-meta 工具 图片信息 EXIF 查看 · 去除元信息
ocr 工具 OCR 识别 图片文字提取
hash 摘要 哈希摘要 MD5 · SHA-1/256/384/512
cipher 加密 对称加密 AES · DES · 3DES
rsa 加密 RSA 密钥生成 · 加解密 · 签名验签
pdf-tools 文档 PDF 拆分合并 按页提取 · 多文件合并
img2pdf 文档 图片转 PDF 多图合成一份 PDF
winupdate 系统 Windows 更新 阻止 · 恢复自动更新

## 图标 SVG 路径（16x16 视图，stroke 1.25，圆头圆角，fill none）
hash: M6 2 L4.7 14 M11.3 2 L10 14 M2.7 6 H13.3 M2.7 10 H13.3
cipher: M3.3 7.3 H12.7 V14 H3.3 Z M5.3 7.3 V4.7 A2.7 2.7 0 0 1 10.7 4.7 V7.3
rsa: M10.2 6.3 A2.7 2.7 0 1 1 4.8 6.3 A2.7 2.7 0 1 1 10.2 6.3 M9.4 8.3 L14 12.9 M12 11.2 L13.4 9.8
base64: M2.7 2.7 H13.3 V13.3 H2.7 Z M5.3 6.3 H10.7 M5.3 9.3 H8.7
url: M6.7 9.3 A2.7 2.7 0 0 0 10.5 9.3 L12.3 7.5 A2.7 2.7 0 0 0 8.5 3.7 L7.6 4.6 M9.3 6.7 A2.7 2.7 0 0 0 5.5 6.7 L3.7 8.5 A2.7 2.7 0 0 0 7.5 12.3 L8.4 11.4
unicode: M4.3 3 V8 A3.7 3.7 0 0 0 11.7 8 V3
timestamp: M13.3 8 A5.3 5.3 0 1 1 2.7 8 A5.3 5.3 0 1 1 13.3 8 M8 4.7 V8 L10.4 9.4
qrcode: M2.7 2.7 H6 V6 H2.7 Z M10 2.7 H13.3 V6 H10 Z M2.7 10 H6 V13.3 H2.7 Z M8.7 8.7 H10.7 V10.7 H8.7 Z M12 10.7 H13.3 V13.3 H12 Z M9.3 12.7 H10.7
ocr: M2.7 5.3 V3.3 H5.3 M10.7 3.3 H13.3 V5.3 M13.3 10.7 V12.7 H10.7 M5.3 12.7 H2.7 V10.7 M5.3 8 H10.7
diff: M5.3 4.7 H12 M10 2.7 L12 4.7 L10 6.7 M10.7 11.3 H4 M6 9.3 L4 11.3 L6 13.3
img-meta: M2.7 3.3 H13.3 V12.7 H2.7 Z M2.7 10.4 L6 7 L8.6 9.6 L10.7 7.6 L13.3 10.2 M5.3 5.2 H7
json: M6 2.7 C4 2.7 4.7 6.7 3.3 8 C4.7 9.3 4 13.3 6 13.3 M10 2.7 C12 2.7 11.3 6.7 12.7 8 C11.3 9.3 12 13.3 10 13.3
sql: M3.1 4.7 A4.9 2.2 0 1 1 12.9 4.7 A4.9 2.2 0 1 1 3.1 4.7 M3.1 4.7 V11.1 A4.9 2.2 0 0 0 12.9 11.1 V4.7 M3.1 8 A4.9 2.2 0 0 0 12.9 8
uuid: M2.7 2.7 H13.3 V13.3 H2.7 Z M5.7 5.7 H6.1 M9.9 5.7 H10.3 M5.7 8 H6.1 M7.8 8 H8.2 M9.9 8 H10.3 M5.7 10.3 H6.1 M7.8 10.3 H8.2 M9.9 10.3 H10.3
pdf-tools: M4.7 2 H10.7 V11.3 H4.7 Z M3.3 4.7 V14 H9.3
img2pdf: M2.7 3.3 H13.3 V12.7 H2.7 Z M2.7 10 L6 6.7 L8.7 9.3 L10.7 7.3 L13.3 10 M10.4 5.2 A0.9 0.9 0 1 1 10.4 5.21
settings: M2.7 5.3 H13.3 M2.7 10.7 H13.3 M6.9 5.3 A1.6 1.6 0 1 1 3.7 5.3 A1.6 1.6 0 1 1 6.9 5.3 M12.3 10.7 A1.6 1.6 0 1 1 9.1 10.7 A1.6 1.6 0 1 1 12.3 10.7
moon: M13.1 10 A5.8 5.8 0 0 1 5.9 2.8 A5.5 5.5 0 1 0 13.1 10 Z
auto: M2.4 3.2 H13.6 V10.8 H2.4 Z M5.6 13.4 H10.4 M8 10.8 V13.4
sun: M11.2 8 A3.2 3.2 0 1 1 4.8 8 A3.2 3.2 0 1 1 11.2 8 M8 0.9 V2.6 M8 13.4 V15.1 M0.9 8 H2.6 M13.4 8 H15.1 M3 3 L4.2 4.2 M11.8 11.8 L13 13 M13 3 L11.8 4.2 M4.2 11.8 L3 13
back: M9.6 3.4 L5 8 L9.6 12.6 M5 8 H13.3
more: M4.6 6.6 L8 10 L11.4 6.6
info: M8 14.5 A6.5 6.5 0 1 1 8 1.5 A6.5 6.5 0 1 1 8 14.5 M8 7.4 V11.4 M8 4.6 L8 5.2