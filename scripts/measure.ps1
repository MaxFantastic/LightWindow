param([string]$OutputPath)
. "$PSScriptRoot\env.ps1"
$taskEvents = @(Get-Content -LiteralPath '.runtime\latest-events.jsonl' -Encoding UTF8 | ForEach-Object { $_ | ConvertFrom-Json })
$taskStart = $taskEvents | Where-Object event -eq 'startup' | Select-Object -Last 1
$taskHostPid = [int]$taskStart.data.hostPid
$taskLiveHost = Get-Process -Id $taskHostPid -ErrorAction Stop
if ($taskLiveHost.Path -notlike "$taskRoot\target\*\light-browser.exe") { throw '日志中的 PID 不属于本项目的原型，停止测量。' }
$taskUiPid = [int]($taskEvents | Where-Object { $_.event -eq 'view_created' -and $_.data.role -eq 'Shell' } | Select-Object -Last 1).data.pid
$taskWebPid = [int]($taskEvents | Where-Object { $_.event -eq 'view_created' -and ($_.data.role -like 'Page(*)' -or $_.data.role -eq 'Left') } | Select-Object -Last 1).data.pid
$taskProcesses = @(Get-CimInstance Win32_Process -ErrorAction Stop | Select-Object ProcessId,ParentProcessId,Name)
$taskKnown = [System.Collections.Generic.HashSet[int]]::new()
$null = $taskKnown.Add($taskHostPid)
do {
    $taskAdded = $false
    foreach ($taskProcess in $taskProcesses) {
        if ($taskKnown.Contains([int]$taskProcess.ParentProcessId) -and $taskKnown.Add([int]$taskProcess.ProcessId)) { $taskAdded = $true }
    }
} while ($taskAdded)
function Get-TaskProcessGroup([int]$TaskPid) {
    $taskCursor = $TaskPid
    for ($taskDepth=0; $taskDepth -lt 12; $taskDepth++) {
        if ($taskCursor -eq $taskUiPid) { return 'ui' }
        if ($taskCursor -eq $taskWebPid) { return 'web' }
        $taskParent = $taskProcesses | Where-Object ProcessId -eq $taskCursor | Select-Object -First 1
        if (-not $taskParent) { break }
        $taskCursor = [int]$taskParent.ParentProcessId
    }
    return 'host'
}
$taskRows = @(foreach ($taskProcess in $taskProcesses) {
    if ($taskKnown.Contains([int]$taskProcess.ProcessId)) {
        $taskLive = Get-Process -Id $taskProcess.ProcessId -ErrorAction SilentlyContinue
        if ($taskLive) { [pscustomobject]@{ pid=$taskProcess.ProcessId; group=(Get-TaskProcessGroup $taskProcess.ProcessId); name=$taskProcess.Name; privateBytes=$taskLive.PrivateMemorySize64; workingSetBytes=$taskLive.WorkingSet64 } }
    }
})
$taskBuild = (Get-ItemProperty -LiteralPath 'HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion').CurrentBuildNumber
$taskReport = [pscustomobject]@{
    measuredAt=(Get-Date -Format o); windowsBuild=$taskBuild; runtime=$taskStart.data.runtime
    executable=$taskLiveHost.Path; executableBytes=(Get-Item -LiteralPath $taskLiveHost.Path).Length
    executableSha256=(Get-FileHash -LiteralPath $taskLiveHost.Path -Algorithm SHA256).Hash
    cpu=(Get-CimInstance Win32_Processor -ErrorAction Stop | Select-Object -First 1).Name
    ramGiB=[math]::Round((Get-CimInstance Win32_ComputerSystem -ErrorAction Stop).TotalPhysicalMemory / 1GB,2)
    uiPid=$taskUiPid; webPid=$taskWebPid
    startupSamples=@($taskEvents | Where-Object event -eq 'shell_interactive' | ForEach-Object { $_.data.elapsedMs })
    totalPrivateMiB=[math]::Round(($taskRows | Measure-Object privateBytes -Sum).Sum / 1MB, 2)
    totalWorkingSetMiB=[math]::Round(($taskRows | Measure-Object workingSetBytes -Sum).Sum / 1MB, 2)
    processes=$taskRows
    note='单次快照，不是稳定性能预算；工作集汇总包含共享页的重复计算。'
}
$taskJson = $taskReport | ConvertTo-Json -Depth 5
if ($OutputPath) { Set-Content -LiteralPath $OutputPath -Value $taskJson -Encoding UTF8 }
$taskJson
