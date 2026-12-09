<#
.SYNOPSIS
    Silently uninstalls the Inno Setup install of Blockwork.

.DESCRIPTION
    Used by `just uninstall` and `just replace` on Windows. The AppId is the
    one in installer/blockwork.iss, so this finds either a per-user or a
    machine-wide install without needing an elevation prompt.
#>
$ErrorActionPreference = "Stop"

$appId = "{0F7D9CCE-3F15-4AE6-B10B-209D104AC2CC}_is1"
$keyPaths = @(
  "HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\$appId"
  "HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\$appId"
  "HKLM:\SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall\$appId"
)

$uninstaller = $null
foreach ($key in $keyPaths) {
    if (-not (Test-Path -LiteralPath $key)) { continue }

    $command = (Get-ItemProperty -LiteralPath $key -ErrorAction SilentlyContinue).UninstallString
    if (-not $command) { continue }

    $candidate = if ($command -match '^"([^"]+)"') {
        $Matches[1]
    } else {
        ($command -split " ")[0]
    }
    # Keep looking if this hive's uninstaller is gone (stale entry); a
    # per-user and a machine-wide install can coexist in different hives.
    if ($candidate -and (Test-Path -LiteralPath $candidate)) {
        $uninstaller = $candidate
        break
    }
}

if (-not $uninstaller -or -not (Test-Path -LiteralPath $uninstaller)) {
    Write-Host "No Inno Setup installation of Blockwork was found."
    exit 0
}

& $uninstaller /VERYSILENT /NORESTART /SP-
if ($LASTEXITCODE -ne 0) { throw "Blockwork uninstall failed with exit code $LASTEXITCODE" }

Write-Host "Uninstalled Blockwork."
