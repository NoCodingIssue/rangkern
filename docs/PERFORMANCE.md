# Phase 0 environment and performance

Measured on 2026-11-29 in WITA on the development host.

## Environment audit

| Item | Verified result |
| --- | --- |
| Host | MacBook Air `MacBookAir7,2`, macOS Monterey 12.7.6 (21H1320), Intel `x86_64` |
| CPU and memory | 2 physical cores, 4 logical cores, 8 GiB RAM |
| Available storage | 23 GiB on the data volume at audit time |
| Rust and Cargo | rustc 1.100.1, Cargo 1.100.1, rustup 1.29.3 |
| Toolchains and targets | Stable `x86_64-apple-darwin` is the active and only installed toolchain and target. Cargo, rustc, std, rustfmt, Clippy and Rust docs are installed. |
| Native linker and SDK | Xcode Command Line Tools selected. Clang and Apple ld 820.1 are available via `xcrun`. The macOS SDK is 13.1. |
| Deployment | `MACOSX_DEPLOYMENT_TARGET` was unset. rustc reported 10.12. Both binaries are Intel Mach-O and `otool` reported an embedded 10.12 deployment target. The smoke test and release executable ran on 12.7.6. Execution on 10.12 and all other OS versions is **UNVERIFIED**. |
| Git | Apple Git 2.37.1. Effective default branch is `main`. User name, email, hooks path and commit signing were unset. The local repository was initialized on `main`. |
| RTK and Codex | RTK 1.2.1, local RTK instruction file present and bypass smoke check successful. Codex CLI 0.172.0. |
| Independent QA parser | Python 3.13.1, used only to verify release output. |

