# LightWindow 0.3.3 源码包

整理日期：2026-12-02。当前版本以根目录 Cargo.toml、README.md 和 docs/plugin-system.md 为准。

本目录本身就是仓库根目录，README.md 与 Cargo.toml 应直接出现在 GitHub 仓库根目录。上传时使用本目录的内容；ZIP 用于传输和备份。

## 内容

包含 Rust 主体、WebView2 适配、Svelte/TypeScript 界面、自有插件和 SDK、测试夹具、构建与 Inno Setup 脚本、原始品牌图、开发文档及版本验证摘要。

不包含个人浏览资料、Cookie、登录状态、下载文件、依赖与工具缓存、编译结果、历史交接备份、原始测试日志和测试截图。文档对未随包提供的历史证据引用已标明。浏览器安装包适合单独放在 GitHub Releases。

## 构建

Windows x64 下准备 Visual Studio C++ Build Tools（包含 Windows SDK）、Node.js 22.12+ 和 pnpm 11.25，然后在仓库根目录运行：

```powershell
.\scripts\setup.ps1
.\scripts\build.ps1 -Release
.\scripts\check.ps1
.\scripts\run.ps1 -Release
```

首次准备需要下载依赖。脚本会重新生成前端与 SDK 的 dist 目录，运行时需要 Microsoft Edge WebView2 Runtime。打包还需要 Inno Setup，并按 AGENTS.md 重新生成对应 EXE 的性能记录。

## 使用 Git 上传

在 GitHub 创建一个空仓库后，在此目录执行（将 remote add 命令中的地址替换为自己的仓库地址）：

```powershell
git init -b main
git add .
git commit -m "Initial import: LightWindow 0.3.3"
git remote add origin https://github.com/YOUR-USER/LightWindow.git
git push -u origin main
```

本源码归档未附带开源许可证；如需授权他人使用、修改或分发，由维护者选择并添加相应 LICENSE。

最新功能与限制见 README.md；笔记功能验证见 docs/validation/notes-0.3.3.md。