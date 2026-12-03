# Functional connector contract

The revision 2 functional bundle contains generated Rust validation, operation routing, a typed invocation and result normalization. The same generator lowers both reviewed recipes through the catalog and finite decoder implementations. The generated Rust module exposes a generic backend callback. It opens no file, initializes no application, and starts no process. The backend selects a resource and performs a fixed invocation within its independently defined authorization and lifecycle policy.

```rust
pub fn dispatch(
    capability: &str,
    arguments: &[u8],
    backend: impl FnOnce(Invocation) -> Result<Vec<u8>, Error>,
) -> Result<Record, Error>
```

The callback receives the fixed opaque binding, scope kind and resource ceilings. The operation layer accepts an empty JSON object within the declared byte limit using only JSON whitespace. Invalid arguments and unknown or unimplemented operations return before the callback. The callback supplies raw bounded bytes or a structured failure. The module rechecks stdout length, decodes the selected primitive and validates the normalized count. Its successful result is the fixed field and integer required by the SDK. Failures use `unknown_capability`, `invalid_arguments`, `not_implemented`, `scope_unavailable`, `timeout`, `output_limit`, `backend_failed`, `invalid_output` or `result_limit`. No application output enters error fields.

| Profile | Phase 6D result |
| --- | --- |
| External CLI | Two Rust recipes with a separate test-only backend |
| Native Rust | Existing native capabilities and declarative/scaffold generation. Functional recipe lowering is planned. |
| Authenticated application IPC | Existing experimental reference contract. Scaffold generation only in this phase. |
| Application API, native library, existing MCP | Declarative/scaffold generation only |
| GUI automation | Planned. Draft metadata and scaffolds only. |

The Rust recipe path requires language `rust` or `both`. The latter still emits an inert Python scaffold. CLI operations in these fixtures can use the Rust template. A future Python functional emitter would need a supported application API or connector contract. Other capabilities in the same bundle retain explicit `not_implemented` behavior.

## Evidence and execution states

| State | Evidence |
| --- | --- |
| Scaffold only | A documented capability with no functional binding. |
| Implementation available | A matching reviewed recipe emitted the functional module. |
| Syntax checked, compiled | The independent fixture harness checked the exact pinned source and compiled it. |
| Functionally tested | The compiled module routed a valid request and normalized actual application output. |
| Conformance verified | The application result agreed with an independent oracle and boundary tests passed for that fixture. |
| Trusted, authorized, production enabled | Independent deployment decisions subject to the existing security gates. |

Emission records implementation availability only. The syntax, compile, functionality, conformance, trust, authorization and enablement flags in the emitted status record remain false. The harness records its separate observations and never edits the generated status. CLI and MCP definitions remain unregistered.

## Controlled reference harness

The harness accepts only the checked Git and SQLite evidence, result and recipe selections. It checks the complete artifact inventory and schemas, canonical regeneration and the exact Rust source digest before compilation. It compiles the checked-in runner plus the verified source using Rust. The runner uses private one-request-at-a-time pipes to call back into the fixture launcher. The launcher compares the fixed binding and limits, checks its temporary scope identity, and chooses the packaged system executable and fixed arguments. This transport exists solely in the tests.

Git uses `ls-files --cached -z --` with a private repository, hooks and fsmonitor disabled and global and system Git configuration excluded. The independent `--stage -z` query counts six index records across four paths, including three stages for one path. The count is not unique paths or working-tree status. The output-limited case uses a larger disposable index.

SQLite uses `-batch -init /dev/null -readonly` and `.databases` with a private preexisting regular database. These flags were checked in the installed documentation and on SQLite 3.37.0. The binding supplies no caller SQL, extension request or user initialization, and accepts one read-only main-database line. The independent read-only Python SQLite query checks the result against `PRAGMA database_list`. The module returns a count and omits the database path.

The fixture starts with a deliberately small environment and bounds both captured streams and wall time. It reaps children and removes the temporary workspace. Directory identity checks precede process creation and target tools reopen their paths. The fixture does not prove a race-free handoff, isolation, executable provenance, aggregate descendant containment, or protection from an untrusted launcher. A process-group signal can fail on Monterey and the harness records a leader-only fallback. [Conformance and reproduction](CONFORMANCE.md) · [Security boundary](SECURITY.md)
