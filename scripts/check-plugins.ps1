. "$PSScriptRoot\env.ps1"
& "$PSScriptRoot\build-plugins.ps1"
& pnpm --dir ui build
if ($LASTEXITCODE -ne 0) { throw 'Embedded UI compilation failed' }
& cargo test -p light-browser --locked native_plugins_switch_revoke_and_recover_without_recreating_page -- --ignored --nocapture --test-threads=1
if ($LASTEXITCODE -ne 0) { throw 'Native plugin integration test failed' }
