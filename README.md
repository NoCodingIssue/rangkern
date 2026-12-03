<h1 align="center">
  <img src="assets/readme/hero.svg" alt="Open Monolith" width="560"><br>
  Rangkern
</h1>
<p align="center">
  <strong>Local software inspection for developers and AI agents.</strong><br>
  A lightweight Rust CLI and MCP server for scoped Git and MP4 inspection and offline integration verification.
</p>
<p align="center">
  <a href="https://github.com/NoCodingIssue/rangkern/releases/tag/v0.1.0"><img src="https://img.shields.io/badge/Developer%20Preview-v0.1.0-315C88?style=flat-square" alt="Developer Preview v0.1.0"></a>
  <a href="https://github.com/NoCodingIssue/rangkern/actions/workflows/preview-ci.yml"><img src="https://github.com/NoCodingIssue/rangkern/actions/workflows/preview-ci.yml/badge.svg?branch=main&amp;event=workflow_dispatch" alt="Developer Preview verification"></a>
  <a href="docs/COMPATIBILITY.md"><img src="https://img.shields.io/badge/Rust-1.100.1-111827?style=flat-square&amp;logo=rust&amp;logoColor=white" alt="Tested with Rust 1.100.1"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/License-Apache--2.0-111827?style=flat-square" alt="Apache 2.0 license"></a>
  <br>
  <a href="#quick-start">Quick Start</a> ·
  <a href="#documentation">Documentation</a> ·
  <a href="#benchmarks">Benchmarks</a> ·
  <a href="#architecture">Architecture</a> ·
  <a href="#roadmap">Roadmap</a> ·
  <a href="docs/README_STATIC.md">Static figures</a>
</p>

