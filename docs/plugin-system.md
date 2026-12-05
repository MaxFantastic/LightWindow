# 自有插件协议 · M3–M4 / API 1

当前版本 0.4.0，Windows 开发者预览。更广泛的组件贡献与后台运行见后续设计草案。[后续设计草案](plugin-system-future.md)

## 包与生命周期

插件可以是静态文件夹或包含单个插件的 `.zip` 压缩包，必须包含 manifest.json。界面和工具面板还需要 HTML 入口。安装时在工作线程校验并复制为 SHA-256 快照；开发目录修改不会影响已安装包。激活时重新校验快照。同名 ID 重新安装会覆盖更新为新快照：若新增所需权限且尚未授予则停用待确认，权限保持兼容则延续启用状态。当前不支持多插件混合 zip、原生 DLL、Node.js 或 Chrome 扩展。

安装后默认停用且无授权。启用时宿主原生弹窗列出尚缺的必需权限（含 `allowedHosts` 允许访问的 HTTPS 域名）；用户拒绝后保持停用。启用不等于运行：工具只有打开时才创建视图，界面只有被应用后才运行。关闭工具、停用、撤销权限和卸载会先撤销消息绑定，再释放视图与实例资源服务器。卸载默认保留 SDK 存储和档案数据，也可在扩展管理选择「卸载并清除数据」一并删除。已启用的 `panel` 插件支持固定到左侧活动栏快捷打开。

一次只运行一个主界面和一个停靠的工具/资料/插件管理面板。界面切换期间允许临时创建一个候选视图；候选必须在 5 秒内完成 ui.ready。提交后释放旧界面，网页控制器及标签 ID 不变；失败保留旧界面。启动时无可用界面则回退内置包。F12 原生入口可以强制回到内置包。内置恢复副本不可停用、卸载或撤销权限，但默认产品界面仍使用同一 SDK 和权限代理。

## 清单

```json
{
  "manifestVersion": 1,
  "id": "sample.notes",
  "name": "随手记",
  "version": "0.1.0",
  "apiVersion": 1,
  "kind": "panel",
  "entry": "index.html",
  "description": "插件说明",
  "permissions": {
    "required": ["storage.local"],
    "optional": ["tabs.read"]
  }
}
```

可选字段 chromeLayout 在 0.2.1 中支持 top（缺省）与 activity-bar。panel 仅支持 top；shell 可选择带 48 CSS px 左侧工具栏的 activity-bar。旧插件不声明该字段时继续使用原顶部布局。

kind 支持 shell、panel 和 tab-bar。shell 必须将 ui.shell.provide 声明为必需权限。ID 为小写字母、数字、点和连字符，3–80 字节，builtin. 前缀保留。API 版本必须等于 1；未知清单字段、权限、缺失的必需入口、不支持资源类型、绝对/越界资源路径、符号链接及 Windows 目录联接会被拒绝。

资源相对路径使用 ASCII 字母、数字、点、下划线、连字符与目录分隔符，包所在文件夹可以是中文路径。包最多 8 MiB、128 个文件、8 层目录，最多安装 32 个包（含内置包）。资源扩展名支持 html/js/mjs/css/json/svg/png/jpg/jpeg/webp/woff2/txt。

## SDK 与 RPC

### 声明式网页选区命令

工具面板可在清单的 `commands` 数组中声明至多八个 `{"id":"save-selection","title":"保存选区到笔记","context":"page-selection"}`，并将 `page.selection.read` 列入必需权限。命令 ID 在插件内唯一，宿主按插件 ID 和命令 ID 路由。

宿主将已启用的命令加入常规窗口的网页正文选区右键菜单，每次最多显示八项。点击命令后，原生确认框显示网站来源和接收插件。仅在用户同意后读取当前 HTTP(S) 网页的非编辑区选中文本，目标框架地址须与主页面相同，每次最多 8 KiB。拒绝时不会读取文字或启动接收面板。

授权后，宿主打开目标工具面板并发送无文本的 `commands.available` 事件。面板用 SDK 的 `browser.takeCommand()` 领取一次 `{id, selection}`，无有效交付时返回 `null`。交付绑定面板实例、活动网页视图和文档代次，十秒内有效。关闭面板、撤权、切换网页或导航都会让失效的交付无法领取。网站没有宿主消息桥，插件也没有通用的网页选区读取接口。

