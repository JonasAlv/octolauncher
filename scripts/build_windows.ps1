$ErrorActionPreference = "Stop"

$RootDir = Split-Path -Parent (Split-Path -Parent $MyInvocation.MyCommand.Path)
Set-Location $RootDir

$VersionLine = Select-String -Path "Cargo.toml" -Pattern '^version\s*=\s*"([^"]+)"' | Select-Object -First 1
if (-not $VersionLine) {
    throw "Could not read version from Cargo.toml"
}
$Version = $VersionLine.Matches[0].Groups[1].Value

$Arch = switch ($env:PROCESSOR_ARCHITECTURE) {
    "ARM64" { "aarch64" }
    default { "x86_64" }
}
$DistSubdir = switch ($Arch) {
    "aarch64" { "windows_arm64" }
    default { "windows_x64" }
}

$OutDir = Join-Path (Join-Path $RootDir "dist") $DistSubdir
New-Item -ItemType Directory -Force -Path $OutDir | Out-Null

Write-Host "Building octolauncher v$Version ($Arch)..."
cargo build --release --locked
if ($LASTEXITCODE -ne 0) {
    throw "cargo build failed with exit code $LASTEXITCODE"
}

$SrcExe = Join-Path $RootDir "target\release\octolauncher.exe"
$OutName = "octolauncher-$Version-$Arch.exe"
$OutExe = Join-Path $OutDir $OutName

Copy-Item -Path $SrcExe -Destination $OutExe -Force

$Hash = (Get-FileHash -Path $OutExe -Algorithm SHA256).Hash.ToLowerInvariant()
Set-Content -Path "$OutExe.sha256" -Value "$Hash  $OutName" -NoNewline

Write-Host "Built: $OutExe"
