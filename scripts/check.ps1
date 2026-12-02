. "$PSScriptRoot\env.ps1"
& pnpm --dir ui exec tsc -p ../packages/plugin-sdk/tsconfig.json --noEmit
if ($LASTEXITCODE -ne 0) { throw 'Plugin SDK checks failed' }
& pnpm --dir ui check
if ($LASTEXITCODE -ne 0) { throw 'Frontend checks failed' }
& cargo fmt --all --check
if ($LASTEXITCODE -ne 0) { throw 'Rust formatting failed' }
& cargo clippy --workspace --all-targets --locked -- -D warnings
if ($LASTEXITCODE -ne 0) { throw 'Clippy checks failed' }
& cargo test --workspace --locked
if ($LASTEXITCODE -ne 0) { throw 'Rust tests failed' }
