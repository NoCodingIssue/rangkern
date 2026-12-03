# Rangkern README figures

This page presents the README illustrations as static text and tables. [Return to the README](../README.md)

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="../assets/branding/logo-dark.svg">
  <img src="../assets/branding/logo-light.svg" alt="Rangkern Open Monolith" width="80" height="80">
</picture>

## Matched benchmark workloads

These historical measurements ran on Intel macOS Monterey 12.7.6. The one-shot medians use 25 interleaved samples per workload after five warmups. The Git fixture contained 10,000 index records. [Benchmark methodology and comparisons](COMPARATIVE_BENCHMARKS.md) · [Raw samples](../benchmarks/results/phase7-output-workflows.json)

| Workload | Rangkern median | Comparison median |
| --- | ---: | ---: |
| Git index record count | 7.959 ms | 30.033 ms for Git listing plus count |
| Selected MP4 header fields | 5.218 ms | 118.712 ms for ffprobe |

The classic MCP MP4 metadata workflow included discovery and 3,000 calls. The standard profile used **2,828,229 wire bytes** and `text-v1` used **1,757,229 wire bytes**. The difference was **1,071,000 bytes**, or **37.9%**, the largest wire-byte reduction in the tested MCP workflows. The experiment had zero model turns. Token and live provider usage savings remain unverified. [MCP measurements](TOKEN_EFFICIENCY.md)

## Command and protocol paths

1. The CLI, Host JSON v1, and MCP over stdio enter `rangkern-cli`, which handles arguments, JSON output, and protocol framing.
2. Native dispatch in `rangkern-core` handles registered operations. Host JSON v1 exposes the two system operations. MCP starts with those system tools and adds Git or MP4 tools for a launcher-selected Unix scope.
3. The CLI also reaches the offline SDK, generator, and registry workflows in `rangkern-core`. These workflows validate inputs and artifacts without granting execution authority.

[Architecture reference](ARCHITECTURE.md) · [MCP specification](MCP_SPEC.md)
