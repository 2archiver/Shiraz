#requires -Version 5.1
<#
.SYNOPSIS
Shiraz: builds vodka.exe and checks how it starts D3D12 without the Agility SDK beside it.
.DESCRIPTION
Checks that the program exports D3D12SDKVersion and D3D12SDKPath, that d3d12.dll is
delay-loaded (so agility::choose sets the version before Windows reads it), that a copy with no
D3D12\ folder beside it makes a D3D12 device on Windows' own runtime, and that the build put
the Agility SDK runtime in D3D12\ (build.rs), with which the program makes a device that has
enhanced barriers, as the layer requires (SHIRAZ_PROBE_D3D12=1).
#>
[CmdletBinding()]
param()
$ErrorActionPreference = 'Stop'

$repo = (Get-Item -LiteralPath (Join-Path $PSScriptRoot '..\..')).FullName
Push-Location -LiteralPath $repo
try {
    # Take the runtimes away, so the build script has to fetch them again and say so.
    foreach ($file in 'D3D12', 'fsr', 'SDL3.dll') {
        $path = Join-Path $repo "target\debug\$file"
        if (Test-Path -LiteralPath $path) { Remove-Item -LiteralPath $path -Recurse -Force }
    }
    $ErrorActionPreference = 'Continue'
    $built = & cargo build --locked -p larp --bin vodka 2>&1 | Out-String
    $code = $LASTEXITCODE
    $ErrorActionPreference = 'Stop'
    Write-Host $built
    if ($code -ne 0) { throw "cargo build failed with exit code $code." }
    if ($built -notmatch 'runtimes: D3D12 \(Agility SDK 620\), FSR and SDL3 are in') { throw 'The build did not say that it fetched the runtimes.' }
    Write-Host 'build: fetched the runtimes and said so'
    $exe = Join-Path $repo 'target\debug\vodka.exe'
    $vswhere = Join-Path ${env:ProgramFiles(x86)} 'Microsoft Visual Studio\Installer\vswhere.exe'
    $vs = & $vswhere -latest -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath
    $dumpbin = Get-ChildItem -Path (Join-Path $vs 'VC\Tools\MSVC') -Recurse -Filter dumpbin.exe |
        Where-Object { $_.FullName -match 'Hostx64\\x64' } | Select-Object -First 1
    if (-not $dumpbin) { throw 'dumpbin.exe not found.' }

    $exports = (& $dumpbin.FullName /nologo /exports $exe) -join "`n"
    foreach ($name in 'D3D12SDKVersion', 'D3D12SDKPath', 'NvOptimusEnablement', 'AmdPowerXpressRequestHighPerformance') {
        if ($exports -notmatch "\b$name\b") { throw "vodka.exe does not export $name." }
    }
    Write-Host 'exports: D3D12SDKVersion, D3D12SDKPath and the discrete-GPU requests present'

    $imports = (& $dumpbin.FullName /nologo /imports $exe) -join "`n"
    $parts = $imports -split 'delay load imports', 2
    if ($parts[0] -match '(?im)^\s*d3d12\.dll\s*$') { throw 'd3d12.dll is a plain import; Windows would read the version before main.' }
    if ($parts.Count -lt 2 -or $parts[1] -notmatch '(?i)d3d12\.dll') { throw 'd3d12.dll is not among the delay-load imports.' }
    Write-Host 'imports: d3d12.dll is delay-loaded'

    function Invoke-Probe([string]$Program) {
        $env:SHIRAZ_PROBE_D3D12 = '1'
        $ErrorActionPreference = 'Continue'
        $out = & $Program 2>&1 | Out-String
        $code = $LASTEXITCODE
        $ErrorActionPreference = 'Stop'
        Remove-Item Env:\SHIRAZ_PROBE_D3D12
        Write-Host $out
        @{ Out = $out; Code = $code }
    }

    # 1. A copy alone in a folder: Windows' own runtime.
    $alone = Join-Path ([IO.Path]::GetTempPath()) ('shiraz-probe-' + [guid]::NewGuid().ToString('N'))
    New-Item -ItemType Directory -Path $alone | Out-Null
    try {
        Copy-Item -LiteralPath $exe -Destination $alone
        $r = Invoke-Probe (Join-Path $alone 'vodka.exe')
        if ($r.Code -ne 0 -or $r.Out -notmatch 'device made') { throw "With no D3D12\ beside it, vodka.exe made no D3D12 device (exit $($r.Code))." }
        if ($r.Out -notmatch "using Windows' own runtime") { throw 'With no D3D12\ beside it, vodka.exe did not pick Windows'' own runtime.' }
        if ($r.Out -notmatch '(?i)runtime file .*\\System32\\D3D12Core\.dll') { throw 'With no D3D12\ beside it, the loaded D3D12Core.dll is not Windows'' own.' }
    } finally {
        # The probe's process can still hold vodka.exe for a moment after it exits: try for a few
        # seconds, and a folder left in the temp folder doesn't fail the check.
        for ($i = 0; $i -lt 20 -and (Test-Path -LiteralPath $alone); $i++) {
            try { Remove-Item -LiteralPath $alone -Recurse -Force -ErrorAction Stop } catch { Start-Sleep -Milliseconds 500 }
        }
        if (Test-Path -LiteralPath $alone) { Write-Warning "The probe's temp folder $alone could not be removed." }
    }
    Write-Host 'probe 1 passed: no D3D12\ beside it, device made on Windows'' own runtime.'

    # 2. As built: build.rs put the Agility SDK runtime in D3D12\, FSR in fsr\ and SDL3.dll beside it.
    foreach ($file in 'D3D12\D3D12Core.dll', 'fsr\amd_fidelityfx_loader_dx12.dll', 'SDL3.dll') {
        if (-not (Test-Path -LiteralPath (Join-Path $repo "target\debug\$file"))) { throw "The build did not put $file beside vodka.exe." }
    }
    $r = Invoke-Probe $exe
    if ($r.Code -ne 0 -or $r.Out -notmatch 'Agility SDK 620 from D3D12') { throw "As built, vodka.exe did not use the Agility SDK runtime (exit $($r.Code))." }
    if ($r.Out -notmatch 'enhanced barriers true') { throw 'As built, the device has no enhanced barriers, which the layer requires.' }
    if ($r.Out -notmatch '(?i)runtime file .*\\target\\debug\\D3D12\\D3D12Core\.dll') { throw 'As built, the loaded D3D12Core.dll is not the one in D3D12\ beside the program.' }
    Write-Host 'probe 2 passed: as built, Agility SDK 620 from D3D12\, device with enhanced barriers.'

    # 3. A source checkout whose build left no runtimes (Americas Launcher's custom runner did):
    #    the program fetches them itself with the checkout's script before D3D12 loads.
    $checkout = Join-Path ([IO.Path]::GetTempPath()) ('shiraz probe ' + [guid]::NewGuid().ToString('N'))
    $release = Join-Path $checkout 'target\release'
    New-Item -ItemType Directory -Path $release, (Join-Path $checkout 'scripts') | Out-Null
    try {
        Copy-Item -LiteralPath $exe -Destination $release
        Copy-Item -LiteralPath (Join-Path $repo 'scripts\get-runtimes.ps1') -Destination (Join-Path $checkout 'scripts')
        $r = Invoke-Probe (Join-Path $release 'vodka.exe')
        if ($r.Out -notmatch 'D3D12 runtime: fetched D3D12, FSR and SDL3') { throw 'With no runtimes beside it in a checkout, vodka.exe did not fetch them.' }
        if (-not (Test-Path -LiteralPath (Join-Path $release 'fsr\amd_fidelityfx_loader_dx12.dll'))) { throw 'After fetching, there is no FSR loader in fsr\ beside the program.' }
        if ($r.Code -ne 0 -or $r.Out -notmatch 'Agility SDK 620 from D3D12') { throw "After fetching, vodka.exe did not use the Agility SDK runtime (exit $($r.Code))." }
        if ($r.Out -notmatch 'enhanced barriers true') { throw 'After fetching, the device has no enhanced barriers.' }
        if ($r.Out -notmatch '(?i)runtime file .*\\release\\D3D12\\D3D12Core\.dll') { throw 'After fetching, the loaded D3D12Core.dll is not the fetched one.' }
    } finally {
        Remove-Item -LiteralPath $checkout -Recurse -Force
    }
    Write-Host 'probe 3 passed: in a checkout with no runtimes, the program fetched them and used Agility SDK 620.'
    Write-Host 'D3D12 probe passed.'
} finally {
    Pop-Location
}
