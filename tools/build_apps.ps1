#Requires -Version 5.1
# Run immediately after the Public build. Never package Dev resources.
$ErrorActionPreference = 'Stop'
$repo = Split-Path $PSScriptRoot -Parent
. "$PSScriptRoot\build_helpers.ps1"
$null = Initialize-BuildTools
$version = (Get-Content "$repo\VERSION" -Raw).Trim()
$core = "$repo\build\dist\ultrasuite-core"
if ((Get-Content "$core\_internal\VERSION" -Raw).Trim() -ne $version) { throw 'Build the matching Public core first.' }
$names = [ordered]@{dock='Ultra Dock'; sentinel='PC Sentinel'; alarm='Code Red Alarm'}
$descriptions = @{dock='Find your windows in taskbar folders.'; sentinel='See which apps and hardware are slowing your PC.'; alarm='Set local alarms and timers on your preferred speaker.'}
$out = "$repo\build\apps"
$oldApp = $env:ULTRASUITE_APP
$oldTarget = $env:CARGO_TARGET_DIR
Push-Location "$repo\ultra_dock"
try {
    $env:CARGO_TARGET_DIR = "$out\target"
    foreach ($app in $names.Keys) {
        $env:ULTRASUITE_APP = $app
        $name = $names[$app]
        $root = "$out\$app"
        New-Item -Path $root -ItemType Directory -Force | Out-Null
        $resources = [ordered]@{'../../build/dist/ultrasuite-core/'=$null}
        if ($app -ne 'dock') {
            $stage = "$root\core"
            if (Test-Path $stage) { Remove-BuildOutput -Target $stage -BuildRoot "$repo\build" }
            New-Item -Path "$stage\_internal" -ItemType Directory -Force | Out-Null
            Copy-Item "$core\ultrasuite-core.exe" $stage
            $exclude = if ($app -eq 'alarm') { 'pc_sentinel' } else { 'code_red_alarm' }
            Get-ChildItem -LiteralPath "$core\_internal" -Force | Where-Object { $_.Name -notin @('insights',$exclude) } | Copy-Item -Destination "$stage\_internal" -Recurse -Force
            if ($app -eq 'sentinel') { Copy-Item "$core\sensor-helper" $stage -Recurse }
            if (Test-Path "$stage\_internal\$exclude") { throw "Unexpected $exclude files in $name" }
            $resources["../../build/apps/$app/core/"] = 'core/'
        }
        $config = [ordered]@{
            productName=$name; mainBinaryName=$name; identifier="com.ultrasuite.$app"
            bundle=@{
                shortDescription=$descriptions[$app]; longDescription=$descriptions[$app]
                icon=@("appicons/$app.ico"); resources=$resources
                windows=@{nsis=@{installerIcon="appicons/$app.ico"; installerHooks='./installer-app.nsh'}}
            }
        }
        $file = "$root\tauri.conf.json"
        [IO.File]::WriteAllText($file, ($config | ConvertTo-Json -Depth 9), (New-Object Text.UTF8Encoding($false)))
        $start = [DateTime]::UtcNow
        Invoke-Native -Step "Build $name" -FilePath "$repo\ultra_dock\node_modules\.bin\tauri.cmd" -ArgumentList @('build','--config',$file)
        $installer = Assert-FreshFile -Path "$env:CARGO_TARGET_DIR\release\bundle\nsis\${name}_${version}_x64-setup.exe" -NotBeforeUtc $start -What $name
        $dest = "$out\$($name.Replace(' ',''))-Setup-$version-x64.exe"
        Copy-Item -LiteralPath $installer.FullName -Destination $dest -Force
        if ((Get-FileHash $dest).Hash -ne (Get-FileHash $installer.FullName).Hash) { throw "$name checksum mismatch" }
        Get-FileHash $dest
    }
} finally {
    $env:ULTRASUITE_APP = $oldApp
    $env:CARGO_TARGET_DIR = $oldTarget
    Pop-Location
}
