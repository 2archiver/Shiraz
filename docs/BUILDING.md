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
.\scripts\check.ps1            # Check the old renderer's runtime and the launcher
.\scripts\build-release.ps1    # Make dist\shiraz-win64.zip and SHA256SUMS.txt
```

**Only `build-release.ps1` gives a Shiraz that plays with the native renderer**, as the downloads do. It also builds the native renderer in `native\` (its own Cargo workspace) and puts it in the zip's `native` folder beside the launcher. Extract the whole zip into one folder and start `vodka-launcher.exe`.

The release script downloads FSR, XeSS and DittoSR and checks them against known hashes.

A plain `cargo build --release` in the repository's top folder builds only Shiraz's old renderer, `vodka.exe`, which 3.6 keeps as a fall-back. It doesn't build the native renderer. To build that alone: `cd native`, then `cargo build --release -p darner-native -p shiraz-native-start` with `DXC` set.

Releases are built by the **Release** workflow on GitHub Actions, with the full source published alongside.

## Americas Launcher

[Americas Launcher](https://github.com/isaac-btw/AmericasLauncher)'s custom runner runs `cargo build --release` and starts the program it makes, so with Shiraz 3.6 it gets only the old renderer, not the native one. For the native renderer, use a Shiraz release or `build-release.ps1`.

To run [Benchmark mode](../README.md#benchmark-mode) with a source build, set `SHIRAZ_BENCHMARK=1` before the game starts.
