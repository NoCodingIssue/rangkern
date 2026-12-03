# Phase 9 · Historical local release verification

This report records the earlier local checkpoint. The subsequent tagged release has its own five-target CI record. [Release compatibility](COMPATIBILITY.md)

This historical report records local Phase 9 validation against the Phase 8 and 8.5 executables. Both baselines matched their recorded identities.

| Baseline | Bytes | SHA-256 |
| --- | ---: | --- |
| Phase 8 | 1,838,776 | `fb2a9cb97bb217c3e354cde5003123e2d3a22be3797bcc46f3ed5318a2003318` |
| Phase 8.5 | 1,860,560 | `492f7e351288cf86e84bf551779a4462761449316c7e739568d66f81fc6202fa` |

The version is 0.1.0 in both unpublished workspace packages and the CLI. Production catalogs contain two system tools, six tools with a Git workspace, and three with an MP4 file. All 11 bundled artifact digests matched. Catalog limits are 64 entries, 512 KiB and 16 artifact labels per entry. [Namespace migration](REBRANDING.md) · [Registry limits](REGISTRY_SPEC.md)

## Source and security audit

| Severity | Boundary and evidence | Mitigation and verification |
| --- | --- | --- |
| Medium, fixed | The Phase 8.5 binary accepted positional array forms for host JSON requests and limits, adapter manifest records, and output packets. Serde's derived struct visitor accepts both maps and sequences. | Reused the SDK's object-only deserializer in `protocol.rs`, `adapter/manifest.rs` and `presentation.rs`. Regression checks cover top-level requests and packets and nested limits, manifest fields and dictionary fragments. Valid v1 output, saved reviews and canonical bundle comparisons passed. |
| Reviewed | `git/format.rs`, `git/index/v2.rs` and `media/mp4.rs` bound disk reads and scans. Git checks index framing, declared counts and SHA-1 before reporting. MP4 verifies offsets with checked arithmetic, limits boxes and tracks, and skips samples. | Existing malformed-input and caps tests passed. Git and ffprobe independently matched the selected reports. Git never interprets an index pathname as a host path. |
| Reviewed, residual OS trust | `scoped.rs` opens component-by-component with `O_NOFOLLOW`, checks type/device/inode before use, rejects hardlinks at regular-file reads, and checks for mutation. Git and media retain launcher descriptors across requests. Paths remain subject to the host file system and mounting policy. | Workspace/media launches preserve descriptor scope. Independent native, registry and scoped MCP checks passed. The protection is descriptor-based and the process has its ordinary OS permissions. |
| Reviewed | `strict_json.rs`, `mcp.rs` and `mcp/wire.rs` reject duplicate JSON keys, enforce framing, limits and selected tool schemas. Offline SDK readers cap input and depth and check object shape. | Both MCP revisions and result profiles, rate/framing limits, malformed requests, and isolated Codex calls passed. |
| Reviewed | Evidence binds reviewed results to the v1 packet digest and bounded citations. Recipes bind fixed fields to embedded allowlisted contracts. Registry snapshots require a selected path and a matching digest or canonical regenerated comparison. | Four saved packet and review pairs matched the historical bytes. Five paired bundle shapes passed determinism and canonical verification against their own generator revisions. Source regeneration and the built pin verifier matched the registered bytes and rejected modified source and pins. |
| Reviewed | Offline output references resolve inside a bounded packet. Input, fragment, expansion, depth and SHA-256 checks guard reversal. | Byte-exact round trip, malformed packets, stale/missing references, and expansion caps passed. |
| Reviewed, restricted to fixtures | Unsafe blocks are confined to Unix descriptor interfaces and the internal process-group test path. Experimental transports, execution gates and consent remain outside production dispatch. | Independent CLI/MCP denial checks and a disposable macOS interposer test passed. The two synthetic document peer tests passed separately. Live application control was outside this run. |

No release-blocking finding remains in the declared local scope. This review covers malformed input and resource bounds, pathname handling, process and socket denials, and trust/diagnostic boundaries. It supplies no general OS containment evidence. [Threat model](THREAT_MODEL.md) · [Release scope](RELEASE_SCOPE.md)

## Repository hygiene, identity and licensing

