# Developer Preview compatibility

The v0.1.0 source-only preview passed the five native runner jobs below at release commit `7579be73c324f13cbd2380d887ccd5d74b0e6b09` using Rust and Cargo 1.100.1. Each job ran formatting, locked compilation, strict Clippy, workspace tests, a locked release build, and the independent preview smoke test. The generated native source tamper check also passed on the four Unix runners. [Completed GitHub Actions run](https://github.com/NoCodingIssue/rangkern/actions/runs/47056479787)

| Target | GitHub runner | Release smoke verification |
| --- | --- | --- |
| `x86_64-apple-darwin` | `macos-15-intel` | Pass, includes scoped Git and MP4 |
| `aarch64-apple-darwin` | `macos-15` | Pass, includes scoped Git and MP4 |
| `x86_64-unknown-linux-gnu` | `ubuntu-24.04` | Pass, includes scoped Git and MP4 |
| `aarch64-unknown-linux-gnu` | `ubuntu-24.04-arm` | Pass, includes scoped Git and MP4 |
| `x86_64-pc-windows-msvc` | `windows-2025` | Pass, portable CLI and MCP plus fail-closed checks |

On Windows and other non-Unix targets, native Git and MP4 readers return `scope_unavailable` and scoped MCP is rejected at startup. Loading a local registry catalog and verifying local registry artifacts return `unsupported_platform`. Bundled metadata discovery is portable. The Windows smoke test exercised the Git and MP4 denials, scoped MCP rejection, local artifact verification denial, and the unscoped server. [Scope design](REGISTRY_SECURITY.md) · [MCP scope](MCP_SPEC.md)

Separate local verification on Intel macOS Monterey **12.7.6** used Rust and Cargo 1.100.1, edition 2024, Apple Clang 14.0.0, and SDK 13.1. The local Intel Mach-O build records deployment target **10.12** as a linker setting. The oldest supported macOS version and minimum supported Rust version remain unverified. Native CI uses each runner's system linker, including MSVC for Windows. [Rust macOS target requirements](https://doc.rust-lang.org/rustc/platform-support/apple-darwin.html)

Python is optional for the Rust CLI. The standalone smoke test uses Python 3 standard-library modules. Phase 9 verification and inventory tooling used Python 3.13.1. Independent source regressions can also use Git, SQLite, FFmpeg/ffprobe, or Codex CLI as specified by each harness. [Conformance](CONFORMANCE.md)

The matrix records verification on the named runner images. Other OS versions, architectures, and production application connectors remain outside this CI coverage. [GitHub-hosted runners](https://docs.github.com/en/actions/how-tos/write-workflows/choose-where-workflows-run/choose-the-runner-for-a-job)
