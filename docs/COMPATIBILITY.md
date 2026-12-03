# Developer Preview compatibility

The v0.1.0 source-only preview was compiled and run on macOS Monterey 12.7.6 on Intel x86_64. The other rows describe source review and test plans.

| Target | Source review | Compiled | Unit tests | Integration tests | Runtime |
| --- | --- | --- | --- | --- | --- |
| `x86_64-apple-darwin` | Unix descriptor paths and macOS fixture cfgs reviewed | PASS | PASS | PASS | PASS on Monterey 12.7.6 |
| `aarch64-apple-darwin` | Same Unix/macOS paths, target-specific behavior unverified | NOT TESTED | NOT TESTED | NOT TESTED | NOT TESTED |
| `x86_64-unknown-linux-gnu` | Unix reader and Linux libc interfaces reviewed | NOT TESTED | NOT TESTED | NOT TESTED | NOT TESTED |
| `aarch64-unknown-linux-gnu` | Unix reader and Linux libc interfaces reviewed | NOT TESTED | NOT TESTED | NOT TESTED | NOT TESTED |
| `x86_64-pc-windows-msvc` | Non-Unix stubs and portable interfaces reviewed | NOT TESTED | NOT TESTED | NOT TESTED | NOT TESTED |

On non-Unix targets the source returns `scope_unavailable` for the native Git and MP4 readers and rejects scoped MCP at startup. Loading a local registry catalog and verifying local registry artifacts return `unsupported_platform`. Bundled metadata discovery has a portable code path. Windows behavior awaits runtime checks. [Scope design](REGISTRY_SECURITY.md) · [MCP scope](MCP_SPEC.md)

The verified Intel Mach-O build records deployment target **10.12** and SDK **13.1**. The deployment load command is a linker setting. Runtime verification applies to macOS **12.7.6**. Source builds were tested with Rust/Cargo 1.100.1, Rust edition 2024, Apple Clang 14.0.0 and Apple's Command Line Tools. The minimum supported Rust version is **UNVERIFIED**. Native CI uses each runner's system linker, including MSVC for Windows. [Rust macOS target requirements](https://doc.rust-lang.org/rustc/platform-support/apple-darwin.html)

Python is optional for the Rust CLI. The standalone smoke test uses Python 3 standard-library modules. Phase 9 verification and inventory tooling used Python 3.13.1. Independent source regressions can also use Git, SQLite, FFmpeg/ffprobe, or Codex CLI as specified by each harness. [Conformance](CONFORMANCE.md)

The manual GitHub Actions workflow covers the five rows. Its definition was prepared locally and remote CI is **NOT RUN**. Runner availability and permissions apply when an authorized maintainer dispatches it. [GitHub-hosted runners](https://docs.github.com/en/actions/how-tos/write-workflows/choose-where-workflows-run/choose-the-runner-for-a-job)
