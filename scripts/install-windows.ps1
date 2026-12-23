<#
.SYNOPSIS
    WarpDesk — 1-command interactive Windows client installer (Windows -> Windows RDP).
.DESCRIPTION
    1. Downloads the prebuilt warpdesk.exe from GitHub Releases (zero Rust install required),
       or compiles from source if cargo is installed and no release binary is reachable.
    2. Runs a 4-question interactive setup (auto-detecting Tailscale Windows peers).
    3. Optionally saves your remote Windows password DPAPI-encrypted in Windows Credential Manager (cmdkey).
    4. Adds warpdesk.exe to user PATH, installs a login Startup shortcut, and starts the background tray daemon.
.EXAMPLE
    irm https://raw.githubusercontent.com/zuhuHix/warpdesk/main/scripts/install-windows.ps1 | iex
#>

$ErrorActionPreference = 'Stop'

$Repo       = "zuhuHix/warpdesk"
$InstallDir = Join-Path $env:LOCALAPPDATA "WarpDesk\bin"
$ExePath    = Join-Path $InstallDir "warpdesk.exe"
$ConfigDir  = Join-Path $env:APPDATA "WarpDesk"
$ConfigPath = Join-Path $ConfigDir "warpdesk.conf"
$StartupLnk = Join-Path $env:APPDATA "Microsoft\Windows\Start Menu\Programs\Startup\WarpDesk.lnk"

function Prompt-Val([string]$Label, [string]$Default) {
    if ($Default) {
        $v = Read-Host "  $Label [$Default]"
        if ([string]::IsNullOrWhiteSpace($v)) { return $Default }
        return $v.Trim()
    } else {
        return (Read-Host "  $Label").Trim()
    }
}

Write-Host "`n  WarpDesk — Instant, borderless Windows -> Windows RDP switcher`n" -ForegroundColor Cyan

New-Item -ItemType Directory -Path $InstallDir -Force | Out-Null
New-Item -ItemType Directory -Path $ConfigDir  -Force | Out-Null

# Stop existing daemon before replacing binary
Get-Process -Name "warpdesk" -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
Start-Sleep -Milliseconds 250

# 1. Obtain warpdesk.exe (prebuilt GitHub Release first -> fallback to local cargo build)
Write-Host "==> Installing warpdesk.exe..." -ForegroundColor Cyan
$downloaded = $false
try {
    $release = Invoke-RestMethod -Uri "https://api.github.com/repos/$Repo/releases/latest" -Headers @{ "User-Agent" = "WarpDesk-Installer" } -TimeoutSec 10
    $asset = $release.assets | Where-Object { $_.name -eq "warpdesk-windows-x86_64.exe" } | Select-Object -First 1
    if ($asset) {
        Invoke-WebRequest -Uri $asset.browser_download_url -OutFile $ExePath -UseBasicParsing
        Write-Host "  ✓ Downloaded prebuilt warpdesk.exe ($($release.tag_name))" -ForegroundColor Green
        $downloaded = $true
    }
} catch {
    Write-Host "  ! Could not download prebuilt binary, checking local Rust toolchain..." -ForegroundColor Yellow
}

if (-not $downloaded) {
    if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) {
        Write-Error "No prebuilt release found and Rust (cargo) is not installed. Install Rust from https://rustup.rs and re-run."
        exit 1
    }
    $srcDir = Join-Path $env:LOCALAPPDATA "WarpDesk\src"
    if (Test-Path (Join-Path $srcDir ".git")) {
        git -C $srcDir pull --ff-only
    } else {
        git clone --depth 1 "https://github.com/$Repo.git" $srcDir
    }
    Push-Location $srcDir
    cargo build --release
    Copy-Item -Path (Join-Path $srcDir "target\release\warpdesk.exe") -Destination $ExePath -Force
    Pop-Location
    Write-Host "  ✓ Built warpdesk.exe from source" -ForegroundColor Green
}

# Add InstallDir to user PATH if missing
$userPath = [Environment]::GetEnvironmentVariable("Path", "User")
if (-not $userPath -or ($userPath -split ';' | Where-Object { $_ -ieq $InstallDir }).Count -eq 0) {
    $newPath = if ($userPath) { "$userPath;$InstallDir" } else { $InstallDir }
    [Environment]::SetEnvironmentVariable("Path", $newPath, "User")
    $env:Path = "$env:Path;$InstallDir"
    Write-Host "  ✓ Added $InstallDir to user PATH" -ForegroundColor Green
}

