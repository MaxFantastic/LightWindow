param([string]$Compiler)
. "$PSScriptRoot\env.ps1"
& "$PSScriptRoot\build-plugins.ps1"
$catalog = Get-Content -LiteralPath (Join-Path $taskRoot 'plugins/common-pack.json') -Raw | ConvertFrom-Json
$reportPath = Join-Path $taskRoot "docs/validation/common-plugins-$($catalog.version).json"
if (-not (Test-Path -LiteralPath $reportPath)) { throw 'Complete the native and Speedometer reference validation before packaging.' }
$report = Get-Content -LiteralPath $reportPath -Raw | ConvertFrom-Json
if ($report.packVersion -ne $catalog.version -or $report.nativeResult -ne 'passed' -or $report.benchmark.url -ne 'https://browserbench.org/Speedometer3.0/' -or -not $report.benchmark.bare.runs.Count -or -not $report.benchmark.dormant.runs.Count) {
    throw 'Incomplete optional-plugin validation record.'
}
$files = @('manifest.json','index.html','main.js','model.mjs','panel.js','panel.css','sdk.js')
foreach ($plugin in $catalog.plugins) {
    foreach ($file in $files) {
        $relative = "plugins/$($plugin.folder)/$file"
        $record = @($report.pluginFiles | Where-Object path -eq $relative)
        if ($record.Count -ne 1 -or (Get-FileHash -LiteralPath (Join-Path $taskRoot $relative) -Algorithm SHA256).Hash -ne $record[0].sha256) {
            throw "Plugin changed after validation: $relative"
        }
    }
}
if (-not $Compiler) { $Compiler = Join-Path ${env:ProgramFiles(x86)} 'Inno Setup 6/ISCC.exe' }
if (-not (Test-Path -LiteralPath $Compiler -PathType Leaf)) { throw 'Inno Setup compiler not found.' }
$buildRoot = Join-Path $taskRoot ('.runtime/plugin-package-build/'+[guid]::NewGuid().ToString('N'))
$staging = Join-Path $buildRoot "LightWindow-Plugins-$($catalog.version)"
New-Item -ItemType Directory -Path $staging -Force | Out-Null
foreach ($plugin in $catalog.plugins) {
    $target = Join-Path $staging $plugin.folder
    New-Item -ItemType Directory -Path $target | Out-Null
    foreach ($file in $files) { Copy-Item -LiteralPath (Join-Path $taskRoot "plugins/$($plugin.folder)/$file") -Destination (Join-Path $target $file) }
}
Copy-Item -LiteralPath (Join-Path $taskRoot 'docs/plugins/USAGE.txt') -Destination (Join-Path $staging 'USAGE.txt')
Copy-Item -LiteralPath (Join-Path $taskRoot 'plugins/common-pack.json') -Destination (Join-Path $staging 'common-pack.json')
$output = Join-Path $taskRoot 'dist'
New-Item -ItemType Directory -Path $output -Force | Out-Null
$zip = Join-Path $output "LightWindow-Plugins-$($catalog.version).zip"
$setup = Join-Path $output "LightWindow-Plugins-$($catalog.version)-Setup.exe"
if ((Test-Path -LiteralPath $zip) -or (Test-Path -LiteralPath $setup)) { throw 'A plugin artifact already exists; preserve released artifacts and choose a new pack version.' }
$stagedZip = Join-Path $buildRoot (Split-Path $zip -Leaf)
$stagedSetup = Join-Path $buildRoot (Split-Path $setup -Leaf)
Add-Type -AssemblyName System.IO.Compression.FileSystem
[IO.Compression.ZipFile]::CreateFromDirectory($staging,$stagedZip,[IO.Compression.CompressionLevel]::Optimal,$true)
& $Compiler "/DPackVersion=$($catalog.version)" "/DPluginSource=$staging" "/O$buildRoot" (Join-Path $taskRoot 'installer/LightWindow-Plugins.iss')
if ($LASTEXITCODE -ne 0) { throw 'Optional plugin installer compilation failed.' }
if (-not (Test-Path -LiteralPath $stagedSetup -PathType Leaf)) { throw 'Installer output missing.' }
Move-Item -LiteralPath $stagedZip -Destination $zip
Move-Item -LiteralPath $stagedSetup -Destination $setup
Get-FileHash -LiteralPath $zip,$setup -Algorithm SHA256
