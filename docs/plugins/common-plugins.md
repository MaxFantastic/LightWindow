# 常用插件包 0.1.0

适用于 LightWindow 0.3.3。三款工具都是独立的 API 1 自有插件，可以分别安装、启用、停用和卸载。浏览器主体和版本号保持不变，不新增内置功能、依赖或后台 JS 运行时。

[下载安装器](https://github.com/MaxFantastic/LightWindow/releases/download/plugins-v0.1.0/LightWindow-Plugins-0.1.0-Setup.exe) · [下载 ZIP](https://github.com/MaxFantastic/LightWindow/releases/download/plugins-v0.1.0/LightWindow-Plugins-0.1.0.zip) · [Release 与 SHA-256](https://github.com/MaxFantastic/LightWindow/releases/tag/plugins-v0.1.0)

| 插件 | 日常用途 | 必需权限 |
| --- | --- | --- |
| 待办清单 `lw.todo` | 添加、编辑、完成、搜索任务，设置重要程度和到期日期 | 自有本地存储、侧栏 |
| 标签会话管家 `lw.tab-sessions` | 把当前网页保存成命名会话，搜索并重新打开，默认跳过重复网址 | 自有本地存储、标签标题与网址、新建和激活标签、侧栏 |
| 文本工具箱 `lw.text-tools` | 字数统计、JSON 美化/压缩、行去重、整理空白、URL 参数及 UTF-8 Base64 编解码 | 逐次确认读取网页选区、侧栏 |

三款工具均支持深浅主题、减少动画和中文输入。已启用但未打开时只保存注册元数据，不创建工具 WebView；收起工具后释放视图。一次打开一个工具面板，网页保持打开。

## 安装和打开

在 `dist` 中选择一种分发方式：

- `LightWindow-Plugins-0.1.0-Setup.exe`：Inno Setup 文件安装器，允许分别选择三款插件，默认展开到 `%LOCALAPPDATA%\Programs\LightWindowPlugins`。
- `LightWindow-Plugins-0.1.0.zip`：解压到自己的文件夹，无需运行安装器。

安装器仅展开插件文件，不改浏览器安装、不操作用户资料、不自动授予权限。随后在 LW 中：

1. 左侧「扩展管理中心」→「从本地文件夹安装」。
2. 填入某个插件文件夹的绝对路径，该文件夹应直接包含 `manifest.json`。例如安装器的默认待办路径为 `%LOCALAPPDATA%\Programs\LightWindowPlugins\todo`；先在资源管理器中解析环境变量，复制实际绝对路径。
3. 安装后点击「启用」，阅读宿主权限确认，再点击「打开工具」。
4. 后续从扩展管理中打开、停用或卸载。收起当前侧栏会关闭工具视图。

另外两个子目录为 `tab-sessions`、`text-tools`。也可以直接从本仓库 `plugins` 下相应目录导入，不需要安装整个包。文件安装器卸载后，浏览器已经导入的快照仍存在；浏览器中的插件由扩展管理控制。

## 使用细节

待办数据在宿主确认保存后才更新清单，失败会显示错误并保留原数据。最多 200 条，同时受约 56 KiB 数据容量限制；超限后请先整理清单。到期日期仅在面板标记，不提供后台提醒。损坏的旧数据不会被空清单覆盖。

标签会话保存 HTTP(S) 网址及标题，跳过空白页和含用户名密码的网址。会话按 20 条摘要分页，使用插件独立文档存储，最多 8 MiB/2000 组，同时受单组文档容量限制。恢复前可预览，再逐个新建标签；可停止后续恢复。默认跳过已经打开和组内重复的网址，并检查窗口 100 标签上限。它不会关闭原标签；会话不包含表单、登录状态、滚动位置或 POST 正文。网址中可能包含敏感参数，保存前请检查。

文本工具箱离线处理输入，不申请存储、历史或标签读取权限。输入最多 128 KiB；关闭面板即丢弃，需保留时先复制。JSON 遇到超出 JavaScript 安全精度的整数或非有限数值时拒绝转换；普通小数仍遵循 JavaScript 数值精度。转换结果始终为纯文本。复制若被系统限制，工具会选中结果，供手动按 Ctrl+C。

也可在网页非编辑区选中文字，右键「在文本工具箱中处理选区」。宿主每次询问是否允许，拒绝时不会读取选区或启动目标面板；同意后交付一次，最多 8 KiB。工具已有输入时，会再询问是否替换，避免覆盖内容。

无痕窗口的存储和常规资料隔离，关闭无痕窗口后清除；文本工具本来就不持久化。插件包不会联网同步数据。

## 开发和验证

运行 `scripts/build-plugins.ps1` 生成 SDK、分发共用面板资源并执行模型测试。面板共用代码位于 `packages/plugin-panel`，各插件业务和容量校验在自己的 `main.js` / `model.mjs` 中。没有 npm 或 Rust 新依赖。

`scripts/check-plugins.ps1` 在隔离资料中执行真实 WebView2 集成回归；夹具设置的授权仅用于自动测试，不代替产品中的用户确认。`crates/plugin-host/examples/prepare_optional_profile.rs` 也只用于项目 `.runtime` 下的新建测试资料，以复用冻结的 0.3.3 验证兼容性和休眠状态。

打包命令：`scripts/package-plugins.ps1`。脚本要求对应版本的验证记录，核对 21 个分发文件的 SHA-256，再输出 ZIP 和 Inno Setup 安装器。浏览器 EXE 不参与插件打包。

[验证与性能记录](../validation/common-plugins-0.1.0.md) · [完整 API 协议](../plugin-system.md)

当前仍为可信本地插件开发预览。没有插件商店、自动更新或覆盖升级；更新同 ID 插件需在浏览器中卸载后重新导入，宿主保留插件存储。
