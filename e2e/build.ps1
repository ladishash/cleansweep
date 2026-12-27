# Builds the test version: no admin prompt, and its window can be steered by the tests. Never hand this one out.
$env:CLEANSWEEP_NO_ADMIN = 1
Set-Location "$PSScriptRoot\.."
npx tauri build --debug --no-bundle --config e2e/test.conf.json
