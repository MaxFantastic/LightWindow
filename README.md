<div align="center">

<img src="./docs/assets/banner.svg" alt="LightWindow Banner" width="100%" />

# LightWindow

**Windows 优先的轻量可扩展浏览器（Rust · Microsoft Edge WebView2 · TypeScript / Svelte）**  
VS Code 风格可调宽停靠侧栏 · 命令与快捷跳转 · Favicon 与标签音频控制 · 选区笔记 · 受控插件网络与 ZIP 导入

<p>
  <a href="https://github.com/MaxFantastic/LightWindow/releases/tag/v0.4.0">
    <img src="https://img.shields.io/badge/Release-v0.4.0%20M4%20Preview-f59e0b?style=for-the-badge&logo=windows" alt="LightWindow v0.4.0" />
  </a>
  <a href="https://github.com/MaxFantastic/LightWindow/releases/tag/plugins-v0.1.0">
    <img src="https://img.shields.io/badge/Plugins%20Pack-v0.1.0-38bdf8?style=for-the-badge" alt="Plugins Pack v0.1.0" />
  </a>
  <img src="https://img.shields.io/badge/Platform-Windows%2010%2F11%20x64-0078D6?style=for-the-badge" alt="Windows 10/11 x64" />
  <img src="https://img.shields.io/badge/Stack-Rust%20%2B%20WebView2%20%2B%20Svelte-ce412b?style=for-the-badge&logo=rust" alt="Rust + WebView2 + Svelte" />
</p>

