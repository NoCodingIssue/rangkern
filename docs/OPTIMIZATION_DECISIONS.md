# Phase 7A–7C optimization decisions

## Compiler screen

All candidates compiled the verified Phase 6E source for the generic Intel Mac target with debug information stripped. The screen used the same fixtures and thirty observed samples per variant. Build durations come from one shared experimental target, so dependencies and profile changes had different cache warmth.

| Experiment | Configuration | Executable | Build time / reported peak RSS | Version median / p95 | 10,000-record CLI count median | Wide emit median | Decision |
| --- | --- | ---: | ---: | ---: | ---: | ---: | --- |
| Baseline | opt-level 3, default LTO, 16 codegen units | 2,209,536 B | Phase 6E build retained | 4.582 / 5.715 ms | 7.732 ms | 22.898 ms | Reference |
| Thin LTO | opt-level 3, 16 units | 2,165,296 B | 58.54 s / 328,820 KiB | 4.666 / 5.453 ms | 7.464 ms | 22.528 ms | **REJECTED** for the default. Small size reduction relative to Fat LTO. |
| Fat LTO | opt-level 3, 16 units | 1,635,800 B | 63.82 s / 328,428 KiB | 4.589 / 6.037 ms | 7.680 ms | 21.478 ms | **ADOPTED**. Strong size reduction with similar startup and large-index behavior. |
| Size-oriented | opt-level s, Thin LTO, one unit | 2,057,688 B | 52.79 s / 327,752 KiB | 4.543 / 5.901 ms | 10.315 ms | 24.483 ms | **REJECTED**. Persistent modern count also regressed from 2.597 to 5.155 ms median. |

The Fat LTO screen had a higher modern echo p95 than the baseline and a lower classic echo p95. A separate paired end-to-end run evaluated the adoption with the runtime changes. Existing opt-level 3 and debug-information stripping remain appropriate. The size-oriented combination changes both codegen units and opt level, so it does not estimate either effect in isolation. Standalone opt-level 2, opt-level z, codegen-unit sweeps, and full symbol stripping were **NOT TESTED**. Retaining symbols keeps local sampling practical. Host-specific CPU options were **NOT TESTED** and remain out of the normal build. [Reproducible methodology](BENCHMARK_METHODOLOGY.md)

PGO is **BLOCKED**. The Rust instrumented probe emitted raw profile data, while the installed Command Line Tools merger rejected the format. The ordinary release requires no PGO profile. Short-duration loader profiling with the local loader statistics setting was **INCONCLUSIVE**. No startup argument parser rewrite was tested. [Profiling results](PROFILING.md)

## Runtime experiments

| Experiment | Decision | Evidence and tradeoff |
| --- | --- | --- |
| Borrow MCP tool-call names and parameter fields | **ADOPTED** | Per-request clones of full request and metadata trees disappear. Serde keeps the same required names, object checks and unknown-field rejection. Independent wire checks cover both revisions. |
| Reuse MCP response storage | **ADOPTED** | Echo, media and Git allocation series made fewer malloc/realloc calls. Successful response bytes remain unchanged. Reuse retains at most 16 KiB after a reply and releases larger allocations. Full serialization and the existing 256 KiB wire cap still precede writing. |
| Compare generated JSON against existing trees | **ADOPTED** | Reduces high-volume temporary JSON allocations and wide emission time. Generated artifacts are still parsed and checked. The verified SDK and source inventory remain in place. |
| Verify canonical bytes with a comparison writer | **ADOPTED** | Removes the second regenerated bundle byte vector. The same-Fat comparison measured wide verification at 20.485 versus 19.094 ms median, with 6,380 versus 5,220 KiB observed peak. Equality still includes the final LF and rejects missing, modified or trailing data. |
| Replace Git SHA-1 or retain multi-megabyte read buffers | **NOT TESTED** | Checksum compression dominates the sampled parser. Preserving existing verification, revalidation and bounded memory takes priority. The workload already releases its per-call index buffer. |
| SIMD, parallel execution and alternative allocators | **NOT TESTED** | No measured low-risk candidate justified extra dependencies, platform-specific paths or execution changes. |

The same-Fat screen isolates the joint runtime changes from release-profile selection. Allocator measurements are diagnostic rather than resident-memory guarantees. CLI and MCP timings, peak observations and stress data remain in the recorded measurement set. [Performance](PERFORMANCE.md) · [Allocation and CPU findings](PROFILING.md)

## Phase 7D–7F output decisions

| Experiment | Decision | Basis |
| --- | --- | --- |
| Launcher-selected full TextContent | ADOPTED | Both shipped MCP revisions and isolated Codex accepted it. Checked workloads preserve the answer and remove the duplicate structured payload. Defaults and tool errors retain both forms |
| Structured-only successes | REJECTED | Text fallback is recommended for compatibility. The phase verified text consumption at the client interface, with no evidence that structured-only results reach every model correctly |
| Automatic protocol negotiation or cross-call schema cache | REJECTED | No compatible client signal establishes how it consumes successful results. Caching across requests creates missing/stale reference hazards |
| Self-contained reference packet | ADOPTED for transfer when smaller | Exact reconstruction and local bounded resolution are verified. Transfer and full workflow costs vary by document |
| Default packing, arbitrary projection and pagination | REJECTED | Smaller output needs a declared equivalent contract. Packing can add bytes and calls. Existing metadata contracts preserve required fields |
| Compatible tokenizer and live provider study | BLOCKED / NOT TESTED | No compatible local tokenizer was found. Live usage requires separately authorized model calls and an appropriate usage metric |

[Output contract](OUTPUT_OPTIMIZATION.md) · [Measured workflow boundaries](TOKEN_EFFICIENCY.md)
