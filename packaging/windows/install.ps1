<#
.SYNOPSIS
    Installs or upgrades Remaster Havoc cleanly over an existing Rayman 3: Hoodlum Havoc installation on Windows.

.DESCRIPTION
    Works both from a prebuilt Windows release archive AND directly from a cloned source repository
    (building remaster-havoc.exe with cargo when needed). Validates that a pre-installed copy of
    Rayman 3 exists (Gamedatabin\fix.lvl and core archives), copies Remaster Havoc alongside original
    files without modifying or deleting them, creates Desktop/Start Menu shortcuts, and writes an
    uninstall manifest.
#>
[CmdletBinding()]
param(
    [string]$GameDir = "",
    [switch]$Build,
    [switch]$ReplaceLauncher,
    [switch]$NoShortcuts,
    [switch]$Unattended
)

$ErrorActionPreference = "Stop"
$ScriptDir = Split-Path -Parent $MyInvocation.MyCommand.Path
$RequiredFiles = @("fix.lvl", "tex32_1.cnt", "tex32_2.cnt", "vignette.cnt")

function Find-RepoRoot {
    $candidates = @($ScriptDir)
    try {
        $parent2 = Resolve-Path (Join-Path $ScriptDir "..\..") -ErrorAction Stop
        $candidates += $parent2.Path
    } catch {}
    foreach ($c in $candidates) {
        if ((Test-Path -LiteralPath (Join-Path $c "Cargo.toml") -PathType Leaf) -and
            (Test-Path -LiteralPath (Join-Path $c "crates\remaster-havoc") -PathType Container)) {
            return $c
        }
    }
    return $null
}

function Test-Rayman3DataDir([string]$DataDir) {
    if (-not (Test-Path -LiteralPath $DataDir -PathType Container)) { return $false }
    foreach ($f in $RequiredFiles) {
        if (-not (Test-Path -LiteralPath (Join-Path $DataDir $f) -PathType Leaf)) {
            return $false
        }
    }
    return $true
}

function Resolve-Rayman3Root([string]$Candidate) {
    if ([string]::IsNullOrWhiteSpace($Candidate)) { return $null }
    $clean = $Candidate.Trim().Trim('"').TrimEnd('\', '/')
    if (-not (Test-Path -LiteralPath $clean -PathType Container)) { return $null }

    # User passed Gamedatabin directly -> normalize to parent root
    if (Test-Rayman3DataDir $clean) {
        $parent = Split-Path -Parent $clean
        if ($parent -and (Test-Rayman3DataDir (Join-Path $parent "Gamedatabin"))) {
            return $parent
        }
        return $clean
    }

    $sub = Get-ChildItem -LiteralPath $clean -Directory -ErrorAction SilentlyContinue |
        Where-Object { $_.Name -ieq "Gamedatabin" } | Select-Object -First 1
    if ($sub -and (Test-Rayman3DataDir $sub.FullName)) {
        return $clean
    }
    return $null
}

function Find-Rayman3Install {
    if (-not [string]::IsNullOrWhiteSpace($env:R3_DATA)) {
        $fromEnv = Resolve-Rayman3Root $env:R3_DATA
        if ($fromEnv) { return $fromEnv }
    }

    $regKeys = @(
        @{ Path = "HKLM:\SOFTWARE\WOW6432Node\GOG.com\Games\1207658930"; Name = "path" },
        @{ Path = "HKLM:\SOFTWARE\GOG.com\Games\1207658930";             Name = "path" },
        @{ Path = "HKCU:\SOFTWARE\GOG.com\Games\1207658930";             Name = "path" },
        @{ Path = "HKLM:\SOFTWARE\WOW6432Node\GOG.com\Games\1207659132"; Name = "path" },
        @{ Path = "HKLM:\SOFTWARE\GOG.com\Games\1207659132";             Name = "path" },
        @{ Path = "HKCU:\SOFTWARE\GOG.com\Games\1207659132";             Name = "path" },
        @{ Path = "HKLM:\SOFTWARE\WOW6432Node\Ubi Soft\Rayman 3";        Name = "InstallDir" }
    )
    foreach ($k in $regKeys) {
        try {
            $val = (Get-ItemProperty -Path $k.Path -Name $k.Name -ErrorAction Stop).($k.Name)
            $root = Resolve-Rayman3Root $val
            if ($root) { return $root }
        } catch {}
    }

    $relPaths = @(
        "GOG Games\Rayman 3",
        "Program Files (x86)\GOG Galaxy\Games\Rayman 3",
        "Program Files (x86)\Ubisoft\Ubisoft Game Launcher\games\Rayman 3 Hoodlum Havoc",
        "Program Files (x86)\Ubisoft\Ubisoft Game Launcher\games\Rayman 3",
        "Program Files (x86)\Ubi Soft\Rayman3",
        "Program Files (x86)\Steam\steamapps\common\Rayman 3",
        "SteamLibrary\steamapps\common\Rayman 3",
        "Games\Rayman 3"
    )
    $drives = Get-PSDrive -PSProvider FileSystem -ErrorAction SilentlyContinue | ForEach-Object { $_.Root }
    foreach ($drv in $drives) {
        foreach ($rel in $relPaths) {
            $root = Resolve-Rayman3Root (Join-Path $drv $rel)
            if ($root) { return $root }
        }
    }
    return $null
}

Write-Host ""
Write-Host "===============================================" -ForegroundColor Yellow
Write-Host "  Rayman 3: Remaster Havoc — Windows Installer" -ForegroundColor White
Write-Host "===============================================" -ForegroundColor Yellow
Write-Host ""

$RepoRoot = Find-RepoRoot
$ExeSource = $null
$BundledExe = Join-Path $ScriptDir "remaster-havoc.exe"

if ((-not $Build) -and (Test-Path -LiteralPath $BundledExe -PathType Leaf)) {
    $ExeSource = $BundledExe
} elseif ($RepoRoot) {
    $BuiltExe = Join-Path $RepoRoot "target\release\remaster-havoc.exe"
    if ($Build -or (-not (Test-Path -LiteralPath $BuiltExe -PathType Leaf))) {
        if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) {
            throw "remaster-havoc.exe not found and 'cargo' is not on PATH. Install Rust from https://rustup.rs/ or download a prebuilt Windows release."
        }
        Write-Host "Building Remaster Havoc release binary from source..." -ForegroundColor Cyan
        Push-Location $RepoRoot
        try {
            & cargo build --release --bin remaster-havoc
            if ($LASTEXITCODE -ne 0) {
                throw "cargo build failed with exit code $LASTEXITCODE"
            }
        } finally {
            Pop-Location
        }
    }
    $ExeSource = $BuiltExe
}

