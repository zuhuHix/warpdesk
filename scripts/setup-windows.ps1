#Requires -RunAsAdministrator
<#
.SYNOPSIS
    WarpDesk — 1-command Windows 10/11 Pro host setup for fast, secure RDP over Tailscale / LAN.
.DESCRIPTION
    1. Enables Windows Remote Desktop (TermService) with NLA enforced.
    2. Tunes GPU hardware AVC 4:4:4 encoding, WDDM, UDP+TCP multitransport, and ~60 FPS adaptive frame rate.
    3. Restricts Windows Firewall RDP rules strictly to Tailscale (100.64.0.0/10) and LocalSubnet.
    4. Prints your Tailscale IP and local username for WarpDesk's Linux installer.
#>

$ErrorActionPreference = 'Stop'

Write-Host "`n==> WarpDesk Windows Host Setup`n" -ForegroundColor Cyan

# 1. Verify Pro/Enterprise edition (Home edition does not include RDP server)
$edition = (Get-ItemProperty "HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion").EditionID
if ($edition -match 'Core|Home') {
    Write-Warning "Detected Windows edition '$edition'. Windows Remote Desktop Server requires Windows Pro, Enterprise, or Education."
}

# 2. Enable Remote Desktop + NLA
Write-Host "  [1/4] Enabling Remote Desktop + Network Level Authentication..." -ForegroundColor White
Set-ItemProperty -Path 'HKLM:\System\CurrentControlSet\Control\Terminal Server' -Name 'fDenyTSConnections' -Value 0 -Type DWord
Set-ItemProperty -Path 'HKLM:\System\CurrentControlSet\Control\Terminal Server\WinStations\RDP-Tcp' -Name 'UserAuthentication' -Value 1 -Type DWord
Set-Service -Name 'TermService' -StartupType Automatic
if ((Get-Service -Name 'TermService').Status -ne 'Running') {
    Start-Service -Name 'TermService'
}

# 3. AVC 4:4:4 + WDDM + stable TCP transport + ~60 FPS frame cap tuning
Write-Host "  [2/4] Tuning AVC 4:4:4, stable TCP transport, and 60 FPS cap..." -ForegroundColor White
$tsPolicy = 'HKLM:\SOFTWARE\Policies\Microsoft\Windows NT\Terminal Services'
if (-not (Test-Path $tsPolicy)) { New-Item -Path $tsPolicy -Force | Out-Null }

# Prefer AVC 4:4:4 (crisp text + smooth video).
# Keep AVCHardwareEncodePreferred=0 to avoid Intel Quick Sync MFT TDR (LiveKernelEvent 141) / TermService crashes on Windows 11 24H2 hybrid-GPU PCs.
Set-ItemProperty -Path $tsPolicy -Name 'AVC444ModePreferred'        -Value 1 -Type DWord
Set-ItemProperty -Path $tsPolicy -Name 'AVCHardwareEncodePreferred' -Value 0 -Type DWord
Set-ItemProperty -Path $tsPolicy -Name 'fEnableWddmDriver'          -Value 1 -Type DWord
# Use TCP transport (1 = TCP only) — avoids Windows 11 24H2 rdpcorets UDP stalls/crashes over Tailscale TUN
Set-ItemProperty -Path $tsPolicy -Name 'SelectTransport'            -Value 1 -Type DWord
# Allow clipboard redirection
Set-ItemProperty -Path $tsPolicy -Name 'fDisableClip'               -Value 0 -Type DWord

# Raise DWM RDP frame interval from default 33ms (30fps) to 15ms (~60fps)
$rdpTcp = 'HKLM:\SYSTEM\CurrentControlSet\Control\Terminal Server\WinStations'
Set-ItemProperty -Path $rdpTcp -Name 'DWMFRAMEINTERVAL' -Value 15 -Type DWord

# 4. Scoped Firewall rules (Tailscale CGNAT + LAN only — never exposed publicly)
Write-Host "  [3/4] Locking RDP firewall rules to Tailscale (100.64.0.0/10) + LAN..." -ForegroundColor White
# Disable broad default RDP rules if enabled, replace with strictly scoped rules
Get-NetFirewallRule -DisplayGroup 'Remote Desktop' -ErrorAction SilentlyContinue | Disable-NetFirewallRule -ErrorAction SilentlyContinue

$allowedAddresses = @('100.64.0.0/10', 'LocalSubnet')
foreach ($proto in @('TCP', 'UDP')) {
    $ruleName = "WarpDesk-RDP-Tailscale-LAN-$proto"
    if (Get-NetFirewallRule -Name $ruleName -ErrorAction SilentlyContinue) {
        Remove-NetFirewallRule -Name $ruleName
    }
    New-NetFirewallRule `
        -Name $ruleName `
        -DisplayName "WarpDesk RDP ($proto - Tailscale & LAN only)" `
        -Direction Inbound `
        -Action Allow `
        -Protocol $proto `
        -LocalPort 3389 `
        -RemoteAddress $allowedAddresses `
        -Profile Any | Out-Null
}

# 5. Summary for Linux installer
Write-Host "  [4/4] Done! Use these values in WarpDesk's Linux installer:`n" -ForegroundColor Green

$tsIp = $null
if (Get-Command tailscale -ErrorAction SilentlyContinue) {
    $tsIp = (tailscale ip -4 2>$null | Select-Object -First 1)
}
$lanIp = (Get-NetIPAddress -AddressFamily IPv4 | Where-Object { $_.InterfaceAlias -notmatch 'Loopback|Tailscale|vEthernet' -and $_.IPAddress -notlike '169.254.*' } | Select-Object -First 1 -ExpandProperty IPAddress)

Write-Host ("    Hostname:      {0}" -f $env:COMPUTERNAME)
Write-Host ("    Username:      {0}" -f $env:USERNAME)
if ($tsIp)  { Write-Host ("    Tailscale IP:  {0}" -f $tsIp) -ForegroundColor Cyan }
if ($lanIp) { Write-Host ("    LAN IP:        {0}" -f $lanIp) }
Write-Host "`n  Note: Windows RDP uses your local Windows password (not a Windows Hello-only PIN)." -ForegroundColor Yellow
Write-Host "  Reboot once if AVC 4:4:4 / 60 FPS tuning doesn't take effect immediately.`n" -ForegroundColor DarkGray
