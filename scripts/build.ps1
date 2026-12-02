param([switch]$Release)
. "$PSScriptRoot\env.ps1"
& pnpm --dir ui install --frozen-lockfile --store-dir "$taskRoot\.tools\pnpm-store"
if ($LASTEXITCODE -ne 0) { throw 'Frontend dependency installation failed' }
& "$PSScriptRoot\build-sdk.ps1"
& pnpm --dir ui check
if ($LASTEXITCODE -ne 0) { throw 'Frontend type checking failed' }
& pnpm --dir ui build
if ($LASTEXITCODE -ne 0) { throw 'Frontend build failed' }
if ($Release) { & cargo build --locked --release } else { & cargo build --locked }
if ($LASTEXITCODE -ne 0) { throw 'Rust build failed' }
$builtProfile = if ($Release) { 'release' } else { 'debug' }
$binaryDir = Join-Path $taskRoot "target/$builtProfile"
$builtExe = Join-Path $binaryDir 'light-browser.exe'
Copy-Item -LiteralPath $builtExe -Destination (Join-Path $binaryDir 'LightWindow.exe') -Force
if ($Release) {
    $version = (Get-Item -LiteralPath $builtExe).VersionInfo.FileVersion
    Copy-Item -LiteralPath $builtExe -Destination (Join-Path $binaryDir "LightWindow-$version.exe") -Force
}