if (-not $ExeSource -or -not (Test-Path -LiteralPath $ExeSource -PathType Leaf)) {
    throw "remaster-havoc.exe was not found next to install.ps1 ($ScriptDir)."
}

$ReadmeSource = Join-Path $ScriptDir "README.txt"
if (-not (Test-Path -LiteralPath $ReadmeSource -PathType Leaf) -and $RepoRoot) {
    $ReadmeSource = Join-Path $RepoRoot "README.md"
}
$LicensesSource = Join-Path $ScriptDir "THIRD_PARTY_LICENSES.txt"
if (-not (Test-Path -LiteralPath $LicensesSource -PathType Leaf) -and $RepoRoot) {
    $LicensesSource = Join-Path $RepoRoot "THIRD_PARTY_LICENSES.txt"
}

$TargetRoot = Resolve-Rayman3Root $GameDir
if (-not $TargetRoot) {
    $Detected = Find-Rayman3Install
    if ($Detected) {
        Write-Host "Detected Rayman 3 installation: $Detected" -ForegroundColor Green
        if ($Unattended) {
            $TargetRoot = $Detected
        } else {
            $ans = Read-Host "Install into this folder? [Y/n] (or enter another path)"
            if ([string]::IsNullOrWhiteSpace($ans) -or $ans -match '^[Yy]') {
                $TargetRoot = $Detected
            } elseif ($ans -notmatch '^[Nn]$') {
                $TargetRoot = Resolve-Rayman3Root $ans
            }
        }
    }
}

while (-not $TargetRoot) {
    if ($Unattended) {
        throw "No valid pre-installed Rayman 3 folder found. Pass -GameDir '<path to Rayman 3>'."
    }
    Write-Host "A pre-installed copy of Rayman 3: Hoodlum Havoc (containing Gamedatabin) is required." -ForegroundColor Yellow
    $entered = Read-Host "Enter your Rayman 3 installation folder (or press Ctrl+C to cancel)"
    $TargetRoot = Resolve-Rayman3Root $entered
    if (-not $TargetRoot) {
        Write-Host "Could not find Gamedatabin\fix.lvl and core .cnt archives in '$entered'." -ForegroundColor Red
    }
}