内置选区笔记把文字写入插件自己的本地存储。后续关闭面板或重启仍可查看已保存的笔记。

SDK 源码位于 packages/plugin-sdk/src/index.ts。运行 scripts/build-sdk.ps1 生成 dist/index.js 和声明，并复制 sdk.js 到示例及常用插件目录。默认 Svelte 界面直接导入同一 SDK 源码；独立插件只依赖复制的 SDK。

[常用插件包](plugins/common-plugins.md) 提供待办、标签会话和文本工具箱，使用现有 0.3.3 API，不增加宿主方法。`packages/plugin-panel` 是其构建时共用的面板样式和生命周期助手，分发时复制进各包，不增加常驻共享运行时。

0.3.2 按订阅实例缓存已成功发送的权限裁剪快照。仅 revision 变化时跳过重复的 state.changed 广播，实际字段变化时仍发送完整快照。revision 继续递增，接收方可观察到跳号。撤销实例时同时释放缓存，state.subscribe 仍立即返回当前状态。

```js
import { browser } from './sdk.js';
const off = await browser.subscribe(state => {
  // state 是宿主按当前授权裁剪的完整快照，包含递增 revision。
});
await browser.request('storage.set', { key: 'note', value: '中文笔记' });
try {
  await browser.request('tabs.list');
} catch (error) {
  console.log(error.code); // E_PERMISSION_DENIED
}
const accepted = await browser.request('permissions.request', {
  permission: 'tabs.read'
});
await browser.request('ui.ready'); // 界面须在初始化并订阅后发送
```

请求为 {protocolVersion:1, requestId, method, params}，不允许传入 pluginId。宿主根据原生视图编号绑定安装身份和精确入口 URL，逐次检查启用状态、来源和授权。响应包含同一 requestId、ok、result 或 error:{code,message}。订阅事件为 {protocolVersion:1,event:"state.changed",data:完整快照}。视图编号不复用，旧实例失效后无法向新实例投递响应。

消息上限 64 KiB，每个实例每秒最多 64 次请求；SDK 最多 32 个在途请求。普通请求 5 秒超时，可选权限请求等待最长 120 秒；同一时刻宿主只允许一个可选权限确认。宿主处理存储请求是有配额的同步操作，包读取与安装在工作线程执行。当前没有独立后台 JS 运行时。

错误码包括 E_PROTOCOL、E_SCHEMA、E_METHOD、E_SOURCE、E_DISABLED、E_REVOKED、E_PERMISSION_DENIED、E_NOT_ACTIVE、E_QUOTA、E_RATE_LIMIT、E_BUSY、E_HOST；SDK 另有 E_TIMEOUT、E_NO_HOST、E_DISPOSED。候选界面提交前只允许 ui.ready、state.get、state.subscribe、storage.get。

## API 与权限

| 方法 | 参数 | 权限 |
| --- | --- | --- |
| ui.ready / state.get / state.subscribe | {} | 实例自身 |
| host.openPlugins / host.togglePlugins / host.recovery | {} | 实例自身；由宿主打开可信入口 |
| permissions.request | {permission} | 仅清单中的可选权限；原生逐次确认 |
| tabs.list | {} | tabs.read；网址还需 tabs.url.read |
| tabs.create | {url?} | tabs.create |
| tabs.activate | {id} | tabs.activate |
| tabs.close / tabs.reopen | {id} / {} | tabs.close |
| navigation.home | {url?}，缺省为空白页，在当前标签打开 | tabs.navigate |
| navigation.navigate | {url} | tabs.navigate |
| navigation.back / forward / reload / stop | {} | tabs.navigate |
| bookmarks.list | {} | bookmarks.read |
| bookmarks.toggle | {}，当前页 | bookmarks.write |
| bookmarks.remove / rename | {id} / {id,title} | bookmarks.write |
| history.list / remove / clear | {} / {id} / {} | history.read / history.clear |
| downloads.list | {} | downloads.read |
| downloads.action | {id,kind:"pause"或"resume"或"cancel"或"retry"} | downloads.manage |
| downloads.clear / downloads.openFolder | {} | downloads.manage |
| ui.openLibrary / ui.toggleLibrary / ui.closeLibrary | {panel:"bookmarks"或"history"或"downloads"或"settings"或"profile"} / {} | ui.library |
| ui.setTheme | {theme:"light"或"dark"} | ui.shell.provide；仅当前已提交的主界面实例可调用 |
| storage.get / set / remove | {key} / {key,value} / {key} | storage.local |
| net.fetch | {url,method?:"GET"\|"POST",headers?,body?} | network.fetch（`url` 主机名须精确匹配清单 `allowedHosts`；禁止本地/私网 IP 与跨跳转，响应上限 256 KiB） |

