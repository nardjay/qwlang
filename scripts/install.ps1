# Installs the QW compiler (qw.exe) into %USERPROFILE%\.cargo\bin and checks it.
# Usage (from the repo root):  powershell -ExecutionPolicy Bypass -File scripts\install.ps1
$ErrorActionPreference = "Stop"
$repo = Split-Path -Parent $PSScriptRoot
Set-Location $repo

if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) {
    Write-Host "Rust is not installed. Get it from https://rustup.rs then run this again." -ForegroundColor Red
    exit 1
}

Write-Host "Building and installing qw from $repo ..."
cargo install --path . --force
if ($LASTEXITCODE -ne 0) { Write-Host "cargo install failed." -ForegroundColor Red; exit 1 }

$bin = Join-Path $env:USERPROFILE ".cargo\bin"
if (($env:Path -split ';') -notcontains $bin) {
    Write-Host "Note: $bin is not on PATH. Add it, then open a new terminal." -ForegroundColor Yellow
}

& (Join-Path $bin "qw.exe") version
Write-Host "Installed. Try: qw run examples\quickstart.qw" -ForegroundColor Green