Write-Host ""
Write-Host "Installing Remaster Havoc into: $TargetRoot" -ForegroundColor Cyan

$InstalledFiles = @()
$InstalledDirs = @()

function Copy-ModFile([string]$Src, [string]$DestName) {
    if (-not [string]::IsNullOrWhiteSpace($Src) -and (Test-Path -LiteralPath $Src -PathType Leaf)) {
        $dst = Join-Path $TargetRoot $DestName
        Copy-Item -LiteralPath $Src -Destination $dst -Force
        $script:InstalledFiles += $DestName
    }
}

Copy-ModFile $ExeSource "remaster-havoc.exe"
Copy-ModFile $ReadmeSource "REMASTER_HAVOC_README.txt"
Copy-ModFile $LicensesSource "REMASTER_HAVOC_LICENSES.txt"
Copy-ModFile (Join-Path $ScriptDir "uninstall.ps1") "uninstall-remaster-havoc.ps1"

foreach ($subDir in @("rework", "ngx")) {
    $srcDir = Join-Path $ScriptDir $subDir
    if (Test-Path -LiteralPath $srcDir -PathType Container) {
        $dstDir = Join-Path $TargetRoot $subDir
        Copy-Item -LiteralPath $srcDir -Destination $dstDir -Recurse -Force
        $InstalledDirs += $subDir
    }
}

$LauncherReplaced = $false
if ($ReplaceLauncher) {
    $origExe = Join-Path $TargetRoot "Rayman3.exe"
    $backupExe = Join-Path $TargetRoot "Rayman3_Original.exe"
    if ((Test-Path -LiteralPath $origExe) -and -not (Test-Path -LiteralPath $backupExe)) {
        Rename-Item -LiteralPath $origExe -NewName "Rayman3_Original.exe"
        Copy-Item -LiteralPath (Join-Path $TargetRoot "remaster-havoc.exe") -Destination $origExe -Force
        $LauncherReplaced = $true
        Write-Host "Backed up Rayman3.exe -> Rayman3_Original.exe and installed launcher hook." -ForegroundColor Green
    }
}

$Shortcuts = @()
if (-not $NoShortcuts) {
    try {
        $wsh = New-Object -ComObject WScript.Shell
        $exePath = Join-Path $TargetRoot "remaster-havoc.exe"
        $desktopLink = Join-Path ([Environment]::GetFolderPath("Desktop")) "Rayman 3 - Remaster Havoc.lnk"
        $sc1 = $wsh.CreateShortcut($desktopLink)
        $sc1.TargetPath = $exePath
        $sc1.WorkingDirectory = $TargetRoot
        $sc1.IconLocation = "$exePath,0"
        $sc1.Description = "Rayman 3: Remaster Havoc"
        $sc1.Save()
        $Shortcuts += $desktopLink

        $startDir = Join-Path ([Environment]::GetFolderPath("Programs")) "Rayman 3 - Remaster Havoc"
        New-Item -ItemType Directory -Path $startDir -Force | Out-Null
        $startLink = Join-Path $startDir "Rayman 3 - Remaster Havoc.lnk"
        $sc2 = $wsh.CreateShortcut($startLink)
        $sc2.TargetPath = $exePath
        $sc2.WorkingDirectory = $TargetRoot
        $sc2.IconLocation = "$exePath,0"
        $sc2.Description = "Rayman 3: Remaster Havoc"
        $sc2.Save()
        $Shortcuts += $startLink
    } catch {
        Write-Warning "Could not create shortcuts: $_"
    }
}

$Manifest = @{
    version          = "1.16.1"
    files            = $InstalledFiles
    dirs             = $InstalledDirs
    shortcuts        = $Shortcuts
    launcherReplaced = $LauncherReplaced
}
$ManifestPath = Join-Path $TargetRoot ".remaster-havoc-manifest.json"
$Manifest | ConvertTo-Json -Depth 4 | Set-Content -LiteralPath $ManifestPath -Encoding UTF8

Write-Host ""
Write-Host "Installation complete!" -ForegroundColor Green
Write-Host "Original Rayman 3 files remain untouched." -ForegroundColor Gray
Write-Host "Run 'remaster-havoc.exe' or use the Desktop shortcut to play." -ForegroundColor White
Write-Host "To uninstall cleanly later, run: $(Join-Path $TargetRoot 'uninstall-remaster-havoc.ps1')" -ForegroundColor Gray
Write-Host ""
