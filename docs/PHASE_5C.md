# Phase 5C · Native Git index inspection

## Baseline

Phase 5B was reviewed and preserved in a local commit (`feat: establish trusted application execution architecture`). The staged files were reviewed for credentials and generated artifacts. The baseline rerun passed 90 tests with 14 inherited ignores, both MCP revisions, 19 independent CLI JSON invocations and the existing process-creation guard. [Phase 5B evidence](PHASE_5B.md)

## Capabilities and schemas

| Capability | One-shot CLI | Scoped MCP |
| --- | --- | --- |
| `git.index.summary` | `rangkern git index-summary --workspace . --json` | `rangkern_git_index_summary` |
| `git.index.conflicts` | `rangkern git conflicts --workspace . --json` | `rangkern_git_index_conflicts` |

The launcher sets the MCP workspace using `rangkern mcp serve --workspace /absolute/selected/repository`. The scoped catalog includes these tools, index count, repository info, echo and system info. The unscoped catalog contains echo and system info. All Git MCP calls require `arguments: {}`. Host v1 requests cannot invoke the index operations. [MCP profile](MCP_SPEC.md)

Examples from a seven-entry fixture containing five distinct indexed paths and one unmerged path:

```json
{"schema_version":1,"capability":"git.index.summary","state":"ok","index_version":2,"checksum_verified":true,"counts":{"entries":7,"paths":5,"stage_zero":4,"unmerged_paths":1,"regular_files":4,"executable_files":1,"symlinks":1,"gitlinks":1},"error":null}
{"schema_version":1,"capability":"git.index.conflicts","state":"ok","index_version":2,"checksum_verified":true,"counts":{"unmerged_paths":1,"stage_1":1,"stage_2":1,"stage_3":1,"truncated":false},"error":null}
```

The mode counts are disjoint index entries across all stages. `regular_files` counts `100644`, `executable_files` counts `100755`, `symlinks` counts `120000`, and `gitlinks` counts `160000`. `paths` counts distinct raw index names. One path can have multiple entries. The conflict report counts nonzero stages and unique unmerged paths. A path can be missing one or more stages. The counts describe index metadata and provide no working-tree status or complete merge analysis. Results contain no indexed filenames, including non-UTF-8 names. Counts are complete for accepted input, so `truncated` is always false. The interface offers no path-detail option.

A missing index in an unborn, empty or existing repository produces `state: "missing"`, `error: "missing_index"` and `counts: null`. An explicitly written empty, checksum-valid v2 index produces zero counts. CLI success exits 0. Rejections exit 2, set `index_version` and `counts` to null, and set `checksum_verified` to false. MCP wraps the same report and sets `isError: true` on rejection. `checksum_verified: true` indicates a fully accepted index and a matching SHA-1 trailer. SHA-1 here is Git's format checksum and supplies no publisher or writer authentication.

## Format and dependency decisions

