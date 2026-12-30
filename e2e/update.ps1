# Tests the Update button for real: put an older release in e2e\update-test\CleanSweep.exe, it has to replace itself with the newest one.
# Started without admin rights, so nothing has to be confirmed and the debugging port works.
$dir = "$PSScriptRoot\update-test"; $exe = "$dir\CleanSweep.exe"; $log = "$dir\update.log"
$env:__COMPAT_LAYER = 'RunAsInvoker'
$env:WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS = '--remote-debugging-port=9333'
$mine = { Get-Process CleanSweep -ErrorAction SilentlyContinue | Where-Object Path -eq $exe }
& {
    "before: $((Get-Item $exe).VersionInfo.ProductVersion), $((Get-FileHash $exe).Hash.ToLower())"
    $old = Start-Process $exe -PassThru
    node "$PSScriptRoot\update.mjs" click 2>&1 | ForEach-Object { "$_" } | Select-String '^ok|^FAIL|Error:' | ForEach-Object Line
    $old.WaitForExit(600000) | Out-Null
    "old version closed: $($old.HasExited)"
    for ($i = 0; $i -lt 40 -and -not (& $mine); $i++) { Start-Sleep -Milliseconds 250 }
    "new version started by itself: $([bool](& $mine))"
    node "$PSScriptRoot\update.mjs" check 2>&1 | ForEach-Object { "$_" } | Select-String '^ok|^FAIL|Error:' | ForEach-Object Line
    Start-Sleep 3
    "after: $((Get-Item $exe).VersionInfo.ProductVersion), $((Get-FileHash $exe).Hash.ToLower())"
    "files: $((Get-ChildItem $dir).Name -join ', ')"
    & $mine | Stop-Process
    'UPDATE TEST DONE'
} | Tee-Object $log
