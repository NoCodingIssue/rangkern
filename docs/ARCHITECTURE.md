# Architecture

## Implemented through Phase 7D–7F

`rangkern-cli` parses OS-native arguments, dispatches commands and writes output. The Phase 0 doctor response retains its schema and reports the compiled OS and architecture. `rangkern-core` owns the protocol, registry, bounded output capture and Unix subprocess supervisor. The workspace compiles into one public executable. Built-in handlers run in process. The subprocess supervisor currently has trusted fixture callers.

### Capability contract

The registry is a static table in discovery order. Each entry lists an ID, capability version, description, read-only status and argument specifications. Each argument lists its name, type, required status and maximum byte length. Only trusted Rust code can register handlers. Protocol and capability versions are separate.

| Capability | Version | Arguments | Captured stdout |
| --- | ---: | --- | --- |
| `system.echo` | 1 | Required UTF-8 string `text`, up to 16,384 bytes, including the empty string | Exact text with no added newline, subject to the capture limit |
| `system.info` | 1 | Empty object | `os=<target>\narch=<architecture>\n` |

`capabilities --json` returns `protocol_version` and a `capabilities` array. `describe <id> --json` returns `protocol_version` and a `capability` object. JSON catalog errors return `protocol_version` and `error`.

### Execution request and response

Rust callers use `dispatch(ExecutionRequest)` or `dispatch_json(&[u8])`. The Rust library JSON entry accepts a single UTF-8 value with a 128 KiB bound before decoding. The request is an object with required numeric `protocol_version` and string `capability`, optional nullable `request_id`, and optional `arguments` and `limits` objects. Missing arguments default to an empty object. Unknown and duplicate request fields and duplicate argument names are rejected. Each handler validates allowed argument names, value types and sizes. Capability IDs are 1–64 ASCII lowercase letters, digits and periods. Request IDs allow ASCII letters, digits, hyphen, underscore and period for 1–64 bytes.

```json
{"protocol_version":1,"request_id":"job-42","capability":"system.echo","arguments":{"text":"Hello Rangkern"},"limits":{"timeout_ms":500,"stdout_bytes":1024,"stderr_bytes":1024}}
```

Timeouts range from 1 to 30,000 ms and default to 1,000 ms. Each stream budget ranges from zero to 262,144 raw bytes and defaults to 16,384 bytes. Fields in a supplied limits object default individually. The `run` command builds v1 requests from flags with default limits and a null request ID. `request --json` reads one bounded v1 request from stdin and calls the same core dispatcher with an explicit allowlist.

An illustrative response is:

```json
{"protocol_version":1,"request_id":"job-42","capability":"system.echo","status":"succeeded","exit_code":null,"duration_us":3,"stdout":"Hello Rangkern","stderr":"","stdout_truncated":false,"stderr_truncated":false,"stdout_invalid_utf8":false,"stderr_invalid_utf8":false,"error":null}
```

`request_id` echoes a validated ID when available. `capability` reports a resolved registry ID or null. `exit_code` carries the numeric child status when applicable. In-process results and signal exits have a null child code. `duration_us` is monotonic execution time in microseconds, excluding request parsing, final UTF-8 conversion and JSON writing. A rejection has zero duration. The per-stream truncation flags indicate discarded bytes past the configured budget. A deadline may also leave a partial stream. Invalid UTF-8 in the captured prefix, including a code point cut by a byte limit, is replaced with U+FFFD and sets that stream's invalid-UTF-8 flag. JSON escaping and replacement can expand the serialized response beyond the raw byte budget.

`error` is null on success or an object with stable snake-case `code` and a readable `message`. Request codes cover `invalid_request`, `request_too_large`, `unsupported_protocol_version`, `invalid_request_id`, `invalid_capability`, `unknown_capability`, `invalid_arguments`, `arguments_too_large` and `invalid_limits`. A JSON rejection carries the newest supported protocol version. The internal executor reports `spawn_failed`, `process_io_failed`, `cleanup_failed`, `child_exit`, `child_signaled` and `timeout`.