# 2. Interactive config
$writeCfg = $true
if (Test-Path $ConfigPath) {
    $keep = Prompt-Val "Config already exists at $ConfigPath. Keep existing? (Y/n)" "Y"
    if ($keep -match '^[Yy]') { $writeCfg = $false }
}

$targetName = "workstation"
$hotkey = "h"

if ($writeCfg) {
    Write-Host "`n==> Quick setup (4 questions)..." -ForegroundColor Cyan
    if (Get-Command tailscale -ErrorAction SilentlyContinue) {
        $tsPeers = tailscale status 2>$null | Where-Object { $_ -match '\bwindows\b' }
        if ($tsPeers) {
            Write-Host "  Detected Tailscale Windows PCs:" -ForegroundColor DarkGray
            $tsPeers | ForEach-Object { Write-Host "    $_" -ForegroundColor DarkGray }
        }
    }

    $targetName = (Prompt-Val "Short target name (lowercase, no spaces)" "workstation").ToLower() -replace '[^a-z0-9_-]', ''
    if (-not $targetName) { $targetName = "workstation" }
    $hostIp  = Prompt-Val "Remote Windows Tailscale or LAN IP (e.g. 100.64.0.10)" ""
    $rdpUser = Prompt-Val "Remote Windows username" $env:USERNAME
    $hotkey  = ((Prompt-Val "Shortcut letter for Win+Shift+<key>" "h").ToLower()).Substring(0, 1)

    @"
# WarpDesk configuration (%APPDATA%\WarpDesk\warpdesk.conf)
[general]
auto_warm = false

[$targetName]
protocol = rdp
host_ip = $hostIp
host_name = $targetName
rdp_user = $rdpUser
rdp_domain = .
rdp_mode = auto
hotkey = $hotkey
"@ | Set-Content -Path $ConfigPath -Encoding UTF8
    Write-Host "  ✓ Wrote $ConfigPath" -ForegroundColor Green

    # Optional: store password DPAPI-encrypted in Windows Credential Manager for 0-prompt login
    if ($hostIp) {
        $savePw = Prompt-Val "Save remote password in Windows Credential Manager now for instant 0-prompt login? (Y/n)" "Y"
        if ($savePw -match '^[Yy]') {
            $sec = Read-Host "  Remote Windows password for $rdpUser@$hostIp" -AsSecureString
            $bstr = [System.Runtime.InteropServices.Marshal]::SecureStringToBSTR($sec)
            try {
                $plain = [System.Runtime.InteropServices.Marshal]::PtrToStringAuto($bstr)
                if ($plain) {
                    & cmdkey.exe "/generic:TERMSRV/$hostIp" "/user:.\$rdpUser" "/pass:$plain" | Out-Null
                    Write-Host "  ✓ Saved encrypted credential in Windows Credential Manager (TERMSRV/$hostIp)" -ForegroundColor Green
                }
            } finally {
                [System.Runtime.InteropServices.Marshal]::ZeroFreeBSTR($bstr)
            }
        }
    }
}

# 3. Auto-start at logon (Startup shortcut)
Write-Host "`n==> Enabling auto-start and launching WarpDesk tray daemon..." -ForegroundColor Cyan
$ws = New-Object -ComObject WScript.Shell
$sc = $ws.CreateShortcut($StartupLnk)
$sc.TargetPath = $ExePath
$sc.Arguments = "daemon"
$sc.WorkingDirectory = $InstallDir
$sc.WindowStyle = 7
$sc.Description = "WarpDesk Instant Remote Desktop Switcher"
$sc.Save()
Write-Host "  ✓ Installed Startup shortcut ($StartupLnk)" -ForegroundColor Green

Start-Process -FilePath $ExePath -ArgumentList "daemon" -WindowStyle Hidden
Start-Sleep -Milliseconds 600

Write-Host "`n==> Running quick network probe..." -ForegroundColor Cyan
& $ExePath netcheck

Write-Host "`nDone! Press Win+Shift+$($hotkey.ToUpper()) to jump into $targetName, and Ctrl+Alt+Shift+Q (or Win+Shift+L) to snap back." -ForegroundColor Green
Write-Host "Right-click the WarpDesk tray icon anytime to switch Smooth / Bad Wi-Fi / Auto.`n" -ForegroundColor DarkGray
