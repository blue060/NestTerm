# Install only inside a fresh, GitHub-hosted Windows runner.
$ErrorActionPreference = 'Stop'
if ($env:GITHUB_ACTIONS -ne 'true' -or $env:RUNNER_OS -ne 'Windows' -or $env:RUNNER_ENVIRONMENT -ne 'github-hosted') {
    throw 'Requires a fresh GitHub-hosted Windows runner'
}
$packages = @(Get-ChildItem 'src-tauri/target/release/bundle/nsis/*-setup.exe')
if ($packages.Count -ne 1) { throw "Expected one NSIS installer" }
$dir = Join-Path $env:RUNNER_TEMP ("NestTerm-" + [guid]::NewGuid())
$installer = Start-Process -FilePath $packages[0].FullName -ArgumentList "/S /D=$dir" -Wait -PassThru
if ($installer.ExitCode -ne 0) { throw "NSIS failed $($installer.ExitCode)" }
$binary = Join-Path $dir 'termnest.exe'
$uninstaller = Join-Path $dir 'uninstall.exe'
if (!(Test-Path $binary) -or !(Test-Path $uninstaller)) { throw 'Incomplete installation' }
$client = Start-Process -FilePath $binary -PassThru
try {
    $deadline = (Get-Date).AddSeconds(45)
    do {
        Start-Sleep -Milliseconds 500
        $client.Refresh()
        if ($client.HasExited) { throw "NestTerm exited $($client.ExitCode)" }
    } until ($client.MainWindowHandle -ne 0 -or (Get-Date) -gt $deadline)
    if ($client.MainWindowHandle -eq 0 -or !$client.Responding) { throw 'Main window unavailable' }
    Write-Output "NestTerm started, window $($client.MainWindowTitle)"
} finally {
    if (!$client.HasExited) {
        $null = $client.CloseMainWindow()
        if (!$client.WaitForExit(8000)) { $client.Kill() }
    }
    $uninstall = Start-Process -FilePath $uninstaller -ArgumentList "/S _?=$dir" -PassThru -Wait
    if ($uninstall.ExitCode -ne 0 -or (Test-Path $binary)) { throw 'Uninstall failed' }
}
