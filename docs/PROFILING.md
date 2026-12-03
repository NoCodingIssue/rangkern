# Phase 7 profiling

## Available tools

Monterey supplied `sample`, Mach-O `otool` and `size`, `nm`, the Command Line Tools' Clang 14, `time -l` and a local `llvm-profdata`. The `xctrace` executable reported that it needs full Xcode and the selected developer directory contains only Command Line Tools. No compatible profile merger was present in the Rust sysroot. A minimal executable built by Rust LLVM 23.1.5 successfully emitted a raw PGO profile. The installed profile merger rejected its instrumentation format. PGO is blocked under the installed toolchain. No package installation was needed.

The dynamic loader timing environment variable produced no timing breakdown. A millisecond-lived command is too short for the available sampling interval to separate its Rust argument handling and loader work reliably. The paired Rust control executable prints the same version line with the normal standard library startup path. Its result measures process launch and the minimal command together. The main and control observations support leaving the current startup parser in place. Built-in capability tables are static. SDK, generator and authentication work begins only on the relevant commands.

## Measured bottlenecks

| Rank | Observation | Implication |
| --- | --- | --- |
| 1 · Large native index CPU | A two-second baseline `sample` run completed 666 modern count calls on a 10,000-record repository. SHA-1 compression was the top leaf in 470 of 736 main-thread samples. Tallying appeared in 53, parsing in 29 and extension handling in 28. Read and descriptor syscalls were also visible. | Index CPU is dominated by required integrity work. Existing descriptor reads, parser validation and checksum stay in place. |
| 2 · Offline generator temporary trees | Baseline wide emission made 66,710 interposed malloc calls and requested 8,820,031 cumulative bytes across counted allocator entry points. Verification requested 9,869,712 B. The generator cloned JSON already constructed for schema checks and allocated a second canonical bundle buffer. | Compare existing JSON values directly and compare serialized verification bytes against the selected input. Retain the parser and exact equality checks. |
| 3 · Transport scaffolding | 300 baseline modern echo calls made 37,218 interposed malloc calls and 3,602 realloc calls. MCP reparsed copied parameter trees and discarded every response buffer. | Borrow validated parameters and reuse bounded small output storage. Retain duplicate-key, argument, depth and frame checks. |
| 4 · Process launch and initialization | Version and help each made 13 interposed malloc calls, one realloc and 138 calloc calls in the diagnostic run. The minimal Rust control had comparable launch latency. | Further argument-vector and initialization work needs better instrumentation. Changes to authorization are outside the optimization path. |

The sample is observational. Counts are leaf samples, include blocked reads and give no isolated wall-clock duration per function. The 10,000-record MCP workload used real parser and safety paths. Small MP4 and Git HEAD data remain descriptor-bounded metadata operations. Neither parser scans payload data gratuitously, and the profiling did not identify a safe high-impact change there.

The diagnostic allocator counts intercepted `malloc`, `calloc`, `realloc`, `free` and cumulative requested bytes. Totals can include process runtime allocations and omit calls that do not pass through those dynamic symbols. Requested bytes are not exclusive live memory or a leak measurement. Separate uninjected RSS measurements cover resident behavior. The interposer and sampling code live outside the production build. [Methodology](BENCHMARK_METHODOLOGY.md) · [Measurements](PERFORMANCE.md)
