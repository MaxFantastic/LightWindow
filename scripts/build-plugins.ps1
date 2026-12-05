. "$PSScriptRoot\env.ps1"
& "$PSScriptRoot\build-sdk.ps1"
if ($LASTEXITCODE -ne 0) { throw 'Plugin SDK generation failed.' }
$catalog = Get-Content -LiteralPath (Join-Path $taskRoot 'plugins/common-pack.json') -Raw -Encoding UTF8 | ConvertFrom-Json
foreach ($plugin in $catalog.plugins) {
    $folder = Join-Path $taskRoot "plugins/$($plugin.folder)"
    $manifest = Get-Content -LiteralPath (Join-Path $folder 'manifest.json') -Raw -Encoding UTF8 | ConvertFrom-Json
    if ($manifest.id -ne $plugin.id -or $manifest.version -ne $catalog.version -or $manifest.kind -ne 'panel' -or $manifest.id.StartsWith('builtin.')) {
        throw "Unexpected optional plugin manifest: $($plugin.folder)"
    }
    foreach ($file in @('main.js','model.mjs','panel.js','sdk.js')) {
        & node --check (Join-Path $folder $file)
        if ($LASTEXITCODE -ne 0) { throw "Plugin syntax check failed: $($plugin.folder)/$file" }
    }
}
& node --test (Join-Path $taskRoot 'tests/plugins/common-tools.test.mjs')
if ($LASTEXITCODE -ne 0) { throw 'Optional plugin model tests failed.' }
Write-Output "Built optional plugin pack $($catalog.version); host minimum $($catalog.minimumBrowserVersion)."