| CLI exit | Meaning |
| ---: | --- |
| 0 | Successful CLI command or `succeeded` execution |
| 1 | Failed to write or flush stdout |
| 2 | Invalid usage or `rejected` request |
| 3 | `failed` execution |
| 4 | `timed_out` execution |

### Subprocess lifecycle

On Unix, trusted internal code supplies an absolute executable and working directory, separate arguments, and validated limits. `CommandExt::process_group(0)` creates a dedicated group with the direct child's PID as its ID. The supervisor clears the child environment, sends stdin to the null device, and drains two nonblocking socket pairs in alternating chunks. It discards excess bytes while draining. No reader threads are created.

Normal completion requires EOF on both streams and a reapable direct child. When a descendant holds a capture handle open, the supervisor leaves the leader's PID reserved by postponing reaping. On timeout or capture failure, `waitid` with `WNOHANG | WNOWAIT | WEXITED` checks wait ownership before signaling. The supervisor checks the group ID, sends `SIGKILL` to the dedicated group and separately targets the direct child, then polls the direct child for up to 250 ms. The group number is used for signaling exclusively before reaping. If the polling budget runs out, an exceptional deferred reaper waits for the direct child when a thread can be created. The request returns `cleanup_failed` on a cleanup error and retains captured prefixes, elapsed duration and any available direct-child status. Built-in budgets are still checked when the bounded handler returns.

