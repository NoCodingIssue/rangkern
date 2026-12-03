# Benchmark methodology

## Reproducible inputs and measurement

The verified Phase 6E repository was clean. Its retained release executable was 2,209,536 B with SHA-256 `c893d129bbb2d95f72963c57fb6105daebee6fece16636901101e1e52c7c84a9`. The compiler was Rust 1.100.1 with LLVM 23.1.5 and target `x86_64-apple-darwin`. The baseline used opt-level 3, Cargo's default LTO behavior, sixteen release codegen units and `strip = "debuginfo"`. The binary linked macOS `libiconv.2.dylib` and `libSystem.B.dylib`. The benchmark retained the executable separately from every candidate.

The MacBookAir7,2 host ran Monterey 12.7.6 with two physical and four logical cores and 8 GiB RAM. The harness records hardware, Rust compiler and target, profile, load before and after, hashes, effective exit statuses, wire byte ranges, raw elapsed nanoseconds, and RSS as available. A build log from Monterey `time -l` provides elapsed time and its build-tree peak RSS observation. Build cache warmth differs between configurations and remains a limitation. Build-tree peak RSS is the tool's reported metric and does not sum simultaneous compiler RSS.

Each round interleaves variants on identical fixtures, with alternating order and a rotation for more than two variants. The main rerun uses fifty retained samples after five warmups. Compiler screening uses thirty after five. p95 is nearest-rank. p99 is only computed with at least 200 retained samples. No run controls OS cache state. These are warm observations and do not establish cold launch cost.

- CLI timing includes spawn, normal process initialization, operation execution and pipe collection. System echo and host JSON also decode a dynamic duration for comparability.
- MCP timing uses one persistent stdio session per binary and workload. It includes client serialization/parsing and pipe I/O. The final run stops the timer before conformance comparison. The compiler screen also included the comparison preparation.
- CLI stdout and stderr match byte-for-byte except that host echo's measured duration is normalized for checking. MCP compares decoded envelopes and their text and structured results. Echo's actual nonnegative duration is checked for internal agreement before normalization. This normalization never changes production output. Workload output lengths still measure the original responses.
- RSS comes from Monterey `time -l`. Persistent sessions also record idle and request 100, 1,000 and 3,000 checkpoints, and run a separate 3,000-request batch under the peak-RSS observer. CLI baseline peak uses the same fifteen non-Git commands as Phase 6E.
- Fixture generation and external oracles occur before timed samples. Runtime does not cache authorization decisions or filesystem contents. Rejection paths assert expected exit codes and error payload equivalence. An unexpected output or exit aborts the run.

## Workload matrix

The full suite covers version, help, doctor, echo and one-shot host JSON, native Git HEAD, index count/summary/conflicts at 100, 1,000 and 10,000 entries and the 8 MiB input limit, native MP4 including a sparse 64 GiB logical file, SDK validation up to 64 KiB, evidence preparation/review through the 160 KiB file and 64 KiB content limits, analysis, native recipe planning, 32-operation functional generation and canonical verification. The index byte-cap fixture has a valid empty v2 index and bounded optional extensions. Smaller Git fixtures include merge stages and byte-oriented paths. The wide plan repeats the Phase 6D shape with one functional operation and thirty-one scaffold effects. Corrupted Git checksum, malformed host JSON and invalid evidence are measured separately.

Both MCP revisions exercise echo, Git HEAD, 10,000-record count and summary, and selected media inspection. The persistent stress pass represents echo, Git count and media separately. The optional profile series count 300 calls per scope. Timed builds and diagnostic interposition are separate from latency runs. [Harness](../benchmarks/phase7.py) · [Profiling](PROFILING.md)

## Phase 7D–7F output workflows

`benchmarks/output7.py` reuses Phase 7 fixture builders and the interleaved timing and RSS helpers. It compares retained Phase 7A–7C defaults, current defaults, and current explicit text mode where applicable. It checks decoded values or exact bytes every round. Host execution duration is measured and normalized only when comparing outputs. MCP totals include framed requests and responses through discovery and all invocations. Reported schema bytes are the compact encoding of the listed schema values. Quoted JSON strings and the remaining response envelope are accounted for separately.

Archive workflows run the same producer steps and compare exact restored bytes. The receiver can expand locally. A separate total counts every local command's stdout, including the archive and restored data. Input/output work and tool-call counts include both codec processes. Source fixture files and intentional output redirection are confined to the benchmark's temporary directory. Measure peak per-process RSS separately from the interleaved rounds.

Direct comparison checks a NUL-delimited Git record count, including merge stages and non-UTF-8 filenames, and equivalent selected media fields with ffprobe on generated media. It includes executable startup, capturing stdout and answer normalization. The RTK run uses a temporary home and disables telemetry. The run verifies raw Git and wrapped Git byte equality before comparing overhead. [Equivalent comparisons](COMPARATIVE_BENCHMARKS.md)
