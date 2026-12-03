# Roadmap

## Phase 0 · Foundation

A local Cargo workspace, diagnostic CLI, development checks, provisional brand guidelines, architecture decisions, naming audit, and baseline performance measurements. See the [performance record](PERFORMANCE.md) for host-specific verification and measurement limits.

## Phase 1 · Rust native core

Protocol v1, typed request dispatch, a static registry with two in-process capabilities, and an internal Unix subprocess executor tested on Monterey. See the [architecture and protocol](ARCHITECTURE.md) and the [security boundary](SECURITY.md).

## Phase 1.1 · Core hardening

Phase 1 is preserved in a verified local baseline commit. The internal Unix executor now supervises dedicated process groups and bounds timeout cleanup. Independent descendant observations, repeat execution tests and new request boundary tests cover the changes on Intel macOS Monterey. See the [Subprocess lifecycle](ARCHITECTURE.md#subprocess-lifecycle).

## Phase 2 · Universal adapter engine

Typed v1 manifests, read-only inspection, a namespace catalog, and a bounded JSON-over-stdio transport demonstrated with a reviewed in-tree fixture on Monterey. [Adapter specification](ADAPTER_SPEC.md)

## Phase 3 · Security and permissions

Deny-by-default manifest inspection, local SHA-256 integrity verification, capability grants, bounded policy limits, and an isolation capability report. The controlled reference pipeline is verified on Intel Monterey. External adapter activation remains blocked pending independent executable provenance and enforced isolation. [Adapter trust boundary](SECURITY.md#adapter-trust-boundary)

## Phase 4 · Agent bridge and MCP

One-shot host v1 requests and a bounded dual-revision local MCP stdio bridge expose the existing read-only built-ins. The integration pack includes four client configurations or guides and a portable skill. External adapters remain blocked by Phase 3 Gate B. [Agent integration and verification scope](AGENT_INTEGRATION.md#persistent-mcp-connection)

## Phase 5A · First native application capability

Launcher-scoped, read-only Git HEAD inspection through native Unix descriptor operations, first exposed in the one-shot CLI. [Git metadata scope](SECURITY.md#git-metadata-scope)

## Phase 5A.1 · Workspace-scoped MCP

An explicit launcher selection enables native Git metadata over both MCP revisions. The session retains the workspace descriptor, and the default catalog stays at two system tools. The independent harness and isolated Codex app-server test verified this scope. Phase 3 Gate B remains **BLOCKED**. [Workspace-scoped MCP](MCP_SPEC.md)

## Phase 5B · Trusted application execution architecture

The integration classes and authorization contract are documented. A local Monterey App Sandbox experiment verified specific filesystem and network controls for a project-owned helper. Gate 5B-A passes. Gate 5B-B and Phase 3 Gate B remain **BLOCKED**. Further work can extend native capabilities or separately evaluate an authenticated application-owned API under its own threat model. [Phase 5B report](PHASE_5B.md) · [Trusted execution](TRUSTED_EXECUTION.md)

## Phase 5C · Native Git index inspection

The CLI and scoped MCP can count entries and merge stages from checksum-verified SHA-1 v2 indexes. The operations reuse launcher-held workspace access and return compact counts without exposing indexed paths. Gate 5B-B and Phase 3 Gate B remain **BLOCKED**. [Phase 5C report](PHASE_5C.md)

## Phase 5D · Native MP4 header inspection

The native CLI and a separate media-scoped MCP session inspect a launcher-selected MP4 descriptor. The profile reports movie-header timing and track counts, with bounded reads that skip sample payloads. Authenticated Blender integration remains a separate authorization and verification effort. Gate 5B-B and Phase 3 Gate B remain **BLOCKED**. [Media specification](MEDIA_SPEC.md)

## Phase 5E · Authenticated application bridge

The test-only Rust bridge and Blender 3.6 reference demonstrate an authenticated local session and a fixed read-only typed result. Public application activation remains blocked pending trusted bootstrap, user authorization and running-peer verification. Phase 5B-B and Phase 3 Gate B remain **BLOCKED**. [Application bridge fixture](BLENDER_CONNECTOR.md#reproduce-independently)

## Phase 5F · Universal Application Adapter SDK

The offline SDK adds versioned descriptors, shared application-session conformance and a synthetic document service alongside Blender. The CLI can validate or describe SDK metadata without activating an adapter. The Phase 6 generator design records the proposed intermediate representation and review steps. [SDK development](SDK_DEVELOPMENT.md) · [Generator design](GENERATOR_DESIGN.md)

## Phase 6A–6B · Intelligent CLI generator foundation

Offline analysis links bounded evidence to SDK operations, then validates a versioned IR. Deterministic bundles contain unregistered CLI and MCP definitions, inert Rust or Python scaffolds, tests and review material. Production activation remains blocked under the existing gates. [Generator workflow](GENERATOR_DEVELOPMENT.md)

## Phase 6C · Universal AI-assisted analysis

The local SDK generator accepts versioned evidence and independently supplied analysis results. Packet integrity and citation checks precede authored plan conversion. The public preview demonstrates the workflow with independently recorded Git and SQLite observations. [Analysis fixture provenance](RELEASE_PROVENANCE.md#evidence-and-generated-source)

## Phase 6D · Functional generation and conformance

The offline generator accepts reviewed recipes for Rust operation validation and bounded decoding. A project-owned harness compiles exact generated Git and SQLite fixtures and compares actual operations with independent oracles. Production activation remains blocked under the existing gates. [Functional connector conformance](CONFORMANCE.md#functional-connector-conformance)

## Phase 6E · Native production integration pilot

The native recipe, reviewed source inventory and static binding produce a scoped Git index-record count through production CLI and MCP. The full evidence and conformance workflow is reproducible. The readiness assessment keeps external and experimental activation blocked and proposes a separately authorized application-control pilot. [Native pilot reproduction](GENERATOR_DEVELOPMENT.md#evidence-to-production-native-pilot) · [Activation roadmap](PRODUCTION_ACTIVATION.md)

## Phase 7A–7C · Profiling and measured optimizations

The reproducible benchmark harness covers native and offline workloads, both MCP revisions, bounded rejection paths and session memory. The release uses measured Fat LTO, bounded response reuse and fewer intermediate generator copies. Existing scope and activation gates remain independent. [Benchmark methodology](BENCHMARK_METHODOLOGY.md)

## Phase 7D–7F · Output profiles and measured comparisons

Launcher-selected full text-only MCP success replies and reversible offline packets are available. Equivalent-task byte and competitor comparisons are recorded. Compatible tokenizer measurement is blocked and live provider usage remains unverified. [Output workflow measurements](../benchmarks/README.md#output-workflow-measurements)

## Phase 7G · Application authorization pilot

Test-only read-only and frame operations exercise a scoped connection, explicit app-owned approval state, a generated typed binding and independent results from Blender 3.6.23. Keep production activation blocked until the trust chain and real user consent can be independently verified. Review each future application adapter under its own controls. [Phase 7G](PHASE_7G.md)

## Phase 7H · Deployment and human authorization

Monterey's integrity diagnostics and the scoped running-peer probe are reproducible. The manual read-only consent checkpoint passed in the disposable Blender fixture. The installed Blender seal and full running-code chain block production application control. The recommended release scope is registered native and offline features, subject to a separate release decision. [Trusted deployment](TRUSTED_DEPLOYMENT.md) · [Phase 7H](PHASE_7H.md)

## Phase 8 · Offline adapter registry

The local CLI lists, searches, describes and verifies bounded catalog metadata and deterministic bundles. Fixture and experimental entries retain their existing execution states. The Developer Preview proposal covers registered native and offline capabilities. Distribution and cross-platform validation remain separate decisions. [Registry development](REGISTRY_DEVELOPMENT.md)

## Phase 8.5 · Rangkern identity and technical namespace

The existing repository now uses Rangkern, the Open Monolith mark, and one CLI and MCP namespace. Generated artifact revisions record the intentional namespace transition. The source-only preview preserves the resulting CLI and MCP namespace. [Namespace migration](REBRANDING.md)

## Phase 9 · Local Developer Preview release engineering

The v0.1.0 candidate is in feature freeze. Release engineering verifies the Intel Monterey scope and prepares a manual matrix for other targets. Public distribution awaits maintainer review and explicit authorization. [Phase 9 report](PHASE_9.md)

## Planned work

1. **Adapter activation prerequisites.** Define executable provenance, enforceable permissions, supported platform policy, and compatibility migration around the v1 adapter contract.
2. **Local adapter execution.** Validate a benign, read-only reference adapter, request limits, cancellation, permissions, and bounded output. Verify platform-specific isolation before allowing adapters that require it.
3. **Portability and performance.** Test macOS, Linux and Windows on native targets. Measure startup, representative application operations, artifact sizes and isolation overhead.
4. **Portable measurements.** Revisit per-target compiler profiling when compatible tools are available and extend matched workload comparisons. Token studies need a named tokenizer and identical model inputs. Keep per-profile activation prerequisites independent. [Benchmark methodology](BENCHMARK_METHODOLOGY.md)
5. **Distribution.** Assess Developer Preview packaging and artifact provenance. Review supplied branding, packaging, and release requirements before public launch.
