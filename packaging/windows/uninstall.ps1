<#
.SYNOPSIS
    Cleanly uninstalls Remaster Havoc from a Rayman 3 installation folder.

.DESCRIPTION
    Removes only the files, shortcuts, and optional launcher hook installed by
    Remaster Havoc, restoring the original Rayman 3 installation untouched.
#>
[CmdletBinding()]
param(
    [string]$GameDir = ""
)

$ErrorActionPreference = "Stop"
if ([string]::IsNullOrWhiteSpace($GameDir)) {
    $GameDir = Split-Path -Parent $MyInvocation.MyCommand.Path
}
$GameDir = $GameDir.Trim().Trim('"').TrimEnd('\', '/')
$ManifestPath = Join-Path $GameDir ".remaster-havoc-manifest.json"

Write-Host ""
Write-Host "Uninstalling Remaster Havoc from: $GameDir" -ForegroundColor Yellow

$filesToRemove = @("remaster-havoc.exe", "REMASTER_HAVOC_README.txt", "REMASTER_HAVOC_LICENSES.txt")
$dirsToRemove = @()
$shortcutsToRemove = @()

if (Test-Path -LiteralPath $ManifestPath -PathType Leaf) {
    $manifest = Get-Content -LiteralPath $ManifestPath -Raw | ConvertFrom-Json
    if ($manifest.files) { $filesToRemove = @($manifest.files) }
    if ($manifest.dirs) { $dirsToRemove = @($manifest.dirs) }
    if ($manifest.shortcuts) { $shortcutsToRemove = @($manifest.shortcuts) }
}

foreach ($f in $filesToRemove) {
    if ($f -eq "uninstall-remaster-havoc.ps1") { continue }
    $p = Join-Path $GameDir $f
    if (Test-Path -LiteralPath $p -PathType Leaf) {
        Remove-Item -LiteralPath $p -Force
        Write-Host "  Removed $f"
    }
}

foreach ($d in $dirsToRemove) {
    $p = Join-Path $GameDir $d
    if (Test-Path -LiteralPath $p -PathType Container) {
        Remove-Item -LiteralPath $p -Recurse -Force
        Write-Host "  Removed $d\"
    }
}

foreach ($sc in $shortcutsToRemove) {
    if (Test-Path -LiteralPath $sc -PathType Leaf) {
        Remove-Item -LiteralPath $sc -Force
        $parent = Split-Path -Parent $sc
        if ($parent -and (Test-Path -LiteralPath $parent) -and ((Get-ChildItem -LiteralPath $parent | Measure-Object).Count -eq 0)) {
            Remove-Item -LiteralPath $parent -Force
        }
        Write-Host "  Removed shortcut $sc"
    }
}

$backupExe = Join-Path $GameDir "Rayman3_Original.exe"
$origExe = Join-Path $GameDir "Rayman3.exe"
if (Test-Path -LiteralPath $backupExe -PathType Leaf) {
    if (Test-Path -LiteralPath $origExe -PathType Leaf) {
        Remove-Item -LiteralPath $origExe -Force
    }
    Rename-Item -LiteralPath $backupExe -NewName "Rayman3.exe"
    Write-Host "  Restored original Rayman3.exe" -ForegroundColor Green
}

if (Test-Path -LiteralPath $ManifestPath -PathType Leaf) {
    Remove-Item -LiteralPath $ManifestPath -Force
}

Write-Host ""
Write-Host "Remaster Havoc uninstalled cleanly. Original Rayman 3 files were preserved." -ForegroundColor Green
Write-Host ""
