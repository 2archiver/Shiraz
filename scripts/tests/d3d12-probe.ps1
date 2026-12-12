#requires -Version 5.1
<#
.SYNOPSIS
Shiraz: builds vodka.exe and checks how it starts D3D12 without the Agility SDK beside it.
.DESCRIPTION
Checks that the program exports D3D12SDKVersion and D3D12SDKPath, that d3d12.dll is
delay-loaded (so agility::choose sets the version before Windows reads it), and that the
program makes a D3D12 device with no D3D12\ folder beside it (SHIRAZ_PROBE_D3D12=1).
#>
[CmdletBinding()]
param()
$ErrorActionPreference = 'Stop'

$repo = (Get-Item -LiteralPath (Join-Path $PSScriptRoot '..\..')).FullName
Push-Location -LiteralPath $repo
try {
    $ErrorActionPreference = 'Continue'
    & cargo build --locked -p larp --bin vodka
    if ($LASTEXITCODE -ne 0) { throw "cargo build failed with exit code $LASTEXITCODE." }
    $ErrorActionPreference = 'Stop'
    $exe = Join-Path $repo 'target\debug\vodka.exe'
    if (Test-Path -LiteralPath (Join-Path $repo 'target\debug\D3D12')) { throw 'target\debug\D3D12 exists; the probe needs it absent.' }

    $vswhere = Join-Path ${env:ProgramFiles(x86)} 'Microsoft Visual Studio\Installer\vswhere.exe'
    $vs = & $vswhere -latest -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath
    $dumpbin = Get-ChildItem -Path (Join-Path $vs 'VC\Tools\MSVC') -Recurse -Filter dumpbin.exe |
        Where-Object { $_.FullName -match 'Hostx64\\x64' } | Select-Object -First 1
    if (-not $dumpbin) { throw 'dumpbin.exe not found.' }

    $exports = (& $dumpbin.FullName /nologo /exports $exe) -join "`n"
    foreach ($name in 'D3D12SDKVersion', 'D3D12SDKPath') {
        if ($exports -notmatch "\b$name\b") { throw "vodka.exe does not export $name." }
    }
    Write-Host 'exports: D3D12SDKVersion and D3D12SDKPath present'

    $imports = (& $dumpbin.FullName /nologo /imports $exe) -join "`n"
    $parts = $imports -split 'delay load imports', 2
    if ($parts[0] -match '(?im)^\s*d3d12\.dll\s*$') { throw 'd3d12.dll is a plain import; Windows would read the version before main.' }
    if ($parts.Count -lt 2 -or $parts[1] -notmatch '(?i)d3d12\.dll') { throw 'd3d12.dll is not among the delay-load imports.' }
    Write-Host 'imports: d3d12.dll is delay-loaded'

    $env:SHIRAZ_PROBE_D3D12 = '1'
    $ErrorActionPreference = 'Continue'
    $out = & $exe 2>&1 | Out-String
    $code = $LASTEXITCODE
    $ErrorActionPreference = 'Stop'
    Remove-Item Env:\SHIRAZ_PROBE_D3D12
    Write-Host $out
    if ($code -ne 0 -or $out -notmatch 'device made') { throw "vodka.exe made no D3D12 device without D3D12\ beside it (exit $code)." }
    Write-Host 'D3D12 probe passed.'
} finally {
    Pop-Location
}
