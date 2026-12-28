#requires -Version 5.1

<#
.SYNOPSIS
Extracts a Shiraz zip as a player does, into a folder with a space in its name, and has its
launcher find and start both renderers from there.
.DESCRIPTION
Shiraz 3.7's launcher looked for the native renderer in its settings folder instead of the
folder it was extracted to, and no check ran the zip's own launcher. No game is needed: the
native start is run on an empty folder and must say that the game isn't there.
#>
[CmdletBinding()]
param([Parameter(Mandatory)][string]$Zip)

$ErrorActionPreference = 'Stop'
$root = Join-Path ([IO.Path]::GetTempPath()) ('shiraz start ' + [guid]::NewGuid().ToString('N').Substring(0, 8))
$install = Join-Path $root 'my games 2.0\shiraz-win64'
$settings = Join-Path $root 'settings folder'
try {
    New-Item -ItemType Directory -Force -Path $install, $settings | Out-Null
    Expand-Archive -LiteralPath $Zip -DestinationPath $install
    $launcher = Join-Path $install 'vodka-launcher.exe'
    $run = Start-Process -FilePath $launcher -ArgumentList '--check-install', "`"$settings`"" -WorkingDirectory $settings -PassThru
    $null = $run.Handle # Keeps the exit code readable.
    if (-not $run.WaitForExit(120000)) {
        $run.Kill()
        throw 'The launcher did not end its check in two minutes.'
    }
    $report = Join-Path $settings 'check-install.txt'
    $said = if (Test-Path -LiteralPath $report) { Get-Content -Raw -LiteralPath $report } else { '(nothing)' }
    Write-Host $said
    if ($run.ExitCode -ne 0) { throw "The launcher from the zip can't start both renderers (exit code $($run.ExitCode))." }
    if ($said -notlike "*$install\native\shiraz-native-start.exe*") { throw 'The native renderer was not started from the folder of the zip.' }
    Write-Host 'Both renderers start from the zip.'
} finally {
    Remove-Item -LiteralPath $root -Recurse -Force -ErrorAction SilentlyContinue
}
