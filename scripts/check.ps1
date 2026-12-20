$ErrorActionPreference = "Stop"

$RootDir = Split-Path -Parent (Split-Path -Parent $MyInvocation.MyCommand.Path)
Set-Location $RootDir

cargo fmt --check
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

cargo clippy --locked --all-targets -- -D warnings
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

cargo test --locked
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

$UiMatches = Get-ChildItem -Path "src\core", "src\platform" -Recurse -Filter "*.rs" |
    Select-String -Pattern "\b(egui|eframe)\b"
if ($UiMatches) {
    Write-Error "ERROR: UI crate reference (egui/eframe) found in UI-free backend (src/core or src/platform):"
    $UiMatches | ForEach-Object { Write-Host "$($_.Path):$($_.LineNumber):$($_.Line)" }
    exit 1
}

Write-Host "All checks passed."
