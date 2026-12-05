# LightWindow（轻量化浏览器）· Codex 项目交接文档

> **交接基线**：LightWindow **v0.4.0**（日常体验与插件协议升级）+ **常用插件包 v0.1.0**
> **交接日期**：2026-12-05
> **工作目录**：`E:\轻量化浏览器`
> **GitHub 仓库**：<https://github.com/MaxFantastic/LightWindow>（公开仓库，`main` 分支，本地已接入 Git 跟踪）

> [!IMPORTANT]
> **过时文档提醒与最新规则覆盖**
> 1. 根目录 [START_HERE_NEXT_GPT.md](file:///E:/轻量化浏览器/START_HERE_NEXT_GPT.md) 仍停留在 **v0.2.6**，已过时，请以本文档和 [README.md](file:///E:/轻量化浏览器/README.md) 为准。
> 2. **最新变更（覆盖原 `AGENTS.md`）**：用户在 2026-12-02 最后一轮 Codex 对话中明确要求 **“之后不要再去 speedometry 测试了”**。请保持原 [AGENTS.md](file:///E:/轻量化浏览器/AGENTS.md) 原文不变，但后续开发与发版**不再强制要求打开 Speedometer 3.0 跑分**；若执行 `scripts/package.ps1`，请先检查该脚本是否仍校验 `docs/validation/speedometer-<版本>.json` 并按需适配。

---

## 1. 项目定位与核心理念

LightWindow 是一款 **Windows 优先、极简主体 + 高度可改装自有插件体系** 的桌面浏览器（最初构想类似“DeepSeek harness”）：

- **主体保持轻量**：只提供基础浏览能力（多标签、地址栏、前进/后退/刷新、书签、历史、下载、会话恢复、无痕窗口、安全与权限隔离、原生恢复）。
- **一切可改装、可按需加载**：默认界面本身也通过公开插件协议（SDK + 宿主权限校验）搭出；扩展安装后默认停用，启用时弹窗授权，工具面板打开才创建视图、收起即释放。
- **独立插件生态**：**不要求兼容 Chrome 扩展**，专注于自研插件系统。

---

## 2. 技术栈与目录结构

- **技术栈**：Windows x64 + **WebView2**（Evergreen 共享运行时）+ **Rust** 原生宿主 + **TypeScript / Svelte** 默认界面 + 自有 JS 插件 SDK + SQLite（`browser.sqlite3`）。
- **核心目录与关键文件**：
  - `Cargo.toml`（当前版本 `0.4.0`）、`rust-toolchain.toml`
  - `apps/browser/`：浏览器桌面主程序（已拆分为 `app.rs`、`app/tabs.rs`、`app/downloads.rs`、`app/snapshot.rs`、`app/privacy.rs`、`app/network.rs`、`app/extensions.rs`、`app/workbench.rs` 等子模块）
  - `crates/browser-core/`、`crates/engine-webview2/`、`crates/plugin-host/`：核心状态、WebView2 视图与插件宿主
  - `ui/`：TypeScript / Svelte 默认界面与品牌静态资源
  - `packages/`：插件 SDK 与共享包
  - `plugins/`：内置与扩展插件：
    - 界面/内置：`default-shell`、`horizontal-tabs`、`vertical-tabs`、`selection-notes`
    - 示例：`compact-shell`、`notes`
    - 常用插件包 v0.1.0：`todo`（待办清单）、`tab-sessions`（标签会话管家）、`text-tools`（文本工具箱）、`common-pack.json`
  - `assets/`：浣熊品牌图标（常规白底 `logo-original.png` 与无痕黑底 `logo-private-original.png` 及 `.ico`）
  - `scripts/`：环境、构建、测试、打包脚本
  - `installer/` & `dist/`：Inno Setup 安装包与产出（含 `LightWindow-0.3.3-win-x64-Setup.exe`、`LightWindow-Plugins-0.1.0-Setup.exe`）
  - `docs/`：架构（`architecture.md`）、插件协议（`plugin-system.md`）、发展路线（`development-plan.md`）、插件使用（`plugins/common-plugins.md`）与各版本验证报告
  - `.tools/`、`.pnpm-store/`、`.runtime/`：本地固定 Rust 工具链、pnpm 缓存与运行时浏览器数据（**切勿删除或覆盖 `.runtime`**）

---

## 3. 已实现功能与版本演进（截至 v0.3.3）

- **M0 → M1 → M2 最小闭环**：已实现单窗口多标签、书签/历史/下载管理、会话恢复、标签休眠/卸载策略（软上限 1–6 可调，优先保留未提交表单/媒体/下载中页面），以及插件安装、启用/停用、授权/撤销、私有存储和失败回退。
- **VS Code 风格界面（0.2.x）**：
  - 左侧活动栏（收藏夹、快捷搜索、扩展、下载、主页、刷新、历史；左下角用户管理与设置）+ “…” 更多工具（垂直标签页、性能、任务管理器 `Shift+Esc`、网页开发者工具 `Ctrl+Shift+I`、无痕窗口 `Ctrl+Shift+N`）。
  - 左侧停靠面板支持**拖动右边缘独立记忆各分区宽度**（双击恢复默认），取消底部数据栏。
  - 深浅主题 + 140–220 ms 过渡动画（遵循减少动画偏好）+ 新标签页插件（最多 12 个快捷入口）。
  - 品牌标识统一为**浣熊徽标**（去黑边，常规白底 / 无痕黑底）。
  - 固定标签（图钉）+ 拖拽重排（横排/竖排共用顺序，重启恢复）。
- **M3 插件预览（0.3.0 – 0.3.3）**：
  - 独立横向/垂直标签栏插件热切换，保留已打开网页和未提交表单内容。
  - 声明式插件命令 + 一次性网页选区授权（拒绝时宿主不读取页面文字）。
  - **0.3.2**：按实例过滤插件状态重复广播。
  - **0.3.3**：选区笔记升级为日常可用版（新建/编辑/自动保存/搜索/分页/删除确认/Markdown & JSON 导出，容量提升至 8 MiB / 最多 2000 篇）。
- **0.3.3 → 0.4.0（2026-12-05）**：
  - 日常体验：网页 Favicon、标签音频播放提示与一键静音、鼠标中键关闭标签、原生 Win32 标签右键菜单、`Ctrl+1~9` 切标签、`Ctrl+±/0` 网页缩放、地址栏书签/历史候选以及 `Ctrl+K` 统一命令与快捷跳转面板。
  - 隐私与更新：设置新增「清除网站数据（Cookie/缓存/DOM 存储/Service Worker）」与手动触发的「检查 GitHub 更新」。
  - 插件顺手度与受控网络：支持原生选择文件夹 / 导入 `.zip` 包安装、同名覆盖更新、一键固定 `panel` 插件到左侧活动栏、卸载时可选同时清除存储及档案数据；新增 `network.fetch` 权限、`allowedHosts` 白名单校验及防 SSRF 的 `net.fetch` 受控 HTTPS 接口。
  - 工程重构与发版基建：`app.rs` 按职责拆分为多个子模块，接入书签/历史/下载快照分频缓存；本地关联 Git 仓库并将 `scripts/package.ps1` 的 Speedometer 记录校验改为可选。

---

## 4. 必须维护的产品与工程红线

1. **轻量与单网页**：保持“主体轻量 + 自有插件”，**不恢复已取消的双网页分屏**，不要求兼容 Chrome 扩展。
2. **原生恢复键位不可侵占**：`F12` 始终保留为原生恢复与诊断入口（查看真实网址、重建 Svelte 界面等）；网页开发者工具使用 `Ctrl+Shift+I`。
3. **品牌与主题**：保留 LightWindow 名称及白底/黑底浣熊图标；保持 VS Code 风格活动栏、可调宽记忆侧栏、深浅主题与短过渡动画。
4. **本地数据与缓存保护**：禁止覆盖或清空 `.runtime` 个人资料目录；复用 `.tools` 和 `.pnpm-store`，不要无故重装工具链。
5. **交互与权限边界**：插件调用网页选区等敏感能力必须走宿主授权校验（如一次性确认），不得放开未授权跨域/本地特权；安装器使用 Inno Setup 面向 Windows x64 构建（`%LOCALAPPDATA%\LightWindow` 独立存放安装版数据）。

---

## 5. 常用构建、验证与运行命令

在 `E:\轻量化浏览器` 下使用 PowerShell 执行：

- **准备 / 构建 / 运行**：
  - `.\scripts\setup.ps1`（仅首次缺环境时）
  - `.\scripts\build.ps1 -Release`
  - `.\scripts\build-sdk.ps1` / `.\scripts\build-plugins.ps1`
  - `.\scripts\run.ps1 -Release`（或直接运行 `target/release/LightWindow.exe`）
- **测试与检查**：
  - `.\scripts\check.ps1`（常规单元/静态检查，0.3.3 基线 35 项全通）
  - `.\scripts\check-plugins.ps1`（真实 WebView2 插件集成验证）
  - `.\scripts\check-download.ps1`（下载回归）
- **打包发布**：
  - `.\scripts\package.ps1`（浏览器主程序 Inno Setup 安装包，注意检查其中对 Speedometer 记录的校验）
  - `.\scripts\package-plugins.ps1`（插件包 ZIP 与 Inno Setup 安装器）

---

## 6. 已知限制与下一步建议

- **当前限制**：
  1. 标签栏插件目前仅支持声明横向/垂直布局，尚不支持完全自定义的组件 UI。
  2. 插件尚无通用网页内容脚本或后台常驻 JS 运行时；网络请求仅开放显式声明 `allowedHosts` 的受控 `net.fetch` HTTPS 接口。
  3. 尚未进行不可信第三方插件安全审计，也未做代码签名（安装包存在 SmartScreen 提示属预期）。
- **下一步方向**（按需展开）：
  - 若继续完善日常使用：补齐标签分组、统一命令面板（兼容 `Ctrl+K`），或扩展更多自有插件接口（受控网络/AI 侧栏/翻译）。
  - 若需要协同开发：建议将本地 `E:\轻量化浏览器` 与 `MaxFantastic/LightWindow` 关联 Git 跟踪，并按需移除 `package.ps1` 中的强制跑分校验。
