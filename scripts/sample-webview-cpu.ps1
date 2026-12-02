param(
    [Parameter(Mandatory=$true)][string]$EventLogPath,
    [Parameter(Mandatory=$true)][string]$OutputPath,
    [ValidateRange(1,120)][int]$Seconds = 60,
    [ValidateRange(1000,10000)][int]$IntervalMs = 2000
)
. "$PSScriptRoot\env.ps1"
$events = @(Get-Content -LiteralPath $EventLogPath -Encoding UTF8 | ForEach-Object { $_ | ConvertFrom-Json })
$startup = $events | Where-Object event -eq 'startup' | Select-Object -Last 1
$hostId = [int]$startup.data.hostPid
$hostProcess = Get-Process -Id $hostId -ErrorAction Stop
if (-not $hostProcess.Path.StartsWith((Join-Path $taskRoot 'target\'), [StringComparison]::OrdinalIgnoreCase)) {
    throw 'The process does not belong to this checkout.'
}
$uiId = [int](($events | Where-Object { $_.event -eq 'view_created' -and $_.data.role -eq 'Shell' } | Select-Object -Last 1).data.pid)
$webId = [int](($events | Where-Object { $_.event -eq 'view_created' -and $_.data.role -like 'Page(*)' } | Select-Object -Last 1).data.pid)
if (-not $webId) { throw 'Open the workload page before starting CPU sampling.' }
$groups = @{}
$parents = @{}
$previous = @{}
$cpu = @{ host = 0.0; ui = 0.0; web = 0.0 }
$samples = [Collections.Generic.List[object]]::new()
$timer = [Diagnostics.Stopwatch]::StartNew()

function Update-ProcessGroups {
    $rows = Get-CimInstance Win32_Process -ErrorAction Stop | Select-Object ProcessId,ParentProcessId
    foreach ($row in $rows) { $parents[[int]$row.ProcessId] = [int]$row.ParentProcessId }
    foreach ($row in $rows) {
        $processId = [int]$row.ProcessId
        $cursor = $processId
        for ($depth = 0; $depth -lt 15 -and $cursor; $depth++) {
            $group = if ($cursor -eq $uiId -and $uiId) { 'ui' } elseif ($cursor -eq $webId) { 'web' } elseif ($cursor -eq $hostId) { 'host' }
            if ($group) { $groups[$processId] = $group; break }
            $cursor = [int]$parents[$cursor]
        }
    }
}

Update-ProcessGroups
do {
    $live = @(Get-Process -Name msedgewebview2 -ErrorAction SilentlyContinue)
    if (@($live | Where-Object { -not $parents.ContainsKey($_.Id) }).Count) { Update-ProcessGroups }
    $memory = @{ host = 0L; ui = 0L; web = 0L }
    foreach ($process in @($hostProcess) + $live) {
        $group = $groups[$process.Id]
        if (-not $group) { continue }
        try {
            $process.Refresh()
            $current = $process.TotalProcessorTime.TotalSeconds
            if ($previous.ContainsKey($process.Id)) { $cpu[$group] += [math]::Max([double]0, $current - $previous[$process.Id]) }
            $previous[$process.Id] = $current
            $memory[$group] += $process.PrivateMemorySize64
        } catch { continue }
    }
    $samples.Add([pscustomobject]@{
        seconds = [math]::Round($timer.Elapsed.TotalSeconds, 3)
        cpuSeconds = $cpu.Clone()
        privateBytes = $memory.Clone()
    })
    if ($timer.Elapsed.TotalSeconds -ge $Seconds -or $hostProcess.HasExited) { break }
    Start-Sleep -Milliseconds $IntervalMs
} while ($true)
$duration = $samples[-1].seconds - $samples[0].seconds
$average = @{}
foreach ($group in 'host','ui','web') {
    $average[$group] = if ($duration -gt 0) { [math]::Round($cpu[$group] / $duration * 100, 3) } else { 0 }
}
$report = [pscustomobject]@{
    runtime = $startup.data.runtime
    hostPid = $hostId
    uiBrowserPid = $uiId
    webBrowserPid = $webId
    measuredSeconds = $duration
    cpuPercentOfOneCore = $average
    samples = $samples
    note = 'Scoped process CPU counters. WebView2 group includes its browser, renderer and utility descendants. Approximate sampling; run separately from score comparisons.'
}
$report | ConvertTo-Json -Depth 7 | Set-Content -LiteralPath $OutputPath -Encoding UTF8
$report | Select-Object runtime,measuredSeconds,cpuPercentOfOneCore | Format-List