The parser handles standard SHA-1 layout, v2 fixed fields, canonical modes, bytewise path ordering, stage ordering, the extended-flag restriction, the long-path length sentinel, the NUL terminator and zero padding. It rejects duplicates, stage-zero and unmerged entries mixed under one path, invalid components, and declared counts inconsistent with decoded records. It verifies `IEOT` offsets and block counts against sequential entry boundaries and checks `EOIE` location and extension-header checksum. Other uppercase optional extensions such as `TREE`, `REUC`, `UNTR` and `FSMN` are bounded opaque payloads. Their framing is validated, and their internal cache semantics are outside the report. Unknown required extensions, `link` split indexes, `sdir` sparse indexes, sparse directory modes, versions 3 and 4, alternate hash formats, linked-worktree redirection and bare layouts fail closed. [Official Git index format 2.37.2](https://git-scm.com/docs/index-format/2.37.2.html)

| Evaluated option | Decision |
| --- | --- |
| `gix-index` | A mature Rust decoder with a byte-slice API, v2–v4 coverage, and support for broader index and extension state. `State::from_bytes` materializes entries and path backing and exposes the stored hash. This use would still require Rangkern's own limits, integrity and layout policy. Its manifest adds a wider graph of Git parsing dependencies. [Gitoxide API](https://docs.rs/gix/latest/gix/index/struct.State.html#method.from_bytes) · [Gitoxide dependency manifest](https://github.com/GitoxideLabs/gitoxide/blob/main/gix-index/Cargo.toml) |
| `git2` | Mature Rust bindings to libgit2 with broader index manipulation and version support. `Index::open` loads by path, while `Index::new` creates a blank in-memory index. The public API does not offer the required decode-from-authorized-bytes entry point. The native library and its build and FFI surface would expand the dependency boundary. [git2 Index API](https://docs.rs/git2/latest/git2/struct.Index.html) · [git2 dependency manifest](https://github.com/rust-lang/git2-rs/blob/main/Cargo.toml) |
| Narrow native v2 parser | Chosen for bounded sequential counts, checksum verification and no parser filesystem API. It borrows paths from the authorized byte buffer and constructs no persistent entry table. RustCrypto `sha1` 0.10.7, with default features off, is the sole added locked package and shares the existing `digest`, `cfg-if` and `cpufeatures` packages on the tested host. [RustCrypto SHA-1](https://docs.rs/crate/sha1/0.10.7) |

The alternative libraries were reviewed through their published APIs and manifests. Only the selected parser was built and measured.

## Scope and limits

| Bound | Limit |
| --- | ---: |
| Input file and initial allocation | 8 MiB |
| Index entries | 100,000 |
| Path bytes per entry | 4,096 |
| Extension payload | 4 MiB per extension, within the total file cap |
| Extension records | 64 |

The reader allocates at most the checked index size and probes one extra byte for growth. Broad input size and entry count checks precede the checksum and entry scan. The parser uses checked framing and offsets, linear work over the bounded input plus at most one sequential entry re-scan for `IEOT`, and a fixed-size signature table. The server processes one request at a time under its existing framing and rate limits. [MCP limits](MCP_SPEC.md)

The native reader reads the fixed `.git/index` within the existing launcher-selected descriptor and Phase 5A layout checks. It refuses symlink, hardlinked, non-regular and cross-device index metadata. Opening index paths, object databases, submodules, or indexed working-tree files is outside this capability. Git subprocesses, mutations and external connector execution remain unavailable through these operations. The scope descriptor stays pinned to the original directory across pathname replacement. Repository metadata may change during inspection. File checks and the checksum limit what is accepted, and a concurrent replacement can still yield a complete old or new result or a structured race error. Ordinary OS atime behavior can apply to reads. [Workspace security](SECURITY.md)

## Verification and gates

The following results are from the historical Phase 5C checkpoint.

- All five workspace Cargo checks passed. The suite recorded **103 passed, 0 failed, 15 ignored, 0 filtered**. The 14 inherited ignores are ten fixture or driver entry points and four opt-in benchmarks. The fifteenth entry is the new opt-in index parsing benchmark, run separately in release mode.
- Apple Git 2.37.1 created 100, 1,000 and 10,000-entry v2 indexes containing non-UTF-8 names, executable, symlink and gitlink modes, and unmerged stages. Both reports agreed with independently aggregated `git ls-files --stage -z` and `git ls-files --unmerged -z`. Git-generated `IEOT` and `EOIE` were accepted. Real empty, v3, v4, split and sparse indexes were checked. Fixture contents stayed identical across read-only checks.
- Release JSON checks covered the 19 preexisting invocations and both index commands. Both MCP revisions passed default and scoped checks, scope/argument rejection, and framing regressions. A verified interposer recorded zero guarded process-creation calls in six index CLI, JSON and MCP processes. It confirmed external capability denial.
- Isolated Codex CLI 0.172.0 app-server on classic `2025-11-25` discovered five tools, called both new tools, and received server-side path rejection for both. It used a temporary client configuration, a loopback placeholder provider and zero model turns. Claude Code and Hermes remain **UNVERIFIED**.

**Gate 5C PASS.** The byte and entry limits, scope, checksum, runtime behavior and release performance were verified on Intel Monterey. Phase 5B-B and Phase 3B remain **BLOCKED**. [Full measurements](PERFORMANCE.md#phase-5c-native-index-measurements)
