# Byte and token measurement

The offline harness separates application JSON bytes, MCP quoted text and structured bytes, response envelope bytes, tool schema bytes, and total bidirectional workflow bytes. Schema bytes are a subset of tool discovery. It also counts commands, MCP invocations and model turns. In archive workflows it tracks transfer bytes, all command stdout and the text restored at the consumer. These are distinct boundaries. [Methodology](BENCHMARK_METHODOLOGY.md)

Simulated transcripts use one decoded TextContent block on each successful MCP reply. That representation is identical across profiles, apart from nondeterministic duration fields. No model sees the transcript in this benchmark. Isolated Codex app-server results verify discovery and returned result content at the client interface. The model-visible provider request and subscription usage remain unverified.

| Metric | Status |
| --- | --- |
| UTF-8, serialized JSON and MCP wire bytes | Measured on checked equivalent tasks |
| Simulated text-only transcript bytes | Measured using the declared presentation rule |
| Exact compatible input and output tokens | Blocked. No local compatible tokenizer or pinned Codex model encoding was available |
| Provider input, output, cache usage and subscription impact | Unverified. Zero model turns |

The analyzer skill was shortened from 2,238 to 1,721 UTF-8 bytes. It retains evidence scope, packet identity and line citations, mechanical correction, unresolved status and human review requirements. Generated skill templates retain their canonical bytes and source inventory. [Analyzer skill](../integrations/rangkern-analyzer/SKILL.md)

A separately authorized live study could preregister a fixed client, provider and model version, paired tasks with independent answer checks, a fresh or documented cache state, tool-call counts and captured provider usage. Repeat trials in randomized order and record per-task correctness and latency. Model accounting would need the exact model-visible representation or measured provider usage. Subscription limits require separate evidence.

## Equivalent workflow results

These are full bidirectional MCP totals through discovery and 3,000 tool calls per profile. All answers matched and no extra tool calls were required. Simulated transcript bytes per call use decoded JSON text. Discovery contributed 243 bytes of schema for system-only sessions, 491 for Git sessions and 305 for media sessions in both profiles. [Raw measurements](../benchmarks/results/phase7-output-workflows.json)

| Workload | Classic standard → text-v1, bytes | Modern standard → text-v1, bytes | Simulated text bytes per call |
| --- | ---: | ---: | ---: |
| System echo | 2,650,934 → 1,708,932 (−35.5%) | 3,323,185 → 2,381,186 (−28.3%) | 293–294 |
| Git record count | 810,177 → 684,177 (−15.6%) | 1,482,430 → 1,356,430 (−8.5%) | 21 |
| Git index summary | 2,388,177 → 1,524,177 (−36.2%) | 3,060,430 → 2,196,430 (−28.2%) | 267 |
| MP4 metadata | 2,828,229 → 1,757,229 (−37.9%) | 3,500,482 → 2,429,482 (−30.6%) | 336 |
| Git checksum error | 1,737,177 → 1,737,177 | 2,409,430 → 2,409,430 | 166 |

The `refs-v1` workflows compare the same exact multi-result JSON array at the transfer boundary. Each pack-and-expand adds two commands and preserves the number of bytes the receiver reads after expansion. Local stdout includes intermediate and final outputs. [Raw measurements](../benchmarks/results/phase7-output-workflows.json) · [Repeated-schema run](../benchmarks/results/phase7-output-references.json)

| Workflow | Plain → `refs-v1` transfer bytes | Plain → `refs-v1` total process stdout bytes | Command count |
| --- | ---: | ---: | ---: |
| SDK validation and description | 1,840 → 2,238 | 1,834 → 5,912 | 2 → 4 |
| Evidence preparation and review | 7,653 → 8,550 | 7,647 → 23,850 | 2 → 4 |
| Wide functional recipe plan and emission | 287,959 → 318,286 | 287,953 → 894,198 | 2 → 4 |
| Bundle verification report | 78 → 224 | 74 → 376 | 1 → 3 |
| Already materialized seven-copy SDK schema fixture | 9,017 → 1,973 (−78.1%) | 0 → 10,990 | 0 → 2 |

Another fixture with 21 evidence entries and short repeated excerpts grew from 6,353 to 7,278 transfer bytes. The existing evidence digest table remains the source of provenance. Small fragments and escaping overhead favor plain JSON. Exact repetition of long schema fragments can make packets useful for transfer. Standard generators and validators return their complete data and retain their existing output bytes.
