# Phase 5B · Trusted application execution architecture

## Verified baseline

Phase 5A.1 was reviewed and preserved in a local commit (`feat: expose native Git inspection through workspace-scoped MCP`). The staged files were reviewed for accidentally included secrets and build artifacts. The baseline rerun passed 88 tests with 14 inherited ignores. Independent release checks passed 19 JSON cases and both MCP revisions. [Workspace-scoped MCP](MCP_SPEC.md)

## Monterey experiment

The experiment ran on Intel macOS Monterey 12.7.6 with stock Command Line Tools, SDK 13.1 and normal user permissions. It used a temporary ad hoc signed `.app`, a bundled inheriting helper, and an ad hoc signed unsandboxed control built from the same project-owned Rust fixture. Each file operation targeted a dummy file. The only network target was a temporary loopback listener. No helper was installed. The temporary App Sandbox container was deleted after the run. [Rust fixture](../crates/rangkern-core/tests/fixtures/monterey_sandbox.rs) · [Apple helper documentation](https://developer.apple.com/documentation/xcode/embedding-a-helper-tool-in-a-sandboxed-app)

| Probe | Independently observed result |
| --- | --- |
| Authorized file read | The parent passed a read-only dummy descriptor as stdin. The sandboxed app read the expected 16 bytes. |
| Unauthorized filesystem access | Direct read and write returned `EPERM`, and the output file did not exist. The unsandboxed control could read and write these paths. |
| Inheritance | The bundled child with the sandbox and inherit entitlements returned `EPERM` for the parent's denied read. |
| Network | Connect to a working IPv4 loopback listener and bind a loopback listener returned `EPERM`. Both unsandboxed control operations succeeded. |
| Process creation | App Sandbox allowed `/usr/bin/true` and the bundled helper. A general spawn ban was not demonstrated. |
| Environment | The sandboxed fixture could see an explicitly passed dummy value. An explicit cleared launcher environment removed it. |
| Deadline and descendant lifecycle | An independent launcher applied a 50 ms wait deadline, killed the dedicated group, reaped the owned direct child, and confirmed the same-group descendant PID disappeared. The fixture's sleeper naturally lasts five seconds. |
| Output | The independent launcher retained a 4 KiB prefix and read one extra byte to detect overflow from a fixed 64 KiB emitter. Existing Rust transport tests independently cover the supervisor's bounded capture behavior. |
| CPU and memory | `RLIMIT_CPU` with soft/hard values of 1/2 seconds terminated the CPU-bound control with `SIGXCPU`. The attempted 96 MiB `RLIMIT_AS` limit returned `EINVAL`. No resident memory or aggregate workload ceiling was demonstrated. |
| Signature and local identity | The signed control passed strict validation and a pinned CodeDirectory-hash requirement. A differently signed image with the same identifier passed the identifier-only requirement and failed the pinned requirement. A byte mutation failed strict validation. After pathname replacement the held descriptor and path had different inodes, and the replacement failed the pin. |

The fixture validates selected OS enforcement and application-level supervision under separate controls. Ad hoc validation establishes local code integrity relative to a trusted pin. It supplies no independent publisher provenance. The experiment did not bind a verified path atomically to exec or control arbitrary descendants. Dependencies, same-user mutation, a child changing group or session, and privileges retained by application APIs remain threat-model inputs. [Code signing requirements](https://developer.apple.com/documentation/technotes/tn3127-inside-code-signing-requirements) · [Isolation matrix](ISOLATION_MATRIX.md)

To reproduce the mechanism, compile the Rust fixture with `rustc --edition 2024 -D warnings -O` into a private temporary directory. In a temporary app bundle, use `probe` as `CFBundleExecutable` and a new, unique bundle identifier. Place copies named `probe` and `inherited` in `Contents/MacOS`. Ad hoc sign the child with `com.apple.security.app-sandbox` and `com.apple.security.inherit`, then sign the parent bundle with `com.apple.security.app-sandbox` only. Use `codesign --verify --strict` and `codesign -d --verbose=4` to check the artifacts. Monterey parses literal requirement arguments to `-R` with a leading `=`. Pair each denial with an unsandboxed control using the same fixture, file or loopback endpoint. Pass only the dummy read descriptor, use a fresh process group and an external deadline for lifecycle probes, and remove the experiment's unique container and temporary artifacts after verification.

## Production regression and interface status

Only `security status --json` adds an `execution_classes` object. It enables `native_in_process` and reports `reviewed_first_party` and `third_party_executable` as disabled. Existing CLI response fields, host protocol v1, and the classic and modern MCP catalogs retain their behavior. Both scoped and unscoped MCP reject all five proposed connector operations. The independently controlled spawn guard loaded in 18 release processes and recorded zero calls to the guarded creation APIs during CLI, JSON and MCP rejection. A separate canary confirmed the guard records a process-creation attempt.

All five workspace Cargo checks passed. The suite recorded **90 passed, 0 failed, 14 ignored, 0 filtered**. The 14 inherited entries are ten fixtures or drivers run by parent tests and four opt-in benchmarks. The standalone signed fixture ran separately from Cargo. The release JSON harness again passed all 19 cases and both MCP revisions. Phase 5A.1 is the Codex interoperability evidence because Phase 5B changes `security status` only among production paths. Claude Code and Hermes remain **UNVERIFIED**.

## Gates

- **Gate 5B-A · PASS.** Architecture, host feasibility, baseline, deny-before-spawn evidence, regression checks, and performance are complete. [Measurements](PERFORMANCE.md#phase-5b-trusted-execution-measurements)
- **Gate 5B-B · BLOCKED.** No candidate production connector demonstrates independently trusted deployment, a race-resistant handoff, and the required process, resource and lifecycle controls.
- **Gate 3B · BLOCKED.** Independent publisher provenance, race-resistant trusted deployment and hostile-code containment remain unresolved.

The next practical path is bounded native work under the existing launcher scope. A separately authorized, authenticated read-only application API is another candidate once peer identity, session authorization and response validation can be tested. The five proposed Git, ffprobe and Blender operations are documented as designs. [Connector plans](TRUSTED_EXECUTION.md#proposed-connector-contracts)
