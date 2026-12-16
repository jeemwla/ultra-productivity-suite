# Install with PowerShell

**Want all three apps? Choose 4.** For just one, choose **1** for PC Sentinel, **2** for Code Red Alarm or **3** for Ultra Dock. Prefer not to paste commands? [Download an EXE instead](../README.md#download-for-windows-x64).

## Open PowerShell

1. Press the **Windows key**, type **PowerShell** and select **Open**. Use your normal Windows account. These installers are for Windows x64 and install for the current user.
2. Copy the entire code box below. Paste it into PowerShell with **Ctrl+V** and press **Enter**.
3. Enter a number and press **Enter**. The menu downloads one installer from GitHub and verifies its SHA-256 checksum. Type **Y** to open setup or press **Enter** to keep the file without running it.
4. Follow the setup wizard. Open your app from **Start** and [check that it works](../README.md#first-things-to-try).

**Already installed?** Stick with your current format. Do not mix standalone apps with the bundle. [Back up before switching](INSTALL.md#switching-formats) and wait until no alarm or timer is running or due in the next 30 minutes. The installers are unsigned, so Windows may show a SmartScreen warning.

## Install menu for 3.7.1

```powershell
& {
    $ErrorActionPreference = 'Stop'
    $ProgressPreference = 'SilentlyContinue'
    $version = '3.7.1'
    $repo = 'https://github.com/jeemwla/ultra-productivity-suite/releases/download'
    $hashes = @{
        PCSentinel   = 'eed75d3e85fc7cf8d14cbb2e0a39131e7630785c093e95294ca1ec422ce60774'
        CodeRedAlarm = '307f62e584fde8472e27f6ba30b9896733b5359fd41142a295ca8c0d0bed7d71'
        UltraDock    = '05fc82bbd7568490a3284bebe131de9198c33d88b80e0beb6bdb6437f94c6342'
        UltraSuite   = 'e3915923707a42363c0b6bea2ac51d2cafd14bb4a82c038106ea5256d8973837'
    }
    Write-Host '1  PC Sentinel      2  Code Red Alarm'
    Write-Host '3  Ultra Dock       4  Ultra Suite (all three)'
    $choice = Read-Host 'Choose 1 to 4, or press Enter to cancel'
    if ($choice -notmatch '^[1-4]$') { return }
    $app = @('PCSentinel','CodeRedAlarm','UltraDock','UltraSuite')[[int]$choice - 1]
    $tag = if ($app -eq 'UltraSuite') { "v$version" } else { "apps-v$version" }
    $name = "$app-Setup-$version-x64.exe"
    $folder = New-Item -ItemType Directory -Path (Join-Path $env:TEMP ([guid]::NewGuid()))
    $file = Join-Path $folder.FullName $name
    Write-Host "Downloading $name ..."
    Invoke-WebRequest -UseBasicParsing -Uri "$repo/$tag/$name" -OutFile $file
    if ((Get-FileHash -LiteralPath $file -Algorithm SHA256).Hash -ne $hashes[$app]) {
        throw 'Checksum mismatch. Do not run this download.'
    }
    Write-Host "Verified: $file"
    if ((Read-Host 'Open setup now? [y/N]') -eq 'y') {
        Start-Process -FilePath $file -WorkingDirectory $folder.FullName
    }
}
```

If you choose not to run setup, PowerShell prints the verified file's temporary location. Windows may clean it up later. If verification fails, do not open the file. Check the [release notes and hashes](https://github.com/jeemwla/ultra-productivity-suite/releases/tag/v3.7.1).

## When you need administrator permission

You don't need an administrator window for the menu. PC Sentinel may ask for permission to install its optional sensor service and PawnIO driver. You can skip that step and use **Set up sensors** later.

If a support step specifically calls for an administrator window, open **Start**, type **PowerShell**, right-click **Windows PowerShell**, select **Run as administrator**, then select **Yes** at the Windows prompt. Close the elevated window when finished. Don't change your execution policy to use this menu.