### 0.4.0 受控网络请求（`network.fetch`）

插件如需请求外部 HTTPS 接口，须在清单将 `network.fetch` 加入 `permissions.required` 或 `optional`，并同步声明 `allowedHosts`（最多 8 个不重复的公开 HTTPS 域名，禁止通配符、端口、IP 字面量及 `.local`/`.localhost`/`.internal`）。宿主在发起 WinHTTP 请求前强制校验公网 DNS 解析、禁用自动重定向、限制请求体 ≤ 64 KiB 与响应体 ≤ 256 KiB，防止 SSRF 与本地服务探测。

### 0.4.0 内置界面与隐私/更新接口

- `host.tabs.setMuted` / `duplicate` / `closeOthers` / `closeRight` / `showMenu`：仅向已提交的内置主界面开放，分别控制标签静音、复制、批量关闭和原生右键菜单。
- `host.plugins.togglePanel` / `host.plugins.setPinned`：仅向内置主界面及侧栏开放，用于在活动栏/命令面板切换工具插件或固定到活动栏。
- `host.privacy.clearSiteData`：仅向内置设置与命令面板开放，经原生确认框后清除 WebView2 Cookie、磁盘缓存、DOM 存储和 Service Worker。
- `host.app.checkUpdates`：仅向内置设置关于页开放，在用户主动点击后查询 GitHub Releases 最新版本（不做后台轮询）。

上表 navigation.forward 等省略前缀的方法仍需填写完整名称。所有浏览 API 当前是当前窗口或当前标签范围，不支持任意网页脚本执行。存储写入或删除成功后，仅向同一插件身份的运行视图发送 storage.changed（data:{key}），其他插件收不到该通知。默认界面用它同步设置和主题。

存储按安装 ID 分隔，每插件最多 64 KiB、128 个键，单键名最多 128 字节；JSON 数据写入插件专属文件，不接受调用方提供命名空间。

### 分页文档存储（0.3.3）

`storage.local` 另提供插件身份隔离的纯文本档案，不改变旧 JSON 设置存储的 64 KiB 配额。档案复用浏览器现有 SQLite 工作线程，不新增 JS 运行时或常驻线程；读写、搜索和导出文件 I/O 均在工作线程执行。每插件最多 8 MiB、2000 篇，单篇正文最多 24 KiB UTF-8，整篇 JSON 编码最多 28 KiB；配额统计逻辑文档字节，不代表 SQLite 文件物理大小。卸载保留数据，无痕窗口使用其独立临时资料。

| 方法 | 参数 | 权限与返回值 |
| --- | --- | --- |
| storage.documents.info | {} | storage.local；count、usedBytes、quotaBytes、maxCount、maxTextBytes、maxDocumentBytes |
| storage.documents.list | {query?:string,offset?:number} | storage.local；{items,total,offset,pageSize:20}，items 正文只含前 160 字摘要 |
| storage.documents.get | {id} | storage.local；完整文档或 null |
| storage.documents.put | {id,title,text,created?,ifAbsent?} | storage.local；返回完整文档；ifAbsent 用于可重试迁移，不覆盖同 ID 文档 |
| storage.documents.remove | {id} | storage.local；{removed:boolean} |
| storage.documents.export | {format:"markdown"或"json",id?:string} | storage.local 和 files.export；原生保存对话框确认后导出单篇或全部，返回 {count,bytes}；取消返回 null |

