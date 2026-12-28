# Building Shiraz

You don't need this to play. [Download a release](https://github.com/2archiver/Shiraz/releases/latest) instead.

## What to install

- **Git**: build from a `git clone` of this repository. GitHub's "Download ZIP" of the source can't build a release, because the release script reads the commit it's on.
- **Rust**, through rustup. The version is set in `rust-toolchain.toml`.
- **Visual Studio Build Tools**, with the C++ x64 workload and the Windows SDK.
- **DirectX Shader Compiler**, an x64 version that accepts `-HV 2021`. Set `DXC` to choose one.
- **Node.js 24**, **pnpm 11** and **Microsoft Edge WebView2**, for the launcher.

## Build it

```powershell
git clone https://github.com/2archiver/Shiraz
cd Shiraz
.\scripts\check.ps1            # Check the launcher and vodka.exe
.\scripts\build-release.ps1    # Make dist\shiraz-win64.zip and SHA256SUMS.txt
```

`build-release.ps1` gives the same Shiraz as the downloads: it builds the launcher, the native renderer in `native\` (its own Cargo workspace) into the zip's `native` folder, and `vodka.exe`. Extract the whole zip into one folder and start `vodka-launcher.exe`. Since 3.7 the native renderer is the only one, so every Shiraz built this way plays with it.

The release script downloads FSR, XeSS and DittoSR and checks them against known hashes.

A plain `cargo build --release` in the repository's top folder builds only `vodka.exe`, the small program that opens the launcher beside it (Shiraz 3.5's updater needs a file of that name). With no launcher beside it, it says so and starts nothing. To build the native renderer alone: `cd native`, then `cargo build --release -p darner-native -p shiraz-native-start` with `DXC` set.

Releases are built by the **Release** workflow on GitHub Actions, with the full source published alongside.

## Americas Launcher

[Americas Launcher](https://github.com/isaac-btw/AmericasLauncher)'s custom runner runs `cargo build --release` and starts the program it makes. With Shiraz 3.7 that is `vodka.exe`, which only opens a launcher beside it, so the runner can't play Shiraz by itself any more. Point it at a Shiraz release or a `build-release.ps1` build instead.

To run [Benchmark mode](../README.md#benchmark-mode) with a source build, set `SHIRAZ_BENCHMARK=1` before the game starts.