On matched Intel macOS Monterey workloads, Rangkern counted 10,000 Git index records in a median of **7.959 ms** versus **30.033 ms** for Git listing plus count, and read selected MP4 fields in **5.218 ms** versus **118.712 ms** for ffprobe. The classic MCP MP4 workflow used **37.9% fewer wire bytes** with `text-v1`. [Benchmark details](#benchmarks)

## What Rangkern solves

Automation often needs a small, typed answer, such as how many records are in a Git index or how many tracks an MP4 contains. Rangkern handles those reads locally and exposes the same operations to an MCP client through a launcher-selected Git workspace or media file. Its offline tools help contributors review integration evidence, regenerate bundles, and check that artifacts match reviewed inputs.

## Quick Start

The [v0.1.0 Developer Preview](https://github.com/NoCodingIssue/rangkern/releases/tag/v0.1.0) ships as source. Use the tested Rust toolchain, **1.100.1**, and a native linker. On Windows, use the MSVC toolchain and linker. Run the following in a POSIX shell or PowerShell. [Installation guide](docs/INSTALLATION.md)

```sh
git clone --branch v0.1.0 --single-branch https://github.com/NoCodingIssue/rangkern.git
cd rangkern
cargo build --release --workspace --locked
```

**macOS and Linux**

```sh
./target/release/rangkern --version
./target/release/rangkern run system.info --json
```

**Windows PowerShell**

```powershell
.\target\release\rangkern.exe --version
.\target\release\rangkern.exe run system.info --json
```

On macOS and Linux, use `git index-count --workspace <directory> --json` with a selected Git workspace or `media info --file <absolute-file> --json` with an approved MP4. The [full quickstart](docs/QUICKSTART.md) includes disposable test fixtures and an offline SDK and registry walkthrough.

## Capabilities

| Area | What you can do |
| --- | --- |
| **System** | Run literal echo and inspect the executable’s target OS and architecture through CLI, host JSON v1, or MCP. |
| **Git and MP4** | Read Git HEAD and branch metadata, count or summarize SHA-1 v2 index records, and inspect duration and track counts from supported non-fragmented MP4 headers. |
| **Integration development** | Validate SDK descriptors, prepare evidence packets, review saved results, and emit and verify deterministic bundles offline. |
| **Registry and output** | Discover bundled adapter metadata, check local artifact digests on Unix, and choose the MCP `text-v1` result profile or reversible offline JSON packing. |

## AI agent integration

Use `rangkern mcp serve` with an absolute path to the executable. This Codex configuration enables the native Git tools on macOS and Linux. The launcher selects the workspace when it starts the server.

```toml
[mcp_servers.rangkern]
command = "/absolute/path/to/rangkern"
args = ["mcp", "serve", "--workspace", "/absolute/path/to/repo"]
```

After tool discovery, pass these parameters to `tools/call` for an index-record count:

```json
{
  "name": "rangkern_git_index_count",
  "arguments": {}
}
```

Start with `["mcp", "serve"]` for the two portable system tools. A separate `--media-file` registration enables MP4 metadata on Unix. For one-shot automation, `rangkern request --json` accepts a host JSON v1 request on stdin for a system operation. Codex stdio discovery and scoped calls were verified in an isolated client run. The Claude Code and Hermes examples await runtime verification. [Agent guide](docs/AGENT_INTEGRATION.md) · [Codex](integrations/codex/README.md) · [Claude Code](integrations/claude-code/README.md) · [Hermes](integrations/hermes/README.md) · [Generic MCP](integrations/generic-mcp/README.md)

## Benchmarks

These historical measurements use matched workloads on Intel macOS Monterey 12.7.6. The one-shot medians cover 25 interleaved samples per workload after five warmups. The animations illustrate the recorded results.

![Median wall time on the measured workloads. Git index count was 7.959 ms with Rangkern and 30.033 ms with Git. Selected MP4 fields took 5.218 ms with Rangkern and 118.712 ms with ffprobe.](assets/readme/benchmark-latency.svg)

The 10,000-record Git fixture took **7.959 ms** with Rangkern and **30.033 ms** with Git listing plus count. The selected MP4 fields took **5.218 ms** with Rangkern and **118.712 ms** with ffprobe. These results apply to the documented fixtures and tool versions. [Method and comparisons](docs/COMPARATIVE_BENCHMARKS.md) · [Raw samples](benchmarks/results/phase7-output-workflows.json)

![Classic MCP MP4 metadata workflow used 2,828,229 wire bytes with the standard profile and 1,757,229 with text-v1, a reduction of 1,071,000 bytes or 37.9 percent.](assets/readme/benchmark-mcp-wire.svg)

**37.9%** was the largest measured wire-byte reduction across the tested MCP workloads. The classic MP4 metadata workflow through discovery and 3,000 calls fell from **2,828,229** to **1,757,229** wire bytes, a difference of **1,071,000 bytes**. The benchmark measured protocol bytes with zero model turns. Token and live provider usage savings remain unverified. [MCP measurement details](docs/TOKEN_EFFICIENCY.md)

## Architecture

![CLI, host JSON v1, and MCP enter rangkern-cli. Rangkern-core provides registered native operations and a CLI-only offline workbench for SDK, generation, and registry checks.](assets/readme/architecture.svg)

`rangkern-cli` handles arguments, machine-readable output, and protocol framing. `rangkern-core` handles typed dispatch, scoped native readers, and offline developer workflows. Host JSON v1 exposes the two system operations. MCP adds Git or MP4 tools according to the scope selected at launch. The animation illustrates an MCP request to native dispatch and a separate CLI request to the offline workbench. [Architecture reference](docs/ARCHITECTURE.md) · [MCP specification](docs/MCP_SPEC.md)

## Platform verification

All five native GitHub Actions jobs passed for the v0.1.0 release commit `7579be7`. Each job checked formatting, compilation, strict Clippy, workspace tests, a release build, and the independent preview smoke test on its runner. [Completed CI run](https://github.com/NoCodingIssue/rangkern/actions/runs/47056479787)

| Target | Runner | Result |
| --- | --- | --- |
| macOS x86_64 | macOS 15 Intel | Pass |
| macOS arm64 | macOS 15 | Pass |
| Linux x86_64 | Ubuntu 24.04 | Pass |
| Linux arm64 | Ubuntu 24.04 Arm | Pass |
| Windows x86_64 MSVC | Windows Server 2025 | Pass, portable paths |

Separate Intel macOS Monterey QA recorded **172 passed, 0 failed, 23 ignored**. Windows smoke verification exercises the portable operations and checks that unsupported native paths fail closed. The generated-source tamper check ran on the four Unix CI targets. [Compatibility and limits](docs/COMPATIBILITY.md)

## Security and preview scope

- **Scope comes from the launcher.** Git and MP4 reads use the selected Unix resource. The process retains the ordinary OS permissions of the account that started it.
- **Windows exposes the portable surface.** Native Git and MP4 readers report `scope_unavailable`, scoped MCP startup is denied, and local registry catalog and artifact verification report `unsupported_platform`. Bundled registry metadata stays available.
- **Offline verification checks bytes.** SDK descriptors, catalog entries, and generated bundles carry no execution authority. A digest or canonical match gives no publisher identity.
- **Application connectors are fixtures.** Blender and document sessions, external executable adapters, and production application control remain disabled. [Security policy](SECURITY.md) · [Threat model](docs/THREAT_MODEL.md) · [Preview scope](docs/RELEASE_SCOPE.md)

## Documentation

- **Get started** with [Installation](docs/INSTALLATION.md), the [full quickstart](docs/QUICKSTART.md), and [Compatibility](docs/COMPATIBILITY.md).
- **Build integrations** with the [SDK guide](docs/SDK_DEVELOPMENT.md), [generator guide](docs/GENERATOR_DEVELOPMENT.md), and [registry guide](docs/REGISTRY_DEVELOPMENT.md).
- **Verify behavior** with the [conformance guide](docs/CONFORMANCE.md), [benchmark harnesses](benchmarks/README.md), and [release provenance](docs/RELEASE_PROVENANCE.md).

## Roadmap

The Developer Preview focuses on registered native readers and offline developer tooling. Future adapter activation depends on independently verified executable provenance, enforceable permissions, and isolation. [Full roadmap](docs/ROADMAP.md)

## Contributing and feedback

[Open an issue](https://github.com/NoCodingIssue/rangkern/issues/new) with the version or commit, your platform, and a minimal reproducible example. Documentation corrections and disposable conformance fixtures are welcome. Use the [security policy](SECURITY.md) for suspected vulnerabilities. [Contributor guide](CONTRIBUTING.md)

[Apache-2.0](LICENSE) · [NOTICE](NOTICE) · [Changelog](CHANGELOG.md) · [Open Monolith brand guide](assets/branding/BRAND_GUIDELINES.md)