文档为 `{id,title,text,created,updated}`。ID 使用 1–80 字节 ASCII 字母、数字、连字符或下划线；标题最多 128 字且不能包含控制字符。created 只在首次创建时生效并限制在有效历史时间内，updated 由宿主生成。正文按纯文本处理。搜索同时匹配标题和正文，使用字面子串，中文原文匹配、ASCII 大小写不敏感；不提供分词或模糊匹配。分页顺序为更新时间倒序；列表和详情分别请求，不把整本笔记加入 state 快照。

新增 `files.export` 权限只允许导出该插件自己的文档，不能指定任意内容、读取文件或传入路径。每次由宿主显示原生保存对话框，确认覆盖后在目标目录写临时文件、同步并替换，出错保留原文件。SDK 等待用户完成选择器，不使用普通请求的 5 秒超时。关闭或撤权的实例不能接收迟到响应；已获准入队的存储写入仍会提交。

内置选区笔记的 UI、搜索交互、编辑、迁移和数据展示仍在插件静态包内实现。原 `storage.get({key:"notes"})` 数组逐篇迁移并保留 ID、正文和创建时间；全部文档获宿主确认提交后才删除旧 key。中断时重试不会覆盖已迁移的修改，格式异常或失败时保留旧 key。JSON 导出包含格式版本和全文；本版尚无导入界面。

快照没有 tabs.read 时移除标签列表、激活项和导航状态；没有 tabs.url.read 时移除地址；书签、历史和下载分别按各自读取权限裁剪。权限为当前窗口全局能力，尚无站点范围和按标签授权。

ui.openLibrary 与 host.openPlugins 保持幂等打开语义；ui.toggleLibrary 和 host.togglePlugins 在同一面板已展开时收起，否则打开或切换。默认活动栏和相应快捷键使用 toggle 方法。state 快照的 surface 表示当前面板，sidebarWidth 表示当前停靠宽度（CSS px，收起为 0）。

0.2.7 的标签快照增加布尔字段 pinned。标签列表顺序与固定状态都由宿主会话保存。host.tabs.setPinned({id,pinned}) 和 host.tabs.move({id,target,after}) 仅对已提交的内置主界面开放。move 在同一固定状态的标签之间按目标 ID 移动，返回是否实际改变顺序。两个调用均保持当前激活项和网页控制器。

宿主设置中的 sidebarWidth 是默认宽度，sidebarWidths 按 surface 保存分区偏好。双击分隔线移除当前分区的覆盖值。旧设置继续使用已有的 sidebarWidth 作为默认值。

0.2.3 增加已明确限制的宿主设置接口：host.settings.get 返回 {config,runtime,version,downloadsFolder}，仅内置身份可读，允许在 ui.ready 前读取以初始化界面；host.settings.update 接收 config 的部分字段，仅内置设置侧栏可写。其他界面/工具插件即使持有 ui.library 也不能读取或修改宿主策略。它与插件自身 storage.local 分开；未来独立设置页扩展需要另行定义设置权限，不能借用内置身份。

config 字段：sidebarWidth（240–720 CSS px）、startupMode（restore/blank/homepage）、startupUrl（HTTP(S) 或 about:blank）、liveTabBudget（1–6）、zoomPercent（50/67/75/80/90/100/110/125/150/175/200）、recordHistory、downloadDirectory（空字符串或已存在文件夹绝对路径）、reducedMotion。成功更新后向内置实例发送 settings.changed。策略保存在数据目录 browser-settings.json；拖动侧栏期间只更新内存，松开后保存，窗口缩窄不会改写偏好宽度。损坏的配置使用默认值；消失的下载目录单独回退为默认目录。

0.2.4 新增 host.settings.chooseDownloadFolder({})，仅内置设置侧栏可调用。宿主显示 IFileOpenDialog 原生文件夹选择器，以当前目录作为起点；选择后校验并保存，返回更新后的 {config,runtime,version,downloadsFolder}，取消返回 null 且不写配置。调用方不提供路径；它不读取、复制或移动文件。SDK 为此交互等待选择器完成，避免常规 5 秒请求超时。普通插件、普通网页和内置主界面均不能借此打开选择器。

