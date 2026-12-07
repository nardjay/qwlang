# Removes the QW compiler (qw.exe) and, optionally, the VS Code extension.
# Usage:  powershell -ExecutionPolicy Bypass -File scripts\uninstall.ps1 [-KeepExtension]
param([switch]$KeepExtension)
$ErrorActionPreference = "Continue"

$bin = Join-Path $env:USERPROFILE ".cargo\bin\qw.exe"
if (Test-Path $bin) {
    Remove-Item $bin -Force
    Write-Host "Removed $bin"
} else {
    Write-Host "No qw.exe in .cargo\bin (already removed?)"
}
Remove-Item ($bin -replace '\.exe$', '.old') -Force -ErrorAction SilentlyContinue

if (-not $KeepExtension -and (Get-Command code -ErrorAction SilentlyContinue)) {
    code --uninstall-extension qw.qw-language | Out-Null
    Write-Host "Removed VS Code extension qw.qw-language (reload VS Code)"
}

Write-Host "Done. Your .qw files and the source repo were not touched."
Write-Host "If 'qw' still runs after this, another copy is on PATH:" -ForegroundColor Yellow
Get-Command qw -All -ErrorAction SilentlyContinue | ForEach-Object { Write-Host "  $($_.Source)" }
