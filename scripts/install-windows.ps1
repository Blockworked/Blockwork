<#
.SYNOPSIS
    Builds a local Inno Setup package from the current release binaries and
    installs it silently.

.DESCRIPTION
    Used by `just install` and `just replace` on Windows. The release binaries
    are built by just, so this script only stages the Qt runtime, compiles the
    installer, and runs it without prompts.
#>
param(
  [string]$ReleaseDirectory = "target/release",
  [switch]$SkipBuild
)

$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot

Push-Location $root
try {
    $hostLine = (& rustc -vV 2>$null | Select-String '^host: (.+)$' | Select-Object -First 1)
    $hostTriple = if ($hostLine) { $hostLine.Matches[0].Groups[1].Value.Trim() } else { "" }
    if (-not $hostTriple) { throw "could not determine the Rust host target (is rustc on PATH?)" }

    $arch = if ($hostTriple -like "aarch64-*") { "arm64" } else { "x64compatible" }
    $archName = if ($hostTriple -like "aarch64-*") { "arm64" } else { "x86_64" }
    $cargoToml = Get-Content (Join-Path $root "Cargo.toml") -Raw
    # Anchored: the workspace version is the column-0 `version =` line;
    # dependency tables use inline `version =` that must not win.
    $version = if ($cargoToml -match '(?m)^version\s*=\s*"([^"]+)"') { $Matches[1] } else { "0.0.0-dev" }
    $output = "blockwork-windows-$archName-$version-setup"

    $buildArgs = @{
      Target             = $hostTriple
      InstallerArch      = $arch
      OutputBaseFilename = $output
      ReleaseDirectory   = $ReleaseDirectory
      SkipBuild          = [bool]$SkipBuild
    }

    & (Join-Path $PSScriptRoot "build-installer.ps1") @buildArgs
    if ($LASTEXITCODE -ne 0) { throw "build-installer.ps1 failed" }

    $setup = Join-Path $root "dist/$output.exe"
    if (-not (Test-Path -LiteralPath $setup)) { throw "installer not found at $setup" }

    & $setup /VERYSILENT /NORESTART /SP-
    if ($LASTEXITCODE -ne 0) { throw "Blockwork installer failed with exit code $LASTEXITCODE" }

    Write-Host "Installed Blockwork from $setup"
} finally {
    Pop-Location
}