浏览器确认和网站脚本提示由原生宿主绘制，与插件 WebView 分离。网站 alert/confirm/prompt/beforeunload 提示保留来源说明，未激活标签不弹出抢占式对话框；网页脚本不能获得插件权限或原生接口。Windows 文件夹选择器及系统/引擎自己的安全界面保持平台行为。

0.2.6 增加内置更多工具托盘（ui.openLibrary / ui.toggleLibrary 的 panel:"tools"）。host.tools.setVerticalTabs({enabled:boolean})、host.tools.setTabBudget({value:1..6})、host.tools.openTaskManager({})、host.tools.openDevTools({}) 仅向已提交的内置主界面或内置 tools 侧栏实例开放；普通插件即使持有 ui.library 也返回 E_PERMISSION。网站继续没有宿主消息桥。布局和性能表单在默认插件中实现，原生宿主只负责持久化、几何、资源策略及调用引擎工具。

0.3.0 增加声明式标签栏插件。kind 为 tab-bar 的插件包只包含 manifest.json，tabLayout 取 horizontal 或 vertical，必需权限只含 ui.tabs.provide。宿主在默认界面中渲染布局，插件无需 HTML 入口或脚本，也不会创建额外 WebView。

扩展管理一次应用一个标签栏。插件注册表单独保存当前标签栏的 ID，首次升级从旧设置 verticalTabs 迁移。停用、撤权、卸载或发现所选安装快照损坏时回退到内置横向栏。state.tabBarPlugin 表示默认界面实际应用的插件 ID，state.verticalTabs 和 verticalTabsWidth 保留原有布局含义。其他主界面继续管理自己的布局。

垂直标签栏默认宽 196 CSS px，窗口过窄时收缩以保留网页空间。网页顶部由 80 px 调整为 40 px，管理侧栏在垂直标签右侧停靠。切换标签栏只调整界面和视图尺寸，复用原有网页控制器。

任务管理器使用 WebView2 OpenTaskManagerWindow，优先选择网页环境，无网页控制器时使用界面环境；两组进程独立，原生窗口不代表 Rust 宿主的全部内存。开发者工具只向当前网页控制器调用 OpenDevToolsWindow；插件新标签页没有网页控制器时返回提示，不向用户开放带权限的 shell 控制台。Shift+Esc 和 Ctrl+Shift+I 由宿主拦截并执行同一操作，F12 保持原生恢复语义。

## 布局与来源限制

0.2.5 为 shell 清单增加可选 newTabPage:true（默认 false，panel 不可声明）。已提交的界面提供者可在 about:blank 标签的内容区域呈现新标签页；宿主仍保留标签元数据、真实地址和权限判断。默认包以此挂载 Svelte 新标签组件，复用现有 shell WebView；仅在实际导航网页时创建无宿主桥的网页视图。没有声明此字段的旧界面继续使用引擎空白页。

state.newTabVisible 表示当前标签展示插件新标签页，仅对持有 tabs.read 的实例保留；导航沿用 navigation.navigate 与 tabs.navigate 权限。默认快捷入口保存于内置界面自身 storage.local 的 newtab.shortcuts，最多 12 项，使用本地字母图标；新标签页不请求远程 favicon、背景图或推荐数据。搜索沿用界面偏好的引擎，中文组合输入的回车不会误提交。跨新标签页的前进后退及视图重新创建使用标签元数据维护逻辑历史。

侧栏展开和收起约 180 ms，完成后释放关闭的视图；撤权、停用与 F12 重建仍立即撤销相关实例。开始时向当前界面发送 layout.transition（{from,to,closing,startedAt,duration}），宽度单位为 CSS px，startedAt 为 Unix 毫秒，duration 为毫秒；默认界面用同一 cubic-out 曲线及 requestAnimationFrame 对齐标签栏和新标签页，避免等待延迟的逐帧消息。动画中仍发送 layout.changed（{sidebarWidth,sidebarClosing}）小事件供其他界面使用，结束时恢复完整 state.changed；避免每帧复制书签和历史列表。定时器和动画帧在结束或取消后清理。reducedMotion 或系统关闭客户区动画时立即完成布局。新建/关闭标签使用宽度和淡入过渡，设置内容使用短位移和淡入；不向网站 DOM 注入动画。

