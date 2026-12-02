# LightWindow 0.3.2 性能诊断与验证

测试日期：2026-11-05。运行环境：Windows 11 25H2（26200.7922）、Intel Core i9-13980HX、WebView2 Runtime 149.0.4022.69、144 DPI。

本版减少了没有内容变化的插件状态广播。75 秒网页负载诊断中，广播从 278 条降至 3 条，其中内容重复的广播从 276 条降至 0。Speedometer 的成绩没有明显回退；现有样本不足以认定分数增长由此改动造成。

## 实现

`App::publish` 为每个已订阅的插件视图保留最近成功发送的状态。状态先经过该实例的权限过滤，再比较除顶层 `revision` 外的字段；内容有变化才序列化并发送 `state.changed`。发送失败不会推进缓存。实例停用或撤销时清理对应缓存。

真实状态变化仍发送完整快照，首次订阅仍返回当前状态。`revision` 可能跳号，不能用它推算消息条数，协议说明已更新。本次缓存每个订阅视图的一份快照，会增加少量内存；状态构造和比较仍在宿主执行，后续可以继续用诊断数据评估这部分开销。

改动集中在状态广播、实例生命周期清理和相应回归验证。发布程序继续使用默认的 WebView2 引擎设置。

## Speedometer 3.0

遵循项目要求使用 [Speedometer 3.0](https://browserbench.org/Speedometer3.0/)，按其[运行说明](https://browserbench.org/Speedometer3.0/instructions.html)保持测试页前台。每轮使用独立空资料、一个标签和同一最大化视口。计分时未连接调试器，也未运行 CPU 采样器。日常桌面环境会波动，这些结果用于版本参考。

先交替测量旧版和只有一个网页视图的参考宿主，再测量优化版；优化版第 1、2 轮之间穿插旧版第 4 轮。以下保留实际顺序，误差为网页显示值。

| 顺序 | 程序 | 轮次 | 分数 |
| --- | --- | --- | --- |
| 1 | LightWindow 0.3.1 | 1 | 20.5 ± 0.90 |
| 2 | 单 WebView2 参考宿主 | 1 | 21.6 ± 1.2 |
| 3 | LightWindow 0.3.1 | 2 | 19.9 ± 0.65 |
| 4 | 单 WebView2 参考宿主 | 2 | 20.9 ± 1.0 |
| 5 | LightWindow 0.3.1 | 3 | 20.9 ± 1.1 |
| 6 | 单 WebView2 参考宿主 | 3 | 21.4 ± 0.77 |
| 7 | LightWindow 0.3.2 | 1 | 21.4 ± 0.69 |
| 8 | LightWindow 0.3.1 | 4 | 21.5 ± 0.79 |
| 9 | LightWindow 0.3.2 | 2 | 21.3 ± 0.75 |
| 10 | LightWindow 0.3.2 | 3 | 21.6 ± 0.71 |

初始三轮中位数为旧版 20.5、参考宿主 21.4，差约 4.2%。参考宿主复用项目网页适配器和网页布局，省去界面插件、数据库和侧栏，只用来判断完整宿主是否有值得排查的开销；这个差值不能归因于某个单独模块。

纳入穿插复测后，旧版四轮中位数为 **20.7**，新版三轮中位数为 **21.4**。穿插旧版达到 **21.5**，与新版接近，加上小样本和重叠误差，不能宣称已证明提分。诊断过程中带调试器或采样器的其他运行不计入此表。

发布记录见 [speedometer-0.3.2.json](speedometer-0.3.2.json)。测试 EXE 的 SHA-256：

- 0.3.1：`22FC4134BAC7AC1AD02A064D81A7973E55A0D470C4A282B3902F13AA12728326`
- 0.3.2：`15F99B68951E82E8B581CC5F154442872899EC82705271F5FEB7E0B44BFCCACF`
- 参考宿主：`E89143EA1347A6FD21CD7740AE2EB017CE0CC6F58D1777F9FD338725667F84B0`

## 状态消息

分别用独立资料运行两版，在 75 秒内完成一次网页负载。只在这些诊断实例启用进程级 `--remote-debugging-port=0`，通过本机端口给界面添加临时计数监听器，结束后移除并关闭实例。这里统计的是界面实际收到的状态消息；字节数为消息 JSON 的 UTF-8 长度，不含底层协议开销。

| 指标 | 0.3.1 | 0.3.2 |
| --- | ---: | ---: |
| `state.changed` 消息 | 278 | 3 |
| 忽略 revision 后与前条相同 | 276 | 0 |
| 消息字节数 | 255671 | 2790 |

旧版另有 10 秒空闲诊断，收到 0 条消息。因此问题集中在网页活动期间触发的无变化发布，不能描述成空闲常驻广播。

消息量下降约 98.9%。真实更新继续送达的行为另由原生集成回归验证，不能仅凭消息数量减少判断功能正确。

## CPU 抽样

在另外的常规实例中，使用进程 CPU 时间计数器抽样，不连接调试器。界面组与网页组分别包含其 WebView2 浏览器进程及子进程；下表百分比以**一个逻辑核心为 100%**，不是整台机器的任务管理器总占用。

| 指标 | 0.3.1 | 0.3.2 |
| --- | ---: | ---: |
| 采样时长（秒） | 61.835 | 61.689 |
| Rust 宿主 | 9.678% | 8.308% |
| 界面 WebView2 进程组 | 5.610% | 4.179% |
| 网页 WebView2 进程组 | 97.310% | 71.807% |

采样窗口与负载阶段没有精确同步，两版网页组负载也明显不同。宿主和界面读数下降可作为后续追踪线索，不能据此量化稳定的 CPU 节省比例。

最初 CPU 脚本的 `Math.Max` 选中了整数重载，截断了小于一秒的时间差。已改为显式 double 并重新抽样；原四份 CPU 记录改名为 `*-cpu-invalid.json`，不参与上表和结论。消息计数与该问题无关。

## 复现与原始证据

原始目录为 `.runtime/perf-diagnosis-2026-11-05/`：

- `scores.jsonl` 按顺序保存十轮计分及各自资料目录。
- `full-active-messages.json`、`optimized-active-messages.json` 保存消息量。
- `full-active-cpu.json`、`optimized-active-cpu.json` 保存修正后的 CPU 原始采样。
- 各测试资料内的 `latest-events.jsonl` 保存启动进程、运行时和视图事件。
- `setup-qa.json` 及其指向目录保存安装、启动、卸载验证结果和日志。

新增工具均用于开发诊断，不会随日常启动执行：

```powershell
# 仅一个网页视图的参考宿主，需要独立 LIGHT_BROWSER_DATA
cargo build -p light-browser --example webview_reference --release --locked --offline

# 在常规实例中测 CPU，独立于正式计分
.\scripts\sample-webview-cpu.ps1 -EventLogPath '<资料>/latest-events.jsonl' -OutputPath '<输出>.json' -Seconds 60

# 在单独启用本机调试端口的隔离实例中统计界面消息
node scripts/profile-shell-messages.mjs '<资料>' '<输出>.json' 75
```

WebView2 性能工作继续参考[微软性能文档](https://learn.microsoft.com/en-us/microsoft-edge/webview2/concepts/performance)，在实际采样后选择改动，不凭单次跑分调整引擎开关。

## 功能与安装验证

- `scripts/build.ps1 -Release` 成功。
- `scripts/check.ps1`：Svelte/TypeScript 0 错误、0 警告；Rust fmt、Clippy 通过，32 个单元测试通过。
- 真实 WebView2 原生集成回归通过 64 项。新增检查验证内容变化能送达 DOM，连续三次无变化发布不会增加消息数，恢复原值也能送达。已有插件权限、选区拒绝、两种标签栏、草稿保留、侧栏和原生恢复检查均通过。证据目录 `.runtime/plugin-integration/1793872933250/`。
- Inno Setup 6.7.3 生成 `dist/LightWindow-0.3.2-win-x64-Setup.exe`，大小 5527883 字节，SHA-256 为 `5644541408875E36F569B38703950F4CEECE99E25695FBEF4C844CA4C4F63D8B`。安装包尚未代码签名。
- 在独立目录安装成功，安装后的 EXE 哈希与计分版本相同；安装标记、0.3.2 注册信息正确，新标签页可交互。卸载返回 0，EXE 与注册项移除，测试资料数据库保留。测试开始前确认没有已有注册安装，未替换用户安装。

当前只验证本机 Windows 11 x64；其他 Windows 电脑的兼容性仍需实机反馈。