[下载安装包](#-下载安装) · [核心特性](#-核心特性一览) · [品牌双模式](#-品牌徽标常规与无痕模式) · [插件生态](#-体验插件与常用插件包) · [快捷键](#-快捷键速查) · [构建与发布](#-本地构建验证与发布流程)

</div>

---

## ⬇️ 下载安装

| 发行物 | 版本 | 说明与下载 |
| :--- | :---: | :--- |
| **LightWindow 主程序安装包** | `v0.4.0` | **[⬇ 下载 Windows x64 安装包（约 5.4 MB）](https://github.com/MaxFantastic/LightWindow/releases/download/v0.4.0/LightWindow-0.4.0-win-x64-Setup.exe)** · [更新说明与 `SHA256SUMS.txt`](https://github.com/MaxFantastic/LightWindow/releases/tag/v0.4.0) |
| **常用插件包（可选）** | `v0.1.0` | **[⬇ 下载插件包安装器](https://github.com/MaxFantastic/LightWindow/releases/download/plugins-v0.1.0/LightWindow-Plugins-0.1.0-Setup.exe)** · [ZIP 便携包](https://github.com/MaxFantastic/LightWindow/releases/download/plugins-v0.1.0/LightWindow-Plugins-0.1.0.zip) · [发布页与校验](https://github.com/MaxFantastic/LightWindow/releases/tag/plugins-v0.1.0) |
| **全部历史版本** | — | [浏览 GitHub Releases](https://github.com/MaxFantastic/LightWindow/releases) |

> **安装说明**
> - 按向导运行即可，无需安装 Rust 或 Node.js；若系统缺少 **Microsoft Edge WebView2 Runtime**，安装器将通过微软 Evergreen 引导程序联网按需补齐。
> - 当前为 **开发者预览版（v0.4.0）**，安装包尚未代码签名；安装版资料默认保存在 `%LOCALAPPDATA%\LightWindow`，升级和卸载均保留用户数据。
> - 常用插件包包含 `todo`、`tab-sessions` 与 `text-tools`，在浏览器内打开 **「扩展管理中心」** 即可通过原生文件夹或 ZIP 选择器导入、固定到侧栏并确认权限（详见 [`docs/plugins/common-plugins.md`](./docs/plugins/common-plugins.md)）。

---

## ✨ 核心特性一览

| 模块 | 设计与功能亮点 |
| :--- | :--- |
| **日常浏览与标签交互（0.4.0）** | 接入网页 **Favicon**、**音频播放状态与一键静音**、**鼠标中键关闭标签**、**原生标签右键菜单**（复制/固定/静音/关闭其他/关闭右侧），支持 `Ctrl+1~9` 切标签与 `Ctrl+±/0` 网页缩放。 |
| **命令与快捷跳转面板（0.4.0）** | `Ctrl+K` 打开统一命令与跳转侧栏，聚合筛选已打开标签、已启用工具插件、常用命令、书签与历史记录，支持键盘 `↑↓` / `Enter` 执行；地址栏输入同步提供本地书签与历史候选。 |
| **隐私闭环与手动更新检查（0.4.0）** | 设置 → 隐私与安全新增 **清除网站数据（Cookie、缓存、DOM 存储与 Service Worker）**；设置 → 关于提供手动触发的 **检查 GitHub 更新**（无后台常驻轮询）。 |
| **VS Code 风格界面与无损标签栏** | 浅色 / 深色即时切换并持久化；拖动侧栏右边缘单独记忆各分区宽度，双击复位；支持横向/垂直标签栏无损切换，复用同一网页控制器。 |
| **插件顺手度与受控网络（0.4.0）** | 扩展管理支持 **原生选择文件夹 / 导入 `.zip` 包**、同名覆盖更新、一键 **固定工具插件到左侧活动栏**、以及 **卸载并清除数据**；插件协议新增带 `allowedHosts` 严格域名白名单与防 SSRF 校验的 `net.fetch` 受控 HTTPS 请求。 |
| **选区笔记、无痕窗口与 F12 恢复** | 选中文字右键 **「保存选区到笔记」**，支持 Markdown / JSON 导出；`Ctrl+Shift+N` 启动独立 InPrivate 无痕窗口；**`F12`** 始终保留为原生恢复入口而不丢失已加载网页。 |

---

## 🦝 品牌徽标（常规与无痕模式）

LightWindow 的象征物是一只浣熊——常规窗口与无痕窗口随当前模式自动切换黑白双色徽标（提供 `128 px` PNG 与 `16–256 px` 九档 `.ico` 资源，并保留 `light-browser.exe` 兼容入口）：

<div align="center">

| 常规窗口徽标（浅色底） | 无痕窗口徽标（深色底） |
| :---: | :---: |
| <img src="./assets/logo-original.png" alt="LightWindow 常规窗口徽标" width="96" /> | <img src="./assets/logo-private-original.png" alt="LightWindow 无痕窗口徽标" width="96" /> |
| `assets/logo-original.png` | `assets/logo-private-original.png` |

</div>

---

## 🧩 体验插件与常用插件包

### 独立常用插件包（`plugins-v0.1.0`，适配 LW `0.3.3+`）

| 插件目录 | 功能说明 | 验证与说明 |
| :--- | :--- | :--- |
| `plugins/todo` | 待办清单，支持编辑、完成标记、搜索、重要程度与到期日期 | [安装说明](./docs/plugins/common-plugins.md) |
| `plugins/tab-sessions` | 命名保存当前标签会话，支持搜索、预览、跳过重复网址与恢复 | [0.1.0 验证记录](./docs/validation/common-plugins-0.1.0.md) |
| `plugins/text-tools` | 离线字数统计、JSON 格式化、行整理、URL 参数与 UTF-8 Base64（网页选区逐次授权） | [插件协议文档](./docs/plugin-system.md) |

### 仓库内置示例插件

- `plugins/compact-shell`：替换整个导航与标签栏外壳，应用后保留所有已打开网页。
- `plugins/notes`：按需打开的选区笔记插件，采用独立 SDK 存储（每插件容量上限 `8 MiB` / 最多 `2000` 篇，单篇正文上限 `24 KiB`；无痕模式关闭即清空，暂无跨设备云同步）。详见 [`docs/validation/notes-0.3.3.md`](./docs/validation/notes-0.3.3.md)。
- `plugins/notes` 默认读取标签会受到权限隔离拒绝，可按需在「扩展管理中心」（`Ctrl+Shift+X`）单独审批或撤销权限；支持文件夹或 `.zip` 包导入与同名覆盖更新。

---

## ⌨️ 快捷键速查

| 操作 | 快捷键 | 操作 | 快捷键 |
| :--- | :--- | :--- | :--- |
| 新建 / 关闭标签 | `Ctrl+T` / `Ctrl+W` | 切换标签 | `Ctrl+Tab` / `Ctrl+Shift+Tab` |
| 切换到第 1–9 个标签 | `Ctrl+1` ~ `Ctrl+9` | 恢复最近关闭标签 | `Ctrl+Shift+T` |
| 聚焦地址栏 | `Ctrl+L` | 命令与快捷跳转面板 | `Ctrl+K` |
| 网页缩放 / 重置 | `Ctrl+=` / `Ctrl+-` / `Ctrl+0` | 收藏当前页 | `Ctrl+D` |
| 书签 / 历史 / 下载 | `Ctrl+Shift+B` / `Ctrl+H` / `Ctrl+J` | 后退 / 前进 | `Alt+←` / `Alt+→` |
| 刷新当前页 | `F5` / `Ctrl+R` | 地址栏与网页切换焦点 | `F6` |
| 扩展管理中心 | `Ctrl+Shift+X` | 浏览器任务管理器 | `Shift+Esc` |
| 当前网页开发者工具 | `Ctrl+Shift+I` | 新建无痕窗口 | `Ctrl+Shift+N` |
| 原生恢复诊断窗口 | `F12` | 关闭当前侧边面板 | `Esc`（侧边面板内） |

---

## 📚 技术细节、数据策略与本地构建

<details>
<summary>1. 界面细节、新标签页与基础浏览功能</summary>

- **新标签页**：显示 LightWindow 徽标、搜索框与 6 个默认网站入口（支持自定义增删至多 12 个快捷入口），复用默认界面视图，不单独生成 WebView 进程。
- **地址栏与导航**：支持 HTTP(S) 直达与 Bing/Google/DuckDuckGo 搜索，并基于本地书签与历史记录提供候选建议；原生提示框覆盖未保存退出、历史/站点数据清理、插件授权与网页 `alert/confirm/prompt`，并随深浅主题切换。
- **设置中心**：分类呈现且支持实时搜索，涵盖外观与网页缩放、搜索引擎、启动策略（继续上次标签/空白页/主页）、隐私与安全（含清除网站数据）、性能软上限（1–6）、下载目录（调用 Windows 原生选择器）、无障碍动效开关、重置与关于（含手动检查 GitHub 更新）。
- **下载管理**：默认保存至数据目录 `downloads/`（可在设置更改），同名自动改名，不自动执行下载文件；进程重启后中断任务可一键重新下载。
- **历史/书签上限与日志**：历史本地保留最多 5,000 条（列表展示最近 300 条）、书签 1,000 条、已结束下载列表 200 条。

</details>

<details>
<summary>2. 数据目录结构、模块组织与内存诚实说明</summary>

- 直接运行编译后的 EXE 时默认在同级创建 `.runtime/`；安装包版使用 `%LOCALAPPDATA%\LightWindow`（可通过环境变量 `LIGHT_BROWSER_DATA` 覆盖，同一数据目录单实例独占）。
- 目录构成：
  - `browser.sqlite3`：书签、历史、下载与会话数据（独立数据库工作线程写入）
  - `profiles/ui`、`profiles/web`：UI 壳层与网页组的独立 WebView2 用户目录
  - `downloads/` 与 `latest-events.jsonl`
  - `plugins/state.json`、`plugins/packages/`（不可变快照）、`plugins/storage/`（按插件 ID 隔离，卸载可选择保留或清除）
- **核心模块拆解（0.4.0）**：`apps/browser/src/app.rs` 已按职责拆分为 `tabs.rs`、`downloads.rs`、`snapshot.rs`（分频缓存书签/历史/下载快照）、`privacy.rs`、`network.rs`（WinHTTP + SSRF 防护）、`extensions.rs`、`workbench.rs` 等子模块。
- **性能诚实说明**：退出恢复仅保存网址，不恢复表单内容、滚动位置或 POST 正文；WebView2 本身的固定进程开销依然明显，「轻量化」为持续演进的架构目标（参见 [`docs/validation/performance-diagnosis-0.3.2.md`](./docs/validation/performance-diagnosis-0.3.2.md)）。

</details>

<details>
<summary>3. 本地构建、验证与安装包打包</summary>

**构建前置**：Windows 10/11 x64、Visual Studio C++ Build Tools（含 Windows SDK）、Node.js 22.12+、pnpm 11.25（Rust 固定工具链与缓存位于 `.tools`，前端已内嵌进 `.exe`）。

```powershell
# 首次准备、编译 Release 与常规校验
.\scripts\setup.ps1
.\scripts\build.ps1 -Release
.\scripts\check.ps1

# 启动当前 Release 版本
.\scripts\run.ps1 -Release

# 真机 WebView2 插件集成验证与下载回归
.\scripts\check-plugins.ps1
.\scripts\check-download.ps1

# 生成插件包 ZIP / 安装器，或主程序 Inno Setup 安装包（dist/）
.\scripts\package-plugins.ps1
.\scripts\package.ps1
```

当前验证环境为 Windows 11 x64，尚未完成不可信第三方插件安全审计。`scripts/package.ps1` 在存在 `docs/validation/speedometer-<版本>.json` 时会顺带核对记录，缺省时按当前发布策略直接打包。

</details>

<details>
<summary>4. 架构文档与各阶段验证报告索引</summary>

- 架构与协议：[总体架构](./docs/architecture.md) · [插件系统协议](./docs/plugin-system.md) · [插件未来规划](./docs/plugin-system-future.md) · [开发路线图](./docs/development-plan.md)
- 里程碑与功能验证：[M0 报告](./docs/m0-report.md) · [M1 报告](./docs/m1-report.md) · [M2 报告](./docs/m2-report.md) · [更多工具验证](./docs/tools-report.md) · [新标签页与动效验证](./docs/newtab-report.md) · [LightWindow 0.2.4 验证](./docs/lightwindow-report.md) · [侧栏调宽与设置验证](./docs/settings-report.md) · [停靠侧栏验证](./docs/sidebar-report.md) · [UI 布局报告](./docs/ui-layout-report.md)
- 性能与发布验证：[0.3.2 性能诊断](./docs/validation/performance-diagnosis-0.3.2.md) · [0.3.3 笔记验证](./docs/validation/notes-0.3.3.md) · [常用插件 0.1.0 验证](./docs/validation/common-plugins-0.1.0.md)

</details>
