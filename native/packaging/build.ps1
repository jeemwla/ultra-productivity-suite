#requires -Version 5.1
[CmdletBinding()]
param(
    [string]$BinaryPath,
    [string]$OutputDir
)
$ErrorActionPreference = 'Stop'
if (!$BinaryPath) { $BinaryPath = Join-Path $PSScriptRoot '..\target\release\ultra-v4.exe' }
if (!$OutputDir) { $OutputDir = Join-Path $PSScriptRoot 'dist' }
$compiler = Join-Path $env:LOCALAPPDATA 'tauri\NSIS\makensis.exe'
$script = Join-Path $PSScriptRoot 'alpha.nsi'
$tauri = (Resolve-Path -LiteralPath (Join-Path $PSScriptRoot '..\..\ultra_dock\src-tauri')).ProviderPath
foreach ($file in @($compiler, $BinaryPath, $script)) {
    if (!(Test-Path -LiteralPath $file -PathType Leaf)) { throw "Missing packaging input: $file" }
}
$binary = (Resolve-Path -LiteralPath $BinaryPath).ProviderPath
$output = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($OutputDir)
[void][IO.Directory]::CreateDirectory($output)
$version = '4.0.0-alpha.2'
$info = (Get-Item -LiteralPath $binary).VersionInfo
if ($info.ProductName -ne 'Ultra Productivity Suite 4' -or $info.ProductVersion -ne $version) {
    throw 'Refusing to package an unrecognized, silent-test or mismatched binary.'
}
$products = [ordered]@{
    PCSentinel   = 'sentinel'
    CodeRedAlarm = 'alarm'
    UltraDock    = 'dock'
    UltraSuite   = 'dock'
}
$defines = @("/DBINARY=$binary", "/DVERSION=$version")
foreach ($id in $products.Keys) {
    # Generated app icons are optional; never run the legacy icon generator here.
    $icon = Join-Path $tauri "appicons\$($products[$id]).ico"
    if (!(Test-Path -LiteralPath $icon -PathType Leaf)) { $icon = Join-Path $tauri 'icons\icon.ico' }
    $defines += "/DICON_$id=$icon"
}
foreach ($id in $products.Keys) {
    $setup = Join-Path $output "$id-Setup-$version-x64.exe"
    if ($setup -eq $binary) { throw "Refusing to overwrite input: $binary" }
    & $compiler /V2 /WX /NOCONFIG @defines "/DPRODUCT=$id" "/DSETUP=$setup" $script
    if ($LASTEXITCODE -ne 0) { throw "NSIS failed for $id (exit $LASTEXITCODE)" }
    Get-Item -LiteralPath $setup
}
