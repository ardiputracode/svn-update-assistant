<#
Purpose: Building the one-click per-user installer for SVN Update Assistant.
Responsibility: Reading the crate version from Cargo.toml, optionally
building the release executable, locating Inno Setup 6 (`iscc`), and
compiling `installer\svn-update-assistant.iss` into `dist\`.
Side effects: Runs `cargo build --release` (unless -SkipCargoBuild) and
writes `dist\SVN-Update-Assistant-Setup-<version>.exe`.
#>
[CmdletBinding()]
param(
    # Skip the Cargo release build (the release workflow builds it first).
    [switch]$SkipCargoBuild
)

$ErrorActionPreference = 'Stop'
$repoRoot = Split-Path -Parent $PSScriptRoot

# The installer version always follows the crate version in Cargo.toml.
$cargoToml = Get-Content (Join-Path $repoRoot 'Cargo.toml') -Raw
if ($cargoToml -notmatch '(?m)^version\s*=\s*"([^"]+)"') {
    throw 'Cannot read the crate version from Cargo.toml.'
}
$version = $Matches[1]

function Find-Cargo {
    $command = Get-Command cargo -ErrorAction SilentlyContinue
    if ($command) { return $command.Source }
    $candidate = Join-Path $env:USERPROFILE '.cargo\bin\cargo.exe'
    if (Test-Path $candidate) { return $candidate }
    throw 'cargo was not found on PATH or in %USERPROFILE%\.cargo\bin.'
}

function Find-Iscc {
    $command = Get-Command iscc -ErrorAction SilentlyContinue
    if ($command) { return $command.Source }
    foreach ($candidate in @(
        'C:\Program Files (x86)\Inno Setup 6\ISCC.exe',
        'C:\Program Files\Inno Setup 6\ISCC.exe'
    )) {
        if (Test-Path $candidate) { return $candidate }
    }
    throw 'Inno Setup 6 (iscc) was not found. Install it from https://jrsoftware.org/isinfo.php or run this script in CI, which installs it.'
}

if (-not $SkipCargoBuild) {
    $cargo = Find-Cargo
    Push-Location $repoRoot
    try {
        & $cargo build --release
        if ($LASTEXITCODE -ne 0) { throw "cargo build --release failed with exit code $LASTEXITCODE." }
    } finally {
        Pop-Location
    }
}

$exe = Join-Path $repoRoot 'target\release\svn-update-assistant.exe'
if (-not (Test-Path $exe)) {
    throw "Release executable not found at $exe. Build it first (cargo build --release)."
}

$iscc = Find-Iscc
$script = Join-Path $repoRoot 'installer\svn-update-assistant.iss'
& $iscc "/DAppVersion=$version" $script
if ($LASTEXITCODE -ne 0) { throw "Inno Setup compilation failed with exit code $LASTEXITCODE." }

$setup = Join-Path $repoRoot "dist\SVN-Update-Assistant-Setup-$version.exe"
if (-not (Test-Path $setup)) {
    throw "Inno Setup did not produce the expected installer at $setup."
}
Write-Output "Installer built: $setup"
