# Output profiles

Existing CLI, host protocol v1, MCP and generator representations remain the standard. Select an existing result whose schema fits the task. For example, `git index-count` reports index records, including merge stages. Use `git index-summary` for checksum status, stages, modes and path counts. This selection is independent of serialization.

## MCP session profile

Append `--result-profile text-v1` after any launcher scope to emit one full JSON TextContent block on successful tool calls. The standard profile also emits `structuredContent`. Both profiles return the same complete tool errors and JSON-RPC errors. There is no profile argument, protocol metadata switch, or change to discovery and permissions. Keep the standard launcher configuration for clients that consume `structuredContent`. [MCP profile](MCP_SPEC.md)

```sh
rangkern mcp serve --workspace /absolute/selected/repository --result-profile text-v1
rangkern mcp serve --media-file /absolute/selected/video.mp4 --result-profile text-v1
```

## Offline local-reference packets

`output pack --input <document> --json` emits a `refs-v1` packet. `output expand --input <packet> --json` validates it and emits the exact original bytes, including key order, whitespace, number spellings and final line ending. Both commands write results to stdout and use the same local file-reading boundary as offline descriptor validation. The caller selects the source and performs any desired redirection.

```sh
rangkern output pack --input review-and-plan.json --json > review-and-plan.refs.json
rangkern output expand --input review-and-plan.refs.json --json > restored.json
cmp review-and-plan.json restored.json
```

| Field | Meaning |
| --- | --- |
| `profile` | Exact identifier `refs-v1` |
| `document_sha256` | Lowercase SHA-256 of the full source byte sequence |
| `dictionary` | Array of `{ "sha256": "…", "json": "…" }` entries. `json` is a UTF-8 string containing the original raw JSON value bytes |
| `pieces` | Ordered original UTF-8 literal strings and integer indexes into this packet's dictionary |

The packer considers repeated exact object, array and value string spans, with longer enclosing spans first at a given offset. Formatting differences can prevent deduplication. Pieces resolve one level within the selected packet. The expander verifies every fragment digest, the full document digest and the reconstructed JSON before emitting anything. A digest checks integrity against the supplied packet. Publisher identity and authorization still require separate verification. Evidence provenance and model-facing instructions are untouched inside the payload. [Evidence contract](AI_ANALYSIS_SPEC.md)

Source and expanded documents are limited to 512 KiB and JSON depth 32. Packets are limited to 1 MiB including the emitted newline, with depth 4, at most 64 entries of 128 bytes through 16 KiB and at most 2,049 pieces. Unknown packet fields, duplicate keys, malformed UTF-8 and invalid JSON are rejected. All validation failures return exit 2 and `{"error":{"code":"…"}}`, with codes `invalid_arguments`, `unreadable_input`, `size_limit`, `invalid_document`, `invalid_packet`, `unknown_profile`, `missing_reference` and `integrity_mismatch`. Packet entries never trigger remote resolution, filesystem reads, or lookup in earlier packets or MCP sessions.

Scan the standard and packet byte counts before choosing a transfer format. Many small or escaping-heavy outputs grow in a packet. Expansion restores the same text for the consumer and adds a local operation. Feed regular JSON or the exact expanded bytes to downstream validators, including bundle verification. [Measured workflows](TOKEN_EFFICIENCY.md)

Arbitrary field expressions, partial security summaries and pagination are outside this profile. Consumers can retrieve the full data directly from the original CLI commands or via exact packet expansion.
