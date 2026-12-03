# Offline generator contract

The generator analyzes local evidence and emits review-only drafts. The command line selects every file read. The generator opens no application, network endpoint, library, embedded reference or output directory. Its reports provide no execution authority.

The Phase 6C `prepare` and `review` commands use their own versioned evidence and result documents. Review emits an authored v2 plan accepted by the existing commands. [Evidence and result specification](AI_ANALYSIS_SPEC.md)

Generator revisions 3 and 4 emit the current namespace while keeping bundle schema v1. Canonical verification regenerates exact bytes with the current generator. Keep the Phase 8 executable to verify historical revisions 1 and 2, and regenerate from the same reviewed input and recipe to migrate them. [Migration notes](REBRANDING.md)

```sh
rangkern generate analyze --input <file> [--descriptor <sdk-file>] --json
rangkern generate plan --input <file> [--descriptor <sdk-file>] --json
rangkern generate emit --plan <file> [--descriptor <sdk-file>] --json
```

Each command writes one newline-terminated JSON object. The exit status is 0 for a completed command, 1 for unreadable selected input, or 2 for a rejected argument, plan or bundle. For analysis, status 0 can include unresolved requirements. Rejections return `schema_version: 1`, a stable `error` token, and `production_authorized: false`. Error reports omit input text and paths.

## Authored input

All three commands accept these formats. The generator validates closed objects and rejects duplicate keys.

| Format | Interpretation |
| --- | --- |
| SDK descriptor v1 | Uses a validated descriptor directly and selects the Rust draft. Every declared capability links to the `sdk-descriptor` evidence label. |
| Generator plan v1 | Preserves the Phase 5F `transport`, `handlers`, `unsupported_features`, `conformance` and `review_state` fields. Labels such as `descriptor_ref` and the vector set are inert relative references. Supply `--descriptor` to bind an explicitly selected SDK document. The profile, protocol, declared revision and capability set must agree. Without that option, the v1 plan supports analysis of unresolved handler declarations. |
| Generator input v2 | An object with `ir_version: 2` and optional `descriptor`, `namespace`, `language`, `evidence`, `operations` and `version_evidence`. Supply a descriptor or evidence. The descriptor embeds SDK v1, and an explicit namespace must match its adapter ID. `language` is `rust`, `python` or `both`, with `rust` as the default. |

An `evidence` entry has `id`, `kind` and an inline UTF-8 `excerpt`. Kinds are `cli_help`, `api_documentation`, `source_excerpt` and `structured_definitions`. The CLI help extractor recognizes the first exact `Commands:` heading, immediately followed by contiguous rows of the form `  name  description`. It uses the command names and stops at the first other row. It needs a descriptor or explicit namespace and makes no inference about flags, execution behavior or permissions. Other evidence is preserved in the authored input and reported as requiring human interpretation. The generator does not echo excerpts into its artifacts.

An `operations` entry links one namespaced `capability` to a list of `evidence` IDs. This records a human or agent candidate over any evidence kind. The SDK supplies typed records, operation descriptions and declared requirements. A candidate without a matching SDK operation keeps unknown behavior and blocks emission. `version_evidence` links excerpts to the declared application version range for independent review. Recorded links establish provenance of a declaration only. They confer no live application compatibility.

## Validated IR and emitted drafts

`analyze` returns analysis v1. It identifies descriptor validation facts, the SDK integration status, protocol revision matching, declared isolation requirements, evidence labels and byte counts, candidate origins and unresolved requirements. Every operation requires review. `declared_read_only` and `declared_mutating` report SDK assertions. `unknown` reports missing behavior. An isolation field marked satisfied means the descriptor requests no such control.

`plan` returns IR v2 with `record: "validated_plan"`. It adds the normalized SDK descriptor, any legacy plan, the selected language and the ordered artifact paths where a draft is supported. A normalized plan is an inspection result. Regenerate using the authored input to retain evidence and reproduce its analysis. `emit` validates the same authored input, builds the artifact set, parses each JSON artifact and checks the plan, definitions and inventory before returning any files.

| SDK profile | Draft generation | SDK runtime status |
| --- | --- | --- |
| Native Rust | Supported | Existing compiled capabilities only |
| External CLI | Supported | Declarative-only |
| Authenticated local IPC | Supported | Experimental fixtures |
| Application API | Supported | Declarative-only |
| Native library | Supported | Declarative-only |
| Existing MCP server | Supported | Declarative-only client integration |
| GUI automation | Supported as a draft | Planned |
| Unknown profile | Rejected | Unsupported |

