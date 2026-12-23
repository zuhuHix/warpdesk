<#
.SYNOPSIS
    WarpDesk — clean Windows client uninstaller.
#>
$ErrorActionPreference = 'SilentlyContinue'

Write-Host "Stopping WarpDesk daemon..."
Get-Process -Name "warpdesk" | Stop-Process -Force

$installRoot = Join-Path $env:LOCALAPPDATA "WarpDesk"
$startupLnk  = Join-Path $env:APPDATA "Microsoft\Windows\Start Menu\Programs\Startup\WarpDesk.lnk"

Remove-Item -Path $startupLnk -Force
Remove-Item -Path $installRoot -Recurse -Force

Write-Host "Removed WarpDesk binary and Startup shortcut."
Write-Host "Your config ($env:APPDATA\WarpDesk\warpdesk.conf) was preserved; delete it manually if desired."
