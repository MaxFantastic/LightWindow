. "$PSScriptRoot\env.ps1"
& cargo test -p light-browser --locked native_download_survives_long_pause_and_finishes -- --ignored --nocapture --test-threads=1
if ($LASTEXITCODE -ne 0) { throw 'Native WebView2 download integration test failed' }
