[CmdletBinding()]
param(
    [string]$InstallerPath,
    [string]$InstallDir,
    [string]$ReportPath,
    [ValidateRange(1024, 65535)]
    [int]$DebugPort = 9223,
    [switch]$Execute,
    [switch]$ConfirmCleanWindows,
    [switch]$RequireMissingWebView2
)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

$root = Split-Path -Parent $PSScriptRoot
if (-not $InstallerPath) {
    $InstallerPath = Join-Path $root 'release/tauri/RM-Studio-0.1.0-x64-setup.exe'
}
if (-not $InstallDir) {
    $InstallDir = Join-Path $root '.tmp/clean-windows-validation/install'
}
if (-not $ReportPath) {
    if ($Execute) {
        $ReportPath = Join-Path $root 'release/tauri/clean-windows-report.json'
    } else {
        $ReportPath = Join-Path $root 'release/tauri/clean-windows-preflight.json'
    }
}

$InstallerPath = [System.IO.Path]::GetFullPath($InstallerPath)
$InstallDir = [System.IO.Path]::GetFullPath($InstallDir)
$ReportPath = [System.IO.Path]::GetFullPath($ReportPath)

function Get-WebView2State {
    $guid = '{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}'
    $locations = @(
        @{ Path = "Registry::HKEY_LOCAL_MACHINE\SOFTWARE\WOW6432Node\Microsoft\EdgeUpdate\Clients\$guid"; Source = 'HKLM WOW6432Node' },
        @{ Path = "Registry::HKEY_LOCAL_MACHINE\SOFTWARE\Microsoft\EdgeUpdate\Clients\$guid"; Source = 'HKLM' },
        @{ Path = "Registry::HKEY_CURRENT_USER\SOFTWARE\Microsoft\EdgeUpdate\Clients\$guid"; Source = 'HKCU' }
    )
    foreach ($location in $locations) {
        $version = Get-ItemPropertyValue -Path $location.Path -Name 'pv' -ErrorAction SilentlyContinue
        if ($version) {
            return [pscustomobject]@{ installed = $true; version = $version; source = $location.Source }
        }
    }
    return [pscustomobject]@{ installed = $false; version = $null; source = $null }
}

function Get-ArtifactState([string]$Path) {
    $item = Get-Item -LiteralPath $Path
    $hash = Get-FileHash -LiteralPath $Path -Algorithm SHA256
    return [pscustomobject]@{
        path = $item.FullName
        bytes = $item.Length
        sha256 = $hash.Hash.ToLowerInvariant()
    }
}

function Write-Report($Value) {
    $parent = Split-Path -Parent $ReportPath
    New-Item -ItemType Directory -Path $parent -Force | Out-Null
    $json = $Value | ConvertTo-Json -Depth 12
    [System.IO.File]::WriteAllText($ReportPath, $json + [Environment]::NewLine, (New-Object System.Text.UTF8Encoding($false)))
}

function Wait-ForDebugPage([System.Diagnostics.Process]$Process) {
    $deadline = [DateTime]::UtcNow.AddSeconds(45)
    while ([DateTime]::UtcNow -lt $deadline) {
        if ($Process.HasExited) {
            throw "RM Studio exited before its production page became available (exit code $($Process.ExitCode))."
        }
        try {
            $response = Invoke-WebRequest -Uri "http://127.0.0.1:$DebugPort/json" -UseBasicParsing -TimeoutSec 2
            $targets = $response.Content | ConvertFrom-Json
            $page = @($targets | Where-Object { $_.type -eq 'page' -and $_.url -eq 'http://tauri.localhost/' }) | Select-Object -First 1
            if ($page) {
                return $page
            }
        } catch {
            Start-Sleep -Milliseconds 500
        }
    }
    throw 'Timed out waiting for the real Tauri production page on the local CDP endpoint.'
}

if (-not (Test-Path -LiteralPath $InstallerPath -PathType Leaf)) {
    throw "Installer not found: $InstallerPath"
}
$installer = Get-ArtifactState $InstallerPath
$checksumPath = Join-Path $root 'release/tauri/SHA256SUMS.txt'
$expectedHash = $null
foreach ($line in [System.IO.File]::ReadLines($checksumPath)) {
    $parts = $line.Trim() -split '\s+', 2
    if ($parts.Count -eq 2 -and $parts[1].Trim().TrimStart('*') -eq [System.IO.Path]::GetFileName($InstallerPath)) {
        $expectedHash = $parts[0].ToLowerInvariant()
        break
    }
}
$hashMatched = $expectedHash -and $installer.sha256 -eq $expectedHash
$os = Get-CimInstance Win32_OperatingSystem
$before = Get-WebView2State

$report = [ordered]@{
    schemaVersion = 1
    recordedAt = [DateTime]::UtcNow.ToString('o')
    mode = if ($Execute) { 'execute' } else { 'preflight' }
    executionRequested = [bool]$Execute
    cleanWindowsConfirmedByOperator = [bool]$ConfirmCleanWindows
    preflightPassed = [bool]($hashMatched -and $os.OSArchitecture -match '64')
    overallPassed = $false
    cleanWindowsEnvironmentVerified = $false
    webview2MissingBootstrapperVerified = $false
    fileDragDropTested = $false
    installer = $installer
    installerSha256Matched = [bool]$hashMatched
    os = [ordered]@{ caption = $os.Caption; version = $os.Version; architecture = $os.OSArchitecture }
    webView2Before = $before
    installDirectory = $InstallDir
    debugPort = $DebugPort
    note = 'Preflight does not prove a clean environment. Execution requires both -Execute and -ConfirmCleanWindows. Native-dialog project export remains a separate real-UI evidence step.'
}

