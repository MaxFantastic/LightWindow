. "$PSScriptRoot\env.ps1"
& pnpm --dir ui exec tsc -p ../packages/plugin-sdk/tsconfig.json
if ($LASTEXITCODE -ne 0) { throw 'Plugin SDK compilation failed' }
foreach ($sample in @('compact-shell', 'notes', 'todo', 'tab-sessions', 'text-tools')) {
    Copy-Item -LiteralPath "$taskRoot\packages\plugin-sdk\dist\index.js" -Destination "$taskRoot\plugins\$sample\sdk.js"
}
foreach ($sample in @('todo', 'tab-sessions', 'text-tools')) {
    foreach ($asset in @('panel.js','panel.css')) {
        Copy-Item -LiteralPath "$taskRoot\packages\plugin-panel\$asset" -Destination "$taskRoot\plugins\$sample\$asset"
    }
}
