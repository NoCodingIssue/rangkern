# Rangkern benchmarks

The Phase 7 harness uses Python's standard library and the repository's independent fixture builders. It runs only disposable Git, MP4, SDK, evidence and generator fixtures. It compares retained executables, never generates or activates a runtime connector during verification, and respects the existing scoped MCP catalogs.

Use the harnesses in this checkout with binaries in the Rangkern namespace. Reproducing the original Phase 7 and Phase 8 runs requires their checkpoint binaries and harnesses. The included result files record the original measurements.

```sh
python3 -B benchmarks/phase7.py \
  --baseline /absolute/path/to/rangkern-baseline \
  --candidate optimized=target/release/rangkern \
  --profile 'baseline=opt-level 3, default LTO, 16 codegen units' \
  --profile 'optimized=opt-level 3, Fat LTO, 16 codegen units' \
  --samples 50 --warmups 5 --rss-samples 5 --stress \
  --output /absolute/new/results.json
```

Use `--compact` for compiler screening. Repeat `--candidate` for up to four candidates and supply `--build-log label=path` for Monterey `time -l` build metadata. Use freshly built binaries and a host without other builds running during timed comparisons. The output is an exclusive creation of one JSON result with bounded raw samples.

```sh
python3 -B benchmarks/profile7.py \
  --binary baseline=/absolute/path/to/rangkern-baseline \
  --binary optimized=target/release/rangkern \
  --sample /absolute/new/profile.txt \
  --output /absolute/new/allocations.json
```

The diagnostic tool uses macOS `sample` and a test-only Clang allocator interposer. Run it separately from latency measurements. The older standalone Rust startup and bridge benchmarks remain available. [Methodology](../docs/BENCHMARK_METHODOLOGY.md) · [Recorded results](../docs/PERFORMANCE.md)

The recorded [compiler screen](results/phase7-compiler.json), [same-profile runtime isolation](results/phase7-runtime.json), [full paired run](results/phase7-final.json), [allocation counts](results/phase7-allocations.json) and [startup control](results/phase7-startup-control.json) contain bounded machine-readable observations. The CPU profile and retained executables are local diagnostic artifacts. For a larger persistent latency sample, use `--compact --mcp-only --samples 200 --rss-samples 0`.

The [200-sample MCP tail comparison](results/phase7-mcp-tail.json) preserves the higher-count follow-up used to assess the initial p95 observations.

## Output workflow measurements

```sh
python3 -B benchmarks/output7.py \
  --baseline /absolute/path/to/rangkern-baseline \
  --candidate target/release/rangkern \
  --output /absolute/new/output-results.json
python3 -B tests/verify_output.py --baseline /absolute/path/to/rangkern-baseline --codex
```

The measurement uses disposable media and Git fixtures with installed Git, FFmpeg, ffprobe and RTK. It records paired defaults, both MCP revisions, tool discovery and full session bytes, offline archive economics, and matched Git and media comparisons. Omit `--codex` if the isolated local client is unavailable. The scripts make zero model calls. [Output methodology](../docs/BENCHMARK_METHODOLOGY.md#phase-7d7f-output-workflows)

[Paired complete workflows](results/phase7-output-workflows.json) and [repeated-schema transfer](results/phase7-output-references.json) preserve the recorded samples.

`application7g.py` interleaves a retained Phase 7D–7F executable and the candidate for production version startup and modern text-profile echo. The read-only and playhead timing paths run in separate optional Blender conformance tests. [Conformance commands](../docs/CONFORMANCE.md#scoped-application-pilot)

```sh
python3 -B benchmarks/application7g.py \
  --baseline /absolute/path/to/rangkern-baseline \
  --candidate target/release/rangkern \
  --output /absolute/new/phase7g-production.json
```

[Phase 7G paired production samples](results/phase7g-production.json)
