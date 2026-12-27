# End-to-end test. Needs the test build, see e2e\build.ps1.
$exe = "$PSScriptRoot\..\src-tauri\target\debug\cleansweep.exe"
& "$PSScriptRoot\setup.ps1"
$env:CLEANSWEEP_TEST_FOLDER = "$env:USERPROFILE\My Zorbex Files"
$app = Start-Process $exe -PassThru
node "$PSScriptRoot\run.mjs" 2>&1 | ForEach-Object { "$_" } | Tee-Object "$PSScriptRoot\run.log"
$code = $LASTEXITCODE
Stop-Process -Id $app.Id -ErrorAction SilentlyContinue
"--- left on disk after the test"
foreach ($p in "$env:LOCALAPPDATA\Programs\Zorbex Test Tool", "$env:APPDATA\Zorbex Test Tool", "$env:APPDATA\Zorbex Test Tool Pro\settings.json", "$env:LOCALAPPDATA\Quux Test Labs\Zorbex Test Tool\cache", "$env:LOCALAPPDATA\Quux Test Labs\Zorbex Test Tool\Saves\slot1.sav", 'HKCU:\Software\Quux Test Labs', "$env:USERPROFILE\My Zorbex Files") { "$(Test-Path -LiteralPath $p)  $p" }
"Run entries: $((Get-Item 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run').GetValueNames() -match 'Zorbex' -join ', ')"
Get-ChildItem "$env:LOCALAPPDATA\CleanSweep\Backups" -Recurse -File | Where-Object LastWriteTime -gt (Get-Date).AddMinutes(-3) | ForEach-Object { "backup: $($_.FullName)" }
& "$PSScriptRoot\setup.ps1" -Remove
"E2E EXIT $code" | Tee-Object "$PSScriptRoot\run.log" -Append