if (-not $hashMatched) {
    Write-Report $report
    throw 'Installer SHA-256 does not match SHA256SUMS.txt.'
}
if ($RequireMissingWebView2 -and $before.installed) {
    Write-Report $report
    throw "RequireMissingWebView2 was specified, but WebView2 $($before.version) is already registered."
}
if (-not $Execute) {
    Write-Report $report
    Write-Host "Preflight passed. No installation, application launch, or uninstall was performed. Report: $ReportPath"
    exit 0
}
if (-not $ConfirmCleanWindows) {
    Write-Report $report
    throw 'Execution refused: -ConfirmCleanWindows is required in addition to -Execute.'
}
if (Test-Path -LiteralPath $InstallDir) {
    Write-Report $report
    throw "Install directory already exists; refusing to overwrite or clean it: $InstallDir"
}

$installPassed = $false
$launchPassed = $false
$uninstallPassed = $false
$app = $null
$failure = $null

try {
    $arguments = @('/S', "/D=`"$InstallDir`"")
    $installProcess = Start-Process -FilePath $InstallerPath -ArgumentList $arguments -Wait -PassThru
    $installedExe = Join-Path $InstallDir 'rm-studio-tauri.exe'
    $uninstaller = Join-Path $InstallDir 'uninstall.exe'
    if ($installProcess.ExitCode -ne 0 -or -not (Test-Path -LiteralPath $installedExe -PathType Leaf) -or -not (Test-Path -LiteralPath $uninstaller -PathType Leaf)) {
        throw "NSIS installation failed or did not produce the expected executable and uninstaller (exit code $($installProcess.ExitCode))."
    }
    $installPassed = $true
    $report['install'] = [ordered]@{
        passed = $true
        exitCode = $installProcess.ExitCode
        installedExecutable = Get-ArtifactState $installedExe
        files = @((Get-ChildItem -LiteralPath $InstallDir -File | ForEach-Object { $_.Name }) | Sort-Object)
    }
    $report['webView2After'] = Get-WebView2State
    $report['webview2MissingBootstrapperVerified'] = [bool](-not $before.installed -and $report.webView2After.installed)

    $oldBrowserArguments = [Environment]::GetEnvironmentVariable('WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS', 'Process')
    try {
        [Environment]::SetEnvironmentVariable('WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS', "--remote-debugging-port=$DebugPort", 'Process')
        $app = Start-Process -FilePath $installedExe -PassThru
    } finally {
        [Environment]::SetEnvironmentVariable('WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS', $oldBrowserArguments, 'Process')
    }
    $report['launchProcessId'] = $app.Id
    $page = Wait-ForDebugPage $app
    $closed = $app.CloseMainWindow()
    if (-not $app.WaitForExit(15000)) {
        throw 'RM Studio did not close within 15 seconds after CloseMainWindow.'
    }
    $launchPassed = $true
    $report['launch'] = [ordered]@{
        passed = $true
        productionUrl = $page.url
        title = $page.title
        nativeIpcMocked = $false
        closeMainWindowRequested = $closed
        exitedNormally = $true
        exitCode = $app.ExitCode
    }
} catch {
    $failure = $_.Exception.Message
} finally {
    if ($app -and -not $app.HasExited) {
        Stop-Process -Id $app.Id -Force -ErrorAction SilentlyContinue
        $app.WaitForExit(5000) | Out-Null
        $report['launchProcessForceStoppedAfterFailure'] = $true
    }
}

$uninstaller = Join-Path $InstallDir 'uninstall.exe'
if (Test-Path -LiteralPath $uninstaller -PathType Leaf) {
    try {
        $uninstallProcess = Start-Process -FilePath $uninstaller -ArgumentList '/S' -Wait -PassThru
        $deadline = [DateTime]::UtcNow.AddSeconds(30)
        while ((Test-Path -LiteralPath $InstallDir) -and [DateTime]::UtcNow -lt $deadline) {
            Start-Sleep -Milliseconds 250
        }
        $remainingFiles = @()
        if (Test-Path -LiteralPath $InstallDir) {
            $remainingFiles = @(Get-ChildItem -LiteralPath $InstallDir -Recurse -File | ForEach-Object { $_.FullName })
        }
        $uninstallPassed = $uninstallProcess.ExitCode -eq 0 -and -not (Test-Path -LiteralPath $InstallDir)
        $report['uninstall'] = [ordered]@{
            passed = $uninstallPassed
            exitCode = $uninstallProcess.ExitCode
            installDirectoryRemoved = -not (Test-Path -LiteralPath $InstallDir)
            remainingFiles = $remainingFiles
        }
    } catch {
        $report['uninstall'] = [ordered]@{ passed = $false; error = $_.Exception.Message }
        if (-not $failure) { $failure = $_.Exception.Message }
    }
} else {
    $report['uninstall'] = [ordered]@{ passed = $false; error = 'Uninstaller was not available.' }
    if (-not $failure) { $failure = 'Uninstaller was not available.' }
}

$report['installPassed'] = $installPassed
$report['launchPassed'] = $launchPassed
$report['uninstallPassed'] = $uninstallPassed
$report['overallPassed'] = [bool]($installPassed -and $launchPassed -and $uninstallPassed -and -not $failure)
$report['cleanWindowsEnvironmentVerified'] = $report['overallPassed']
if ($failure) { $report['error'] = $failure }
Write-Report $report

if (-not $report.overallPassed) {
    throw "Clean Windows validation failed. Report: $ReportPath. Error: $failure"
}
Write-Host "Installation, production launch, and uninstall passed. Report: $ReportPath"
