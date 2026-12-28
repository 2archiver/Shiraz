# Run with Windows PowerShell. Exercises the real packager without Cargo, DXC or NSIS.
$ErrorActionPreference = 'Stop'
$temp = [IO.Path]::GetTempPath()
$fixture = Join-Path $temp ('shiraz-package-[local]-' + [guid]::NewGuid().ToString('N'))
$packager = Join-Path $fixture 'scripts\build-release.ps1'
$target = Join-Path $fixture 'target'

function Set-FixtureFile([string]$Name, [string]$Content) {
    $path = Join-Path $fixture $Name
    [void][IO.Directory]::CreateDirectory([IO.Path]::GetDirectoryName($path))
    [IO.File]::WriteAllText($path, $Content)
}

# No commits needed. Leave status to Git so the test exercises its real porcelain output.
function git {
    if ($args[2] -eq 'rev-parse') { return 'a' * 40 }
    & git.exe @args
}

function Assert-PackageFailure([string]$Pattern) {
    try {
        & $packager -TargetDir $target -SkipBuild -SkipInstaller
    } catch {
        if ($_.Exception.Message -notmatch $Pattern) { throw }
        return
    }
    throw "Expected packaging to fail with '$Pattern'."
}

try {
    [void][IO.Directory]::CreateDirectory((Split-Path -Parent $packager))
    Copy-Item -LiteralPath (Join-Path $PSScriptRoot '..\build-release.ps1') -Destination $packager
    foreach ($file in @('LICENSE', 'README.md', 'crates/larp-ultrawide/CREDITS.txt',
        'crates/larp-gpu/d3d12ma/LICENSE.txt', 'crates/larp-gpu/d3d12ma/NOTICES.txt',
        'third-party/open-frame-gen/LICENSE.txt')) {
        Set-FixtureFile $file 'fixture'
    }
    # Shiraz bundles FSR and XeSS: stand in for get-runtimes.ps1 without the network.
    Set-FixtureFile 'scripts/get-runtimes.ps1' (@(
        'param([string]$Destination, [string[]]$Components)',
        '$files = @{ fsr = @(''amd_fidelityfx_loader_dx12.dll'', ''amd_fidelityfx_upscaler_dx12.dll'', ''amd_fidelityfx_framegeneration_dx12.dll'', ''LICENSE.md''); xess = @(''libxess.dll'', ''libxess_fg.dll'', ''libxell.dll'', ''LICENSE.txt''); dittosr = @(''amd_fidelityfx_dx12.dll'', ''LICENSE.txt'', ''THIRD-PARTY-NOTICES.md'', ''LICENSE-snapdragon-gsr.txt'', ''LICENSE-ffx_api.txt'', ''LICENSE-cortao.txt'', ''LICENSE-optiscaler.txt'') }',
        'foreach ($folder in $files.Keys) { foreach ($name in $files[$folder]) { [IO.File]::WriteAllText((Join-Path (Join-Path $Destination $folder) $name), ''fixture'') } }'
    ) -join "`n")
    $package = 'name = "larp-launcher"' + "`n" + 'version = "1.2.3"'
    $lock = 'launcher/src-tauri/Cargo.lock'
    Set-FixtureFile 'launcher/src-tauri/Cargo.toml' "[package]`n$package"
    Set-FixtureFile $lock "version = 4`n[[package]]`n$package"
    Set-FixtureFile 'launcher/package.json' '{"version":"1.2.3"}'
    Set-FixtureFile 'launcher/src-tauri/tauri.conf.json' '{"version":"1.2.3"}'
    Set-FixtureFile 'CHANGELOG.md' "## Unreleased`n## 1.2.3 - Example"
    $linux = @('linux/setup.sh', 'linux/run.sh', 'linux/common.sh', 'linux/README.md')
    foreach ($file in $linux) { Set-FixtureFile $file 'fixture' }
    Set-FixtureFile 'linux/build.sh' 'source only'
    $rust = 'crates/larp-gpu/src/retired_shaders.rs'
    $list = 'const RETIRED: &[&str] = &['
    Set-FixtureFile $rust ($list + " // ignored`n" + '"aaaaaaaaaaaaaaaa.pixel",];')
    $shadow = '191ecaed66eea3b1.compute'
    $odName = "shader-replace/nvidia-od/$shadow.dxil"
    foreach ($shader in 'aaaaaaaaaaaaaaaa.pixel', 'bbbbbbbbbbbbbbbb.compute', $shadow) {
        Set-FixtureFile "shaders/replace/$shader.hlsl" 'fixture'
        Set-FixtureFile "target/shader-replace/$shader.dxil" ('0' * 32)
    }
    Set-FixtureFile "target/$odName" ('2' * 32)
    Set-FixtureFile 'target/shader-replace/nvidia-od/bbbbbbbbbbbbbbbb.compute.dxil' 'unrelated'
    $id = 'VODKA-BUILD-ID:aaaaaaaaaaaa-20260101000000;'
    Set-FixtureFile 'target/x86_64-pc-windows-msvc/release/vodka.exe' $id
    Set-FixtureFile 'target/launcher/release/larp-launcher.exe' $id
    # Shiraz 3.6: the native renderer's three files (no build ID), from <TargetDir>\native.
    $native = @('native/shiraz-native-start.exe', 'native/shiraz-native.exe', 'native/shiraz_native.dll')
    foreach ($file in $native) { Set-FixtureFile "target/native/release/$(Split-Path -Leaf $file)" 'native fixture' }
    & git.exe init --quiet $fixture
    if ($LASTEXITCODE) { throw 'Fixture git init failed.' }
    # Ignore only the baseline files and outputs. New inputs must remain visible.
    $baseline = Get-ChildItem -LiteralPath $fixture -Recurse -File |
        ForEach-Object { $_.FullName.Substring($fixture.Length).Replace('\', '/') }
    Set-FixtureFile '.git/info/exclude' (($baseline + '/dist/') -join "`n")
    foreach ($i in 1..7) { Set-FixtureFile "launcher/src-tauri/icons/icon-$i.png" 'draft' }
    Set-FixtureFile 'dist/VODKA-Setup.exe' 'old installer'
    Set-FixtureFile 'dist/shiraz-win64.zip' 'old zip'
    Set-FixtureFile 'dist/shiraz-win64/README.md' 'old folder'
    $setup = Join-Path $fixture 'dist\VODKA-Setup.exe'
    $zip = Join-Path $fixture 'dist\shiraz-win64.zip'
    # A missing installer tool must be diagnosed before checking an absent
    # binary, even in a checkout whose name contains wildcard characters.
    $oldNsis = $env:MAKENSIS
    try {
        $env:MAKENSIS = 'missing-' + [guid]::NewGuid().ToString('N') + '.exe'
        try {
            & $packager -TargetDir (Join-Path $fixture 'missing') -SkipBuild
            throw 'Expected the installer preflight to fail.'
        } catch {
            if ($_.Exception.Message -notmatch 'MAKENSIS points to') { throw }
        }
    } finally {
        if ($null -eq $oldNsis) { Remove-Item -LiteralPath Env:MAKENSIS -ErrorAction SilentlyContinue }
        else { $env:MAKENSIS = $oldNsis }
    }

    $handle = [IO.File]::Open($setup, 'Open', 'Read', 'None')
    try { Assert-PackageFailure 'VODKA-Setup\.exe' } finally { $handle.Dispose() }
    if ([IO.File]::ReadAllText($zip) -ne 'old zip') { throw 'Published zip with locked installer.' }
    if ([IO.File]::ReadAllText((Join-Path $fixture 'dist\shiraz-win64\README.md')) -ne 'old folder') {
        throw 'Did not restore the previous folder with locked installer.'
    }
    & {
        # Dot-source only the fixture copy, in an isolated scope, to exercise
        # the real environment helper without invoking cargo, pnpm or NSIS.
        . $packager -TargetDir $target -SkipBuild -SkipInstaller
        $key = 'VODKA_FIXTURE_' + [guid]::NewGuid().ToString('N')
        try {
            Invoke-Build $fixture @{ $key = '1' } {
                if ([Environment]::GetEnvironmentVariable($key) -ne '1') { throw 'Variable not set.' }
                $LASTEXITCODE = 0
            }
            if ($null -ne [Environment]::GetEnvironmentVariable($key)) { throw 'Absent variable became empty.' }
            [Environment]::SetEnvironmentVariable($key, 'prior')
            try {
                Invoke-Build $fixture @{ $key = $null } {
                    if ($null -ne [Environment]::GetEnvironmentVariable($key)) { throw 'Variable not removed.' }
                    throw 'Simulated command failure.'
                }
                throw 'Ignored command failure.'
            } catch {
                if ($_.Exception.Message -ne 'Simulated command failure.') { throw }
            }
            if ([Environment]::GetEnvironmentVariable($key) -ne 'prior') { throw 'Variable not restored.' }
        } finally {
            Remove-Item -LiteralPath "Env:$key" -ErrorAction SilentlyContinue
        }
    }
    if (Test-Path -LiteralPath $setup) { throw 'Stale installer survived.' }
    $sums = [IO.File]::ReadAllText((Join-Path $fixture 'dist\SHA256SUMS.txt')).Trim()
    $sumLines = @($sums -split "`r?`n")
    if ($sumLines[0] -ne "$((Get-FileHash -LiteralPath $zip).Hash)  shiraz-win64.zip") { throw 'Incorrect sums.' }
    # The small update zip: every file of the full zip but the 15 runtime files,
    # which SHA256SUMS.txt lists for the updater to check in place.
    $updateZip = Join-Path $fixture 'dist\shiraz-update-win64.zip'
    if ($sumLines[1] -ne "$((Get-FileHash -LiteralPath $updateZip).Hash)  shiraz-update-win64.zip") { throw 'Incorrect update zip sum.' }
    $runtimeLines = @($sumLines | Select-Object -Skip 2)
    if ($runtimeLines.Count -ne 15 -or @($runtimeLines | Where-Object { $_ -cnotmatch '^[0-9a-f]{64}  runtime/(fsr|xess|dittosr)/[^/]+$' }).Count) {
        throw "Incorrect runtime sums: $runtimeLines"
    }
    $full = [IO.Compression.ZipFile]::OpenRead($zip)
    $small = [IO.Compression.ZipFile]::OpenRead($updateZip)
    try {
        $runtimeNames = @($runtimeLines | ForEach-Object { $_.Substring(66 + 'runtime/'.Length) })
        $expectedSmall = @($full.Entries.FullName | Where-Object { $runtimeNames -notcontains $_ })
        if ($expectedSmall.Count -ne $full.Entries.Count - 15) { throw 'The runtime sums do not name the full zip''s runtime files.' }
        if (Compare-Object $expectedSmall @($small.Entries.FullName)) { throw "Unexpected update zip files: $($small.Entries.FullName)" }
    } finally {
        $full.Dispose()
        $small.Dispose()
    }
    $archive = [IO.Compression.ZipFile]::OpenRead($zip)
    try {
        $scripts = @($archive.Entries.FullName -like 'linux/*')
        if (Compare-Object $linux $scripts) { throw "Unexpected Linux files: $scripts" }
        $nativeEntries = @($archive.Entries.FullName -like 'native/*')
        if (Compare-Object $native $nativeEntries) { throw "Unexpected native files: $nativeEntries" }
        $shaders = @($archive.Entries.FullName -like 'shader-replace/*')
        $expected = @('shader-replace/bbbbbbbbbbbbbbbb.compute.dxil', "shader-replace/$shadow.dxil", $odName)
        if (Compare-Object $expected $shaders) {
            throw "Unexpected packaged shaders: $shaders"
        }
        $reader = [IO.StreamReader]::new($archive.GetEntry($odName).Open())
        try {
            if ($reader.ReadToEnd() -ne ('2' * 32)) { throw 'Wrong Blackwell shader in ZIP.' }
        } finally { $reader.Dispose() }
    } finally { $archive.Dispose() }

    $odPath = Join-Path $fixture "target/$odName"
    Remove-Item -LiteralPath $odPath
    Assert-PackageFailure 'Missing shader output .*nvidia-od'
    Set-FixtureFile "target/$odName" 'short'
    Assert-PackageFailure 'nvidia-od.*incomplete or stale'
    Set-FixtureFile "target/$odName" ('0' * 32)
    Assert-PackageFailure 'identical to the optimized shader'
    Set-FixtureFile "target/$odName" ('2' * 32)
    [IO.File]::SetLastWriteTimeUtc($odPath, [DateTime]::UtcNow.AddDays(-1))
    Assert-PackageFailure 'nvidia-od.*incomplete or stale'
    Set-FixtureFile "target/$odName" ('2' * 32)
    $extra = 'dist/shiraz-win64/shader-replace/nvidia-od/bbbbbbbbbbbbbbbb.compute.dxil'
    Set-FixtureFile $extra 'user file'
    Assert-PackageFailure 'Move .*nvidia-od.*bbbbbbbbbbbbbbbb'
    Remove-Item -LiteralPath (Join-Path $fixture $extra)
    $nativeDll = 'target/native/release/shiraz_native.dll'
    Remove-Item -LiteralPath (Join-Path $fixture $nativeDll)
    Assert-PackageFailure 'Release executable missing at .*shiraz_native\.dll'
    Set-FixtureFile $nativeDll ''
    Assert-PackageFailure 'shiraz_native\.dll.* is empty'
    Set-FixtureFile $nativeDll 'native fixture'
    Set-FixtureFile 'dist/shiraz-win64/native/render.pack' 'made by the native start'
    Assert-PackageFailure 'Move .*native.*render\.pack'
    Remove-Item -LiteralPath (Join-Path $fixture 'dist/shiraz-win64/native/render.pack')
    & $packager -TargetDir $target -SkipBuild -SkipInstaller

    Set-FixtureFile $lock ("[[package]]`n$package" -replace '1\.2\.3', '1.2.4')
    Assert-PackageFailure 'Versions disagree: .*Cargo\.lock=1\.2\.4'
    Set-FixtureFile $lock ("[[package]]`n$package" -replace 'larp-launcher', 'other')
    Assert-PackageFailure 'Expected one larp-launcher package'
    Set-FixtureFile $lock "[[package]]`n$package"
    Set-FixtureFile 'launcher/package.json' '{}'
    Assert-PackageFailure 'Versions disagree'
    Set-FixtureFile 'launcher/package.json' '{"version":"1.2.3"}'
    # Shiraz 3.1: a .0 release's changelog heading has two parts (## 1.2); another fails.
    $zero = $package -replace '1\.2\.3', '1.2.0'
    Set-FixtureFile 'launcher/src-tauri/Cargo.toml' "[package]`n$zero"
    Set-FixtureFile $lock "version = 4`n[[package]]`n$zero"
    Set-FixtureFile 'launcher/package.json' '{"version":"1.2.0"}'
    Set-FixtureFile 'launcher/src-tauri/tauri.conf.json' '{"version":"1.2.0"}'
    Set-FixtureFile 'CHANGELOG.md' "## Unreleased`n## 1.2 - Example"
    & $packager -TargetDir $target -SkipBuild -SkipInstaller
    Set-FixtureFile 'CHANGELOG.md' "## Unreleased`n## 1.3 - Example"
    Assert-PackageFailure 'Versions disagree: .*CHANGELOG\.md=1\.3'
    Set-FixtureFile 'launcher/src-tauri/Cargo.toml' "[package]`n$package"
    Set-FixtureFile $lock "version = 4`n[[package]]`n$package"
    Set-FixtureFile 'launcher/package.json' '{"version":"1.2.3"}'
    Set-FixtureFile 'launcher/src-tauri/tauri.conf.json' '{"version":"1.2.3"}'
    Set-FixtureFile 'CHANGELOG.md' "## Unreleased`n## 1.2.3 - Example"
    foreach ($bad in 'missing', "$list];", ($list + '"aaaaaaaaaaaaaaaa.pixel", UNKNOWN];')) {
        Set-FixtureFile $rust $bad
        Assert-PackageFailure 'RETIRED'
    }
    Set-FixtureFile $rust ($list + '"aaaaaaaaaaaaaaaa.pixel"];')
    Set-FixtureFile 'launcher/src-tauri/icons/icon-8.png' 'unexpected'
    Assert-PackageFailure '\?\? launcher/src-tauri/icons/icon-8\.png'
    Remove-Item -LiteralPath (Join-Path $fixture 'launcher/src-tauri/icons/icon-8.png')
    Set-FixtureFile 'shaders/replace/local.hlsli' 'untracked'
    Assert-PackageFailure '\?\? shaders/replace/local\.hlsli'
    Set-FixtureFile 'target/shader-replace/bbbbbbbbbbbbbbbb.compute.dxil' ('1' * 32)
    Set-FixtureFile "target/shader-replace/$shadow.dxil" ('0' * 32)
    Set-FixtureFile "target/$odName" ('2' * 32)
    & $packager -TargetDir $target -SkipBuild -SkipInstaller -AllowDirty
    Write-Host 'Release packaging checks passed.'
} finally {
    if ((Test-Path -LiteralPath $fixture) -and (Resolve-Path -LiteralPath $fixture).ProviderPath -eq $fixture -and
        $fixture.StartsWith($temp, [StringComparison]::OrdinalIgnoreCase)) {
        Remove-Item -LiteralPath $fixture -Recurse -Force
    }
}
