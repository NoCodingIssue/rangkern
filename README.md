# Rangkern

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/branding/logo-dark.svg">
  <img src="assets/branding/logo-light.svg" alt="Rangkern Open Monolith" width="96" height="96">
</picture>

**The Core of Interoperability** · **Rangkern v0.1.0 — Developer Preview**

This preview is distributed as source. Build instructions and reproducible fixtures are included. Historical unsigned and unnotarized binaries are excluded.

Rangkern is a local Rust framework for inspecting software capabilities and invoking a small, registered set through CLI and MCP. It reads Git and MP4 metadata directly and provides offline tools for validating SDK descriptors, reviewing evidence, generating deterministic bundles, and checking registry artifacts. Indonesian Foundation, German Engineering. [Project identity](docs/REBRANDING.md)

| Capability | Verified preview behavior |
| --- | --- |
| System | Literal echo and executable target OS/architecture through CLI, host JSON v1, and MCP |
| Git | Read HEAD and branch metadata, count SHA-1 v2 index records, summarize modes and merge stages |
| MP4 | Inspect duration and track counts in selected non-fragmented container headers |
| Offline development | Validate SDK descriptors, prepare evidence packets, review saved responses, emit and verify scoped bundles |
| Registry | List, search, describe, and verify local artifacts against a bundled or explicitly selected catalog |
| Output optimization | Select the MCP full text-only result profile or use reversible offline JSON packing |

## Build and try it

Use a checkout of this repository, the Rust toolchain, and a platform linker. Cargo uses the checked-in lockfile. The tested toolchain is Rust 1.100.1, edition 2024. [Build from source](docs/INSTALLATION.md)

```sh
cargo build --release --workspace --locked
rk=./target/release/rangkern
"$rk" --version
"$rk" doctor --json
"$rk" capabilities --json
"$rk" run system.echo --text 'Hello Rangkern' --json
"$rk" run system.info --json
```

Select a disposable or approved ordinary Git workspace and a local MP4 file. Pass the absolute physical path to the MP4.

```sh
"$rk" git info --workspace "$repo" --json
"$rk" git index-count --workspace "$repo" --json
"$rk" media info --file "$video" --json
```

Index count includes merge-stage records. The native parser reads v2 index and HEAD metadata within the selected directory. MP4 inspection reads container headers and skips media payloads. [Git limits](docs/PHASE_5C.md) · [MP4 limits](docs/MEDIA_SPEC.md)

## Offline SDK, generator, and registry

```sh
"$rk" sdk validate --descriptor sdk/examples/document.json --json
"$rk" generate prepare --input examples/preview/stocktool.evidence.json --json
"$rk" generate review --input examples/preview/stocktool.result.json \
  --evidence examples/preview/stocktool.evidence.json --json
"$rk" registry list --json
"$rk" registry search --query document --json
"$rk" registry verify-artifact --id document --version 1.0.0 \
  --artifact sdk/examples/document.json --input sdk/examples/document.json --json
```

The review emits a draft plan. The quickstart extracts it, emits two identical bundles, and verifies their exact canonical bytes. It also includes a Python verifier for the documented workflows using disposable fixtures. [Quickstart](docs/QUICKSTART.md) · [Functional recipe workflow](docs/GENERATOR_DEVELOPMENT.md#evidence-to-a-functional-bundle) · [Registry specification](docs/REGISTRY_SPEC.md)

## Scoped MCP

Configure your MCP client to launch `rangkern mcp serve` over stdio. The launcher can select one absolute Git workspace or one absolute MP4 file. The client lists tools and invokes them with typed arguments. Scoped operations take an empty argument object and use the descriptor the launcher selected. [MCP protocol and profiles](docs/MCP_SPEC.md) · [Client configuration](integrations/generic-mcp/README.md)

| Launcher selection | Tools |
| --- | --- |
| Default | `rangkern_system_echo`, `rangkern_system_info` |
| `--workspace` | Default tools plus the four `rangkern_git_*` readers |
| `--media-file` | Default tools plus `rangkern_media_container_info` |

## Architecture and security

`rangkern-cli` owns argument handling, JSON stdout and MCP framing. `rangkern-core` owns typed dispatch, native readers, and offline validation. Production dispatch uses a static catalog and applies launcher-selected scope to native readers. SDK and registry claims, evidence review and canonical bundles carry no execution authority. The source includes experimental application connector fixtures for development. Production session and external executable activation remain disabled. [Architecture](docs/ARCHITECTURE.md) · [Security scope](SECURITY.md) · [Preview scope](docs/RELEASE_SCOPE.md)

| Platform | Preview verification |
| --- | --- |
| macOS x86_64, Monterey 12.7.6 | Local compilation, workspace tests, independent runtime checks |
| macOS aarch64 | NOT TESTED |
| Linux x86_64 | NOT TESTED |
| Linux aarch64 | NOT TESTED |
| Windows x86_64 | NOT TESTED. Unix descriptor-backed capabilities fail closed by design. |

Git requires a standard local SHA-1 repository and, for the index operations, its supported v2 index profile. MP4 inspection covers selected non-fragmented headers. The CI matrix is prepared and remains **NOT RUN**. [Compatibility details](docs/COMPATIBILITY.md)

## Measured workloads

Phase 7D–7F on Intel macOS Monterey 12.7.6 measured a median of 7.959 ms versus 30.033 ms for the specified Git count workload, and 5.218 ms versus 118.712 ms for selected MP4 fields versus ffprobe. The largest measured MCP wire-byte reduction was 37.9% for the tested workloads with the full text-only response profile. These are historical measurements for the documented fixtures, tool versions, and response shapes. Exact token measurements remain blocked, live usage savings unverified, and a matched CLI-Anything performance comparison untested. [Results and reproduction](docs/COMPARATIVE_BENCHMARKS.md) · [MCP wire-byte results](docs/TOKEN_EFFICIENCY.md)

## Contributing and license

Use disposable fixtures for development and keep machine-readable stdout stable. See the local QA commands, release checklist, and changelog. Rangkern ships under Apache-2.0. The provenance notes record dependency and fixture licensing. [Contributing](CONTRIBUTING.md) · [Release checklist](docs/RELEASE_CHECKLIST.md) · [Changelog](CHANGELOG.md) · [License](LICENSE)