The native compiler smoke test printed `native smoke: macos x86_64`. The CLI links to macOS `libSystem.B.dylib` and its Cargo dependency graph contains only the two workspace crates. Rust deployment target documentation is available in the [rustc book](https://doc.rust-lang.org/rustc/platform-support/apple-darwin.html).

## Baseline measurements

The primary build used the standard release profile with debug information stripped. The two repeat builds used fresh Cargo target directories on the same host. Each was built serially from the same source with the default Cargo job count. The machine was connected to AC power. Background load and temperature were uncontrolled.

| Metric | Measured result |
| --- | ---: |
| Release binary, logical size | 426,880 bytes (416.875 KiB) |
| Release artifact disk usage | 932 KiB |
| Workspace `target/` after QA, including release | 12,360 KiB (12.07 MiB) |
| Fresh release build, wall clock (n=3) | 4.27 s, 1.35 s, 1.71 s |
| First `--version` launch after each build (n=3) | 1,329.162 ms, 1,187.868 ms, 986.609 ms |
| Maximum observed peak RSS, `--version` (n=5) | 839,680 bytes (820 KiB) |
| Maximum observed peak RSS, `doctor` (n=5) | 856,064 bytes (836 KiB) |
| Maximum observed peak RSS, `doctor --json` (n=5) | 860,160 bytes (840 KiB) |

Warm timings are elapsed wall time from process spawn through exit, including CLI execution, serialization where applicable, and process reaping. Each cell shows minimum / median / nearest-rank p95 in milliseconds, with 50 sequential samples following five warmups per command per build.

| Command | Primary release | Repeat 2 | Repeat 3 |
| --- | ---: | ---: | ---: |
| `--version` startup proxy | 4.071 / 6.167 / 12.001 | 4.434 / 6.556 / 9.494 | 3.529 / 4.510 / 5.815 |
| `doctor` execution | 2.884 / 5.981 / 8.390 | 4.254 / 7.119 / 19.909 | 3.396 / 4.919 / 7.364 |
| `doctor --json` execution | 2.773 / 4.098 / 6.138 | 3.790 / 6.974 / 9.335 | 3.652 / 4.885 / 8.165 |

The first-launch series uses freshly linked executables before their first execution and serves as a cold-start proxy. macOS filesystem and OS caches were uncontrolled, so a verified cold-cache startup is **UNVERIFIED**. Timing uses Rust's monotonic `Instant`, with child streams directed to the null device. RSS comes from the maximum resident set size reported by Monterey's `/usr/bin/time -l` in bytes. Build time is the `real` result from `/usr/bin/time -p`. Binary size uses `stat -f %z`. Artifact usage uses `du -sk`, which reports allocated space and counts hard-linked files once per traversal. Temporary smoke and repeat builds are outside the workspace totals. No adapter, application workload, or cross-project comparison was benchmarked.

## Reproduce

Run from the workspace root. These commands measure the current checkout. Reproducing the historical Phase 0 values requires the original source and toolchain. Use a fresh Cargo target directory for the build and first-launch sample.

```sh
bench_dir=$(mktemp -d)
rustc --edition 2024 -O benchmarks/startup.rs -o "$bench_dir/startup"
CARGO_TARGET_DIR="$bench_dir/target" /usr/bin/time -p cargo build --release --workspace
"$bench_dir/startup" "$bench_dir/target/release/rangkern"
/usr/bin/time -l "$bench_dir/target/release/rangkern" doctor --json >/dev/null
stat -f %z "$bench_dir/target/release/rangkern"
du -sk "$bench_dir/target/release"
```

## Quality checks

`cargo fmt --all -- --check`, `cargo check --workspace`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, and `cargo build --release --workspace` passed. Cargo ran six integration tests. The release checks exercised all four valid invocations, decoded JSON independently, verified five invalid-argument cases and a closed stdout pipe, and checked that a dummy secret was excluded from output.

# Phase 1 regression measurements

Measured on the same Intel Monterey host with the same release profile on 2026-11-29 in WITA. The machine reported AC power. Background load, temperature and system caches were uncontrolled. Phase 0 records above are unchanged.

## Comparison with the primary Phase 0 release

| Metric | Phase 0 | Phase 1 |
| --- | ---: | ---: |
| Executable size | 426,880 bytes | 534,736 bytes (+25.3%) |
| Warm `--version` median / p95 | 6.167 / 12.001 ms | 4.111 / 8.760 ms |
| Warm `doctor` median / p95 | 5.981 / 8.390 ms | 3.573 / 8.428 ms |
| Warm `doctor --json` median / p95 | 4.098 / 6.138 ms | 4.167 / 11.697 ms |
| Highest observed peak RSS across measured commands | 840 KiB | 916 KiB |
| Release build wall time | 4.27 / 1.35 / 1.71 s | 24.41 / 24.15 / 24.48 s |
| Release artifact disk usage after QA | 932 KiB | 41,448 KiB (40.48 MiB) |
| Workspace `target/` after QA | 12,360 KiB | 142,012 KiB (138.68 MiB) |

The first Phase 1 build used the existing workspace target containing Phase 0 artifacts. All Phase 1 dependencies were compiled for release. Builds two and three used empty Cargo target directories and fetched sources. Disk usage uses `du -sk` and includes artifacts from QA, the release-mode executor benchmark and prior workspace builds. Before compiling the release-mode test harness, the workspace target used 139,828 KiB, with 39,264 KiB under `target/release`. Peak RSS is the largest Monterey `time -l` maximum across five samples per command on the primary release. The largest Phase 1 value came from `capabilities --json` (937,984 bytes).

All three Phase 1 builds met the 10 ms warm startup median target. The executable and observed RSS were below 5 MiB and 10 MiB respectively. Latency varied across runs. The primary JSON doctor p95 increased, and size, RSS and build cost increased. Timing variation prevents attributing differences in startup or doctor wall time to an individual code change.

## Warm command samples

Each cell is minimum / median / nearest-rank p95 in milliseconds from 50 sequential samples after five warmups per command per build. Timing is monotonic wall time from spawning the release process through reaping it, with child streams redirected to the null device.

| Command | Primary release | Repeat 2 | Repeat 3 |
| --- | ---: | ---: | ---: |
| `--version` | 2.735 / 4.111 / 8.760 | 2.705 / 2.894 / 3.998 | 2.717 / 3.070 / 4.527 |
| `doctor` | 2.816 / 3.573 / 8.428 | 2.741 / 3.206 / 4.361 | 2.749 / 3.157 / 4.284 |
| `doctor --json` | 2.804 / 4.167 / 11.697 | 2.714 / 2.808 / 3.737 | 2.772 / 2.894 / 3.759 |
| `capabilities` | 2.767 / 4.053 / 8.703 | 2.713 / 2.892 / 3.560 | 2.737 / 2.896 / 3.856 |
| `capabilities --json` | 2.767 / 2.908 / 3.704 | 2.736 / 2.844 / 3.685 | 2.766 / 2.993 / 4.903 |
| `run system.echo` | 2.770 / 3.524 / 8.394 | 2.740 / 2.866 / 3.882 | 2.769 / 2.907 / 3.790 |
| `run system.info` | 2.774 / 2.999 / 4.051 | 2.735 / 2.862 / 3.732 | 2.755 / 2.984 / 3.680 |

Echo used the 16-byte ASCII string `Hello AgentForge`. A separate series collected each builtin's reported `duration_us` with five warmups and 50 samples. Both builtins measured 2 / 2 / 3 µs minimum / median / p95. This field measures the bounded handler invocation and output capture. It excludes CLI startup, final formatting and JSON serialization and has microsecond resolution.

The first-launch observations were 1,000.810, 518.591, and 536.460 ms. Verified OS-cache-cold startup remains **UNVERIFIED**.

## Internal subprocess overhead

A release-mode test harness ran the same trusted, empty Rust fixture directly and under the Unix executor. Both paths capture output. Each path used five warmups and 50 samples. Direct spawn and capture measured 3.638 / 5.105 ms median / p95. The executor measured 5.516 / 7.938 ms. The difference between medians was 1.877 ms in this run. The fixture's test-harness startup is present in both paths. This comparison estimates supervision and bounded capture overhead for this fixture and says nothing about application performance.

## Dependencies and reproduction

Phase 1 adds Serde 1.0.229 and serde_json 1.0.154 as direct dependencies. Cargo locked 11 external crates in total, including derive-time dependencies. Typed encoding and decoding enforce request shapes and escape quotes, controls and Unicode consistently. They avoid hand-rolled JSON parsing and encoding. The size and latency comparison measures the combined feature and dependency change. The release executable links only to the system `libSystem.B.dylib` and uses no external language runtime. See the [Serde documentation](https://serde.rs/) and [serde_json API](https://docs.rs/serde_json/1.0.154/serde_json/).

Follow the Phase 0 reproduction steps above and append `--phase1` to the startup runner. For the internal fixture measurement, run:

```sh
cargo test --release -p rangkern-core executor::tests::benchmark_executor -- --exact --ignored --nocapture
```

Phase 1 formatting, check, Clippy, tests and release build all passed. The workspace suite passed 23 tests, including all six Phase 0 tests. Trusted fixture entry points are invoked by subprocess tests, and the opt-in release benchmark passed separately. All nine documented CLI invocations were verified on the release binary, with independent JSON decoding and checks for rejection and closed stdout.

# Phase 1.1 hardening regression measurements

Measured on the same Intel Monterey host, release profile and AC power. The Phase 0 and Phase 1 records above are preserved. The primary release reused its workspace target directory. Builds two and three used fresh target directories and the locked, locally cached dependencies.

| Metric | Phase 1 | Phase 1.1 |
| --- | ---: | ---: |
| Release executable size | 534,736 bytes | 534,728 bytes |
| Warm `--version` median / p95 | 4.111 / 8.760 ms | 2.954 / 4.171 ms |
| Warm `doctor --json` median / p95 | 4.167 / 11.697 ms | 2.930 / 4.348 ms |
| Warm `capabilities --json` median / p95 | 2.908 / 3.704 ms | 2.880 / 3.671 ms |
| Highest observed peak RSS | 916 KiB | 872 KiB |
| Supervisor overhead, difference of medians | 1.877 ms | 1.166 ms |
| Timeout cleanup, median / p95 | Not measured | 1.733 / 2.998 ms |
| Release build wall time | 24.41 / 24.15 / 24.48 s | 5.98 / 23.68 / 21.78 s |
| Release artifact disk usage after QA | 41,448 KiB | 51,440 KiB |
| Workspace `target/` after QA | 142,012 KiB | 210,324 KiB |

The first build time in each column includes the newly added dependency compilation in the reused workspace. The final two timings in each column are clean-target builds. Disk comparisons use `du -sk` and include retained artifacts from earlier builds and QA. The two fresh Phase 1.1 targets used 45,432 and 46,072 KiB. The peak RSS came from `doctor`, at 892,928 bytes. RSS used Monterey's `time -l` across five samples each for seven command forms. The release executable links to macOS system libraries `libSystem.B.dylib` and `libiconv.2.dylib`. The latter is linked by `libc` on this target. The Unix-only `libc` crate provides process-group and wait bindings and requires no separate install at runtime.

## Warm samples and process fixture

Each cell is minimum / median / nearest-rank p95 in milliseconds. The Phase 1 runner used the same five warmups and 50 sequential samples per command and build, with stdout and stderr sent to the null device.

| Command | Primary release | Fresh build 2 | Fresh build 3 |
| --- | ---: | ---: | ---: |
| `--version` | 2.778 / 2.954 / 4.171 | 2.759 / 4.600 / 8.002 | 2.721 / 2.872 / 4.311 |
| `doctor` | 2.718 / 2.844 / 3.553 | 2.743 / 4.536 / 7.143 | 2.721 / 2.854 / 3.465 |
| `doctor --json` | 2.725 / 2.930 / 4.348 | 2.779 / 3.159 / 5.465 | 2.719 / 2.824 / 3.924 |
| `capabilities` | 2.698 / 3.009 / 4.800 | 2.754 / 3.047 / 4.764 | 2.720 / 2.842 / 3.521 |
| `capabilities --json` | 2.752 / 2.880 / 3.671 | 2.752 / 3.047 / 4.936 | 2.755 / 2.871 / 3.756 |
| `run system.echo` | 2.744 / 2.866 / 4.131 | 2.772 / 3.130 / 5.335 | 2.745 / 2.869 / 3.878 |
| `run system.info` | 2.734 / 2.865 / 3.813 | 2.747 / 3.139 / 5.849 | 2.736 / 2.831 / 3.852 |

Reproduce with the Phase 1 commands above. The internal benchmark used the same empty fixture with 5 warmups and 50 samples in each path. Direct spawn and capture measured 4.201 / 7.791 ms median / p95. Supervision measured 5.367 / 9.744 ms. Timeout cleanup used the harmless sleeping fixture with a 60 ms deadline, 5 warmups and 50 samples. It measures elapsed supervision time beyond the configured deadline, including scheduling overshoot and direct-child reaping. The fixture performs no application work. In this run the difference of medians fell while the supervised p95 rose versus Phase 1 (7.938 ms). This comparison represents a single host and fixture. OS load and caches were uncontrolled. Verified OS-cache-cold startup remains **UNVERIFIED**.

All three warm startup medians met the 10 ms target. The primary peak process RSS and executable size were below 10 MiB and 5 MiB respectively.

# Phase 2 adapter regression measurements

Measured on Intel macOS Monterey 12.7.6 on AC power with the same release profile. The Phase 0, Phase 1, and Phase 1.1 records above are unchanged. The primary build reused the workspace target. The two repeat builds used empty target directories and locked local crate sources.

| Metric | Phase 1.1 | Phase 2 |
| --- | ---: | ---: |
| Public executable size | 534,728 bytes | 793,440 bytes (+48.4%) |
| Warm `--version` median / p95 | 2.954 / 4.171 ms | 3.191 / 5.528 ms |
| Warm `doctor --json` median / p95 | 2.930 / 4.348 ms | 2.943 / 6.345 ms |
| Warm `capabilities --json` median / p95 | 2.880 / 3.671 ms | 3.146 / 4.774 ms |
| Highest observed public CLI RSS | 872 KiB | 992 KiB |
| Release build wall time | 5.98 / 23.68 / 21.78 s | 8.83 / 32.77 / 32.15 s |
| Release artifacts after QA | 51,440 KiB | 57,724 KiB |
| Workspace `target/` after QA | 210,324 KiB | 301,316 KiB |

The CLI now links manifest file inspection, Serde manifest deserialization, validation, and JSON reporting. The public binary grew by 258,712 bytes. Transport dispatch and the reference adapter are exercised in test builds. The Rust reference executable was measured separately at 647,112 bytes under the Cargo examples target. No crates were added to the lockfile. The public executable links to the same macOS system libraries as Phase 1.1. The latest workspace totals include previous build and QA artifacts. Fresh Phase 2 targets used 48,684 and 49,448 KiB. RSS is the maximum reported by Monterey `time -l` over five samples per executable and command form. The public peak was `adapters describe --json`; the directly invoked reference child peaked at 876 KiB. These are distinct process measurements.

## Warm CLI samples

Each cell shows minimum / median / nearest-rank p95 in milliseconds, with 50 samples after five warmups per command and build. The harness measures wall time from spawning the process through reaping it and discards CLI output after formatting.

| Command | Primary release | Fresh build 2 | Fresh build 3 |
| --- | ---: | ---: | ---: |
| `--version` | 2.780 / 3.191 / 5.528 | 3.078 / 5.427 / 8.705 | 2.847 / 3.603 / 7.111 |
| `doctor` | 2.798 / 3.036 / 5.672 | 4.066 / 4.864 / 7.807 | 2.809 / 3.443 / 5.886 |
| `doctor --json` | 2.774 / 2.943 / 6.345 | 3.996 / 4.803 / 7.380 | 2.820 / 3.218 / 5.832 |
| `capabilities` | 2.779 / 3.050 / 5.831 | 3.747 / 5.180 / 7.785 | 2.850 / 3.827 / 7.582 |
| `capabilities --json` | 2.814 / 3.146 / 4.774 | 4.096 / 7.572 / 13.932 | 3.079 / 4.061 / 7.727 |
| `run system.echo` | 2.792 / 3.148 / 5.211 | 3.466 / 5.700 / 9.603 | 2.796 / 3.281 / 6.737 |
| `run system.info` | 2.782 / 3.050 / 6.123 | 3.078 / 5.307 / 10.798 | 2.803 / 3.244 / 5.308 |
| `adapters validate --json` | 2.942 / 3.250 / 6.555 | 2.967 / 4.238 / 16.795 | 2.959 / 3.318 / 4.860 |
| `adapters describe --json` | 2.963 / 3.332 / 5.530 | 2.993 / 3.298 / 6.401 | 2.967 / 3.438 / 5.630 |

All three warm startup medians met the 10 ms target. The CLI executable and observed process RSS remained below 5 MiB and 10 MiB respectively. Startup, discovery and validation varied across samples. Build 2 showed a higher tail on several commands. Background load and filesystems were uncontrolled. First launches of the new executable measured 639.157, 1,335.149 and 700.155 ms. Verified OS-cache-cold startup remains **UNVERIFIED**.

## Reference adapter transport

The release-mode transport benchmark used a checked-in Rust fixture with the same 16-byte echo payload on both subprocess paths. Each path ran five warmups and 50 samples. Direct execution writes a prepared request, captures the reply and reaps the fixture. Round-trip execution includes host capability validation, request encoding, process-group supervision, bounded I/O, response decoding and correlation checks. The median delta estimates engine overhead for this fixture. Phase 1.1's 1.166 ms supervision delta used an empty test-harness fixture without adapter wire traffic, so it remains a separate benchmark.

| Metric | Phase 2 median / p95 |
| --- | ---: |
| Request JSON encoding | 1.480 / 1.518 µs |
| Response JSON decoding and validation | 1.268 / 1.366 µs |
| Direct reference adapter execution | 3.162 / 5.481 ms |
| Supervised reference adapter round trip | 3.994 / 6.970 ms |
| Engine overhead, difference of medians | 0.832 ms |
| Timeout cleanup over its 75 ms deadline | 1.744 / 2.320 ms |

Codec benchmarks each used 1,000 samples in process and excluded child startup. Cleanup measures elapsed wall time beyond the configured deadline for the no-read fixture. Phase 1.1 measured 1.733 / 2.998 ms for the sleeping supervisor fixture beyond a 60 ms deadline.

Use the existing startup runner with `--phase2 examples/adapters/echo/adapter.json`. To reproduce adapter transport results, build the fixture in the same profile before executing the filtered test.

```sh
cargo build --release -p rangkern-core --example rangkern-reference-adapter
cargo test --release -p rangkern-core adapter::transport::tests::benchmark_adapter -- --exact --ignored --nocapture
```

# Phase 3 security regression measurements

Measured on Intel macOS Monterey 12.7.6 on AC power with Rust and Cargo 1.100.1 and the same release profile. Earlier measurement sections are unchanged. The primary build reused the workspace target and compiled the new SHA-256 dependency stack. Repeats used empty target directories and locked cached sources.

| Metric | Phase 2 | Phase 3 |
| --- | ---: | ---: |
| Public executable size | 793,440 bytes | 799,976 bytes (+0.8%) |
| Warm `--version` median / p95 | 3.191 / 5.528 ms | 3.417 / 5.729 ms |
| Warm `doctor --json` median / p95 | 2.943 / 6.345 ms | 3.220 / 5.786 ms |
| Warm `adapters validate --json` median / p95 | 3.250 / 6.555 ms | 3.299 / 5.873 ms |
| Warm `adapters describe --json` median / p95 | 3.332 / 5.530 ms | 3.433 / 5.962 ms |
| Highest observed public CLI RSS | 992 KiB | 1,064 KiB |
| Release build wall time | 8.83 / 32.77 / 32.15 s | 14.78 / 35.99 / 35.11 s |
| Release artifacts after QA | 57,724 KiB | 77,432 KiB |
| Workspace `target/` after QA | 301,316 KiB | 465,940 KiB |

Peak public RSS is the largest Monterey `time -l` high-water mark across five samples per measured command. Phase 3 peaked on `adapters validate --json`, at 1,089,536 bytes. `security check` peaked at 991,232 bytes (968 KiB). The workspace totals include retained artifacts from earlier phases and QA. The two fresh Phase 3 release targets used 61,724 and 61,660 KiB. The separate fixture executable was 647,240 bytes. The public release includes manifest inspection and security status and links the same macOS system libraries as Phase 2. Symbol inspection found no artifact hashing or adapter launch path in the public executable. RustCrypto `sha2` 0.10.9 and its support crates are used by the macOS integrity path exercised in tests.

## Public CLI samples

Each cell is minimum / median / nearest-rank p95 in milliseconds, five warmups and 50 samples per command and build. The runner measures spawn through reaping with output directed to the null device after formatting. OS caches and host load were uncontrolled.

| Command | Primary release | Fresh build 2 | Fresh build 3 |
| --- | ---: | ---: | ---: |
| `--version` | 2.823 / 3.417 / 5.729 | 4.010 / 5.241 / 8.529 | 2.763 / 3.229 / 5.321 |
| `doctor --json` | 2.777 / 3.220 / 5.786 | 2.806 / 4.122 / 6.657 | 2.784 / 3.228 / 6.064 |
| `capabilities --json` | 2.806 / 3.183 / 4.947 | 2.816 / 3.284 / 5.533 | 2.833 / 3.453 / 6.571 |
| `adapters validate --json` | 2.942 / 3.299 / 5.873 | 2.942 / 3.227 / 5.380 | 2.940 / 3.384 / 5.986 |
| `adapters describe --json` | 2.960 / 3.433 / 5.962 | 2.955 / 3.302 / 5.388 | 2.943 / 3.364 / 5.816 |
| `security status --json` | 2.788 / 3.273 / 6.419 | 2.786 / 3.117 / 5.910 | 2.785 / 3.231 / 5.103 |
| `security check --json` | 2.929 / 3.481 / 5.176 | 2.939 / 3.292 / 6.194 | 2.938 / 3.323 / 5.871 |

All three warm startup medians met the 10 ms target. Public RSS and size were below 10 MiB and 5 MiB. First-launch values were 723.026, 682.609 and 572.085 ms. OS-cache-cold startup remains **UNVERIFIED**.

## Controlled security pipeline

This release-mode benchmark ran the in-tree adapter with a 16-byte echo payload. The bare and secured paths used the same executable, working directory, effective limits and wire message. The secured path adds manifest validation and hashing, policy resolution and checks, descriptor hashing and path rechecks, and an in-memory decision. It reuses the same bounded adapter transport. Measurements use a warmed fixture.

| Metric | Median / p95 |
| --- | ---: |
| Parsed grant evaluation in memory | 72 / 95 ns |
| SHA-256 over the fixture bytes in memory | 4.070 / 6.122 ms |
| Artifact open, streaming verification, and metadata checks | 4.527 / 8.732 ms |
| Bare reference wire round trip in Phase 3 | 4.498 / 7.792 ms |
| Secured reference round trip | 9.903 / 13.148 ms |
| Added security cost, difference of medians | 5.405 ms |

The grant microbenchmark used 1,000 samples. Hashing, verification and both subprocess paths each used 50 samples. Each used five warmups. The grant measurement excludes policy parsing and contains timer overhead. The SHA-256-only measurement excludes file opens and child startup. The verification measurement includes cached file reads. Phase 2's supervised reference median was 3.994 ms under its earlier fixture measurement. The 5.405 ms delta uses the matched Phase 3 control to separate the added checks from child startup. Artifact hashing was the largest measured security cost.

Run the existing startup harness with `--phase3 examples/adapters/echo/adapter.json`. Build the reference Cargo example in release mode before the filtered tests.

```sh
cargo build --release -p rangkern-core --example rangkern-reference-adapter
cargo test --release -p rangkern-core benchmark_security_components -- --ignored --nocapture
cargo test --release -p rangkern-core benchmark_secured_adapter -- --ignored --nocapture
```

# Phase 4 agent bridge regression measurements

Measured on Intel macOS Monterey 12.7.6 with Rust and Cargo 1.100.1. Earlier phase records remain unchanged. The primary build reused the workspace target and the two repeat builds used fresh targets with the same locked dependencies. Background load and OS caches were uncontrolled.

| Metric | Phase 3 | Phase 4 |
| --- | ---: | ---: |
| Public executable | 799,976 bytes | 960,064 bytes (+20.0%) |
| Warm `--version` median / p95 | 3.417 / 5.729 ms | 3.152 / 6.151 ms |
| Warm `doctor --json` median / p95 | 3.220 / 5.786 ms | 2.944 / 3.701 ms |
| Warm `adapters validate --json` median / p95 | 3.299 / 5.873 ms | 3.019 / 4.342 ms |
| Warm `security check --json` median / p95 | 3.481 / 5.176 ms | 3.043 / 3.931 ms |
| Highest observed one-shot CLI RSS | 1,064 KiB | 1,072 KiB |
| Release build wall time | 14.78 / 35.99 / 35.11 s | 10.79 / 31.45 / 30.95 s |
| Release artifacts after QA | 77,432 KiB | 79,032 KiB |
| Workspace `target/` after QA | 465,940 KiB | 503,084 KiB |

The public binary includes the host stdin intake, dual-revision MCP handling, and strict JSON codec. It adds no crates and links the same macOS system libraries. The one-shot peak came from `adapters validate --json` (1,097,728 bytes). `request --json` peaked at 1,012 KiB. RSS was measured using Monterey `time -l`, five samples per command. The clean release target directories occupied 61,724 and 60,828 KiB. The retained workspace totals include prior artifacts and the new Rust benchmark example. Build time uses `time -p` wall time.

Warm observations have five warmups and 50 samples per command and build. Repeat build startup medians/p95 were 3.100/4.050 ms and 3.063/4.197 ms. First-launch observations were 598.824, 602.495 and 513.671 ms. Verified OS-cache-cold startup remains **UNVERIFIED**.

## Stdio latency and bytes

The Rust benchmark drove the public release over local pipes. The benchmark client process was already running for every measured operation. Timers for persistent RPCs start before writing the current request and stop after the complete reply line is read. JSON decoding by the benchmark client occurs after timing. CLI timing includes process creation, stdin EOF, response and reap.

| Operation | Samples after 5 warmups | Median / p95 |
| --- | ---: | ---: |
| One-shot `request --json` and reap | 50 | 3.069 / 4.504 ms |
| MCP server spawn return | 50 | 0.906 / 1.372 ms |
| MCP spawn through first classic ping reply | 50 | 2.680 / 4.212 ms |
| Classic initialization on the started server | 50 | 85.951 / 135.903 µs |
| First modern discovery after spawn return | 50 | 1.773 / 2.428 ms |
| Persistent modern `tools/list` | 50 | 54.497 / 97.179 µs |
| Persistent modern `tools/call` | 1,000 | 39.226 / 79.816 µs |

CLI requests and MCP calls both executed the exact 16-byte payload `Hello AgentForge` through `system.echo`. The dispatcher duration field has whole-microsecond resolution and reported 0 µs at the median and p95 for the persistent loop. It cannot resolve the built-in cost at that scale. Server startup and transport overhead remain outside that field.

| Observed request/response | Wire bytes including LF |
| --- | ---: |
| One-shot CLI `request --json` | 90 / 281 |
| Modern `server/discover` | 176 / 223 |
| Modern `tools/list` | 172 / 818 |
| Modern echo `tools/call` | 245 / 818 |
| 16,384 NUL characters in echo | 98,534 / 213,779–213,781 |

These byte counts include the chosen IDs and metadata. Tool responses include structured content and its JSON text copy. Counts can vary with timing fields and IDs.

## MCP memory

Three independent release processes each completed discovery, then 3,000 small echo requests, then one maximum-size control-character echo. `ps` resolution is KiB. Idle was sampled after discovery before the first tool call. `time -l` measured peak RSS over the whole process.

| Trial | Idle | After 100 | After 1,000 | After 3,000 | After large echo | Peak |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| 1 | 956 | 1,196 | 1,196 | 1,196 | 1,872 | 1,880 |
| 2 | 956 | 1,140 | 1,196 | 1,196 | 1,904 | 1,912 |
| 3 | 956 | 1,076 | 1,196 | 1,196 | 1,876 | 1,884 |

Small-request RSS plateaued by sample 1,000 in all three sessions. This bounded experiment covers only the echo workload and measured host. All CLI startup, executable size, CLI RSS and idle MCP RSS targets were met.

Reproduce startup with the previous `--phase3` runner and the Phase 4 release executable. Run the bridge timings with the example target.

```sh
cargo build --release --workspace
cargo build --release -p rangkern-cli --example rangkern-bridge-bench
./target/release/examples/rangkern-bridge-bench ./target/release/rangkern
```

# Phase 5A native Git measurements

Measured on Intel macOS Monterey 12.7.6 with the same Rust release profile and installed toolchain. The build reused the workspace target. Earlier benchmark sections were retained.

| Metric | Phase 4 | Phase 5A |
| --- | ---: | ---: |
| Public executable size | 960,064 bytes | 1,004,160 bytes (+4.6%) |
| Warm `--version` median / p95 | 3.152 / 6.151 ms | 3.167 / 4.444 ms |
| Highest observed one-shot CLI RSS | 1,072 KiB | 1,064 KiB |
| Release build in reused target | 10.79 s | 10.77 s |
| Release artifacts | 79,032 KiB | 79,436 KiB |
| Workspace `target/` | 503,084 KiB | 520,448 KiB |

The release command runner used 5 warmups and 50 samples. RSS is the maximum of five Monterey `time -l` samples per command. The highest CLI RSS observed was `adapters describe --json`. Git inspection peaked at 928 KiB with a loose branch and 1,000 KiB with a packed branch. Workspace disk includes retained earlier artifacts. No crates or system-library links were added. OS-cache-cold startup remains **UNVERIFIED**.

## Equivalent attached-HEAD queries

The fixture was a temporary single-branch SHA-1 repository created with an empty Git template, no user or system config, no network, and one empty commit. The first case used a loose ref. The second packed that ref and removed its loose copy with `git pack-refs --all --prune`. Both commands agreed on the active full branch ref and object ID. The Git executable was resolved once with `xcrun --find git` and launched directly, excluding the cost of the system launcher. It reported Git 2.37.1 (Apple Git-137.1).

```sh
rangkern git info --workspace <fixture-directory> --json
git -C <fixture-directory> for-each-ref --format='%(HEAD)%09%(refname)%09%(objectname)' refs/heads
```

| Reference storage | Rangkern pre-rename build median / p95 | Git median / p95 |
| --- | ---: | ---: |
| Loose | 5.050 / 11.580 ms | 10.280 / 22.604 ms |
| Packed | 5.066 / 7.176 ms | 9.863 / 14.623 ms |

Five warmups and 50 serial samples per command used the same Python subprocess harness and a monotonic clock. Elapsed time includes process startup, metadata read, formatting, captured I/O and reaping. The Rust startup results above use the existing launcher harness. These comparisons apply to this fixture and host. The native reader serializes JSON and checks its own workspace boundary. Git emits three text fields and traverses the single branch for the comparison query. Background load and filesystem cache state were uncontrolled. Scoped MCP was not implemented, so there are no Git MCP timing samples.

# Phase 5A.1 workspace-scoped MCP measurements

Measured on Intel macOS Monterey 12.7.6 with Rust and Cargo 1.100.1 and the existing release profile. The Phase 5A checkpoint binary was retained and remeasured alongside Phase 5A.1. Both ran against the same temporary single-branch SHA-1 fixtures. The loose and packed fixtures report the same HEAD reference and object ID. Background load, temperature, and filesystem caches were uncontrolled.

| Metric | Phase 5A recorded | Phase 5A remeasured | Phase 5A.1 |
| --- | ---: | ---: | ---: |
| Public executable size | 1,004,160 bytes | 1,004,160 bytes | 1,024,760 bytes |
| Warm CLI `--version` median / p95 | 3.167 / 4.444 ms | 2.880 / 3.910 ms | 2.759 / 3.749 ms |
| Highest observed CLI peak RSS | 1,064 KiB | 1,100 KiB | 1,052 KiB |
| Native Git loose median / p95 | 5.050 / 11.580 ms | 4.577 / 5.885 ms | 4.610 / 5.576 ms |
| Native Git packed median / p95 | 5.066 / 7.176 ms | 4.573 / 5.726 ms | 4.550 / 6.102 ms |

| Phase 5A.1 scoped MCP metric | Loose | Packed |
| --- | ---: | ---: |
| Startup through modern discovery, median / p95 | 4.935 / 6.054 ms | 4.916 / 6.158 ms |
| Persistent Git call, median / p95 | 0.271 / 0.336 ms | 0.278 / 0.363 ms |
| Idle RSS after discovery | 1,016 KiB | 1,020 KiB |
| Peak RSS over 3,000 calls | 1,240 KiB | 1,256 KiB |

Each timing series used five warmups and 50 serial observations. The existing Rust `benchmarks/startup.rs` runner measured `--version` from spawn through exit with streams discarded. A Python standard-library harness timed native Git JSON from spawn through exit with captured streams. It timed scoped startup from spawn through the decoded `server/discover` response. It timed each persistent request from encoding `tools/call` through decoding the reply. This includes the MCP wrapper and its text copy of the Git payload. Every `structuredContent` matched native CLI JSON for the same fixture. The persistent measurement excludes process startup and workspace establishment, both of which occur once per session.

The CLI peak is the largest Monterey `/usr/bin/time -l` maximum across five samples per command, covering 17 CLI command variants. Adapter description had the highest observed RSS in both contemporary runs. Phase 5A.1 native Git peaked at 960 KiB loose and 940 KiB packed. MCP used three fresh processes per reference storage mode. `ps` reported idle RSS and checkpoints after serial calls, and `time -l` reported whole-process peak RSS.

| Fixture | Idle | After 100 calls, range | After 1,000 calls | After 3,000 calls | Peak |
| --- | ---: | ---: | ---: | ---: | ---: |
| Loose | 1,016 KiB | 1,136–1,196 KiB | 1,236 KiB | 1,236 KiB | 1,240 KiB |
| Packed | 1,020 KiB | 1,220–1,252 KiB | 1,252 KiB | 1,252 KiB | 1,256 KiB |

RSS plateaued by 1,000 calls in all six sessions. The benchmark covers small single-branch metadata and the measured host. It does not establish a memory ceiling for every supported fixture. All Phase 5A.1 startup, size, CLI RSS and MCP idle RSS targets were met. [Workspace-scoped MCP](MCP_SPEC.md)

# Phase 5B trusted execution measurements

Measured on the same Intel macOS Monterey host with Rust and Cargo 1.100.1. Phase 5B changes security status reporting in production. The signed helper and its experimental launcher were separate temporary artifacts.

| Production metric | Phase 5A.1 recorded | Phase 5A.1 remeasured | Phase 5B |
| --- | ---: | ---: | ---: |
| Public executable size | 1,024,760 bytes | 1,024,760 bytes | 1,025,584 bytes |
| Warm `--version`, median / p95 | 2.759 / 3.749 ms | 3.289 / 4.601 ms | 6.920 / 13.211 ms |
| Peak CLI RSS | 1,052 KiB | 1,092 KiB | 1,080 KiB |
| Native loose Git, median / p95 | 4.610 / 5.576 ms | 12.725 / 31.615 ms | 7.729 / 13.990 ms |
| Native packed Git, median / p95 | 4.550 / 6.102 ms | 11.630 / 18.053 ms | 6.358 / 13.019 ms |
| Scoped startup through discovery, loose | 4.935 / 6.054 ms | — | 5.539 / 23.949 ms |
| Scoped startup through discovery, packed | 4.916 / 6.158 ms | — | 8.010 / 15.469 ms |
| Persistent scoped loose Git, median / p95 | 0.271 / 0.336 ms | — | 0.354 / 1.609 ms |
| Persistent scoped packed Git, median / p95 | 0.278 / 0.363 ms | — | 0.289 / 0.487 ms |

The sequential series use five warmups and 50 samples. Warm `--version` uses the existing Rust process runner. CLI RSS is the maximum of five Monterey `time -l` samples per command across 17 command variants. The Python harness used equivalent loose and packed fixtures and validated persistent MCP responses against the native JSON result. Background load, temperature and caches were uncontrolled. Both the median and upper tail varied across runs.

A separate standard-library Python run alternated the order of the two binaries for every sample pair, with five warmup pairs and 50 measured pairs. Its warm startup measured 7.936 / 16.601 ms for Phase 5A.1 and 8.138 / 14.957 ms for Phase 5B. Paired persistent loose Git measured 0.557 / 3.310 ms and 0.609 / 2.397 ms. Paired packed Git measured 0.400 / 1.264 ms and 0.536 / 2.164 ms. These observations show host variability and do not isolate a causal timing change. Both startup series met the 10 ms median target. Binary size and RSS met their preferred targets.

The release binary occupied 1,004 KiB on disk in both phases. After Phase 5B QA the reused release target occupied 80,316 KiB and the workspace target occupied 534,988 KiB, including historical and debug artifacts. Disk values use `du` in allocated KiB. The release depends on the same system libraries and Cargo dependencies as Phase 5A.1.

## Test-only Monterey fixture

| Experiment | Result |
| --- | ---: |
| First signed sandbox launch to ready and exit | 1,106.877 ms |
| Warm ad hoc control launch, median / p95 | 9.718 / 17.574 ms |
| Warm sandbox app launch, median / p95 | 14.954 / 25.615 ms |
| Warm sandbox versus control launch median difference | 5.236 ms |
| Strict `codesign` verification with pinned CodeDirectory hash, median / p95 | 24.948 / 56.287 ms |
| Sandboxed one-shot 16-byte pipe read, median / p95 | 15.501 / 23.400 ms |
| Group cleanup with a fixture descendant, median / p95 | 1.541 / 8.193 ms |
| Single-process cleanup after the same deadline | 1.393 ms |
| Signed parent size / allocated app bundle disk usage | 698,784 bytes / 1,376 KiB |

Warm launch, verification and read timings use five warmups and 40 serial measurements. Launch includes spawn, sandbox initialization where applied, output capture and reaping. The launch difference includes bundle context and estimates whole-fixture overhead. It does not isolate the kernel's initialization cost. Strict signature verification includes the `codesign` process and does not represent an in-process API call. Group cleanup uses five warmups and 20 measurements from signal initiation through reaping and disappearance of the same-group descendant PID. It excludes the 50 ms wait deadline and initial launch. The first sandbox timing is one fresh-bundle observation with uncontrolled OS caches. There is no production connector benchmark. [Experiment and controls](PHASE_5B.md)

# Phase 5C native index measurements

Measured on Intel macOS Monterey 12.7.6 with Rust and Cargo 1.100.1. The existing release profile was used. A retained copy of the verified Phase 5B binary was measured alongside Phase 5C. Background load and caches were uncontrolled. Comparative timing series regularly alternated the order of the two commands or tools, with five warmup pairs and 50 measured pairs. Latencies are median / nearest-rank p95.

| Metric | Phase 5B recorded | Phase 5B paired | Phase 5C |
| --- | ---: | ---: | ---: |
| Public executable size | 1,025,584 bytes | 1,025,584 bytes | 1,067,880 bytes |
| Warm `--version` | 6.920 / 13.211 ms | 6.939 / 11.619 ms | 7.474 / 11.554 ms |
| Baseline CLI peak RSS | 1,080 KiB | 1,080 KiB | 1,060 KiB |
| Persistent repository-info MCP, loose ref | — | 0.330 / 0.552 ms | 0.326 / 0.485 ms |
| Persistent repository-info MCP, packed ref | — | 0.366 / 0.540 ms | 0.372 / 0.563 ms |

Warm startup includes process launch and exit with output discarded. CLI peak RSS uses the largest of five `/usr/bin/time -l` samples for each of 15 existing non-Git command variants. The main binary grew by 42,296 bytes. The single added Cargo package is RustCrypto `sha1` 0.10.7, with no new locked transitive packages or system library links. The reused release target occupied 89,860 KiB after QA and the parser benchmark, up from 80,316 KiB at baseline. The workspace target grew from 534,988 to 739,752 KiB, including retained debug and release build products. These figures describe the existing target tree and its caches.

## Index parsing and query latency

Each size used an ordinary temporary SHA-1 repository with the stated total entry count, a single unmerged path with three stage entries, and regular, executable, symlink and gitlink modes. The Git oracle was Apple Git 2.37.1. The independent harness ran `git ls-files --stage -z` or `git ls-files --unmerged -z` and aggregated the relevant modes, paths and stages to the same counts as the corresponding native command. Both one-shot timings include spawn, output capture, decode and exit. The Git oracle also includes its Python aggregation. These are index queries on these fixtures. The persistent MCP timings include stdio and response decoding and exclude session startup.

| Entries | Byte parser and SHA-1 | Native summary CLI | Git stage query + counts | Native conflicts CLI | Git unmerged query + counts | Persistent summary MCP | Persistent conflicts MCP |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 100 | 0.022 / 0.038 ms | 5.281 / 7.343 ms | 10.297 / 14.555 ms | 4.976 / 6.000 ms | 9.687 / 11.980 ms | 0.254 / 0.279 ms | 0.250 / 0.381 ms |
| 1,000 | 0.212 / 0.220 ms | 5.375 / 6.521 ms | 12.259 / 14.223 ms | 5.377 / 8.804 ms | 9.688 / 12.335 ms | 0.610 / 1.055 ms | 0.533 / 1.075 ms |
| 10,000 | 2.136 / 3.443 ms | 9.038 / 11.445 ms | 33.413 / 46.116 ms | 8.543 / 11.267 ms | 12.019 / 15.615 ms | 2.761 / 4.544 ms | 2.749 / 3.687 ms |

The parse-only series uses an in-memory synthetic v2 index with the same entry counts and no offset extensions. The Git-generated fixtures included `IEOT` and `EOIE`. The byte buffers for the parser series were 8,032, 80,032 and 800,032 bytes. Reproduce the parser measurements with `cargo test --release -p rangkern-core git::index::v2::tests::benchmark_index_v2 -- --exact --ignored --nocapture`.

## Result bytes and memory

All wire sizes include LF where used. The normalized counts-only column is a compact JSON encoding of the exact counts obtained by either implementation. Raw Git output enumerates entry names, modes and object IDs. It carries additional information beyond the reports. MCP counts include JSON-RPC metadata and both result representations.

| Entries | Native CLI summary / conflicts | Modern MCP summary / conflicts | Normalized counts only | Raw Git stage / unmerged output |
| ---: | ---: | ---: | ---: | ---: |
| 100 | 260 / 209 B | 776 / 668 B | 128 / 75 B | 6,078 / 177 B |
| 1,000 | 264 / 209 B | 784 / 668 B | 132 / 75 B | 60,978 / 177 B |
| 10,000 | 268 / 209 B | 792 / 668 B | 136 / 75 B | 609,978 / 177 B |

| Entries | Peak index CLI RSS | Scoped MCP idle | MCP after 100 | MCP after 1,000 | MCP after 3,000 | MCP peak |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 100 | 940 KiB | 1,024 KiB | 1,284 KiB | 1,288 KiB | 1,288 KiB | 1,292 KiB |
| 1,000 | 1,056 KiB | 1,032 KiB | 1,340 KiB | 1,340 KiB | 1,340 KiB | 1,344 KiB |
| 10,000, trial 1 | 1,752 KiB | 1,028 KiB | 2,048 KiB | 2,048 KiB | 2,048 KiB | 2,052 KiB |
| 10,000, trial 2 | — | 1,028 KiB | 2,044 KiB | 2,048 KiB | 2,048 KiB | 2,052 KiB |

Each MCP trial used a fresh scoped process and alternated both operations across 3,000 requests. Idle and checkpoints use `ps`, and peak uses Monterey `time -l`. A separate synthetic 8 MiB cap fixture with opaque optional extensions measured 9,112 KiB peak CLI RSS and 1,064 / 9,448 KiB idle / peak MCP RSS over 25 calls. The enforced buffer ceiling is 8 MiB. Process RSS includes the runtime and allocator and is an observation. The timing and size targets were met, and RSS stabilized by request 1,000 in all four long trials. [Phase 5C profile](PHASE_5C.md)

# Phase 5D native media measurements

Measured on the Intel MacBook Air with macOS Monterey 12.7.6 and Rust and Cargo 1.100.1. Warm startup and the one-shot comparisons alternated command order across 50 measured pairs after five warmup pairs. Figures are median / nearest-rank p95. Timing includes process launch, capture and reaping, plus JSON decoding when comparing metadata. Background load, temperature and caches were uncontrolled.

| Metric | Phase 5C recorded | Phase 5C paired | Phase 5D |
| --- | ---: | ---: | ---: |
| Public executable | 1,067,880 B | 1,067,880 B | 1,092,600 B |
| Warm `--version` | 7.474 / 11.554 ms | 6.540 / 8.192 ms | 6.497 / 7.104 ms |
| Baseline CLI peak RSS | 1,060 KiB | 1,080 KiB | 1,072 KiB |
| Persistent Git index summary, 10,000 entries | 2.761 / 4.544 ms | 2.604 / 2.926 ms | 2.671 / 3.188 ms |
| Persistent Git conflicts, 10,000 entries | 2.749 / 3.687 ms | 2.594 / 3.117 ms | 2.668 / 3.285 ms |

Baseline peak RSS uses five Monterey `time -l` samples each for 15 existing non-Git command variants. The Phase 5D release build in the existing target took 12.34 s wall time. At the Phase 5C checkpoint the reused release and workspace targets occupied 89,004 and 728,272 KiB. After Phase 5D they occupied 89,308 and 758,636 KiB, including previous build products. The public executable grew by 24,720 bytes. The dependency lock and system library links stayed unchanged.

## Equivalent selected media fields

The ordinary late-`moov` MP4 is a one-second synthetic MPEG-4 video plus AAC audio fixture. Two copies append a sparse extended-size `mdat` with the indicated logical payload. The same original streams, sample offsets and movie metadata are present in each copy. `ffprobe` 7.1 was invoked with only the `file` protocol and selected brand, file size, duration and stream types. The harness normalized those values and compared them with the native report. ffprobe probes a broader media surface, including stream and sample metadata. Its reported duration can differ from the `mvhd` declaration for other inputs. These measurements compare only the stated fixture and queries. [ffprobe documentation](https://ffmpeg.org/ffprobe.html)

| Fixture | Logical size | Read / skipped | Native CLI | ffprobe selected | Persistent MCP |
| --- | ---: | ---: | ---: | ---: | ---: |
| Ordinary | 10,932 B | 236 / 10,696 B | 4.916 / 6.540 ms | 117.952 / 159.439 ms | 0.129 / 0.249 ms |
| Additional 8 MiB sparse payload | 8,399,556 B | 252 / 8,399,304 B | 4.875 / 6.019 ms | 118.096 / 121.046 ms | 0.192 / 0.276 ms |
| Additional 512 MiB sparse payload | 536,881,860 B | 252 / 536,881,608 B | 4.903 / 5.883 ms | 118.191 / 120.826 ms | 0.199 / 0.407 ms |

Read counts measure bytes delivered by positioned reads to the parser and exclude OS readahead. The extra extended header adds 16 bytes. Persistent latency measures a serialized request and decoded reply over stdio, after session startup, with five warmups and 50 calls.

| Fixture | Native / ffprobe raw JSON | Modern MCP | Shared fields, compact JSON | Media CLI peak RSS | MCP idle / after 100 / 1,000 / 3,000 / peak |
| --- | ---: | ---: | ---: | ---: | ---: |
| Ordinary | 337 / 360 B | 935 B | 90 B | 948 KiB | 1,016 / 1,172 / 1,224 / 1,224 / 1,228 KiB |
| Additional 8 MiB | 339 / 362 B | 939 B | 92 B | 912 KiB | 1,016 / 1,224 / 1,224 / 1,224 / 1,228 KiB |
| Additional 512 MiB | 341 / 364 B | 943 B | 94 B | 912 KiB | 1,016 / 1,112 / 1,224 / 1,224 / 1,228 KiB |

Sizes include LF. The shared projection gives identical bytes for either source. Raw ffprobe output includes per-stream types and whitespace. Native JSON also includes schema, timing fields and read counts. The MCP frame includes both result representations. The media CLI peak is the largest of five observations. Each RSS series used one fresh media-scoped session, `ps` checkpoints and a whole-process peak from `time -l`. Every session stabilized by request 1,000. The payload-size increase caused no proportional reads or memory allocation. [Media specification](MEDIA_SPEC.md) ·

# Phase 5E application bridge measurements

The Phase 5D and 5E production binaries were byte-for-byte identical. The bridge builds only in the test harness. Warm startup measurements on Intel Monterey alternated the two retained binaries across 50 pairs after five warmup pairs. Production RSS is the maximum of five Monterey `time -l` observations for each of 15 existing non-Git command variants. System load and OS caches were uncontrolled.

| Production metric | Phase 5D recorded | Phase 5D paired | Phase 5E |
| --- | ---: | ---: | ---: |
| Public executable | 1,092,600 B | 1,092,600 B | 1,092,600 B |
| Warm `--version`, median / p95 | 6.497 / 7.104 ms | 7.186 / 11.977 ms | 7.619 / 12.398 ms |
| Baseline CLI peak RSS | 1,072 KiB | 1,124 KiB | 1,140 KiB |

The unchanged production release check took 0.37 s wall time with the existing build products. The updated optimized application integration test took 9.81 s to build in the same target and its executable was 1,485,336 B. Reused release / workspace targets occupied 89,308 / 758,636 KiB at the baseline checkpoint and 98,320 / 997,196 KiB after QA and experimental builds. The lock adds RustCrypto `hmac` 0.12.1 and its `subtle` transitive package for tests only.

## Experimental transport and Blender

The independent Rust peer fragmented frames and ran 30 fresh authenticated Unix conversations without starting Blender. Authentication median / p95 was **0.173 / 0.487 ms** and one authenticated request / reply was **0.089 / 0.203 ms**. One `time -l` sample of that standalone test process peaked at **1,596 KiB**, including the Rust test harness and peer thread.

| Blender fixture | Start through activation | One first handshake | Scene operation median / p95 | Full IPC median / p95 | Timer gap median / p95 | Callback work median / p95 | Response frame |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Background, 4 objects | 2,567.177 ms | 8.122 ms | 0.086 / 0.484 ms | 6.970 / 8.771 ms | 6.871 / 8.326 ms | 0.612 / 1.807 ms | 344 B |
| Background, 128 objects | 2,177.785 ms | 9.275 ms | 0.248 / 0.564 ms | 6.655 / 8.867 ms | 6.635 / 8.636 ms | 0.726 / 2.264 ms | 346 B |
| Background, 1,024 objects | 2,778.832 ms | 10.024 ms | 1.468 / 2.838 ms | 8.244 / 10.181 ms | 8.087 / 10.680 ms | 1.901 / 4.106 ms | 347 B |
| Interactive, 128 objects | 5,932.107 ms | 3,603.346 ms | 0.232 / 0.541 ms | 6.455 / 7.839 ms | 6.470 / 30.184 ms | 0.678 / 1.676 ms | 346 B |

These are synthetic scenes with one mesh, armature, camera and light plus empty objects at the larger sizes. IPC measures 50 authenticated, validated calls after five warmups. The fixture observes up to 64 timings per series for the bpy handler, timer or pump gap, and callback work. Background mode manually pumps on Blender's main thread with the requested 5 ms sleep. Interactive mode uses the registered timer in Blender's actual window loop. The first interactive handshake includes waiting for that loop to begin processing after bootstrap. Timer gaps include the requested delay and scheduler time. This is observed fixture scheduling. There was no matched control for user-input latency or general viewport performance. Responses include the authenticated envelope, length prefix and HMAC tag. No experimental MCP latency applies.

| Fixture | Blender process RSS before authentication | After 55 scene reads | Last observed repeated-call RSS |
| --- | ---: | ---: | ---: |
| Background, 4 objects | 145,424 KiB | 145,492 KiB | 145,492 KiB at 455 reads |
| Background, 128 objects | 147,404 KiB | 147,468 KiB | 147,468 KiB at 455 reads |
| Background, 1,024 objects | 159,440 KiB | 159,568 KiB | 159,568 KiB at 455 reads |
| Interactive, 128 objects | 193,780 KiB | 245,208 KiB | 245,208 KiB at 255 reads |

These `ps` values include Blender itself, synthetic scene data, and fixture instrumentation. The interactive rise spans initial window startup and first operation activity, and the experiment did not isolate those contributions. RSS stayed flat at the observed repeated-call checkpoints after warmup in each fixture. These values are separate from Rangkern CLI RSS. [Blender reproduction](BLENDER_CONNECTOR.md) ·

# Phase 5F Application Adapter SDK measurements

Measurements ran on Intel macOS Monterey 12.7.6 using Rust and Cargo 1.100.1. The paired baseline was rebuilt from the retained local checkpoint. Startup used 50 interleaved `--version` pairs after five warmup pairs, reversing execution order on alternating pairs. Production peak RSS is the largest of five Monterey `time -l` samples for each of the same 15 existing non-Git command variants. Host load and caches were uncontrolled.

| Production metric | Phase 5E historical | Phase 5E paired | Phase 5F |
| --- | ---: | ---: | ---: |
| Public executable | 1,092,600 B | 1,092,600 B | 1,351,944 B |
| Warm startup median / p95 | 7.619 / 12.398 ms | 6.656 / 9.828 ms | 8.218 / 11.076 ms |
| Baseline CLI peak RSS | 1,140 KiB | 1,084 KiB | 1,100 KiB |

The executable grew by 259,344 B. The dependency lock and workspace manifests stayed unchanged. The final incremental release check took 0.27 s wall time. Reused release and workspace targets occupied 106,192 and 1,084,632 KiB after QA, up from 98,320 and 997,196 KiB at the Phase 5E checkpoint. These totals include caches, prior products and the optimized bridge test.

| Descriptor | Validate median / p95 | Validate peak RSS | Validate / describe JSON |
| --- | ---: | ---: | ---: |
| Synthetic document reference | 5.931 / 9.544 ms | 1,092 KiB | 259 / 1,575 B |
| Blender reference | — | 1,136 KiB | 258 / 2,437 B |
| 64 KiB at-cap fixture | 7.182 / 11.378 ms | 1,364 KiB | 260 / 60,052 B |

The validation pair interleaved 50 invocations after five warmups. Each sample includes CLI startup, reading, validation and decoding the report in the measurement harness. The large descriptor contains 32 capabilities with 20 integer output fields each, occupying 59,779 B in compact JSON before padding with spaces to the exact input limit. RSS includes the whole CLI process. Response sizes include LF.

## Experimental conformance

The optimized Rust and Python document fixture observed 1.455 ms from process launch through bootstrap write and 94.038 ms from then through authenticated readiness, including Python startup overlapped with the handshake. Persistent statistics requests had a 1.666 ms median and 1.786 ms p95 across 50 calls after five warmups. The independently checked document info response was 97 B including its authenticated framing. The shared transport retains the separate sockets, grants and bounds from Phase 5E.

| Blender fixture | Accepted IPC median / p95 | Authenticated scene response |
| --- | ---: | ---: |
| Background, 4 objects | 6.831 / 8.701 ms | 344 B |
| Background, 128 objects | 6.806 / 7.145 ms | 346 B |
| Background, 1,024 objects | 7.438 / 8.656 ms | 347 B |
| Interactive, 128 objects | 6.152 / 6.592 ms | 346 B |

The interactive figure is from the isolated passing rerun after an initial handshake timeout. Its successful first handshake took 3,519.617 ms, including waiting for the viewport event loop. Fixture data, Python and Blender resource use are outside the production CLI results. [Conformance reproduction](CONFORMANCE.md) · [SDK development](SDK_DEVELOPMENT.md)

# Phase 6A–6B offline generator measurements

Measurements ran on Intel macOS Monterey 12.7.6 with Rust and Cargo 1.100.1. The Phase 5F executable was verified byte-for-byte against the baseline release build and retained for paired measurements. Startup used 50 alternating pairs after five warmup pairs, reversing order on each pair. The host load was uncontrolled. Two startup series are recorded because the first exceeded the target for both binaries.

| Production metric | Phase 5F historical | Phase 5F paired | Phase 6A–6B paired |
| --- | ---: | ---: | ---: |
| Public executable | 1,351,944 B | 1,351,944 B | 1,775,928 B |
| Warm `--version`, first median / p95 | 8.218 / 11.076 ms | 13.745 / 50.495 ms | 13.810 / 29.555 ms |
| Warm `--version`, repeat median / p95 | — | 6.621 / 11.943 ms | 6.443 / 11.785 ms |
| Baseline CLI peak RSS | 1,100 KiB | 1,108 KiB | 1,188 KiB |

Baseline RSS is the largest of five Monterey `time -l` observations for each of 15 existing non-Git command variants. The repeat startup series met the 10 ms median target on both releases. The paired series varied substantially between runs.

## Startup path checks

The CLI checks the first argument and enters generator parsing only for `generate`. The two-capability host registry is static. Help and version use fixed text. Doctor and capabilities serialize JSON only when requested. SDK input and generator state are created after dispatch to those commands. Code inspection established those call boundaries. Process-wide RSS includes system libraries and allocator memory. This run did not separately instrument allocation counts or time isolated parsing and serialization.

| Command | Phase 5F median / p95 | Phase 6A–6B median / p95 | Phase 5F / 6A–6B stdout |
| --- | ---: | ---: | ---: |
| `--help` | 7.550 / 10.872 ms | 6.579 / 14.566 ms | 1,614 / 1,903 B |
| `doctor` | 7.341 / 17.585 ms | 10.578 / 18.480 ms | 60 / 60 B |
| `doctor --json` | 7.702 / 15.434 ms | 8.686 / 15.972 ms | 64 / 64 B |
| `capabilities --json` | 8.538 / 17.727 ms | 10.723 / 19.549 ms | 346 / 346 B |
| `sdk validate`, document reference | 5.579 / 9.890 ms | 9.134 / 16.275 ms | 259 / 259 B |

These command checks used 25 interleaved pairs after five warmups and measure full process latency. The overlap and host variability limit attribution to individual functions. The dynamic loader statistics option returned no timing breakdown on this configuration. The executable grew by 423,984 B. Mach-O `__TEXT` increased from 933,888 to 1,228,800 B, `__DATA` from 20,480 to 24,576 B, and `__LINKEDIT` from 401,408 to 524,288 B. No dependencies or system libraries were added.

## Bounded generator workload

Each latency series is 30 paired `generate plan` and `generate emit` commands after five warmup pairs, including process startup and response decoding. Each RSS value is the largest of five whole-CLI observations. The medium input uses twelve capabilities with eight integer result fields each and 8 KiB of evidence. The maximum fixture uses 32 capabilities with twenty integer result fields each, 64 KiB of evidence and padding to the 160 KiB file limit. Three emissions per input were byte-identical.

| Plan | Input | Plan median / p95 | Emit median / p95 | Plan / emit peak RSS | Files · decoded bytes · stdout bytes |
| --- | ---: | ---: | ---: | ---: | ---: |
| Stocktool, 1 capability | 1,955 B | 8.244 / 17.836 ms | 8.072 / 15.939 ms | 1,368 / 1,524 KiB | 10 · 6,609 · 7,789 |
| Medium, 12 capabilities | 19,310 B | 9.595 / 16.675 ms | 16.341 / 23.322 ms | 1,456 / 2,492 KiB | 11 · 55,288 · 63,965 |
| At-cap, 32 capabilities | 163,840 B | 15.505 / 19.472 ms | 56.526 / 71.564 ms | 2,200 / 7,820 KiB | 11 · 256,766 · 299,864 |

The full release regeneration reused the existing target and took 45.84 s wall time. Reused release and workspace targets occupied 109,944 and 1,166,248 KiB, compared with 106,192 and 1,084,632 KiB at the Phase 5F checkpoint. Target totals include caches and test binaries. [Generator limits](GENERATOR_SPEC.md) · [Generator workflow](GENERATOR_DEVELOPMENT.md)

# Phase 6C offline analysis measurements

Measurements ran on Intel macOS Monterey 12.7.6 using Rust and Cargo 1.100.1. Startup alternated the verified Phase 6A–6B executable with Phase 6C in 50 pairs after five warmup pairs. Peak baseline RSS is the maximum of five Monterey `time -l` observations for each of the same 15 existing non-Git command variants. Host load and system caches were uncontrolled. Preparation and review initialize only after dispatch to their CLI commands.

| Production metric | Phase 6A–6B historical | Phase 6A–6B paired | Phase 6C paired |
| --- | ---: | ---: | ---: |
| Release executable | 1,775,928 B | 1,775,928 B | 2,011,792 B |
| Warm startup median / p95 | 6.443 / 11.785 ms | 4.841 / 5.651 ms | 4.874 / 6.282 ms |
| Baseline CLI peak RSS | 1,188 KiB | 1,136 KiB | 1,128 KiB |

The incremental release build took 27.67 s wall time. Reused release and workspace targets occupied 113,652 and 1,339,252 KiB, up from 109,944 and 1,166,248 KiB at the Phase 6A–6B checkpoint. These totals include retained build products and test binaries. RustCrypto `sha2` 0.10.9 moved from platform and test dependency sections to the common production dependency section. Cargo.lock and linked macOS system libraries were unchanged.

## Analysis stages and same-plan emission

The small workload is the checked Git example with one operation. The synthetic medium input uses 12 operations, eight integer output fields per operation and four distinct 4 KiB excerpts. The at-cap input uses 32 operations, 20 fields, eight distinct 8 KiB excerpts and padding to the 160 KiB input cap. Each series used 30 interleaved samples after five warmups. Samples include process startup, input, computation and JSON report decoding. No reasoning agent or model participated in the timings.

| Workload | Prepare median / p95 | Review with plan conversion | Validate and render converted plan | Full generation |
| --- | ---: | ---: | ---: | ---: |
| Small | 5.416 / 6.370 ms | 5.798 / 7.209 ms | 5.306 / 6.916 ms | 5.784 / 7.304 ms |
| Medium | 5.879 / 6.900 ms | 7.371 / 8.165 ms | 6.043 / 7.232 ms | 10.154 / 10.865 ms |
| At-cap | 7.808 / 8.338 ms | 15.541 / 16.520 ms | 9.780 / 11.276 ms | 32.047 / 33.793 ms |

A separate paired review run marked one otherwise identical operation as an unverified inference to measure a review that returns no plan. Median/p95 for deferred versus converting reviews were 5.340/6.187 versus 5.550/7.025 ms for small, 6.282/7.260 versus 7.490/8.744 ms for medium, and 9.623/13.641 versus 17.158/22.591 ms at the cap. Both paths validate the packet and proposal. Conversion adds plan construction, generator validation and response serialization. These are end-to-end path measurements. They do not isolate conversion instructions or time from I/O.

| Workload | Prepare / review / plan / emit peak RSS | Phase 6A–6B same-plan emit median / p95 | Phase 6C same-plan emit median / p95 |
| --- | ---: | ---: | ---: |
| Small | 1,308 / 1,540 / 1,364 / 1,452 KiB | 5.580 / 6.797 ms | 5.596 / 6.877 ms |
| Medium | 1,436 / 1,924 / 1,448 / 2,472 KiB | 9.901 / 11.228 ms | 10.078 / 11.008 ms |
| At-cap | 1,732 / 3,820 / 2,072 / 8,892 KiB | 32.164 / 34.595 ms | 32.275 / 34.217 ms |

Each peak is the largest of five whole-CLI samples. Same-plan emission used the identical converted authored plan for both versions. Produced bundles were byte-identical across releases and repeated calls.

## Evidence and response bytes

| Workload | Raw evidence file | Raw excerpt bytes | Packet | Authored plan | Review response | Decoded artifacts / bundle stdout |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Git | 1,718 B | 370 B | 4,077 B | 1,720 B | 2,861 B | 6,664 / 7,816 B |
| SQLite | 1,988 B | 374 B | 4,410 B | 2,008 B | 3,219 B | 6,938 / 8,119 B |
| Medium | 18,826 B | 16,384 B | 21,818 B | 13,683 B | 21,546 B | 58,541 / 67,488 B |
| At-cap | 163,840 B | 65,536 B | 74,982 B | 66,851 B | 87,054 B | 266,091 / 310,039 B |

Wire counts include LF. The two real packets carried no duplicate excerpt bytes. The packet includes schema and reference overhead. For an equivalent duplicate case, eight 8 KiB copies of the same excerpt became one 8 KiB content record with all eight reference records retained. That removed 57,344 duplicate content bytes. The shared packet was 17,151 B versus 74,516 B for a compact representation containing the same excerpt inline in every reference, with other metadata retained. These are byte measurements and supply no token count or usage claim. [Analysis bounds](AI_ANALYSIS_SPEC.md) · [Analysis fixture provenance](RELEASE_PROVENANCE.md#evidence-and-generated-source)

# Phase 6D functional generation measurements

Measurements ran on Intel macOS Monterey 12.7.6 with Rust and Cargo 1.100.1. Startup alternated the verified Phase 6C and Phase 6D binaries in fifty pairs after five warmup pairs. Baseline RSS is the largest of five Monterey `time -l` observations for each of the same fifteen existing non-Git command variants. Host load and OS caches were uncontrolled.

| Production metric | Phase 6C historical | Phase 6C paired | Phase 6D paired |
| --- | ---: | ---: | ---: |
| Public executable | 2,011,792 B | 2,011,792 B | 2,164,448 B |
| Warm startup median / p95 | 4.874 / 6.282 ms | 4.875 / 6.437 ms | 4.868 / 5.956 ms |
| Baseline CLI peak RSS | 1,128 KiB | 1,136 KiB | 1,152 KiB |

The incremental release build took 28.11 s wall time. Release and workspace targets occupied 116,004 and 1,418,500 KiB, up from 113,652 and 1,339,252 KiB at the baseline. This includes retained products and debug test binaries. No dependency versions, package declarations or linked macOS system libraries changed. The recipe catalog is parsed only for explicit recipe commands.

## Offline generation and verification

Each series used thirty interleaved samples after five warmups and includes process startup, input, computation and JSON report decoding. Recipe plan timing includes authored plan validation and catalog binding. Verification regenerates and compares the canonical bundle. Peaks are the highest of five whole-process observations. The wide case is an offline-only plan with one functional capability and thirty-one scaffolds containing fourteen integer output fields each.

| Plan | Recipe plan median / p95 | Functional emit median / p95 | Verify median / p95 | Plan / emit / verify peak |
| --- | ---: | ---: | ---: | ---: |
| Git | 5.294 / 6.600 ms | 5.892 / 6.851 ms | 5.985 / 7.247 ms | 1,476 / 1,652 / 1,620 KiB |
| SQLite | 5.572 / 6.995 ms | 6.121 / 7.334 ms | 6.028 / 7.909 ms | 1,552 / 1,752 / 1,800 KiB |
| Wide | 8.587 / 9.794 ms | 24.337 / 26.590 ms | 22.615 / 24.215 ms | 1,932 / 6,304 / 7,000 KiB |

| Plan | Files | Decoded artifacts | Bundle stdout | Generated Rust source | Paired Phase 6C / 6D scaffold median |
| --- | ---: | ---: | ---: | ---: | ---: |
| Git | 12 | 12,008 B | 13,580 B | 4,036 B | 5.633 / 5.659 ms |
| SQLite | 12 | 12,388 B | 13,990 B | 4,086 B | 6.122 / 6.242 ms |
| Wide | 12 | 194,855 B | 227,552 B | 5,989 B | 24.553 / 24.219 ms |

Every functional bundle regenerated byte-for-byte. On the same authored inputs, the scaffold output stayed byte-identical to Phase 6C.

## Test-only connector operations

The harness interleaved thirty direct and generated calls after five warmups. Each direct query is the identical fixed subprocess used by the connector, including application startup, bounded stream capture and reaping. Backend wait inside the persistent Rust fixture additionally includes the private pipe exchange. Validation and normalization use the fixture's internal monotonic clock. End-to-end latency includes the full parent exchange and excludes the fixture build. The values compare these specific operation queries.

| Fixture | Direct median / p95 | Generated median / p95 | Backend wait median / p95 | Validation median / p95 | Normalize median / p95 | Compact response |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Apple Git 2.37.1 | 19.995 / 20.972 ms | 20.383 / 21.685 ms | 20.223 / 21.535 ms | 0.247 / 0.413 µs | 1.135 / 1.524 µs | 17 B |
| SQLite 3.37.0 | 6.307 / 6.715 ms | 6.740 / 7.897 ms | 6.580 / 7.693 ms | 0.287 / 0.477 µs | 1.372 / 1.983 µs | 20 B |

The optimized Rust fixtures compiled in 559.304 and 578.719 ms. Response byte counts measure the compact JSON value, excluding the private transport and timing fields. The generated layer checks its recipe ceilings before returning a result. The fixture supervisor captures at most the permitted stdout and stderr and rejects overflow. The timeout and oversized-output probes produced bounded errors and recorded cleanup. [Fixture contract](FUNCTIONAL_CONNECTOR_SPEC.md) · [Functional connector conformance](CONFORMANCE.md#functional-connector-conformance)

# Phase 6E generated native pilot measurements

Measurements ran on Intel macOS Monterey 12.7.6 with Rust and Cargo 1.100.1. Startup used fifty interleaved pairs after five warmup pairs. Baseline peak RSS is the maximum of five Monterey `time -l` samples per command across the same fifteen existing non-Git variants. Host load and caches were uncontrolled.

| Production metric | Phase 6D historical | Phase 6D paired | Phase 6E paired |
| --- | ---: | ---: | ---: |
| Public executable | 2,164,448 B | 2,164,448 B | 2,209,536 B |
| Warm startup median / p95 | 4.868 / 5.956 ms | 4.759 / 6.738 ms | 4.837 / 5.991 ms |
| Baseline CLI peak RSS | 1,152 KiB | 1,152 KiB | 1,264 KiB |

The workspace release build took 34.47 s wall time. Release and workspace targets occupied 140,268 and 2,009,368 KiB, compared with 114,632 and 1,408,036 KiB at the verified Phase 6D checkpoint. These totals include retained artifacts, the new source guard build and the optimized opt-in benchmark. The existing `sha2` package was reused as a build dependency. Cargo.lock and linked macOS libraries stayed unchanged.

## Offline generation

Each native recipe timing used thirty interleaved samples after five warmups. The CLI measurement includes process startup, input, validation, any generation work and JSON decoding in the harness. Recipe initialization remains lazy.

| Stage | Median / p95 | Peak process RSS |
| --- | ---: | ---: |
| Authored plan and native recipe binding | 5.823 / 6.759 ms | 1,516 KiB |
| Functional native generation | 5.906 / 6.762 ms | 1,760 KiB |
| Canonical bundle verification | 5.686 / 6.778 ms | 1,716 KiB |

The evidence packet and review were 4,696 and 2,951 B. The verified bundle had twelve files, 9,628 decoded artifact bytes and 11,112 JSON bytes. The checked-in Rust module was 1,251 B. Native maxima above are for this single operation, while the Phase 6D wide sample also included thirty-one scaffolds.

## Equivalent record count

All calls projected the count of staged index records, including merge stages. Git's oracle uses `ls-files --stage -z` and counts NUL terminators. It returns full records on stdout, while the native CLI counts inside the process. The paired Phase 6D and Phase 6E summary outputs were identical for each fixture. No working-tree status query is included.

| Records / index bytes | Phase 6D summary median / p95 | Phase 6E summary | Phase 6E count | Git oracle |
| --- | ---: | ---: | ---: | ---: |
| 7 / 596 | 4.811 / 5.644 ms | 5.010 / 6.297 ms | 4.938 / 6.388 ms | 21.140 / 22.313 ms |
| 1,000 / 80,036 | 5.108 / 5.899 ms | 5.213 / 6.201 ms | 5.349 / 6.019 ms | 21.572 / 23.095 ms |
| 10,000 / 800,036 | 7.663 / 8.721 ms | 8.150 / 9.122 ms | 7.784 / 8.478 ms | 29.452 / 31.245 ms |

The one-shot table covers launch, descriptor selection, filesystem reads, checksum, parsing and result handling. Each row interleaved thirty samples per variant after five warmups. At 10,000 records the summary and count peaked at 1,796 and 1,756 KiB. A valid synthetic zero-entry index with bounded optional extensions filled the 8 MiB file limit. Its one-shot count peaked at 9,156 KiB over five samples.

The separate optimized parser benchmark measured 0.022/0.035, 0.213/0.363 and 2.004/2.860 ms median/p95 at 100, 1,000 and 10,000 entries respectively. It supplies in-memory parser and checksum timings without filesystem or transport work. In the same opt-in run, batched generated empty-request validation and count normalization on a predecoded value measured 1.5/1.7 ns per call. Compact JSON serialization to a new vector measured 109.6/257.8 ns. These microbenchmarks use 1,024 iterations per sample and exclude response framing and I/O. Treat the generated microbenchmark as a small in-process component measurement.

## Persistent MCP and response bytes

| Records | Classic summary / count median | Modern summary / count median | Summary / count CLI bytes | Classic summary / count frame | Modern summary / count frame |
| --- | ---: | ---: | ---: | ---: | ---: |
| 7 | 0.149 / 0.131 ms | 0.233 / 0.208 ms | 255 / 18 B | 653 / 147 B | 764 / 258 B |
| 1,000 | 0.437 / 0.415 ms | 0.458 / 0.432 ms | 264 / 21 B | 671 / 153 B | 782 / 264 B |
| 10,000 | 2.494 / 2.472 ms | 2.506 / 2.484 ms | 268 / 22 B | 679 / 155 B | 790 / 266 B |

At 10,000 entries, classic count p95 was 3.008 ms and modern count p95 was 3.216 ms. The MCP series interleaved thirty calls using the same live scope after warmups, including serialization, pipe I/O and client parsing. Byte samples include LF and both result representations in MCP. Request identifier length can change the exact frame length. Git's full oracle output at 10,000 entries was 609,978 B. These are byte and latency measurements for the specified interfaces.

A separate modern session on the same 10,000-entry index used 1,088 KiB after startup and 2,072 KiB after requests 100, 1,000 and 3,000. These are RSS checkpoints and show stability over that run. A pre-existing 4,096-call per-second limiter and the bounded record reader remain in effect. [Native pilot reproduction](GENERATOR_DEVELOPMENT.md#evidence-to-production-native-pilot)

## Phase 7 benchmark inventory

- Paired startup by command, executable size, baseline RSS and initialization cost. Profile startup before comparing LTO, PGO or feature-specific initialization.
- Bounded parser CPU and allocations at representative entry counts and byte ceilings. Preserve checksum and malformed-input behavior in all comparisons.
- Generated request validation, result encoding, one-shot CLI, classic and modern MCP and repeated-session memory. Measure compact response profiles and duplicated structured result costs with the same semantics.
- Offline packet, plan, recipe and bundle throughput and memory. Measure schema deduplication and evidence reference reuse with byte-stable oracle outputs.
- Model token measurements require explicitly identified tokenization and equivalent model inputs. Byte counts alone provide no model usage estimate.

# Phase 7A–7C measured optimization

The baseline is Phase 6E checkpoint. The full paired comparison ran on Intel Monterey with Rust 1.100.1. It retained fifty samples after five warmups, used the same fixture and output contract for each pair, and observed a one-minute load average of 1.627 at the start and 2.204 at the end. No OS cache control was used. [Methodology](BENCHMARK_METHODOLOGY.md) · [Raw paired samples](../benchmarks/results/phase7-final.json)

| Measure | Phase 6E paired | Phase 7A–7C paired |
| --- | ---: | ---: |
| Release binary | 2,209,536 B | 1,635,360 B |
| Version median / p95 | 4.786 / 6.042 ms | 4.698 / 5.970 ms |
| Help median / p95 | 4.616 / 5.533 ms | 4.595 / 5.439 ms |
| Baseline CLI peak RSS across 15 commands | 1,196 KiB | 1,104 KiB |

The minimal Rust version-printing control measured 4.607/5.575 ms median/p95. Its paired pre-rename build values were 4.650/5.732 ms for Phase 6E and 4.596/5.946 ms for Phase 7. That second series used the same process-spawn and pipe harness. It supports retaining the startup parser while keeping the target open. Fat LTO reduced Mach-O `__TEXT` from 1,540,096 to 1,310,720 B and `__LINKEDIT` from 643,072 to 303,104 B. Linked libraries, generic Intel target and the Mach-O macOS 10.12 minimum load command stayed the same. This test ran on Monterey. [Compiler decisions](OPTIMIZATION_DECISIONS.md)

## Allocation and offline generation

| Diagnostic workload | Baseline malloc / realloc calls | Optimized malloc / realloc calls | Baseline / optimized cumulative requested bytes |
| --- | ---: | ---: | ---: |
| 300 modern echo calls | 37,218 / 3,602 | 33,919 / 612 | 6,002,122 / 4,781,956 |
| 300 modern Git count calls | 27,042 / 2,702 | 24,043 / 11 | 243,874,158 / 243,148,566 |
| 300 modern media calls | 36,329 / 3,602 | 33,330 / 612 | 5,046,619 / 4,013,351 |
| Wide functional emit | 66,710 / 801 | 58,382 / 799 | 8,820,031 / 7,887,138 |
| Wide canonical verify | 66,722 / 825 | 58,393 / 812 | 9,869,712 / 8,412,659 |

These are allocation entry-point counts and cumulative requests from a separate diagnostic run. They include repeated index input allocations. The Fat-only run kept the baseline's malloc and realloc counts on these workloads. The paired same-Fat run isolates the runtime changes. [Allocation data](../benchmarks/results/phase7-allocations.json) · [Same-profile runtime data](../benchmarks/results/phase7-runtime.json)

| **Offline CLI** | Baseline median / p95 | Optimized median / p95 | Baseline / optimized peak RSS |
| --- | ---: | ---: | ---: |
| SDK validation at 64 KiB | 5.509 / 6.514 ms | 5.461 / 6.566 ms | 1,400 / 1,344 KiB |
| Wide generator analysis | 6.298 / 7.185 ms | 6.128 / 7.120 ms | 1,932 / 1,792 KiB |
| Native recipe planning | 5.184 / 6.150 ms | 5.104 / 5.740 ms | 1,544 / 1,324 KiB |
| Wide functional emission | 22.898 / 24.399 ms | 20.900 / 22.034 ms | 5,456 / 5,612 KiB |
| Wide bundle verification | 21.896 / 24.038 ms | 19.285 / 21.052 ms | 6,528 / 5,820 KiB |
| Maximum-file evidence prepare | 6.959 / 8.473 ms | 6.903 / 8.189 ms | 1,732 / 1,616 KiB |
| Maximum-file evidence review | 7.059 / 8.036 ms | 6.885 / 8.192 ms | 2,128 / 1,992 KiB |

The 227,552 B wide bundle matches byte-for-byte. Peak verification memory fell. Peak emission memory rose by 156 KiB in this run despite lower allocator requests. RSS varies with allocator pages and loaded segments. The highest of these two offline peaks still fell by 708 KiB. The evidence review uses the same single native proposal with additional bounded evidence, so these timings do not represent thirty-two analyzed operations.

## Native and persistent operations

| Operation | Baseline median / p95 | Optimized median / p95 |
| --- | ---: | ---: |
| Git HEAD CLI | 4.974 / 5.752 ms | 4.904 / 5.981 ms |
| Git index count CLI, 100 | 4.946 / 6.009 ms | 4.885 / 6.021 ms |
| Git index count CLI, 1,000 | 5.203 / 6.422 ms | 5.184 / 6.675 ms |
| Git index count CLI, 10,000 | 7.614 / 8.825 ms | 7.571 / 8.468 ms |
| Git count CLI, 8 MiB ceiling | 28.981 / 30.086 ms | 28.817 / 30.130 ms |
| Small MP4 CLI | 4.880 / 6.080 ms | 4.809 / 6.046 ms |
| 64 GiB sparse MP4 CLI | 5.071 / 7.010 ms | 5.159 / 6.522 ms |
| Classic MCP echo | 126.9 / 207.9 µs | 119.6 / 231.7 µs |
| Modern MCP echo | 129.3 / 238.1 µs | 116.2 / 172.5 µs |
| Classic MCP Git count, 10,000 | 2.501 / 3.086 ms | 2.558 / 3.609 ms |
| Modern MCP Git count, 10,000 | 2.561 / 3.102 ms | 2.577 / 3.096 ms |
| Modern MCP Git summary, 10,000 | 2.565 / 3.576 ms | 2.604 / 3.231 ms |
| Modern MCP media | 123.2 / 205.2 µs | 116.0 / 199.5 µs |

The count still returns 22 CLI bytes at 10,000 records. The modern count sample remained 266–267 bytes depending on request ID length. The maximum file CLI count peaked at 9,112 KiB versus 9,156 KiB. The SHA-1 integrity path dominates native index CPU. All fixture checksums, limits and descriptor revalidation remain part of every measured request.

| Modern 3,000-request scope | Baseline RSS idle / 100 / 1,000 / 3,000 | Optimized RSS idle / 100 / 1,000 / 3,000 | Baseline / optimized whole-session peak |
| --- | --- | --- | ---: |
| Echo | 1,008 / 1,188 / 1,260 / 1,260 KiB | 940 / 1,080 / 1,144 / 1,144 KiB | 1,264 / 1,148 KiB |
| Git count | 1,116 / 2,072 / 2,072 / 2,072 KiB | 1,004 / 1,944 / 1,944 / 1,944 KiB | 2,084 / 1,960 KiB |
| Media | 1,044 / 1,236 / 1,288 / 1,288 KiB | 968 / 1,148 / 1,148 / 1,148 KiB | 1,296 / 1,160 KiB |

Classic sessions also stabilized and reduced peak RSS. The final profile build took 65.95 s and reported 332,752 KiB build-tree peak RSS. The earlier Phase 6E incremental release took 34.47 s. Cache warmth and rebuild work differ, so the two times describe observed costs without an equal-conditions estimate of the compiler overhead. [Compiler comparison](OPTIMIZATION_DECISIONS.md) · [Raw results](../benchmarks/results/phase7-final.json)

The optimized opt-in parser isolated 100, 1,000 and 10,000 records at 0.020/0.022, 0.203/0.205 and 2.031/2.572 ms median/p95. The historical Phase 6E isolated 10,000-record value was 2.004/2.860 ms. These two isolated runs were collected separately. The end-to-end paired table is the controlled comparison. Predecoded generated request and normalization measured 1.5/1.6 ns per iteration. Compact JSON serialization to a vector measured 122.3/125.2 ns. Neither microbenchmark includes stdio or request parsing.

The initial 50-sample classic count p95 increase did not repeat in a separate 200-sample interleaved tail series. That series used the retained baseline, Fat-only build and optimized release. The classic count median increased modestly. The modern count median also increased by about 1.9%. Modern echo's p99 widened in this tail series, while its median and p95 improved. At 200 samples, two observations inform the p99 tail. Treat it as a descriptive result.

| 200-sample workload | Baseline median / p95 / p99 | Fat-only median / p95 / p99 | Optimized median / p95 / p99 |
| --- | ---: | ---: | ---: |
| Classic echo | 70.2 / 159.2 / 227.2 µs | 68.2 / 145.7 / 177.3 µs | 66.4 / 126.8 / 159.5 µs |
| Modern echo | 84.9 / 161.1 / 186.2 µs | 81.7 / 163.7 / 220.4 µs | 78.9 / 159.0 / 242.3 µs |
| Classic Git count, 10,000 | 2.497 / 3.172 / 3.705 ms | 2.490 / 3.042 / 3.219 ms | 2.542 / 3.125 / 3.544 ms |
| Modern Git count, 10,000 | 2.516 / 2.990 / 3.700 ms | 2.515 / 3.131 / 3.553 ms | 2.563 / 3.109 / 3.552 ms |

The retained workspace targets were 232,144 KiB under `target/release` and 2,119,752 KiB under `target`, compared with Phase 6E's 140,268 and 2,009,368 KiB. These include old profile products and the separately compiled opt-in test. The disposable compiler experiment target occupied 235,020 KiB before removal. The verified baseline and candidate executables were retained separately. No packages or linked libraries changed. [Tail samples](../benchmarks/results/phase7-mcp-tail.json)

# Phase 7D–7F paired output performance

The controlled Monterey run on the MacBookAir7,2 used Rust 1.100.1 and the same Fat LTO profile for both binaries. The run used 5 warmups and 25 interleaved one-shot samples per arm. Each MCP series used 3,000 requests including 5 warmups. Startup means warm version-process latency. The logs include initial and final host load. [Raw measurements](../benchmarks/results/phase7-output-workflows.json)

| Metric | Phase 7A–7C rebuilt baseline | Phase 7D–7F standard |
| --- | ---: | ---: |
| Release executable | 1,635,360 B | 1,674,472 B |
| Startup median / p95 | 4.651 / 5.802 ms | 4.768 / 5.723 ms |
| Sampled baseline CLI peak RSS | 1,040 KiB | 1,072 KiB |
| One-shot host JSON median / p95 | 4.832 / 6.604 ms | 5.013 / 8.456 ms |
| Wide functional emission median / p95 | 20.810 / 22.223 ms | 21.163 / 22.641 ms |
| Wide bundle verification median / p95 | 20.390 / 22.177 ms | 20.051 / 21.842 ms |

The binary grew by 39,112 bytes (2.4%). The candidate incremental release build took 44.96 seconds. Release target usage was 233,232 KiB and workspace target usage 2,163,100 KiB, including prior build artifacts. Locked packages and AgentForge linked system libraries remained the same. The one-shot host JSON p95 increase was observed in a 25-sample run and remains a tail to recheck.

| Modern persistent workload | Standard median / p95 / p99 | `text-v1` median / p95 / p99 |
| --- | ---: | ---: |
| Echo | 80.69 / 164.54 / 235.74 µs | 69.83 / 141.07 / 186.13 µs |
| 10,000-record Git count | 2.512 / 3.125 / 3.842 ms | 2.490 / 3.164 / 3.872 ms |
| 10,000-record Git summary | 2.584 / 3.299 / 3.873 ms | 2.546 / 3.256 / 3.914 ms |
| MP4 metadata | 117.94 / 215.50 / 327.77 µs | 105.80 / 186.28 / 267.97 µs |

Text mode improved measured echo and MP4 latency. The modern Git count p95 and p99 and both revisions' Git summary p99 widened slightly. Modern Git count `text-v1` stayed at 1,996 KiB live RSS from request 100 through 3,000. The standard arm ended at 2,004 KiB. Both reported 1,952 KiB peak in the separately launched 3,000-request batch observer.

The wide plan-plus-emission workflow went from 29.145 ms to 55.426 ms median when exact pack and expand were added. The repeated seven-copy schema fixture saved 78.1% of transferred bytes and cost 10.859 ms median and 1,140 KiB sampled peak RSS across the codec commands. The complete archive comparisons include smaller workloads where transfer size increased. [Workflow bytes](TOKEN_EFFICIENCY.md#equivalent-workflow-results) · [Direct comparisons](COMPARATIVE_BENCHMARKS.md#matched-one-shot-measurements)

# Phase 7G · Session pilot measurement

The release comparison and scoped Blender results are separate. Production timing uses the two retained executables and the existing version and modern text echo workloads. The Blender measurements use an isolated connector fixture and capture process startup, the first handshake, request round-trip and app-thread samples separately. Application startup and GUI warmup dominate some first handshakes. These observations do not establish an interactive response deadline. [Pilot report](PHASE_7G.md)

| Production workload | Paired Phase 7D–7F | Phase 7G |
| --- | ---: | ---: |
| Release executable | 1,674,472 B | 1,712,384 B |
| Warm version startup median / p95 | 4.784 / 5.717 ms | 4.761 / 5.928 ms |
| Baseline CLI peak RSS | 1,072 KiB | 1,116 KiB |
| Modern text echo median / p95 / p99 | 60.43 / 125.20 / 153.94 µs | 60.56 / 124.52 / 171.71 µs |

Both builds used Fat LTO. The candidate incremental release build took 47.77 seconds. The paired run used 5 warmups, 30 independent startup samples and 200 persistent echo invocations per binary. It checked identical answers and recorded raw samples and host load. The small observed p95 startup and p99 echo increases have no demonstrated connection to application control. No dependencies or linked libraries changed. [Raw paired measurements](../benchmarks/results/phase7g-production.json)

## Disposable Blender 3.6.23 observations

These are authenticated fixture operations, with the Rust test host in the debug profile and Blender's embedded Python 3.10. Each scope used a fresh process. Setup reports launch through the connector-ready marker, followed by the first complete handshake. Read-only timings cover 12 requests per session. Timeline RTT covers 20 alternating valid requests per session. The app-thread timing also includes the frame safety checks.

| Measurement | Background | Interactive, three attempts |
| --- | ---: | ---: |
| Read-only setup / first authentication | 2.577 s / 13.570 ms | 2.988–3.944 s / 3.591–4.619 s |
| Timeline setup / first authentication | 6.004 s / 6.474 ms | 2.219–2.608 s / 2.768–3.697 s |
| Read-only RTT median / p95 | 8.864 / 18.822 ms | 11.366–19.930 / 24.216–46.262 ms |
| Timeline RTT median / p95 | 6.953 / 9.112 ms | 20.737–23.425 / 25.939–37.792 ms |
| Timeline work on the app thread median | 0.054 ms | 0.130–0.195 ms |
| Median timeline callback interval | 7.068 ms | 19.834–20.535 ms |
| Timeline cleanup after revoke | 95.800 ms | 190.641–197.470 ms |

The read-only result was 274 serialized JSON bytes. The frame-change result was 55 bytes. Framing, HMAC and transport envelope add overhead. No production MCP end-to-end result exists for these operations.

Background Blender RSS at pre-authentication, post-authentication and after repeated changes was 146,724 / 146,756 / 146,760 KiB. For the three GUI runs it was 192,508–192,580 KiB before authentication, 254,212–257,248 KiB after authentication, and 250,676–252,204 KiB after the repeated calls. These are whole Blender process snapshots. GUI initialization dominates the early increase and makes incremental connector memory attribution inconclusive. The sampled steady-state window showed no sustained RSS increase. It was a short run. [Fixture conditions](PHASE_7G.md)

The independent Rust-only Unix socketpair check measured 0.626/0.776 ms authentication and 0.349/0.495 ms request/reply median/p95 over 30 pairs in the debug profile. It uses the same frame and MAC format without Blender scheduling. [Measurement test](../crates/rangkern-core/tests/application/verify.rs)

# Phase 8 · Offline registry

On the Intel MacBook Air under Monterey 12.7.6, the retained Phase 7H executable and candidate used the same Fat LTO profile. The benchmark used five warmups and 30 interleaved samples for version startup and canonical verification. The peak CLI RSS measurement uses the existing base command set. Registry operation RSS values are the maximum of three separate `time -l` observations. [Raw measurements](../benchmarks/results/phase8-registry.json)

| Measure | Phase 7H | Phase 8 |
| --- | ---: | ---: |
| Release size | 1,712,384 B | 1,838,776 B |
| Warm version startup median / p95 | 4.941 / 6.151 ms | 5.018 / 5.693 ms |
| Peak CLI RSS | 1,072 KiB | 1,048 KiB |
| Equivalent canonical check median / p95 | 5.657 / 6.873 ms using `generate verify` | 6.159 / 7.268 ms using `registry verify` |
| Canonical result bytes | 74 | 244 |
| Workspace target footprint | 2,274,828 KiB | 2,396,828 KiB |
| Release target footprint | 233,544 KiB | 236,348 KiB |

The candidate release build took 50.76 seconds and sampled 350,968 KiB maximum RSS. Footprints include prior incremental build products. The canonical check used an exact 13,580-byte reviewed Git fixture bundle. The registry report adds size, adapter version and SHA-256 fields while using stricter explicit file checks. Cargo dependencies and linked system libraries remain unchanged.

| Input | Validation median / p95 | List median / p95 | Search median / p95 | List bytes / peak RSS |
| --- | ---: | ---: | ---: | ---: |
| Bundled, 6 entries | — | 5.214 / 6.828 ms | — | 2,518 B / 1,216 KiB |
| Small, 2 entries and 3,651 B | 5.019 / 6.028 ms | 5.107 / 5.770 ms | 5.071 / 6.297 ms | 925 B / 1,196 KiB |
| Medium, 16 entries and 28,963 B | 5.313 / 6.784 ms | 5.732 / 7.077 ms | 5.491 / 6.654 ms | 6,763 B / 1,324 KiB |
| Maximum, 64 entries and 512 KiB | 11.256 / 12.336 ms | 12.043 / 13.179 ms | 11.332 / 12.449 ms | 39,451 B / 2,836 KiB |

The maximum catalog contained 497,507 bytes of populated metadata before padding, 11 capabilities per entry and 16 artifact labels per entry. Validation used up to 2,436 KiB RSS and returned 152 bytes. The single-match search used up to 2,552 KiB and returned 706 bytes. These are host-specific observations. [Benchmark harness](../benchmarks/registry8.py)

# Phase 8.5 · Rangkern namespace migration

The paired migration runs used archived Phase 8 and Phase 8.5 executables on Intel Monterey. The migration harness and raw samples are archived with the historical release material. [Namespace compatibility](REBRANDING.md)