The protocol version, status values, error codes, field names and public exit codes are unchanged. The `cleanup_failed` message now covers group signaling and reaping failures. See the [Unix executor security boundary](SECURITY.md#internal-unix-executor).

### Adapter metadata and wire transport

`rangkern-core::adapter` validates typed v1 JSON manifests, reports platform and protocol compatibility, and maps capability namespaces through an in-memory catalog. `rangkern-cli` uses the inspection API for `adapters validate` and `adapters describe`. These commands leave the execution registry unchanged.

On Unix the internal fixture transport selects a trusted executable independently of the manifest, validates request arguments against the capability, and calls the existing process-group supervisor. A nonblocking socket writes bounded stdin in chunks while two other sockets drain stdout and stderr. Closing stdin signals end of the request. The process deadline covers all three streams and normal reaping. A response is accepted only after process completion, envelope validation, and matching version and identifiers. A successful child exit with an application-level error remains an adapter error. Transport or cleanup failures take precedence over protocol replies. The launch authorization type is constructible only in tests. [Adapter specification](ADAPTER_SPEC.md)

### Trust and authorization

`rangkern-core::adapter::security` reports read-only decisions and the isolation controls available on the current target. The controlled build checks exact JSON manifest bytes and artifact SHA-256 against a separately trusted policy. It evaluates the capability and permission grant, reduces limits to the trusted ceilings, and rejects unsupported isolation before the existing transport can spawn. After supervision and response validation it returns a structured decision alongside the transport result. The public CLI exposes inspection only. [Permissions](PERMISSIONS.md)

### MCP stdio bridge

`mcp serve` supports classic and modern MCP with the same framing, validation, and tool result handling. Default MCP and the one-shot request entry point route the two system built-ins through the host dispatcher. The launcher can select either a Git workspace or a media file. The server's immutable scope controls both discovery and dispatch. The bridge has no adapter launch path. [MCP profile](MCP_SPEC.md)

### Launcher-scoped Git inspection

`git.repository.info` is a native `rangkern-core` operation reached by `git info --workspace <directory> --json` and by `rangkern_git_repository_info` in a scoped MCP session. The MCP launcher supplies an absolute path via `mcp serve --workspace`, and startup validates that workspace with the native reader. The server owns its directory descriptor through shutdown. Each Git invocation passes the descriptor to the reader, which validates the current local layout and resolves HEAD using bounded loose or packed metadata. Both entry points return the versioned Git metadata schema. The host v1 dispatcher remains limited to its system capabilities. [Git metadata scope](SECURITY.md#git-metadata-scope)

### Native Git index reports

`git.index.summary` and `git.index.conflicts` use the same authorized workspace directory as the repository metadata capability. The reader revalidates the supported `.git` layout and reads the fixed `index` entry through a no-follow descriptor, with a checked 8 MiB allocation cap. The v2 decoder receives only an already-authorized slice. It verifies the SHA-1 trailer, walks ordered raw-byte paths, validates offset extensions and aggregates counters. No indexed path, file data, or object ID is serialized. The optional offset table is checked against a second sequential pass over entry boundaries. Each report uses schema version 1 with an explicit result state. Both CLI and scoped MCP use the same reader and output schema. [Git index reports](PHASE_5C.md)

### Native media header inspection

`rangkern-core` shares the descriptor-relative opener between Git and media. `MediaScope` holds a read-only file descriptor and checks a metadata snapshot around every scan. The MP4 walker receives a logical size and a positioned-read callback. It has no path or external application API. It traverses only the four inspected levels, reads fixed prefixes and advances over payloads with checked offsets. CLI and media-scoped MCP use the same versioned report. [Media profile](MEDIA_SPEC.md)

### Trusted application execution

Phase 5B defines three execution classes. Native in-process handlers use the shipped registry and operation-specific scope. First-party connectors require independent target verification, typed operations, a launcher grant and demonstrated controls for the selected application. Third-party executable adapters additionally require the Phase 3 Gate B provenance, deployment and isolation controls. Only native capabilities are enabled. The local macOS App Sandbox fixture is a separate test artifact and has no production dispatch path. [Trusted execution design](TRUSTED_EXECUTION.md) · [Isolation matrix](ISOLATION_MATRIX.md)

### Experimental authenticated application bridge

The integration-test target compiles the shared Rust host and an independent peer. The transport consumes a connected local descriptor and a privately supplied grant. It authenticates the handshake and sequenced request frames. Application-specific handlers and validators implement one Blender main-thread operation and two synthetic document operations. Production builds omit the bridge transport and Python runtime. [Bridge contract](APPLICATION_BRIDGE_SPEC.md) · [Blender connector](BLENDER_CONNECTOR.md)

### Offline Application Adapter SDK

The Rust descriptor parser validates SDK v1 metadata and closed scalar operation records within fixed byte and shape limits. SDK descriptors use a versioned schema distinct from executable manifests. They reuse the manifest permission and resource vocabulary. Public CLI inspection reads one explicitly selected descriptor and reports structural validity, compatibility and profile support. Existing host v1 and MCP ingress continue to use their own production registries. [SDK specification](SDK_SPEC.md) · [Conformance](CONFORMANCE.md)

### Offline integration generator

The developer CLI selects a bounded SDK descriptor or versioned generator input. Analysis reuses SDK validation, links evidence and candidates, and records uncertainty before artifact planning. The emitter projects validated records into an unregistered CLI and MCP schema, fixed Rust or Python scaffold and review files. The offline dispatch is separate from host protocol v1, the MCP catalogs and the execution policy. Both input handling and emission begin only after selection of the generator command. [Generator pipeline](GENERATOR_DESIGN.md) · [Wire and file limits](GENERATOR_SPEC.md)

### Evidence and result exchange

Phase 6C adds a local preprocessor for the offline generator. Preparation deduplicates bounded, explicitly selected excerpts and gives each packet a SHA-256 identity. Review rebuilds the packet, checks line citations and launcher-selected capability constraints, validates SDK v1 and returns an authored v2 plan when review can proceed. Agent or human reasoning happens outside the Rust CLI. No model client, credentials, runtime dispatch or production registry participate. [Analysis contract](AI_ANALYSIS_SPEC.md)

### Reviewed functional generation

The optional recipe binder matches an authored plan to a closed catalog entry. Rust lowering produces a fixed typed operation, early input validation and bounded normalization. Application selection, scope, execution and lifecycle are supplied by the private fixture harness. Canonical bundle verification re-emits bytes without executing a bundle. The public generator, host v1 and MCP have no execution route for these connectors. [Functional connector specification](FUNCTIONAL_CONNECTOR_SPEC.md)

### Generated native production registration

The native recipe lowers a typed empty request and compact bounded result. Cargo verifies a checked-in source inventory and compiles the exact captured bytes. The reviewed CLI and MCP routes supply a callback only after workspace selection. That callback shares the v2 index reader with the existing reports. Public `git.index.count` is distinct from the offline SDK draft identity. A bundle cannot add a runtime registration or authorize a resource. [Lifecycle](INTEGRATION_LIFECYCLE.md) · [Native binding](NATIVE_BINDING_SPEC.md)

### Bounded runtime and generator storage

MCP borrows tool-call fields from its validated message tree. The response encoder retains one small session-local buffer, releasing large allocations after writing a complete bounded frame. The generator reparses its JSON artifacts for consistency and compares them directly against existing schema trees. Offline verification compares canonical serialized bytes with the selected bundle. The runtime registry, generated native source digest and descriptor-scoped readers are unchanged. [Optimization decisions](OPTIMIZATION_DECISIONS.md)

### Output presentation

Tool dispatch returns the same typed results in both launcher-selected MCP profiles. Presentation serializes successes to one or two existing result fields after arguments, scope and permission checks. Host protocol v1 and standard CLI remain unchanged. A separate offline codec packs exact JSON spans into a bounded, digest-checked, self-contained packet. The codec performs no application dispatch and shares no state with the MCP server. [Output contract](OUTPUT_OPTIMIZATION.md)

## Planned design

### Execution lifecycle

Parse and validate a typed request, resolve an explicit adapter and capability version, evaluate policy, allocate a request deadline and resource budget, run the adapter, validate its result, filter approved output fields and emit a response. On failure or cancellation, apply timeouts to cleanup as well, reap child processes and map the failure to a stable error. The host owns process lifecycle and the protocol envelope. Adapter code owns application-specific operations.

### Universal adapter contract

A future trusted registration layer may bind a reviewed executable or interpreter to an adapter ID and capability manifest. Keep that binding outside untrusted manifest data. Manifest schema, wire protocol, and capability versions evolve independently. Before enabling third-party adapters, specify compatibility and migration for those versions, including how declared permissions are enforced.

### Permissions and resources

Grant scoped filesystem, application and network authority per operation. Enforce it through OS facilities or an isolated worker where required. Treat a subprocess as a lifecycle boundary. Use a bounded queue, concurrency limits, deadlines, and byte limits on input and captured streams. Platform-specific memory and CPU limits require separate verification. See [Security](SECURITY.md).

### Interoperability, filtering and caching

Let agents discover command capabilities from manifests and call them using explicit argv plus JSON stdin. Keep the default response concise and stable. Projection selects schema-approved fields after validation and redaction. Report truncation explicitly or return a bounded error when a valid result cannot fit. Treat adapter content as untrusted data when handing it to agents.

Cache only explicitly declared read-only operations. Include adapter and operation versions, normalized parameters, relevant application state, and permission scope in the cache key. Prefer opt-in caching with expiry, bounded storage, private files and atomic updates. Skip caching where result freshness or isolation cannot be established.

### Measurement, generator and registry

Measure process launch separately from command wall time, adapter time, output processing, memory and artifacts. Gate performance claims on repeatable baselines. See [Performance](PERFORMANCE.md).

The offline generator creates typed scaffolds and conformance definitions from reviewed schemas. Future work can evaluate an agent-assisted workflow and a separately authorized registry with verified package references. Installation and execution remain explicit user actions under deployment policy. [Generator workflow](GENERATOR_DEVELOPMENT.md)

## Offline registry

The registry CLI branch is initialized only on registry commands. The core parses closed catalog metadata around existing SDK descriptors and uses explicit, bounded snapshots for content verification. Canonical verification reuses the generator's exact-byte check. Native registry rows reuse the existing MCP registration table, while externally selected catalogs report structural and compatibility facts. [Registry contract](REGISTRY_SPEC.md)