CLI and MCP schemas are closed JSON object projections of the SDK input and result records. Integer bounds and enums are preserved. The string extension `x-rangkern-max-utf8-bytes` carries the SDK byte bound. JSON Schema `maxLength` applies to characters, so consumers still need SDK byte validation. MCP names use the `rangkern_` prefix and replace dots and hyphens with underscores. Colliding names abort emission. Both definitions report `registered: false`. The SDK draft replaces free-text descriptions with review placeholders and points to the generated README. This keeps raw evidence and arbitrary prose out of source and documents while preserving typed records, behaviors, permissions, isolation, errors and limits.

The bundle is a version 1 object with `generator_revision`, `production_authorized: false`, `total_bytes` and ordered `files` entries carrying `path` and `content`. The fixed filenames and contents are independent of the launcher path and current directory. `bundle.json` lists member byte lengths and names itself separately. The release CLI supports stdout only. The launcher can capture that stream explicitly.

## Bounds

| Resource | Limit |
| --- | ---: |
| Authored JSON file | 160 KiB |
| JSON container depth | 14 |
| Standalone SDK file or canonical embedded descriptor | 64 KiB |
| Capabilities or proposed operations | 32 |
| Fields per SDK input or result | 32 |
| Capability identifier | 64 bytes |
| Evidence entries / one excerpt / all excerpts | 12 / 8 KiB / 64 KiB |
| Evidence links per proposal / version links | 8 / 8 |
| Generated files with both languages | 11 |
| Decoded generated artifact bytes | 320 KiB |

Output expansion is limited to the built-in records and scaffold templates. The JSON envelope adds quoting and field overhead to the decoded artifact total. An oversized bundle fails as a whole. The file reader checks the opened regular file and caps bytes again on read. Conventional filesystem path resolution applies to launcher-selected files. The generator supplies no filesystem snapshot or OS sandbox. [SDK limits](SDK_SPEC.md) · [Security](SECURITY.md)

## Functional generation and verification

```sh
rangkern generate plan --input plan.json --recipe recipe.json --json
rangkern generate emit --plan plan.json --recipe recipe.json --json
rangkern generate verify --input bundle.json --plan plan.json [--recipe recipe.json] --json
```

A recipe is an alternative to the legacy `--descriptor` option. Functional generation requires an authored plan with its descriptor. The binder returns the normalized plan, checked recipe and implementation status. Emission keeps bundle schema version 1 and uses generator revision 4 for the functional variant. It adds `recipe.json` and `implementation-status.json`, emits the functional Rust module and preserves any other scaffolds. The functional maximum is 13 files within the same 320 KiB artifact budget. Commands without a recipe use generator revision 3. Earlier internal-name bundles used revisions 1 and 2.

Verification accepts at most 2 MiB of bundle bytes, then regenerates from the selected plan and optional recipe. It requires byte equality including the final newline. It accepts authored v2 or a standalone SDK plan for canonical comparison and has no descriptor lookup or code-loading path. Historical bundles are retained with their original generator. Regenerate a current bundle from the reviewed inputs to migrate it, rather than editing its name or inventory. A successful verification sets `canonical_match: true` and `production_authorized: false`. It provides bundle consistency and never attests to compilation, runtime conformance or trust. [Recipe contract](RECIPE_SPEC.md)

The optional native recipe profile emits a typed in-process Rust binding with the same bundle schema and inventory. Its implementation status can describe an advisory registration candidate. Its trust, authorization and enablement flags stay false. The reviewed workspace build uses a separate exact source pin and explicit registry entry. [Native binding specification](NATIVE_BINDING_SPEC.md)

### Authenticated application fixture

One reviewed application-session recipe emits a closed `connector/operation.json` alongside the inert scaffold. The fixture uses the generated record for argument and result validation. The binder checks the exact version, effect, session ceilings, schemas and evidence labels. Canonical verification includes the artifact. `generate emit` writes the review bundle to stdout with `production_authorized: false`. There is no handler execution or registration in the generator. [Recipe variant](RECIPE_SPEC.md#authenticated-application-record-variant) · [Reproduction](PHASE_7G.md)
