# Comparative benchmarks

The matched-workload benchmarks use disposable fixtures. The recorded Rangkern measurements predate the project rename. Startup, external tool execution, result shaping, persistent transport, and generation are distinct workloads. The recorded direct runs include startup and normalize only the stated answer. They record actual stdout, which differs by interface. [Benchmark procedure](BENCHMARK_METHODOLOGY.md#phase-7d7f-output-workflows)

| Implementation | Evidence | Scope and limitations |
| --- | --- | --- |
| Rangkern (pre-rename build) with Apple Git 2.37.1 as oracle | Measured at 10,000 index records | `ls-files --stage -z` counts all index records, including merge stages. The summary provides additional fields. The native parser checks its supported Git index profile and checksum |
| Rangkern (pre-rename build) with ffprobe 7.1 as oracle | Measured on generated MP4 | Match file size, major brand, milliseconds on the controlled fixture, and track counts. ffprobe has a broader probing scope and emits a different report |
| RTK 1.2.1 | Measured wrapping the same Git command | Exact byte passthrough on this operation. It measures wrapper overhead with a temporary home. Other RTK filters and token statistics are outside the result |
| SQLite 3.37.0 | Independent Phase 6D fixture rerun | Direct `.databases` and the generated fixture both report one attached database. The connector is test-only, with controlled arguments and a read-only fixture |
| CLI-Anything | Documented, timing not tested | Upstream describes an agent-assisted generator and installable Python application harnesses. A reviewed installed Monterey harness for these exact operations was unavailable. Package dependencies, setup cost, performance and security boundaries were not independently verified here |
| Hosted agent or model | Unverified | No live task, provider call, subscription measurement or billable model turn |

Git’s record oracle and ffprobe’s selected field query are documented upstream. They support more operations than the benchmark exercises. The Apple Git and system SQLite binaries are part of the local operating environment. The RTK and Homebrew ffprobe executable sizes and linked libraries in the raw data exclude transitive installations and integration setup. [Git ls-files](https://git-scm.com/docs/git-ls-files) · [ffprobe](https://ffmpeg.org/ffprobe.html) · [SQLite CLI](https://sqlite.org/cli.html)

RTK upstream `v1.2.1` points to `d0f0399a5ff8cd1d81325a033f0b2d8864d665f6`. The local binary reports that version and has a separately recorded digest. The project is Apache-2.0 licensed. CLI-Anything documentation and its Apache-2.0 license were reviewed at `34f519533bc175d2fe287ab8316b0dd99bb9cc43`. Neither implementation was copied or downloaded for execution. [RTK tagged documentation](https://github.com/rtk-ai/rtk/tree/v1.2.1) · [RTK license](https://github.com/rtk-ai/rtk/blob/v1.2.1/LICENSE) · [CLI-Anything documentation](https://github.com/HKUDS/CLI-Anything/blob/34f519533bc175d2fe287ab8316b0dd99bb9cc43/README.md) · [CLI-Anything license](https://github.com/HKUDS/CLI-Anything/blob/34f519533bc175d2fe287ab8316b0dd99bb9cc43/LICENSE)

## Matched one-shot measurements

MacBookAir7,2, macOS Monterey 12.7.6, 25 interleaved samples after 5 warmups. Peak RSS is one separate `/usr/bin/time -l` observation per variant. Each arm issued one command per task. Values apply to these fixtures. [Raw samples, versions, digests and link dependencies](../benchmarks/results/phase7-output-workflows.json)

| Task and implementation | Median / p95 | Stdout bytes | Peak RSS |
| --- | ---: | ---: | ---: |
| Git record count, direct listing and count | 30.033 / 36.491 ms | 609,978 | 3,888 KiB |
| Git record count, RTK-wrapped listing and count | 45.082 / 56.151 ms | 609,978 | 5,392 KiB |
| Git record count, native summary and extract | 8.404 / 9.334 ms | 268 | 1,720 KiB |
| Git record count, native count | 7.959 / 9.733 ms | 22 | 1,696 KiB |
| Selected MP4 fields, ffprobe | 118.712 / 122.210 ms | 360 | 13,032 KiB |
| Selected MP4 fields, native media | 5.218 / 6.680 ms | 337 | 924 KiB |

The independent fixed SQLite fixture run observed 6.659/7.596 ms direct and 7.228/8.254 ms generated connector median/p95. Both reported one attached database. The connector returned a 20-byte normalized result and reaped its direct child. This remains a test-only reference comparison. [Functional harness](../tests/verify_functional.py)
