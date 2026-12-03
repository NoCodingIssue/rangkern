# Offline application analysis contract

The launcher selects an evidence file. Rangkern normalizes it into a deterministic packet that a human or an independently operated agent can inspect. The launcher separately supplies the original evidence and a result for review. Review validates their relationship and can return a Phase 6A–6B authored plan. The deterministic emitter then produces an inert bundle. Model invocation, source acquisition, deployment review and runtime activation belong outside this CLI. [Workflow and examples](AI_AGENT_WORKFLOW.md)

## Evidence input v1

A closed JSON object has `evidence_version: 1`, `application`, `evidence`, `candidates` and `unresolved_questions`. Optional `language` selects `rust`, `python` or `both`, with Rust as the default. `application` carries the canonical `id`, an SDK capability `namespace`, an optional canonical numeric `version`, and a `profile` from the SDK. The launcher owns the selected profile and namespace. Reserved namespaces are rejected.

Each evidence record contains the following fields.

| Field | Contract |
| --- | --- |
| `id` | Unique SDK-style identifier within the packet. |
| `kind` | `cli_help`, `api_documentation`, `source_excerpt`, `structured_api`, `mcp_tools`, `sdk_descriptor` or `application_version`. An SDK excerpt must parse as SDK v1. Other text stays untrusted and inert. |
| `source` | Relative reference label with safe path components. The CLI never dereferences the label. |
| `version` | Optional application's canonical numeric version for this source. |
| `source_line` | One-based source line of the excerpt, from 1 to 1,000,000. |
| `content` | Nonempty UTF-8 excerpt. CRLF is normalized to LF. Tabs and newlines are the only permitted control characters. |
| `omissions` | Explicit labels for unsupported or missing information. |

A `candidates` entry names a `capability` in the selected namespace and supplies `behavior` as `read_only`, `mutating` or `unknown`, `permissions` and `isolation` from the SDK, and an `evidence` list of IDs that must be cited. An empty candidate list supports discovery. The author then selects constraints and prepares a new packet before review can produce a draft. Constraints are review inputs. They issue no runtime grants. Questions, omissions and operation check lists use unique inert labels of 1–64 lowercase ASCII letters, digits, underscores or hyphens, with up to 32 labels per list.

## Analysis packet v1

`generate prepare` returns the selected application, evidence references, candidate constraints, unresolved questions, all seven SDK profiles, required review stages and an embedded result schema. Each reference keeps its source label, origin line, evidence ID, version, line count, byte count and SHA-256. The `contents` map holds each distinct normalized excerpt once, keyed by its digest. `supplied_content_bytes` counts input excerpt bytes before normalization. `unique_content_bytes` measures stored excerpt bytes and `duplicate_content_bytes` measures exact normalized duplicates eliminated. Oversized input is rejected, so successful packets set `truncated: false` and carry declared omissions explicitly.

The packet ID is SHA-256 of the ASCII domain `AgentForge analysis packet v1` followed by NUL and the compact UTF-8 JSON of the packet body. Body fields use emitted order and exclude `packet_id` and the output newline. Review rebuilds the packet from the original evidence and checks the exact ID. SHA-256 detects changes relative to the rebuilt input. It establishes neither source authenticity nor publisher identity. [Result schema](../schemas/analysis-result-v1.schema.json)

The v1 domain and embedded result schema bytes retain their original spelling so saved review inputs keep their packet IDs. [Migration notes](REBRANDING.md)

## Analysis result v1 and review

A result has `analysis_version: 1`, the `packet_id`, an `operations` list and an optional SDK v1 `descriptor`. The descriptor is required when any operation is proposed and contains exactly those operations. SDK v1 provides descriptions, input and result schemas, integration profile, permissions and isolation, resource ceilings and session requirements. Result descriptions use bounded ASCII prose with spaces, periods, commas, parentheses, hyphens and underscores. The draft replaces this prose with placeholders.

Every operation supplies a `capability`, `status`, `claim`, `behavior`, `citations`, `implementation_requirements`, `unsupported_features`, `uncertainties`, `conformance_tests` and `review_status: "required"`.

- Status is `proposed`, `unsupported` or `unresolved`. A proposal needs known behavior and nonempty implementation and conformance lists. An unsupported operation must name an unsupported feature. An unresolved operation must name an uncertainty.
- Claim is `documented_fact`, `evidence_backed_proposal`, `unverified_inference` or `unknown`. This is the author's classification. Review always returns `factual_claims_verified: false`. A proposal classified as unknown is rejected. An unverified inference keeps the result pending.
- Each citation names an `evidence_id` and `first_line` and `last_line` as one-based inclusive coordinates **within that normalized excerpt**. A range must cover at least one nonblank line. Every required source ID must be cited. A structurally valid citation can still be irrelevant or misinterpreted.
- Review checks SDK schemas, identity, namespaces, the selected profile and version range, exact permission and isolation sets, and agreement between proposed behavior and the launcher constraints. Every scoped operation must be addressed. Unknown behavior needs source review before it can become a read-only or mutating proposal.
- Authority, registration, confidence, executable paths and command fields are outside the closed contract. Source excerpts and result descriptions supply no executable template inputs.

A valid review returns `draft_plan_ready` or `needs_review`. An unresolved operation, unverified inference, or discovery without launcher constraints suppresses the plan. Unsupported operations can remain in the review while supported proposals proceed. The plan uses Phase 6A–6B authored v2 format and contains integrity references in place of raw excerpts. Preserve the review alongside the plan for line citations and implementation, uncertainty and conformance notes. The review and generated bundle both require human review and carry `production_authorized: false`. [Generator contract](GENERATOR_SPEC.md)

## Bounds and errors

| Item | Limit |
| --- | ---: |
| Each selected JSON file | 160 KiB |
| JSON depth | 14 |
| One excerpt / all supplied excerpts | 8 KiB / 64 KiB |
| Evidence entries / version entries | 12 / 8 |
| Candidate or result operations | 32 |
| Citations per operation | 8 |
| Canonical result SDK descriptor | 64 KiB |
| Packet or review response including LF | 192 KiB |

Success returns a single newline-terminated JSON object and code 0, including `needs_review`. Unreadable selected input or output failure uses code 1. Rejection uses code 2 and the generator's structured error report. Error codes include `packet_mismatch`, `evidence_reference`, `unapproved_capability`, `behavior_conflict`, `requirement_conflict`, `invalid_packet` and `invalid_result`. Diagnostics omit evidence text and local paths. A packet deliberately exposes the authorized excerpts to its recipient. Read it before sharing it with any agent. [Threat model](THREAT_MODEL.md)
