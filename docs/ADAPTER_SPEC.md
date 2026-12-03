# Adapter manifest and stdio protocol v1

Phase 2 implements manifest validation, a local in-memory catalog, and a one-request-per-process JSON transport verified with an in-tree Rust fixture. Public inspection reads a specified JSON file. It returns metadata and compatibility without registering capabilities for execution.

## Manifest

A manifest is one UTF-8 JSON object, up to 65,536 wire bytes and eight levels of object or array nesting. This limit applies before decoding. Unknown fields and duplicate JSON keys are rejected. Numeric integer fields use integer literals. The structural schema lists required members, enum values, lengths, types and numeric bounds. The runtime additionally enforces wire limits, property-name uniqueness, capability and argument ID uniqueness, and exact namespace ownership. [JSON Schema](../schemas/adapter-manifest-v1.schema.json) · [Draft 2020-12](https://json-schema.org/draft/2020-12/json-schema-validation)

- `schema_version` is `1`. `adapter_id` is an ASCII segment of 1–32 bytes, starting with a lowercase letter and followed by lowercase letters, digits, or hyphens. `adapter_version` has three dot-separated decimal components of up to six digits each, with no leading zeroes except zero itself.
- `description` and capability descriptions have 1–256 Unicode scalar values. `operating_systems`, `architectures`, and `protocol_versions` are nonempty lists of unique values. OS and architecture compatibility are independent, so all declared combinations are considered compatible for metadata purposes.
- `transport` is `stdio_json`. `execution.mode` is `one_request_per_process`. `execution.isolation` declares `none` or `os_sandbox`. `required_permissions` declares a unique list of `filesystem_read`, `filesystem_write`, `network`, or `subprocess`. A declaration grants no authority.
- `capabilities` contains 1–32 unique IDs of at most 64 bytes. Each ID begins with the exact adapter ID and a period, followed by one or more identifier segments separated by periods. `system` and built-in root namespaces are reserved. Example names include `example.echo`, `blender.scene.info`, `ffmpeg.media.inspect`, and `git.repository.status`. Phase 2 implements only the reference `example` fixture. The library catalog rejects a second manifest for an existing namespace.
- Each capability declares a positive integer `version`, `read_only`, and up to 16 arguments with distinct identifier names. Arguments declare `type` and `required`. The types are UTF-8 `string`, signed 64-bit `integer`, and `boolean`. Strings require `max_bytes` in 1–65,536. The other types omit it. An absent optional argument stays absent. Unknown arguments and mismatched value types are rejected.
- `resource_limits` is optional. When supplied, all four fields are required. `timeout_ms` allows 1–30,000. `stdin_bytes` and `stdout_bytes` allow 1–262,144. `stderr_bytes` allows 0–262,144. Defaults are 1,000 ms, 65,536 stdin bytes, and 16,384 bytes per output stream. Limits count raw bytes before UTF-8 conversion.

A manifest can be valid with no shared protocol version or with a different host platform. Future protocol versions can be advertised. Phase 2 selects version `1` if offered. The compatibility report checks the compiled target and shared version. Public `trusted`, `authorized`, and `executable` fields remain false for all manifests, including the reference example. Valid incompatible manifests still return successful inspection with `compatible: false`. Missing or unreadable regular files return code 1. Invalid manifest content or usage returns code 2. File paths, diagnostics from parsers, and invalid raw metadata are omitted from error output. [Reference manifest](../examples/adapters/echo/adapter.json)

## Transport

The wire protocol is separate from the existing host execution protocol v1. The adapter receives one JSON request followed by a newline and EOF on stdin. It writes one JSON response to stdout. Surrounding JSON whitespace is accepted. A second value, banners, invalid UTF-8, incomplete or oversized output, and mismatched request or capability IDs cause protocol errors. Both directions use UTF-8 with JSON escaping. [RFC 8259](https://www.rfc-editor.org/rfc/rfc8259)

```json
{"protocol_version":1,"request_id":"req-1","capability":"example.echo","arguments":{"text":"Hello Rangkern"},"limits":{"timeout_ms":3000,"stdout_bytes":4096,"stderr_bytes":1024}}
```

`request_id` is 1–64 ASCII letters, digits, underscores, hyphens or periods. The host chooses a mutually supported version from the manifest before spawn. The advertised deadline is the total host-side execution budget. It covers request encoding, launch, nonblocking stdin delivery, both output streams and response validation, subject to OS syscall and scheduling limitations. It is enforced independently of adapter behavior. Timeout or I/O failure can trigger group cleanup with its own 250 ms polling budget.

On success the adapter replies with `status: "ok"` and a `result` object containing up to 32 uniquely named scalar fields with the same three primitive types as arguments. Result keys use 1–64 ASCII lowercase letters, digits, underscores, hyphens or periods. The other fields are the matching request identifiers and version.

```json
{"protocol_version":1,"request_id":"req-1","capability":"example.echo","status":"ok","result":{"text":"Hello Rangkern"}}
```

An application-level error uses `status: "error"` and an `error` object with a code token using the result-key alphabet and a 1–512 byte message. The adapter exits zero for a complete valid reply of either status. A nonzero child exit, spawn failure, broken input stream, timeout, or cleanup failure is a transport failure. If an adapter receives a version it cannot interpret, it can return an `unsupported_protocol` error in a supported envelope where it can recover the identifiers safely. The host rejects replies with versions other than the negotiated version.

```json
{"protocol_version":1,"request_id":"req-1","capability":"example.echo","status":"error","error":{"code":"unsupported_protocol","message":"Protocol version 1 is required."}}
```

Stderr is a bounded, separate diagnostic stream. It never supplies protocol fields. Result strings and diagnostics are untrusted adapter data. Before they are displayed or used in future automation, the consumer must validate them for that use.

## Security gate in Phase 3

The reference transport also runs behind an explicit test policy that binds the adapter ID, version, manifest bytes and selected executable digest. The effective ceilings sent to the fixture are the component-wise minimum of the manifest and policy ceilings. Public adapter commands remain read-only, and the v1 manifest and wire fields are unchanged. [Permissions](PERMISSIONS.md)

## Implementing a future adapter

Rust, Python, Zig, Go, or another language can implement the same byte-level interface using its standard stream and JSON facilities. Read the single bounded request through EOF, validate version, identifiers, and types, perform only the mapped capability, and emit the single JSON reply. Send diagnostics to stderr, flush the reply, and exit. Each adapter's runtime is a deployment decision independent of the wire format. A future host activation mechanism must verify executable provenance and enforce permissions outside this contract. [Security](SECURITY.md)
