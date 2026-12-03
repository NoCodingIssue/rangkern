# v0.1.0 Developer Preview scope

The candidate includes a Rust CLI, host JSON v1, and a stdio MCP server. The production catalog has literal system echo and target information, read-only Git metadata and Git SHA-1 v2 index reports for a selected directory, and supported non-fragmented MP4 metadata for one selected file. MCP protocol revisions `2025-11-25` and `2026-07-28` use the same launcher-selected scope. The default and `text-v1` result profiles preserve the same operation results. [MCP specification](MCP_SPEC.md)

Offline tools validate SDK descriptors, prepare evidence, review saved evidence responses, emit and verify deterministic bundles, and inspect or verify a local registry. Functional recipes and application descriptors can describe reviewed fixtures. Registry and generator outputs retain their authority-free status. The new generator emits scaffold revision 3 and functional revision 4. Earlier generated bundles use the corresponding historical generator for canonical verification. [Generator revisions](REBRANDING.md) · [Registry design](REGISTRY_SECURITY.md)

Production executable adapters, Blender and document sessions, and unrestricted application control remain disabled. Gates 7H-B, 7H-D, 7H-E, 5E-C, 5B-B, and 3B remain blocked. Human application-side authorization evidence applies to disposable fixtures. [Trusted deployment](TRUSTED_DEPLOYMENT.md) · [Security](SECURITY.md)

The source-only preview includes build instructions, the full registry inventory and functional fixture workflows. It excludes historical unsigned and unnotarized executables. The runtime evidence applies to Intel macOS Monterey 12.7.6. [Quickstart](QUICKSTART.md) · [Platform matrix](COMPATIBILITY.md)
