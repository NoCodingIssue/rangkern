# Offline adapter registry v1

The default catalog combines a compiled copy of the reviewed JSON metadata with native Git and MP4 registrations obtained from the same built-in table used by scoped MCP. `--catalog` selects one local v1 catalog independently. The tool performs no merge, directory discovery, dependency resolution, retrieval or activation. `registry` is a CLI-only developer interface.

## Catalog format

The root is `{"registry_version":1,"entries":[...]}`. Each entry is a closed object with `descriptor`, `claims` and `artifacts`. `descriptor` is the existing inline SDK v1 descriptor. It supplies adapter and application identity, exact adapter version, supported application version bounds, integration profile, SDK and protocol contracts, capabilities, permissions, isolation, resource and platform requirements, and documentation references. `claims` has `implementation` (`metadata_only`, `implemented`, `fixture`) and `conformance` (`not_claimed`, `claimed`). Entries from a local catalog always report `metadata_only` and `not_established` as derived status even if their claims say otherwise.

`artifacts` is a sequence of `{ "path": "review/notes.md", "bytes": 20, "sha256": "…" }` entries. The `path` is a logical label inside the catalog. `bytes` is the exact byte count, and `sha256` is lowercase hexadecimal for those bytes. Supported labels end in `.json`, `.rs`, `.py`, `.md` or `.txt`. Discovery reports `declared` when an inventory is present and `not_listed` otherwise. It never assumes a labeled file exists. JSON artifact verification checks that the supplied content is syntactically valid JSON with bounded depth. The SDK and canonical bundle operations provide separate schema and consistency checks.

| Limit | v1 behavior |
| --- | --- |
| Catalog | 512 KiB, 16 container levels, 1–64 entries |
| Embedded SDK descriptor | Existing SDK v1 field/capability bounds plus 64 KiB serialized size |
| Adapter version | Exact numeric `major.minor.patch`, using SDK grammar. No range queries or dependency resolution |
| Artifact inventory | Up to 16 distinct labels per entry. Relative ASCII labels of at most 128 bytes, no traversal or URI labels. Declared and verified artifacts are limited to 2 MiB |
| Search | 1–64 ASCII alphanumeric, hyphen, underscore or period characters. Case-insensitive substring over ID, application ID and capability IDs |
| Bundle inputs | 2 MiB bundle, 160 KiB authored plan or SDK input with its existing limits, 8 KiB recipe |

Entries sort by adapter ID and numeric version. Inventories sort by label. A reused adapter/version pair is invalid. Multiple versions of one ID must keep the same application ID and integration profile. Description without `--version` requires exactly one match. SDK reserved namespaces, unknown keys and duplicate record keys are rejected. Host platform match compares the descriptor with the compiled OS and architecture without probing installed applications. Protocol compatibility follows the SDK table. Structurally valid future revisions can report incompatibility. This indicates metadata compatibility only. [Catalog schema](../schemas/registry-v1.schema.json) · [SDK contract](SDK_SPEC.md)

## CLI contract

```sh
rangkern registry list [--catalog <path>] --json
rangkern registry search --query <term> [--catalog <path>] --json
rangkern registry describe --id <id> [--version <version>] [--catalog <path>] --json
rangkern registry validate --input <catalog> --json
rangkern registry verify --input <bundle> --plan <plan> [--recipe <recipe>] --json
rangkern registry verify-artifact --id <id> --version <version> --artifact <key> --input <path> [--catalog <path>] --json
```

Flags follow the order shown. Reports include `registry_version: 1` and `production_authorized: false`. An unavailable explicit input uses exit code 1. Invalid metadata, arguments, unsafe paths, unsupported content and verification failures use exit code 2. `error` contains a stable snake-case code. Descriptor and canonical generator failures include the original code under `invalid_descriptor` or `invalid_bundle`. Path diagnostics do not echo supplied file names.

`verify-artifact` applies to SDK catalog entries with a declared inventory. It selects one exact adapter and version and compares the explicitly supplied file against the label's size and SHA-256. It never appends a label to a directory path. A matching digest has `digest_verified: true`, `canonical_verified: false`, and `publisher_verified: false`. `verify` takes an original authored plan with its descriptor inline, or a standalone SDK descriptor, and the reviewed recipe if used. It regenerates the expected bundle and requires exact bytes, including its final newline. The report includes the verified model's adapter ID and version and the digest of the bundle. Its `publisher_verified` remains false. Both operations keep execution and runtime registration disabled. [Security model](REGISTRY_SECURITY.md)
