# Tests the app with admin rights on a made-up program that leaves traces everywhere.
# Needs the test build, see e2e\build.ps1. Start it from a normal window: it asks for admin rights itself and writes e2e\admin.log.
param([switch]$Elevated)
$log = "$PSScriptRoot\admin.log"
if (-not $Elevated) {
    Remove-Item $log -ErrorAction SilentlyContinue
    $p = Start-Process powershell.exe -Verb RunAs -PassThru -WindowStyle Hidden -ArgumentList '-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', "`"$PSCommandPath`"", '-Elevated'
    # Not -Wait: that would also wait for everything the script started.
    if ($p) { $p.WaitForExit() }
    Get-Content $log; exit
}
Start-Transcript $log -Force | Out-Null
$name = 'Zorbex Admin Tool'; $svc = 'ZorbexAdminSvc'
$dir = "$env:ProgramFiles\$name"; $exe = "$dir\ZorbexAdminTool.exe"
$near = "$env:ProgramFiles\Zorbex Neighbour"; $nearExe = "$near\Neighbour.exe"
$id = '{6D809377-6AF0-444B-8957-A3773F0A0001}'; $nearId = '{6D809377-6AF0-444B-8957-A3773F0A0002}'
$sw = 'HKLM:\SOFTWARE'; $cv = "$sw\Microsoft\Windows\CurrentVersion"; $cls = "$sw\Classes"
$log32 = 'HKLM:\SYSTEM\CurrentControlSet\Services\EventLog\Application'

function Set-Key($path, $value, $valueName = '(default)') {
    if (-not (Test-Path -LiteralPath $path)) { New-Item -Path ($path -replace '\*', '`*') -Force | Out-Null }
    Set-ItemProperty -LiteralPath $path -Name $valueName -Value $value
}
# What the program leaves, as (what, how to see whether it is there)
$traces = [ordered]@{
    'Program Files folder'            = { Test-Path $dir }
    'ProgramData folder'              = { Test-Path "$env:ProgramData\$name" }
    'Registry: uninstall entry'       = { Test-Path "$cv\Uninstall\ZorbexAdminTool" }
    'Registry: own key (64-bit)'      = { Test-Path "$sw\Quux Admin Labs" }
    'Registry: own key (32-bit)'      = { Test-Path "$sw\WOW6432Node\Quux Admin Labs" }
    'Registry: starts with Windows'   = { (Get-Item "$cv\Run").GetValueNames() -contains 'ZorbexAdmin' }
    'Registry: App Paths'             = { Test-Path "$cv\App Paths\ZorbexAdminTool.exe" }
    'Registry: file type'             = { Test-Path "$cls\ZorbexAdminTool.doc" }
    'Registry: COM component'         = { Test-Path "$cls\CLSID\$id" }
    'Registry: right-click menu'      = { Test-Path "$cls\Directory\shell\ZorbexAdmin" }
    'Registry: right-click handler'   = { Test-Path -LiteralPath "$cls\*\shellex\ContextMenuHandlers\ZorbexAdmin" }
    'Registry: Default apps list'     = { (Get-Item "$sw\RegisteredApplications").GetValueNames() -contains 'Zorbex Admin Tool' }
    'Registry: event log source'      = { Test-Path "$log32\ZorbexAdminTool" }
    'Registry: tracing'               = { Test-Path "$sw\Microsoft\Tracing\ZorbexAdminTool_RASAPI32" }
    'Registry: installer folder list' = { (Get-Item "$cv\Installer\Folders").GetValueNames() -contains "$dir\" }
    'Service'                         = { [bool](Get-Service $svc -ErrorAction SilentlyContinue) }
    'Scheduled task'                  = { [bool](Get-ScheduledTask -TaskName 'ZorbexAdminTask' -ErrorAction SilentlyContinue) }
    'Firewall rule'                   = { [bool](Get-NetFirewallRule -Name 'ZorbexAdminRule' -ErrorAction SilentlyContinue) }
    'Firewall rule with [brackets]'   = { @((Get-Item 'HKLM:\SYSTEM\CurrentControlSet\Services\SharedAccess\Parameters\FirewallPolicy\FirewallRules').GetValueNames() -eq 'Zorbex[a]*Rule').Count -gt 0 }
}
$neighbours = [ordered]@{
    'Program Files folder' = { Test-Path $nearExe }
    'Uninstall entry'      = { Test-Path "$cv\Uninstall\ZorbexNeighbour" }
    'Starts with Windows'  = { (Get-Item "$cv\Run").GetValueNames() -contains 'ZorbexNeighbour' }
    'COM component'        = { Test-Path "$cls\CLSID\$nearId" }
    'Right-click menu'     = { Test-Path "$cls\Directory\shell\ZorbexNeighbour" }
    'Scheduled task'       = { [bool](Get-ScheduledTask -TaskName 'ZorbexNeighbourTask' -ErrorAction SilentlyContinue) }
    'Firewall rule'        = { [bool](Get-NetFirewallRule -Name 'Zorbexa-Rule' -ErrorAction SilentlyContinue) }
}
function Clear-Everything {
    Stop-Service $svc -Force -ErrorAction SilentlyContinue; sc.exe delete $svc | Out-Null
    'ZorbexAdminTask', 'ZorbexNeighbourTask' | ForEach-Object { Unregister-ScheduledTask -TaskName $_ -Confirm:$false -ErrorAction SilentlyContinue }
    'ZorbexAdminRule', 'Zorbexa-Rule', 'Zorbex`[a`]`*Rule' | ForEach-Object { Remove-NetFirewallRule -Name $_ -ErrorAction SilentlyContinue }
    foreach ($p in $dir, $near, "$env:ProgramData\$name", "$cv\Uninstall\ZorbexAdminTool", "$cv\Uninstall\ZorbexNeighbour", "$sw\Quux Admin Labs", "$sw\WOW6432Node\Quux Admin Labs",
        "$cv\App Paths\ZorbexAdminTool.exe", "$cls\ZorbexAdminTool.doc", "$cls\CLSID\$id", "$cls\CLSID\$nearId", "$cls\Directory\shell\ZorbexAdmin", "$cls\Directory\shell\ZorbexNeighbour",
        "$cls\*\shellex\ContextMenuHandlers\ZorbexAdmin", "$log32\ZorbexAdminTool", "$sw\Microsoft\Tracing\ZorbexAdminTool_RASAPI32") {
        if (Test-Path -LiteralPath $p) { Remove-Item -LiteralPath $p -Recurse -Force }
    }
    Remove-ItemProperty "$cv\Run" -Name 'ZorbexAdmin', 'ZorbexNeighbour' -ErrorAction SilentlyContinue
    Remove-ItemProperty "$sw\RegisteredApplications" -Name 'Zorbex Admin Tool' -ErrorAction SilentlyContinue
    Remove-ItemProperty "$cv\Installer\Folders" -Name "$dir\" -ErrorAction SilentlyContinue
}

try {
    Clear-Everything
    $ErrorActionPreference = 'Stop'
    New-Item -ItemType Directory $dir, $near, "$env:ProgramData\$name" | Out-Null
    & "$env:WINDIR\Microsoft.NET\Framework64\v4.0.30319\csc.exe" /nologo /out:"$exe" /r:System.ServiceProcess.dll "$PSScriptRoot\service.cs"
    Copy-Item "$env:WINDIR\System32\where.exe" $nearExe
    Set-Content "$env:ProgramData\$name\data.txt" 'x'
    # Like many real uninstallers: takes itself off the list and leaves the rest.
    Set-Content "$dir\uninstall.cmd" "@echo off`r`nreg delete `"HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\ZorbexAdminTool`" /f >nul`r`n"
    foreach ($p in @("$cv\Uninstall\ZorbexAdminTool", $name, $dir, "`"$dir\uninstall.cmd`""), @("$cv\Uninstall\ZorbexNeighbour", 'Zorbex Neighbour', $near, "`"$nearExe`"")) {
        Set-Key $p[0] $p[1] DisplayName; Set-Key $p[0] 'Quux Admin Labs' Publisher; Set-Key $p[0] $p[2] InstallLocation; Set-Key $p[0] $p[3] UninstallString
    }
    foreach ($r in $sw, "$sw\WOW6432Node") { Set-Key "$r\Quux Admin Labs\$name" '1' setting }
    Set-Key "$sw\Quux Admin Labs\$name\Capabilities" $name ApplicationName
    Set-Key "$cv\Run" "`"$exe`" /tray" ZorbexAdmin; Set-Key "$cv\Run" "`"$nearExe`"" ZorbexNeighbour
    Set-Key "$cv\App Paths\ZorbexAdminTool.exe" $exe
    Set-Key "$cls\ZorbexAdminTool.doc\shell\open\command" "`"$exe`" `"%1`""
    Set-Key "$cls\CLSID\$id\InprocServer32" "$dir\shell.dll"; Set-Key "$cls\CLSID\$nearId\InprocServer32" "$near\shell.dll"
    Set-Key "$cls\Directory\shell\ZorbexAdmin\command" "`"$exe`" `"%1`""; Set-Key "$cls\Directory\shell\ZorbexNeighbour\command" "`"$nearExe`" `"%1`""
    [Microsoft.Win32.Registry]::SetValue('HKEY_LOCAL_MACHINE\SOFTWARE\Classes\*\shellex\ContextMenuHandlers\ZorbexAdmin', '', $id)
    Set-Key "$sw\RegisteredApplications" "Software\Quux Admin Labs\$name\Capabilities" $name
    Set-Key "$log32\ZorbexAdminTool" $exe EventMessageFile
    New-Item "$sw\Microsoft\Tracing\ZorbexAdminTool_RASAPI32" -Force | Out-Null
    Set-Key "$cv\Installer\Folders" '' "$dir\"
    New-Service -Name $svc -BinaryPathName "`"$exe`"" -DisplayName 'Zorbex Admin Service' | Out-Null; Start-Service $svc
    Register-ScheduledTask -TaskName 'ZorbexAdminTask' -TaskPath '\Quux\' -Action (New-ScheduledTaskAction -Execute $exe) -Trigger (New-ScheduledTaskTrigger -Once -At '2030-01-01') | Out-Null
    Register-ScheduledTask -TaskName 'ZorbexNeighbourTask' -TaskPath '\Quux\' -Action (New-ScheduledTaskAction -Execute $nearExe) -Trigger (New-ScheduledTaskTrigger -Once -At '2030-01-01') | Out-Null
    foreach ($r in @('ZorbexAdminRule', $exe), @('Zorbex[a]*Rule', $exe), @('Zorbexa-Rule', $nearExe)) { New-NetFirewallRule -Name $r[0] -DisplayName "Zorbex test $($r[0])" -Program $r[1] -Action Block | Out-Null }
    $ErrorActionPreference = 'Continue'

    if (Test-Path "$PSScriptRoot\speed.exe") { & "$PSScriptRoot\speed.exe" real_speed --ignored --nocapture 2>&1 | ForEach-Object { "$_" } | Select-String 'SPEED|panicked' | ForEach-Object { $_.Line } }
    $before = @{}; foreach ($k in $traces.Keys) { $before[$k] = & $traces[$k] }
    "service is $((Get-Service $svc).Status)"
    # The test build runs with the rights of whoever starts it, so with admin rights here.
    $app = Start-Process "$PSScriptRoot\..\src-tauri\target\debug\cleansweep.exe" -PassThru
    & node "$PSScriptRoot\admin.mjs" 2>&1 | ForEach-Object { "$_" }
    $code = $LASTEXITCODE
    Stop-Process -Id $app.Id -ErrorAction SilentlyContinue

    '=== what the program left      before  after'
    $bad = 0
    foreach ($k in $traces.Keys) {
        $after = & $traces[$k]
        $ok = $before[$k] -and -not $after; if (-not $ok) { $bad++ }
        '{0,-34} {1,-6} {2,-6} {3}' -f $k, $before[$k], $after, $(if ($ok) { 'cleaned' } else { 'PROBLEM' })
    }
    '=== the neighbour, which has to stay'
    foreach ($k in $neighbours.Keys) { $there = & $neighbours[$k]; if (-not $there) { $bad++ }; '{0,-34} {1}' -f $k, $(if ($there) { 'still there' } else { 'PROBLEM' }) }

    '=== putting the registry backup back'
    $b = Get-ChildItem "$env:LOCALAPPDATA\CleanSweep\Backups" -Directory | Where-Object Name -like "*$name*" | Sort-Object LastWriteTime | Select-Object -Last 1
    if (-not $b -or $b.LastWriteTime -lt (Get-Date).AddMinutes(-5)) { throw 'no backup from this run' }
    "$(@(Get-ChildItem -LiteralPath $b.FullName).Count) files in $($b.Name)"
    Get-ChildItem -LiteralPath $b.FullName -Filter *.reg | ForEach-Object { reg.exe import $_.FullName 2>&1 | Out-Null; if ($LASTEXITCODE) { $bad++; "PROBLEM importing $($_.Name)" } }
    foreach ($k in 'Registry: own key (64-bit)', 'Registry: own key (32-bit)', 'Registry: starts with Windows', 'Registry: App Paths', 'Registry: COM component', 'Registry: right-click menu', 'Registry: right-click handler', 'Registry: event log source') {
        $back = & $traces[$k]; if (-not $back) { $bad++ }; '{0,-34} {1}' -f $k, $(if ($back) { 'restored' } else { 'PROBLEM' })
    }
    '=== the real release build'
    $rel = Start-Process "$PSScriptRoot\..\src-tauri\target\release\cleansweep.exe" -PassThru
    for ($i = 0; $i -lt 40 -and -not $rel.MainWindowTitle; $i++) { Start-Sleep -Milliseconds 250; $rel.Refresh() }
    $open = $rel.MainWindowTitle -eq 'CleanSweep' -and $rel.Responding; if (-not $open) { $bad++ }
    "opens with admin rights: $open"
    Stop-Process -Id $rel.Id -ErrorAction SilentlyContinue
    "ADMIN TEST: $bad problems, window test exit $code"
} catch { "ADMIN TEST STOPPED: $_ at $($_.InvocationInfo.ScriptLineNumber)" }
finally { $ErrorActionPreference = 'Continue'; Clear-Everything; "left of the test itself: $(@($traces.Keys | Where-Object { & $traces[$_] }).Count + @($neighbours.Keys | Where-Object { & $neighbours[$_] }).Count)"; Stop-Transcript | Out-Null }
