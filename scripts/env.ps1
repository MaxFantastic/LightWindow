$ErrorActionPreference = 'Stop'
$taskRoot = Split-Path -Parent $PSScriptRoot
$env:pnpm_config_store_dir = Join-Path $taskRoot '.tools\pnpm-store'
if (Test-Path -LiteralPath (Join-Path $taskRoot '.tools\cargo\bin\cargo.exe')) {
    $env:CARGO_HOME = Join-Path $taskRoot '.tools\cargo'
    $env:RUSTUP_HOME = Join-Path $taskRoot '.tools\rustup'
    $env:PATH = "$env:CARGO_HOME\bin;$env:PATH"
}
Set-Location -LiteralPath $taskRoot
