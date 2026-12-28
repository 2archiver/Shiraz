# Building Shiraz

You don't need this to play. [Download a release](https://github.com/2archiver/Shiraz/releases/latest) instead.

## What to install

- **Rust**, through rustup. The version is set in `rust-toolchain.toml`.
- **Visual Studio Build Tools**, with the C++ x64 workload and the Windows SDK.
- **DirectX Shader Compiler**, an x64 version that accepts `-HV 2021`. Set `DXC` to choose one.
- **Node.js 24**, **pnpm 11** and **Microsoft Edge WebView2**, for the launcher.

## Build it

```powershell
.\scripts\check.ps1            # Check the runtime and launcher
.\scripts\build-release.ps1    # Make dist\shiraz-win64.zip and SHA256SUMS.txt
```

The release script downloads FSR and XeSS and checks them against known hashes. If you move a build, keep the `shader-replace` folder beside `vodka.exe`.

Releases are built by the **Release** workflow on GitHub Actions, with the full source published alongside.

## Use it with Americas Launcher

[Americas Launcher](https://github.com/isaac-btw/AmericasLauncher) can build Shiraz as a custom runner. This was checked with its version 3.0.6.

1. Paste `https://github.com/2archiver/Shiraz` under **Settings > Custom Runners**.
2. Pick it on **Launch** and press **Install / Update**.
3. Custom runners have no Runtime page, so run this once in the runner's source folder:

```powershell
.\scripts\get-runtimes.ps1 -Destination target\release -Components D3D12,SDL3,FSR,XeSS
```

To run [Benchmark mode](../README.md#benchmark-mode) this way, set `SHIRAZ_BENCHMARK=1` before the game starts.
