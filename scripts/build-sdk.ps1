. "$PSScriptRoot\env.ps1"
& pnpm --dir ui exec tsc -p ../packages/plugin-sdk/tsconfig.json
if ($LASTEXITCODE -ne 0) { throw 'Plugin SDK compilation failed' }
foreach ($sample in @('compact-shell', 'notes')) {
    Copy-Item -LiteralPath "$taskRoot\packages\plugin-sdk\dist\index.js" -Destination "$taskRoot\plugins\$sample\sdk.js"
}
