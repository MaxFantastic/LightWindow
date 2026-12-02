# LightWindow 常用插件包 v0.1.0

适用于 **LightWindow 0.3.3**。本次独立发布三款自有插件，浏览器主体和版本保持不变，可按需分别安装、启用和卸载。

## 下载

- **[Windows 插件文件安装器（约 2.2 MB）](https://github.com/MaxFantastic/LightWindow/releases/download/plugins-v0.1.0/LightWindow-Plugins-0.1.0-Setup.exe)**
- [ZIP 便携包（约 28 KB）](https://github.com/MaxFantastic/LightWindow/releases/download/plugins-v0.1.0/LightWindow-Plugins-0.1.0.zip)
- [SHA-256 校验文件](https://github.com/MaxFantastic/LightWindow/releases/download/plugins-v0.1.0/SHA256SUMS.txt)
- 尚未安装浏览器：[下载 LW 0.3.3](https://github.com/MaxFantastic/LightWindow/releases/download/v0.3.3/LightWindow-0.3.3-win-x64-Setup.exe)

## 三款工具

- **待办清单**：添加、编辑、完成、搜索任务，支持重要程度、到期标记和删除确认，本机保存。
- **标签会话管家**：命名保存当前网页，搜索、查看网址并恢复，默认跳过重复网址。保留原标签和未提交内容；保存的是网址与标题，不包含表单、登录状态或滚动位置。
- **文本工具箱**：离线字数统计、JSON 美化/压缩、行去重、整理空白、URL 参数和 UTF-8 Base64 编解码。不持久化输入；关闭前请复制需要的结果。

三款均支持深浅主题和减少动画。启用但未打开时不创建工具视图，收起即释放，不新增后台运行时。网页选区须由宿主逐次询问，拒绝时插件读不到文字。

## 安装步骤

1. 运行安装器选择需要的插件文件，或解压 ZIP，二选一即可。
2. 在 LW 左侧「扩展管理中心」的「从本地文件夹安装」中填写插件文件夹的绝对路径。安装器默认位置：`%LOCALAPPDATA%\Programs\LightWindowPlugins`，子文件夹为 `todo`、`tab-sessions`、`text-tools`。可在资源管理器中打开此位置，再复制子文件夹的实际路径。
3. 分别点击「安装插件」→「启用」，核对权限并确认，再点击「打开工具」。

安装器只展开文件，不自动导入、启用或授予权限，也不替换浏览器。文件安装器卸载后，LW 已导入的快照仍由浏览器扩展管理控制。[详细用法与权限](https://github.com/MaxFantastic/LightWindow/blob/main/docs/plugins/common-plugins.md)

## 验证

8 项插件模型测试、35 项 Rust 单元测试及真实 WebView2 的 72 项原有回归、14 项新增插件检查通过。独立目录安装/卸载均返回 0，21 个插件文件与 ZIP、安装结果的哈希一致。

同机、同运行时、同视口的 Speedometer 3.0 参考：未安装三款插件 **19.8 ± 0.85**，启用但未打开 **19.7 ± 0.83**，误差重叠，未见明显回退。仅作小样本参考。[完整验证记录](https://github.com/MaxFantastic/LightWindow/blob/main/docs/validation/common-plugins-0.1.0.md)

当前为本地插件开发预览，安装器尚未代码签名；没有插件商店或自动更新。无痕存储与常规资料隔离，关闭无痕窗口后清除。文本工具的输入本来就不保存。
