# Puts a made-up program on this PC (current user only) for the end-to-end test. -Remove takes it away again.
param([switch]$Remove)
$ErrorActionPreference = 'Stop'
$name = 'Zorbex Test Tool'
$dir = "$env:LOCALAPPDATA\Programs\$name"
$sw = 'HKCU:\Software'
$un = "$sw\Microsoft\Windows\CurrentVersion\Uninstall\ZorbexTestTool"
$run = "$sw\Microsoft\Windows\CurrentVersion\Run"
$made = $dir, "$env:APPDATA\$name", "$env:APPDATA\$name Pro", "$env:LOCALAPPDATA\Quux Test Labs", "$([Environment]::GetFolderPath('Desktop'))\$name.lnk", "$env:USERPROFILE\My Zorbex Files", "$([Environment]::GetFolderPath('MyDocuments'))\$name"

if ($Remove) {
    foreach ($p in $made) { if (Test-Path -LiteralPath $p) { Remove-Item -LiteralPath $p -Recurse -Force; "removed $p" } }
    foreach ($k in $un, "$sw\Quux Test Labs") { if (Test-Path $k) { Remove-Item $k -Recurse; "removed $k" } }
    Remove-ItemProperty $run -Name 'ZorbexTest', 'ZorbexNeighbour' -ErrorAction SilentlyContinue
    # The folder the disk map test puts on a drive.
    foreach ($d in Get-PSDrive -PSProvider FileSystem) { foreach ($n in 'Zorbex Map Test', 'Zorbex Map Test 2') { $p = Join-Path $d.Root $n; if (Test-Path -LiteralPath $p) { Remove-Item -LiteralPath $p -Recurse -Force; "removed $p" } } }
    'E2E CLEAN'; exit
}
function New-File($p) { New-Item -ItemType Directory -Force (Split-Path $p) | Out-Null; Set-Content -LiteralPath $p 'test' }
New-File "$dir\readme.txt"
Copy-Item "$env:WINDIR\System32\where.exe" "$dir\ZorbexTestTool.exe"
New-File "$env:APPDATA\$name\settings.json"
New-File "$env:APPDATA\$name Pro\settings.json"
New-File "$env:LOCALAPPDATA\Quux Test Labs\$name\cache\a.bin"
New-File "$env:LOCALAPPDATA\Quux Test Labs\$name\Saves\slot1.sav"
New-File "$env:USERPROFILE\My Zorbex Files\one\drawing.zorbextesttool_pro"
# An empty folder, as many programs leave them in Documents.
New-Item -ItemType Directory -Force "$([Environment]::GetFolderPath('MyDocuments'))\$name\Presets" | Out-Null
# Leaves readme.txt behind, like many real uninstallers do.
Set-Content "$dir\uninstall me.cmd" "@echo off`r`nreg delete HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\ZorbexTestTool /f >nul`r`ndel `"%~dp0ZorbexTestTool.exe`"`r`n"
$k = New-Item $un -Force
foreach ($v in @{ DisplayName = "$name 1.2.3"; Publisher = 'Quux Test Labs'; DisplayVersion = '1.2.3'; InstallLocation = "$dir\"; UninstallString = "`"$dir\uninstall me.cmd`"" }.GetEnumerator()) { Set-ItemProperty $un $v.Key $v.Value }
New-Item "$sw\Quux Test Labs\$name" -Force | Set-ItemProperty -Name setting -Value 1
Set-ItemProperty $run 'ZorbexTest' "`"$dir\ZorbexTestTool.exe`" /tray"
Set-ItemProperty $run 'ZorbexNeighbour' "`"$dir Two\x.exe`""
$s = (New-Object -ComObject WScript.Shell).CreateShortcut($made[4]); $s.TargetPath = "$dir\ZorbexTestTool.exe"; $s.Save()
'E2E READY'
