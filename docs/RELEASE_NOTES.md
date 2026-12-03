# Rangkern v0.1.0 — Developer Preview

Rangkern is a lightweight Rust framework for native software inspection, scoped MCP, deterministic integration generation, and offline adapter discovery.

This source-only prerelease includes read-only Git and MP4 inspection, launcher-scoped MCP, offline SDK and evidence workflows, deterministic bundle generation and verification, registry checks, and reversible output packing. It includes reproducible test fixtures and instructions for building from source.

The v0.1.0 release commit passed native CI on macOS and Linux for x86_64 and arm64, and on Windows for x86_64 MSVC. Separate local verification covered Intel macOS Monterey 12.7.6. Windows passed its portable smoke checks, including fail-closed behavior for unsupported features. [Completed CI run](https://github.com/NoCodingIssue/rangkern/actions/runs/47056479787)

Experimental connectors remain test fixtures. External executable activation is disabled. Historical unsigned and unnotarized binaries are excluded. Live token and Codex usage savings remain unverified.

[Installation](INSTALLATION.md) · [Quickstart](QUICKSTART.md) · [Compatibility](COMPATIBILITY.md) · [Release scope](RELEASE_SCOPE.md)
