# Installation

## Source checkout

Build from the repository root with Rust and Cargo 1.100.1, an edition 2024 toolchain, and a native linker. The verified Intel macOS environment uses Apple Command Line Tools, Apple Clang 14.0.0, and SDK 13.1. On Linux, use the native system linker. On Windows, use the x86_64 MSVC Rust toolchain and the Microsoft C++ build tools. The lockfile fixes the dependency versions. The minimum supported Rust version remains unverified.

```sh
cargo build --release --workspace --locked
```

On macOS and Linux:

```sh
./target/release/rangkern --version
```

On Windows PowerShell:

```powershell
.\target\release\rangkern.exe --version
```

Use `--offline` when the locked dependencies are already cached. Run the built executable by its path. The [quickstart](QUICKSTART.md) includes reproducible source examples.

The source-only preview ships without prebuilt executables. [Compatibility and tooling](COMPATIBILITY.md)
