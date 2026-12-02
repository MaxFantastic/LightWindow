. "$PSScriptRoot\env.ps1"
foreach ($taskTool in @('node','pnpm')) {
    if (-not (Get-Command $taskTool -ErrorAction SilentlyContinue)) { throw "需要先安装 $taskTool；参见 README.md。" }
}
$env:CARGO_HOME = Join-Path $taskRoot '.tools\cargo'
$env:RUSTUP_HOME = Join-Path $taskRoot '.tools\rustup'
$taskRustup = Join-Path $env:CARGO_HOME 'bin\rustup.exe'
if (-not (Test-Path -LiteralPath $taskRustup)) {
    $taskDownload = Join-Path $taskRoot '.tools\downloads'
    New-Item -ItemType Directory -Path $taskDownload -Force | Out-Null
    $taskInstaller = Join-Path $taskDownload 'rustup-init.exe'
    Invoke-WebRequest -Uri 'https://static.rust-lang.org/rustup/dist/x86_64-pc-windows-msvc/rustup-init.exe' -OutFile $taskInstaller
    & $taskInstaller -y --no-modify-path --profile minimal --default-toolchain none
    if ($LASTEXITCODE -ne 0) { throw 'Rust installer failed' }
}
$env:PATH = "$env:CARGO_HOME\bin;$env:PATH"
& $taskRustup toolchain install 1.99.1 --profile minimal --component rustfmt --component clippy
if ($LASTEXITCODE -ne 0) { throw 'Rust toolchain installation failed' }
& pnpm --dir ui install --frozen-lockfile --store-dir "$taskRoot\.tools\pnpm-store"
if ($LASTEXITCODE -ne 0) { throw 'Frontend dependency installation failed' }
& cargo fetch --locked
if ($LASTEXITCODE -ne 0) { throw 'Rust dependency download failed' }
Write-Output '准备完成。执行 .\scripts\build.ps1 -Release，然后执行 .\scripts\run.ps1 -Release。'