shell 使用宿主约束的两种布局。top 保留原有 80 CSS px 顶部；activity-bar（默认界面）由 40 px 地址标题栏、40 px 标签栏和 48 px 左侧活动栏组成，活动栏延伸到底部。右上 138 px 为原生窗口按钮保留区域，位于地址栏同一行；该区域从插件的原生绘制及命中区域中排除。

0.2.2 中管理面板使用主窗口内的原生子容器，按需创建单一面板视图；不再创建管理窗口。默认宽 320 CSS px，窄窗口下限制宽度以保留网页空间。activity-bar 模式下面板从标题栏下方开始，网页与标签栏一同右移；top 模式下面板位于整个顶部区域下方。切换收藏夹、历史和下载复用内容视图；切换至扩展管理撤销旧内容通道并保留同一个停靠容器，权限来源继续独立。收起时释放内容与消息绑定，并恢复网页宽度。原生恢复和权限确认仍由宿主负责。

0.2.3 用一个原生子窗口承接侧栏边缘拖动与鼠标捕获，不增加 WebView。所有面板共享宽度；双击边缘复位，边缘获得焦点后可用左右方向键以 16 px 步长调整。有效宽度受网页至少 240 CSS px 的剩余空间限制，首选宽度随 DPI 缩放。默认设置在同一侧栏内提供分类列表、搜索与详情，不占用网页标签。

一个 shell 仍只创建一个 WebView2；浏览网页时由原生父窗口按 L 形裁剪，网页填满剩余矩形，展示插件新标签页时向该 shell 开放内容区域。切换回 top 插件时，宿主收回左侧空间；不会增加一个用于活动栏的浏览器视图。0.2.4 已取消底部 24 px 数据栏，网页和侧栏延伸到底边；真实地址与诊断信息仍可在 F12 原生恢复查看。顶部空白区用 app-region:drag，交互元素用 app-region:no-drag。

ui.setTheme 仅让当前主界面选择宿主的 light/dark 配色；不接受任意样式代码。默认界面将主题、主页、搜索引擎和本地显示名称保存于自身 storage.local 的 browser.preferences，界面重建时读取。其他插件仍可用同一 SDK 和权限提供独立界面。


每个运行实例拥有独立 loopback 来源，只供应安装快照内资源；停用后服务停止。插件和网页使用不同 WebView2 用户数据目录。插件视图限制导航、下载、弹窗、Web 权限和外部资源请求，同时使用 CSP（connect-src 'none' 等），没有原生 HostObject。普通网页禁用宿主 WebMessage。

这些是当前实现的防护和验证边界，并不构成已审计的不可信插件沙箱。插件共享 UI 引擎组，不能承诺进程级故障隔离或全部网络通道封锁；当前仅运行可信本地开发包。Microsoft 的 [WebView2 安全建议](https://learn.microsoft.com/en-us/microsoft-edge/webview2/concepts/security) 要求来源检查及限制宿主能力；顶栏拖动使用 [Settings9 非客户区支持](https://learn.microsoft.com/en-us/microsoft-edge/webview2/reference/win32/icorewebview2settings9)。

## 示例与验证

- plugins/default-shell/manifest.json：随 exe 嵌入的默认 Svelte 产品界面。
- plugins/compact-shell：独立 HTML/JS 的第二套界面，验证 SDK 不依赖 Svelte。
- plugins/notes：按需笔记面板，验证专属存储、缺省拒绝和可选权限申请。
- fixtures/plugins/broken-shell：故意不发送 ui.ready，验证事务回退。

执行 scripts/check.ps1 运行常规检查；scripts/check-plugins.ps1 运行真实 WebView2 集成验证，使用独立数据目录与测试夹具授权，不操作用户插件配置。M2 基线见 [M2 报告](m2-report.md)，四区布局与主题基线见 [0.2.1 验证](ui-layout-report.md)，停靠行为见 [0.2.2 验证](sidebar-report.md)。
