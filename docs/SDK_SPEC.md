# Application Adapter SDK descriptor v1

The descriptor is an offline, language-independent description of an integration. It has its own `sdk_version: 1` and does not extend the executable adapter manifest or host protocol v1. The JSON Schema describes structural form. The Rust validator adds namespace, byte, cross-field and compatibility checks. It never resolves references, discovers applications, loads code or registers capabilities. [Descriptor schema](../schemas/sdk-descriptor-v1.schema.json) · [Existing manifest](ADAPTER_SPEC.md)

## Integration profiles

| `profile` | `protocol.kind` | Revisions recognized by the SDK | Support |
| --- | --- | --- | --- |
| `native_in_process` | `host` | `1` | **Implemented** for compiled native capabilities. Descriptors cannot add native handlers. |
| `external_cli` | `adapter_transport` | `1` | **Declarative-only** for SDK integrations. The earlier reference executor remains sealed to tests. |
| `authenticated_local_ipc` | `application_session` | `1` | **Experimental**, with authenticated Blender and synthetic document fixtures. |
| `application_api` | `application_api` | None | **Declarative-only**. The API and deployment need independent evidence. |
| `native_library` | `native_abi` | None | **Declarative-only**. No library loader or binding resolver. |
| `existing_mcp` | `mcp` | `2025-11-25`, `2026-07-28` | **Declarative-only** for consuming existing servers. Rangkern's own server remains available. |
| `gui_automation` | `gui_provider` | None | **Planned**. No GUI provider in this SDK. |

`protocol_compatible` means a declared revision intersects the recognized list. It does not attest to an endpoint, an installed version, or live interoperability. A well-formed descriptor for a future revision can be valid and incompatible. MCP revision tokens are date-shaped strings. Other revisions use canonical numeric components separated by dots, with at most 16 bytes. [Application session contract](APPLICATION_BRIDGE_SPEC.md) · [MCP profile](MCP_SPEC.md)

## Required records

- The root declares `sdk_version`, `adapter_id`, `adapter_version`, `application_id`, `application_versions`, `profile`, `protocol`, `platforms`, `resources`, `session`, `capabilities`, and `documentation`. All objects are closed and reject duplicate keys. JSON objects cannot be replaced by positional arrays or alternate enum encodings.
- Identifiers reuse the Phase 2 lowercase namespace convention. A capability belongs to its `adapter_id` prefix and has a unique ID within a descriptor. Reserve `system`, `rangkern`, `agentforge`, `git`, `media` and compiled built-in namespaces. The previous project namespace stays reserved to prevent shadowing. Native host names also follow the host grammar for hyphens. Adapter and application versions are canonical numeric `major.minor.patch` values. `application_versions.min` and `.max` are inclusive and ordered numerically.
- `platforms` is a list of one to 12 unique OS and architecture pairs. These are declared target constraints. The validator does not probe the target machine or application. `documentation` contains one to eight relative reference labels, each up to 128 bytes, with no URI, empty segment or traversal. The validator treats labels as inert text.
- `resources` reuses the Phase 2 numeric fields `timeout_ms`, `stdin_bytes`, `stdout_bytes`, and `stderr_bytes`. SDK input and output sizes budget the JSON records. Any future transport must enforce its own envelope and total stream bounds as well. The generic ceilings are 30,000 ms and 256 KiB per stream, with positive input and output caps and optional zero stderr.
- Test-compatible IPC requires `session` with `mode: "authenticated"`, `ttl_ms` from 1 to 60,000, and `max_requests` from 1 to 3,000. It also requires an I/O timeout at most 10,000 ms and within the TTL, up to 3,936 B per input and output record for envelope headroom, and zero stderr. Other profiles declare `{"mode":"none"}`. These fields describe requirements and do not issue a session.
- Each descriptor lists one to 32 `capabilities`. A record includes an `id`, positive `version`, `description`, `behavior`, `input`, `output`, `permissions`, `isolation`, and `errors`. Behavior is `read_only` or `mutating`. A read-only capability cannot declare `filesystem_write`. Permissions use the existing `filesystem_read`, `filesystem_write`, `network`, and `subprocess` categories. Isolation can require `filesystem`, `network`, `process_creation`, `cpu`, `memory`, or `os_sandbox`. A requested isolation control is reported as unsatisfied because the production SDK does not establish one.
- Structured errors have a unique lowercase `code` and bounded description. A capability may declare up to 16 errors. Capability and error descriptions are 1–256 UTF-8 bytes without control characters.

`input` and `output` each define a flat record of up to 32 uniquely named fields. A field has `name`, `required`, and `shape`. Shapes are `boolean`, `integer` with inclusive signed 64-bit `min` and `max`, `string` with `max_bytes` from 1 to 4,096, or `enum` with one to 16 unique tokens. Field, enum and error-code tokens match `[a-z][a-z0-9_]{0,31}`. Optional fields may be omitted. Supplied nulls, unknown keys, arrays, nested data, duplicate keys and wrong value types are rejected. The validator checks that the conservative maximum compact JSON record fits its budget. SDK processing limits descriptor bytes to 64 KiB and nesting to ten levels before decoding. There are no schema expressions, nested schema references or remote lookups.

## Offline report

```sh
rangkern sdk validate --descriptor sdk/examples/document.json --json
rangkern sdk describe --descriptor sdk/examples/document.json --json
```

Both commands return one JSON report with `schema_version: 1`. `describe` includes the normalized descriptor on success. Status 0 indicates valid metadata, even if incompatible. Status 1 indicates an unreadable or non-regular selected file. Status 2 indicates invalid arguments, input limits, or invalid metadata. Rejections carry a stable error code and omit the descriptor. Validity, protocol compatibility and isolation requirements are separate fields. `conformance_tested`, `trusted`, `authorized` and `executable` remain false in offline inspection. Determining those states requires evidence outside the descriptor and a separate trusted decision. [Developer workflow](SDK_DEVELOPMENT.md) · [Conformance](CONFORMANCE.md)

## Generator use

Phase 6A–6B accepts SDK v1 directly or as a generator input record. Emitted descriptors reuse SDK v1, preserve operation requirements and replace untrusted free text with review placeholders. Generated CLI and MCP definitions remain draft metadata. [Generator specification](GENERATOR_SPEC.md)
