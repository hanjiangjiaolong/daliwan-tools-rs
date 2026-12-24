//! 应用主体：集中管理全局状态、主题切换、页面导航、弹窗与事件分发。
//!
//! 代码结构（按职责拆到 `src/app/` 下，本文件只做模块声明与对外再导出）：
//! - `state.rs`：`PageId` / `NavItem` 导航定义、各页面状态结构体（`HashState` 等）与 `App` 结构体；
//! - `methods.rs`：`App` 的通用方法（主题、复制、计时刷新、导航、弹窗分发）；
//! - `render.rs`：`Render` 实现，负责把侧栏、顶栏与当前页面组装成窗口根节点；
//! - `init.rs`：窗口尺寸规则、组件库主题同步与 `new_app` 初始化；
//! - `shell.rs`：外壳（侧栏 / 顶栏）的具体绘制；页面绘制在 `pages/` 下各自文件。

mod init;
mod methods;
mod render;
mod shell;
mod state;

pub use init::*;
pub use state::*;
