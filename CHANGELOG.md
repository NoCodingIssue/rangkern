# Changelog

## v0.1.0 Developer Preview

- Read-only native system operations, Git repository and v2 index metadata, and MP4 header inspection.
- CLI, host JSON v1, and stdio MCP revisions `2025-11-25` and `2026-07-28`. Git and MP4 MCP tools use launcher-selected scopes. The optional `text-v1` result profile returns full text content.
- Offline SDK validation, saved evidence review, deterministic bundle generation and canonical checks, plus local registry discovery and verification.
- Strict record-shape validation for host JSON requests, adapter manifests, and offline output packets.
- Source-only distribution. Native CI passed on macOS and Linux for x86_64 and arm64, and on Windows for x86_64 MSVC with the portable feature set. Separate local verification covered Intel macOS Monterey 12.7.6.
- Reproducible Git and SQLite evidence observations generated in disposable fixtures. Production application sessions and external executable adapters remain disabled.

[Release scope](docs/RELEASE_SCOPE.md) · [Compatibility](docs/COMPATIBILITY.md) · [Verification](docs/PHASE_9.md)
