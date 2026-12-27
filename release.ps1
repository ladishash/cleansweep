# Builds the CleanSweep.exe to hand out. The compiler writes source paths into the file, so the ones with your user name are replaced.
Set-Location $PSScriptRoot
Remove-Item Env:CLEANSWEEP_NO_ADMIN -ErrorAction SilentlyContinue
$env:RUSTFLAGS = "--remap-path-prefix=$env:USERPROFILE=~"
npx tauri build --no-bundle
if ($LASTEXITCODE) { exit 1 }
$exe = 'src-tauri\target\release\cleansweep.exe'
if ([Text.Encoding]::GetEncoding(28591).GetString([IO.File]::ReadAllBytes((Resolve-Path $exe))) -match [regex]::Escape((Split-Path $env:USERPROFILE -Leaf))) { 'WARNING: your user name is still in the file' }
Copy-Item $exe CleanSweep.exe -ErrorAction SilentlyContinue
if (-not $?) { Copy-Item $exe CleanSweep-new.exe; 'CleanSweep is open, so this is CleanSweep-new.exe' }
"SHA-256: $((Get-FileHash $exe).Hash.ToLower())"
