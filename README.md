# LightWindow

## 下载安装

**[⬇ 下载 Windows x64 安装包 · v0.3.3（约 5.6 MB）](https://github.com/MaxFantastic/LightWindow/releases/download/v0.3.3/LightWindow-0.3.3-win-x64-Setup.exe)**

[查看更新说明与 SHA-256 校验文件](https://github.com/MaxFantastic/LightWindow/releases/tag/v0.3.3) · [查看全部版本](https://github.com/MaxFantastic/LightWindow/releases)

下载后运行安装包，按向导完成安装即可，无需安装 Rust 或 Node.js。缺少 Microsoft Edge WebView2 Runtime 时，安装器会联网下载安装运行时。

当前为开发者预览版，安装包尚未代码签名。

**可选插件：[⬇ 常用插件包 v0.1.0 安装器](https://github.com/MaxFantastic/LightWindow/releases/download/plugins-v0.1.0/LightWindow-Plugins-0.1.0-Setup.exe)** · [ZIP 便携包](https://github.com/MaxFantastic/LightWindow/releases/download/plugins-v0.1.0/LightWindow-Plugins-0.1.0.zip) · [更新说明与校验文件](https://github.com/MaxFantastic/LightWindow/releases/tag/plugins-v0.1.0)

包含待办清单、标签会话管家、文本工具箱，适用于现有 LW 0.3.3。安装器仅展开插件文件；随后在「扩展管理中心」逐个导入文件夹、启用并确认权限。[查看安装步骤](docs/plugins/common-plugins.md)。插件按需运行，浏览器主体保持轻量。

---

Windows 优先，采用 WebView2、Rust、TypeScript/Svelte。当前为 **M3 插件预览（0.3.3）**，支持独立标签栏、声明式命令和可编辑的本地笔记。每个窗口支持多标签，每次显示一个网页。默认界面采用 VS Code 风格布局，支持浅色和深色主题。原生窗口按钮位于地址栏右侧。插件状态按实例过滤重复广播；[0.3.2 性能诊断](docs/validation/performance-diagnosis-0.3.2.md)保留前版测量结果。

## 运行

可直接启动 `target/release/LightWindow.exe`，也可使用发布目录 `dist` 下的 Inno Setup 安装包。运行时需要 Microsoft Edge WebView2 Runtime，无需 Node.js。

```powershell
.\scripts\run.ps1 -Release
```

首次准备与构建：

```powershell
.\scripts\setup.ps1
.\scripts\build.ps1 -Release
.\scripts\check.ps1
```

构建要求：Windows x64、Visual Studio C++ Build Tools（含 Windows SDK）、Node.js 22.12+、pnpm 11.25。固定 Rust 工具链和缓存位于项目 `.tools`；首次准备及包管理器的依赖策略检查需要网络。前端资源已嵌入 exe，无需开发服务器。

## 发布

1. 执行 `scripts/build.ps1 -Release` 和 `scripts/check.ps1`。构建会保留带版本号的 EXE，供后续对照。
2. 用上一版和当前版的 EXE 依次启动，每次通过 `LIGHT_BROWSER_DATA` 指向独立的空测试目录。在同一台机器、同一 WebView2 Runtime、同样的最大化视口下打开 [Speedometer 3.0](https://browserbench.org/Speedometer3.0/)。只打开测试页，保持前台直到完成，记录分数和网页显示的误差。明显下降时复测并排查。
3. 参考 `docs/validation/speedometer-0.2.10.json`，把两版结果记入 `docs/validation/speedometer-<版本>.json`。记录的 SHA-256 由 `Get-FileHash -Algorithm SHA256` 读取。
4. 执行 `scripts/package.ps1`。脚本核对基准记录和当前发布 EXE，使用 Inno Setup 生成 `dist/LightWindow-<版本>-win-x64-Setup.exe`。可通过 `-Compiler` 指定 ISCC.exe。

安装包面向 Windows 10/11 x64，按当前用户安装。仅在缺少 WebView2 时通过微软 Evergreen 引导程序联网安装运行时。安装版资料存放在 `%LOCALAPPDATA%\LightWindow`，升级和卸载均保留该目录。项目内直接运行的版本仍使用原有 `.runtime`。

## 界面与主题

- 新标签页：LightWindow logo、搜索框与六个默认网站入口，使用选定的搜索引擎；支持添加、移除和保存快捷入口，最多 12 个。内容由默认界面插件提供，空白标签复用界面视图，不单独创建网页视图。
- 标签新建/关闭、侧栏展开/收起、设置内容切换加入 140–220 ms 的短过渡。“设置 → 无障碍 → 减少界面动画”和 Windows 的减少动画偏好都会生效；动画完成后停止计时，不常驻轮询。
- 左侧上部：收藏夹、快捷搜索、扩展管理中心、下载、主页、刷新/停止、历史记录。收藏夹、扩展和下载在主窗口左侧展开，再点同一图标收起；切换面板保留网页和当前面板宽度。
- 顶部第一行：地址栏与前后导航，右侧为原生窗口控制；第二行为已打开标签。
- 网页与标签栏自动为侧栏让出空间，收起后恢复。侧栏内容按需加载，收起时释放视图；历史、用户与设置也使用同一停靠区域。
- 拖动侧栏右边缘调整当前分区的宽度，松开保存，重启后继续使用。双击边缘让该分区重新使用默认宽度。原来保存的全局宽度作为默认值，小窗口会临时缩窄侧栏，为网页保留空间。
- 左下角：用户管理与设置。用户入口当前管理本机浏览资料的显示名称，不涉及在线账号。
- 已取消底部数据栏，网页与侧栏延伸到底部；F12 原生恢复继续提供真实地址与诊断信息。
- 关闭未保存标签、退出确认、历史清除、插件授权以及网页 alert/confirm/prompt 使用统一原生提示框，随深浅主题变化。
- 设置 → 外观：浅色和深色即时切换并保存，重启及 F12 重建后继续使用。
- 设置按分类呈现，支持搜索：外观与网页缩放、搜索引擎、启动与主页、隐私与安全、性能、下载、无障碍、重置和关于；仍在侧栏中显示。
- 启动可选择继续上次标签、空白页或主页；性能可设置 1–6 个网页视图软上限；下载可设置现有文件夹；历史记录可停止新增；无障碍可减少界面动画。
- 下载位置使用“选择文件夹…”打开 Windows 原生选择器，确认后立即保存，取消保持原值；支持恢复默认位置。

- 左侧“更多工具”托盘提供垂直显示标签页、性能、任务管理器、开发者工具。垂直标签布局自动保存，复用现有 shell；与管理侧栏共存，网页跟随调整。性能可查看标签和已加载网页数量，设置视图软上限。任务管理器和开发者工具调用 WebView2 原生窗口，按需打开；新标签页不开放内置界面的开发控制台。

[更多工具验证](docs/tools-report.md) · [新标签页与动效验证](docs/newtab-report.md) · [LightWindow 0.2.4 验证](docs/lightwindow-report.md) · [侧栏调宽与设置验证](docs/settings-report.md) · [停靠侧边面板验证](docs/sidebar-report.md)

LightWindow 的象征物是浣熊。常规窗口使用白底徽标，无痕窗口使用黑底徽标，两种徽标均随窗口模式显示。两份原图保存在 assets/logo-original.png 和 assets/logo-private-original.png，使用 scripts/import-brand.ps1 的 Source 和 PrivateSource 参数可生成 128 px PNG 与 16–256 px 的九档 ICO。Windows 发布程序嵌入两套窗口图标，并保留 light-browser.exe 旧入口。

左侧活动栏的「更多工具 → 新建无痕窗口」和 Ctrl+Shift+N 均可打开独立无痕窗口。无痕窗口使用独立的 WebView2 InPrivate 配置和内存数据库，浏览历史与标签会话不会保存。下载的文件保留在选择的下载位置。

## 体验插件

在「扩展管理」找到「横向标签栏」或「垂直标签栏」，点「应用标签栏」。默认界面一次应用一个标签栏，重启后恢复选择。「更多工具」中的垂直标签开关也可在两种内置布局间切换。切换复用网页控制器，保留已经打开的网页、固定标签、顺序和未提交输入。

在常规窗口的网页正文中选中文字，右键点「保存选区到笔记」，确认「仅此一次」即可写入本地笔记并打开左侧面板。之后可从「扩展管理 → 选区笔记 → 打开工具」查看已有笔记。

0.3.3 的笔记支持新建、标题与正文编辑、自动保存、Ctrl+S、标题/正文搜索、分页和删除确认，配色与浏览器深浅主题同步。导出菜单可将当前一篇或全部笔记保存为 Markdown/JSON，使用原生保存对话框。文档容量为每插件 8 MiB、最多 2000 篇，单篇正文最多 24 KiB，整篇编码最多 28 KiB。列表只读取当前 20 条摘要，打开编辑时才读取全文；不增加后台运行时或额外常驻视图。旧笔记首次打开时迁移，输入后以「已保存」提示确认落盘。JSON 设置存储的 64 KiB 配额保持独立。当前没有导入、云同步或跨设备同步。

无痕窗口中的笔记在关闭窗口后清除，面板有明确提示，需保留时先导出。[0.3.3 笔记验证与发布记录](docs/validation/notes-0.3.3.md)

点击左侧“扩展管理中心”或按 Ctrl+Shift+X 打开宿主插件管理页，填写包含 manifest.json 的文件夹绝对路径并安装。安装后默认停用；启用时原生弹窗确认必需权限。界面插件再点击“应用界面”，工具插件点击“打开工具”。管理页可查看权限、撤销、停用和卸载。

另有独立的 **常用插件包 0.1.0**，适用于现有 0.3.3，无需升级浏览器：

- `plugins/todo`：待办清单，支持编辑、完成、搜索、重要程度和到期日期。
- `plugins/tab-sessions`：命名保存标签会话，搜索、预览、跳过重复网址并恢复。
- `plugins/text-tools`：离线字数统计、JSON、行整理、URL 参数和 UTF-8 Base64；网页选区逐次授权，不保存输入。

每款可单独安装，打开才创建工具视图，收起即释放。[安装与使用说明](docs/plugins/common-plugins.md) · [验证记录](docs/validation/common-plugins-0.1.0.md)。运行 `scripts/package-plugins.ps1` 可生成插件 ZIP 和独立 Inno Setup 文件安装器；安装器只展开文件，仍由用户在 LW 中导入并确认权限。

仓库另提供两个独立示例：

- plugins/compact-shell：替换整个导航与标签界面，应用后保留现有网页。
- plugins/notes：按需打开的笔记，SDK 独立存储；默认读取标签会收到拒绝，可另外申请读取标题权限。

默认 Svelte 产品界面同样经过 SDK 与宿主权限检查。内置恢复副本由宿主保留；F12 可强制切回默认界面。当前仅支持可信本地开发包，没有 Chrome 兼容、插件商店、后台常驻或通用内容脚本。

[当前插件协议与开发方法](docs/plugin-system.md) · [M2 实现与验证报告](docs/m2-report.md)

## 基础功能

- 多标签支持新建、切换、关闭和恢复最近关闭标签。点击图钉固定标签，拖动标签标题在固定区或普通区内重排。两种标签布局共用顺序与固定状态，重启后恢复。
- 地址栏支持 HTTP(S) 网址和 Bing 搜索；前进、后退、刷新、停止加载。
- 书签：收藏、列表、筛选、重命名、删除。
- 历史：成功导航后记录；筛选、删除单条、清除全部。
- 下载：进度、暂停、继续、取消、重新下载、打开保存文件夹、清除已结束记录。
- 会话：自动保存标签顺序、URL、激活项和最近关闭标签；重启只加载当前标签。
- 原生恢复：独立查看真实网址、重建 Svelte 界面、重新加载网页、关闭侧边面板。

下载默认保存至当前数据目录的 `downloads`，可在设置中修改新下载的保存位置。同名文件自动改名，不自动执行文件。重新启动后未完成任务标记为中断，可重新下载；不承诺跨进程断点续传。

## 快捷键

| 操作 | 快捷键 |
| --- | --- |
| 新建 / 关闭标签 | Ctrl+T / Ctrl+W |
| 切换标签 | Ctrl+Tab / Ctrl+Shift+Tab |
| 恢复最近关闭标签 | Ctrl+Shift+T |
| 地址栏 | Ctrl+L / Ctrl+K |
| 收藏当前页 | Ctrl+D |
| 书签 / 历史 / 下载 | Ctrl+Shift+B / Ctrl+H / Ctrl+J |
| 后退 / 前进 | Alt+← / Alt+→ |
| 刷新 | F5 / Ctrl+R |
| 地址栏与网页间切换焦点 | F6 |
| 插件管理 | Ctrl+Shift+X |
| 任务管理器 | Shift+Esc |
| 当前网页开发者工具 | Ctrl+Shift+I |
| 原生恢复 | F12 |
| 关闭侧边面板 | Esc（侧边面板内） |

原生恢复窗口提供“测试界面卡死”诊断按钮；测试后可用原生“重建界面”恢复，已加载网页继续保留。

## 数据与内存策略

默认数据位于 `.runtime`：

- `browser.sqlite3`：本程序拥有的书签、历史、下载与会话数据，独立数据库工作线程写入。
- `profiles/ui`、`profiles/web`：界面组和网页组的独立 WebView2 用户数据。
- `downloads`：下载文件；`latest-events.jsonl`：本次运行日志。
- `plugins/state.json`：安装元数据、启用状态和授权；`plugins/packages`：不可变快照；`plugins/storage`：按插件 ID 隔离的 SDK 存储。卸载保留插件数据。

`LIGHT_BROWSER_DATA` 可以覆盖数据目录；同一数据目录只允许一个实例。直接运行的 EXE 默认在旁边创建 `.runtime`；安装版默认使用 `%LOCALAPPDATA%\LightWindow`，不会自动迁移便携版资料。

插件启用但未运行时只保留元数据，不创建网页视图；打开工具才创建一个额外视图，关闭时释放。包校验、复制与加载在工作线程执行，SDK 不需要独立 JS 运行时。

标签元数据与网页视图分离。重启时其他标签延迟加载；切到后台后尝试挂起，网页缓存软上限默认 3 个，可设置为 1–6 个。超过上限时优先卸载最久未用的安全后台页；未保存输入、播放媒体、加载中或下载中的页面优先保留，因此不是硬性数量限制。卸载后重新导航，不能保留全部页面内存状态。历史本地最多 5000 条、列表最近 300 条；书签最多 1000 条；结束下载列表最多 200 条。

退出恢复保存网址，不恢复表单、滚动位置、完整文档状态或 POST 请求正文。WebView2 的固定开销仍然明显，“轻量化”目前是架构目标。

## 验证与后续

[M2 报告](docs/m2-report.md) 记录插件闭环与当前限制；[M1 报告](docs/m1-report.md) 保留基础功能与之前的测量结果。[M0 报告](docs/m0-report.md) 保留为历史可行性试验，不代表当前有分屏功能。

`scripts/measure.ps1` 只统计本项目进程树，需要系统允许读取进程信息；工作集汇总可能重复计算共享页。

- [总体架构](docs/architecture.md)
- [当前自有插件协议](docs/plugin-system.md)
- [开发路线](docs/development-plan.md)

当前验证平台为 Windows 11 x64。运行 `scripts/check.ps1` 做常规检查，`scripts/check-plugins.ps1` 做真实 WebView2 插件集成验证，`scripts/check-download.ps1` 回归下载。原生测试使用独立数据目录；插件测试的授权由测试夹具设置，不点击用户授权弹窗。当前未完成不可信插件安全审计，其他系统、架构和广泛网站兼容性后续验证。