The original tracked and reachable scan covered 232 paths, 22 commits and 615 distinct blobs. It checked recognizable credential patterns, file types and names, local identifiers and paths, and commit metadata. Matches were the synthetic Git fixture identity and process-local test references. No apparent secret or private project payload was identified. The history contains a single non-routable author identity. The check was pattern-based and used local tools.

The four Open Monolith SVG variants match their approved geometry and palette, use transparent canvases, and contain only local path geometry and fills. XML validation found no scripts, external resources, embedded raster assets, or fonts. All four sources and the brand guidelines retain their original bytes. Historical AgentForge references, the v1 cryptographic domains, private fixture protocol identifiers, the reserved former SDK namespace, and historical measurements were preserved. [Brand guidelines](../assets/branding/BRAND_GUIDELINES.md) · [Migration record](REBRANDING.md)

Phase 8.5 recorded no indexed exact-name project collision and HTTP 404 for the three proposed crates.io names. The refreshed indexed search found no confirmed collision. The direct API recheck received HTTP 403 and supplies no new availability result. Trademark clearance and visual clearance remain unverified. [Naming review](REBRANDING.md)

The Apache-2.0 license matches Phase 8. The release inventory accounts for all 24 locked registry crates and the installed Rust standard-library notices. The source-only preview replaced the captured Git and SQLite manual text with records from disposable tests. The original local release evidence used the captured excerpts. [License and attribution](RELEASE_PROVENANCE.md)

## QA and demonstrations

- Cargo fmt check, workspace check, Clippy with warnings denied, workspace tests, and release build passed with the committed dependency versions on Intel Monterey.
- Workspace totals are **172 passed, 0 failed, 23 ignored**, across 16 suites. The two affected opt-in document tests passed separately. Counts match Phase 8.5.
- The independent suite covered native Git at 100, 1,000 and 10,000 entries, six supported MP4 oracle reports, SDK validation, saved analysis, deterministic generation, functional Git/SQLite fixtures, registered source, registry artifacts, output profiles, scope and production denials, and namespace equivalence.
- Codex CLI 0.172.0 used an isolated app-server fixture with zero model turns. Classic MCP discovered and invoked scoped Git and media, exercised default and text-v1 results and rejected caller path substitution.
- The quickstart and archive smoke test cover system, Git, MP4, SDK, evidence, scaffold generation and canonical verification, registry discovery and digest checks, and both MCP revisions and profiles. The package includes the reviewed descriptor and stocktool fixtures needed by the demo.

## Historical performance follow-up

The local release review compared retained binaries under paired workloads on Intel Monterey. It included a same-binary control and observed run-to-run variation in the MCP echo tail. The historical paired migration scripts and samples are archived separately.

Exact token measurement remains **BLOCKED**. Live Codex usage savings remain **UNVERIFIED**. CLI-Anything matched performance remains **NOT TESTED**. Historical Git/MP4 and wire-byte results apply to the referenced workloads. [Comparative benchmarks](COMPARATIVE_BENCHMARKS.md) · [Output workflow measurements](../benchmarks/README.md#output-workflow-measurements)

## Release gates

| Gate | Scope and evidence |
| --- | --- |
| 9A | Local PASS. Source and hygiene reviewed, record-shape issue fixed, baseline and security regressions verified. |
| 9B | macOS Intel PASS. Other platforms NOT TESTED. Manual workflow prepared, remote CI NOT RUN. |
| 9C | Local license, dependency and SVG checks PASS. Public naming and mark clearance unverified. The source-only preview supplies test observations for its evidence fixtures. |
| 9D | PASS. README, quickstart, scope, compatibility, release notes and reproducible workflows verified on Monterey. |
| 9E | See the local manifest for exact source commit, artifact and archive identities, build inputs, license inventory, and extraction verification. |

External execution gates 7H-B, 7H-D, 7H-E, 5E-C, 5B-B and 3B remain **BLOCKED**. Human authorization remains verified for disposable fixtures only. Public repository creation, pushing, tags, package publication, public releases, signing credentials and notarization submission are separate explicit decisions. [Compatibility](COMPATIBILITY.md) · [Release provenance](RELEASE_PROVENANCE.md) · [Checklist](RELEASE_CHECKLIST.md)

[Source-only release notes](RELEASE_NOTES.md)
