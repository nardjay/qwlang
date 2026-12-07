# Installs the QW compiler (qw.exe) into %USERPROFILE%\.cargo\bin and checks it.
# Usage (from the repo root):
#   powershell -ExecutionPolicy Bypass -File scripts\install.ps1            # downloads the release binary
#   powershell -ExecutionPolicy Bypass -File scripts\install.ps1 -FromSource # builds with Rust/cargo
# The release download needs no Rust. Building from source needs Rust (https://rustup.rs).
param([switch]$FromSource)

$ErrorActionPreference = "Stop"
$repo = Split-Path -Parent $PSScriptRoot
Set-Location $repo

$bin = Join-Path $env:USERPROFILE ".cargo\bin"
New-Item -ItemType Directory -Force -Path $bin | Out-Null
$target = Join-Path $bin "qw.exe"

# Stop a running qw.exe so Windows lets us replace it.
Get-Process -Name qw -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue

$installed = $false
if (-not $FromSource) {
    try {
        Write-Host "Looking for a prebuilt qw.exe on GitHub ..."
        $rel = Invoke-RestMethod -Uri "https://api.github.com/repos/nardjay/qwlang/releases/latest" -Headers @{ "User-Agent" = "qw-install" }
        $asset = $rel.assets | Where-Object { $_.name -like "qw-*-windows-x64.zip" } | Select-Object -First 1
        if ($null -eq $asset) { throw "release $($rel.tag_name) has no Windows binary" }
        $tmp = Join-Path $env:TEMP ("qw-install-" + [guid]::NewGuid().ToString("N"))
        New-Item -ItemType Directory -Force -Path $tmp | Out-Null
        $zip = Join-Path $tmp $asset.name
        Write-Host "Downloading $($asset.name) ($($rel.tag_name)) ..."
        Invoke-WebRequest -Uri $asset.browser_download_url -OutFile $zip -UseBasicParsing
        Expand-Archive -Path $zip -DestinationPath $tmp -Force
        $exe = Get-ChildItem -Path $tmp -Filter qw.exe -Recurse | Select-Object -First 1
        if ($null -eq $exe) { throw "qw.exe not found in $($asset.name)" }
        Copy-Item -Path $exe.FullName -Destination $target -Force
        Remove-Item -Recurse -Force $tmp
        $installed = $true
    } catch {
        Write-Host "Download failed: $($_.Exception.Message)" -ForegroundColor Yellow
        Write-Host "Falling back to building from source." -ForegroundColor Yellow
    }
}

if (-not $installed) {
    if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) {
        Write-Host "No prebuilt binary and Rust is not installed. Get Rust from https://rustup.rs and run this again." -ForegroundColor Red
        exit 1
    }
    Write-Host "Building and installing qw from $repo ..."
    cargo install --path . --force
    if ($LASTEXITCODE -ne 0) { Write-Host "cargo install failed." -ForegroundColor Red; exit 1 }
}

if (($env:Path -split ';') -notcontains $bin) {
    Write-Host "Note: $bin is not on PATH. Add it, then open a new terminal." -ForegroundColor Yellow
}

& $target version
Write-Host "Installed. Try: qw run examples\quickstart.qw" -ForegroundColor Green
