<#
.SYNOPSIS
    Builds the Blockwork release binary and packages it into a Windows installer.

.DESCRIPTION
    Prerequisite (one-time, local machine only): install Inno Setup 6
        https://jrsoftware.org/isdl.php
    (default install path assumed below: "C:\Program Files (x86)\Inno Setup 6\ISCC.exe")

.PARAMETER Version
    Version string to stamp on the installer. Defaults to the version in Cargo.toml.

.PARAMETER Target
    Rust target triple whose release binaries should be packaged.

.PARAMETER ReleaseDirectory
    Override the release directory, for builds made without --target.

.PARAMETER InstallerArch
    Inno Setup ArchitecturesAllowed/InstallIn64BitMode value.

.PARAMETER OutputBaseFilename
    Name of the generated setup.exe, without the extension. Defaults to
    blockwork-windows-<arch>-<version>-setup based on -Target and -Version.

.PARAMETER SkipBuild
    Package release binaries that have already been built.

.EXAMPLE
    pwsh -File scripts/build-installer.ps1
    pwsh -File scripts/build-installer.ps1 -Version 0.4.0
    pwsh -File scripts/build-installer.ps1 -SkipBuild -ReleaseDirectory target/release
#>
param(
  [string]$Version,
  [string]$Target = "x86_64-pc-windows-msvc",
  [string]$ReleaseDirectory = "",
  [string]$InstallerArch = "x64compatible",
  [string]$OutputBaseFilename = "",
  [switch]$SkipBuild
)

$ErrorActionPreference = "Stop"
$RepoRoot = Split-Path -Parent $PSScriptRoot

if (-not $Version) {
    $cargoToml = Get-Content (Join-Path $RepoRoot "Cargo.toml") -Raw
    # Anchored: the workspace version is the column-0 `version =` line;
    # dependency tables use inline `version =` that must not win.
    if ($cargoToml -match '(?m)^version\s*=\s*"([^"]+)"') {
        $Version = $Matches[1]
    } else {
        $Version = "0.0.0-dev"
    }
}

if ($ReleaseDirectory -and -not $SkipBuild) {
    throw "-ReleaseDirectory packages an existing build directory; pass -SkipBuild with it (without -SkipBuild, cargo builds into target/$Target/release)"
}

if (-not $OutputBaseFilename) {
    $archName = if ($Target -like "aarch64-*") { "arm64" } else { "x86_64" }
    $fileVersion = $Version -replace '^v', ''
    $OutputBaseFilename = "blockwork-windows-$archName-$fileVersion-setup"
}

Push-Location $RepoRoot
try {
    if ($SkipBuild) {
        $shownDir = if ($ReleaseDirectory) { $ReleaseDirectory } else { "target/$Target/release" }
        Write-Host "Using release binaries in $shownDir..."
    } else {
        Write-Host "Building blockwork.exe (release, version $Version)..."
        cargo build --release --target $Target --workspace --exclude blockwork-linux-bridge
        if ($LASTEXITCODE -ne 0) { throw "cargo build failed" }
    }

    $deployArgs = @{ Target = $Target }
    if ($ReleaseDirectory) { $deployArgs.ReleaseDirectory = $ReleaseDirectory }
    & (Join-Path $PSScriptRoot "deploy-qt-windows.ps1") @deployArgs

    $iscc = "C:\Program Files (x86)\Inno Setup 6\ISCC.exe"
    if (-not (Test-Path $iscc)) {
        throw "ISCC.exe not found at '$iscc'. Install Inno Setup 6: https://jrsoftware.org/isdl.php"
    }

    New-Item -ItemType Directory -Force -Path (Join-Path $RepoRoot "dist") | Out-Null

    Write-Host "Compiling installer (version $Version)..."
    & $iscc "/DMyAppVersion=$Version" "/DTargetTriple=$Target" "/DInstallerArch=$InstallerArch" "/DOutputBaseFilename=$OutputBaseFilename" (Join-Path $RepoRoot "installer\blockwork.iss")
    if ($LASTEXITCODE -ne 0) { throw "ISCC.exe failed" }

    Write-Host "Installer written to dist\$OutputBaseFilename.exe"
} finally {
    Pop-Location
}
