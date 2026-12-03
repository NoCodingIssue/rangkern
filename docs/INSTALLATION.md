# Installation

## Source checkout

Build from the repository root with Rust and Cargo 1.100.1, an edition 2024 toolchain, and a native linker. The verified Intel macOS environment uses Apple Command Line Tools, Apple Clang 14.0.0, and SDK 13.1. The lockfile fixes the dependency versions. The minimum supported Rust version remains unverified.

```sh
cargo build --release --workspace --locked
./target/release/rangkern --version
```

Use `--offline` when the locked dependencies are already cached. Run the built executable by its path. The [quickstart](QUICKSTART.md) includes reproducible source examples.

The source-only preview ships without prebuilt executables. [Compatibility and tooling](COMPATIBILITY.md)
