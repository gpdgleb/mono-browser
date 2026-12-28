# Count only the Mono process and WebView2 processes using its profile.
$ErrorActionPreference = 'Stop'
$processes = Get-CimInstance Win32_Process -Filter "Name = 'msedgewebview2.exe' OR Name = 'Mono.exe'" |
    Where-Object {
        ($_.Name -eq 'Mono.exe' -and $_.ExecutablePath -like "$PSScriptRoot\*") -or
        ($_.Name -eq 'msedgewebview2.exe' -and $_.CommandLine -like "*\MonoBrowser\WebView*")
    }
if (!$processes) { throw 'Start Mono first' }
$rows = Get-CimInstance Win32_PerfFormattedData_PerfProc_Process |
    Where-Object IDProcess -in $processes.ProcessId
$rows | Select-Object Name,IDProcess,@{Name='PrivateWorkingSetMiB';Expression={[math]::Round($_.WorkingSetPrivate/1MB,1)}} | Format-Table
$total = ($rows | Measure-Object WorkingSetPrivate -Sum).Sum
Write-Host "Private working set total = $([math]::Round($total/1MB,1)) MiB"
