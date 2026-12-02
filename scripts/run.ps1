param([switch]$Release)
. "$PSScriptRoot\env.ps1"
$taskProfile = if ($Release) { 'release' } else { 'debug' }
$taskBinary = Join-Path $taskRoot "target\$taskProfile\LightWindow.exe"
if (-not (Test-Path -LiteralPath $taskBinary)) { throw '请先运行 scripts/build.ps1' }
& $taskBinary
