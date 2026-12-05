param(
    [string]$Compiler,
    [string]$Bootstrapper
)
. "$PSScriptRoot\env.ps1"
$browserExe = Join-Path $taskRoot 'target\release\LightWindow.exe'
if (-not (Test-Path -LiteralPath $browserExe)) { throw 'Run scripts/build.ps1 -Release first.' }
$version = (Get-Item -LiteralPath $browserExe).VersionInfo.FileVersion
$reportPath = Join-Path $taskRoot "docs\validation\speedometer-$version.json"
if (Test-Path -LiteralPath $reportPath) {
    $report = Get-Content -LiteralPath $reportPath -Raw | ConvertFrom-Json
    $exeHash = (Get-FileHash -LiteralPath $browserExe -Algorithm SHA256).Hash
    if ($report.url -ne 'https://browserbench.org/Speedometer3.0/' -or
        $report.candidate.version -ne $version -or $report.candidate.sha256 -ne $exeHash -or
        [version]$report.baseline.version -ge [version]$version -or
        -not $report.candidate.runtime -or $report.baseline.runtime -ne $report.candidate.runtime) {
        throw 'The benchmark report must compare the exact release binary with a previous version on the same WebView2 runtime.'
    }

    function Get-Median($runs) {
        $scores = @($runs | ForEach-Object { [double]$_.score } | Sort-Object)
        if (-not $scores.Count -or @($scores | Where-Object { $_ -le 0 -or [double]::IsNaN($_) -or [double]::IsInfinity($_) }).Count) {
            throw 'Each version needs at least one completed Speedometer run.'
        }
        $left = [int][math]::Floor(($scores.Count - 1) / 2)
        $right = [int][math]::Floor($scores.Count / 2)
        ($scores[$left] + $scores[$right]) / 2
    }
    $previous = Get-Median $report.baseline.runs
    $current = Get-Median $report.candidate.runs
    Write-Host "Speedometer 3.0 median: $previous -> $current"
    if ($current -lt $previous) { Write-Warning 'The new score is lower. Review measurement variability and retest a material drop.' }
} else {
    Write-Host "Speedometer 3.0 report not present; skipping benchmark check per release policy."
}

if (-not $Compiler) {
    $Compiler = (Get-Command ISCC.exe -ErrorAction SilentlyContinue).Source
    if (-not $Compiler) {
        $Compiler = Join-Path ${env:ProgramFiles(x86)} 'Inno Setup 6\ISCC.exe'
    }
}
if (-not (Test-Path -LiteralPath $Compiler -PathType Leaf)) { throw 'Inno Setup compiler not found. Specify -Compiler.' }
if (-not $Bootstrapper) {
    $Bootstrapper = Join-Path $taskRoot 'target\release\prerequisites\MicrosoftEdgeWebview2Setup.exe'
    if (-not (Test-Path -LiteralPath $Bootstrapper -PathType Leaf)) {
        New-Item -ItemType Directory -Force -Path (Split-Path -Parent $Bootstrapper) | Out-Null
        Invoke-WebRequest -Uri 'https://go.microsoft.com/fwlink/p/?LinkId=2124703' -OutFile "$Bootstrapper.download"
        Move-Item -LiteralPath "$Bootstrapper.download" -Destination $Bootstrapper -Force
    }
}
$Bootstrapper = (Resolve-Path -LiteralPath $Bootstrapper).Path
$signature = Get-AuthenticodeSignature -LiteralPath $Bootstrapper
if ($signature.Status -ne 'Valid' -or $signature.SignerCertificate.Subject -notmatch '(?:^|, )O=Microsoft Corporation(?:,|$)') {
    throw "Microsoft WebView2 bootstrapper signature is invalid: $($signature.Status)"
}

$output = Join-Path $taskRoot 'dist'
$script = Join-Path $taskRoot 'installer\LightWindow.iss'
& $Compiler "/DAppVersion=$version" "/DBrowserExe=$browserExe" "/DWebViewBootstrapper=$Bootstrapper" "/O$output" $script
if ($LASTEXITCODE -ne 0) { throw "Inno Setup compilation failed ($LASTEXITCODE)." }
$setup = Join-Path $output "LightWindow-$version-win-x64-Setup.exe"
Get-FileHash -LiteralPath $setup -Algorithm SHA256
