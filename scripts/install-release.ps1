$ErrorActionPreference = 'Stop'

try {
    $root = Split-Path -Parent $PSScriptRoot
    $sourceExe = Join-Path $root 'src-tauri\target\release\wallpaper-studio.exe'
    $sourceSidecar = Join-Path $root 'src-tauri\binaries\wallpaper-live-host-x86_64-pc-windows-msvc.exe'
    $appDir = Join-Path ([Environment]::GetFolderPath('LocalApplicationData')) 'Wallpaper Studio\app'
    $targetExe = Join-Path $appDir 'Wallpaper Studio.exe'
    $targetSidecar = Join-Path $appDir 'wallpaper-live-host-x86_64-pc-windows-msvc.exe'
    $shortcutPath = Join-Path ([Environment]::GetFolderPath('Desktop')) 'Wallpaper Studio.lnk'

    if (-not (Test-Path -LiteralPath $sourceExe -PathType Leaf)) { throw "Missing release build: $sourceExe" }
    if (-not (Test-Path -LiteralPath $sourceSidecar -PathType Leaf)) { throw "Missing live-host sidecar: $sourceSidecar" }

    New-Item -ItemType Directory -Path $appDir -Force | Out-Null
    Copy-Item -LiteralPath $sourceExe -Destination $targetExe -Force
    Copy-Item -LiteralPath $sourceSidecar -Destination $targetSidecar -Force

    if (Test-Path -LiteralPath $shortcutPath) { Remove-Item -LiteralPath $shortcutPath -Force }
    $shell = New-Object -ComObject WScript.Shell
    $shortcut = $shell.CreateShortcut($shortcutPath)
    $shortcut.TargetPath = $targetExe
    $shortcut.WorkingDirectory = $appDir
    $shortcut.IconLocation = "$targetExe,0"
    $shortcut.Description = 'Wallpaper Studio'
    $shortcut.Save()

    $created = $shell.CreateShortcut($shortcutPath)
    Write-Host "Shortcut: $shortcutPath"
    Write-Host "TargetPath: $($created.TargetPath)"
    Write-Host "WorkingDirectory: $($created.WorkingDirectory)"
    if (-not (Test-Path -LiteralPath $created.TargetPath -PathType Leaf)) {
        throw "Shortcut target missing: $($created.TargetPath)"
    }
}
catch {
    [Console]::Error.WriteLine("Install failed: $($_.Exception.Message)")
    exit 1
}
