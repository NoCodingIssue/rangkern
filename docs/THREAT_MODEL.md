# Threat model

## Assets and assumptions

Rangkern protects the host user's files, application data, credentials, environment, network access, process availability, and integrity of capability decisions. Manifests, request fields, and adapter output may be attacker-controlled. A native adapter may be malicious or replaced after review. The controlled reference binary and its test policy come from reviewed repository source. The host's OS, Cargo tooling and trust root are assumed intact. A hostile process running as the same user can change many objects that Rangkern relies on. Phase 3 does not attempt to contain that attacker.

## Boundaries

| Threat | Current treatment | Residual risk |
| --- | --- | --- |
| Modified manifest or tampered trust configuration | Bound and validate manifest and trusted policy JSON separately. Bind a decision to the adapter ID, version, and SHA-256 of the original manifest bytes. | An attacker able to rewrite the trusted policy can substitute both hashes or grants. No signed policy, privileged store, or remote trust distribution is implemented. |
| Untrusted executable or replacement after review | The trusted policy supplies the relative artifact path. Check path components, mode, file type, native Mach-O header, and SHA-256. Compare file and path metadata before dispatch. | The loader opens by path after the last check. Same-user races, writable ancestors, hard-link aliases, and replacement between check and exec remain possible. The digest covers the main executable. Its dependencies and code loaded at runtime need separate provenance checks. |
| Symlink or traversal | Reject absolute artifact references, traversal, unsafe components and symlinks seen during traversal. Open the final component with `O_NOFOLLOW` and `O_NONBLOCK`. | Intermediate checks are separate filesystem operations. Parent directory races are outside the guarantees of this implementation. Public manifest inspection follows ordinary paths to bounded regular files and grants no trust. |
| Unauthorized capability or permission escalation | Validate version and capability against the manifest. Require an exact policy grant and explicit permission categories. Deny undeclared permissions and unavailable isolation before spawn. | Declared permissions describe caller intent and policy. Native code can ignore them once launched without an OS boundary. |
| Credential and environment leakage | Clear the child environment and use explicit arguments. Keep payloads, environment values, output streams, and local paths out of security records. | Native code can access same-user files and credential services when the OS allows it. Environment clearing cannot isolate those resources. |
| Filesystem, network or process abuse | Required OS restrictions cause rejection. External activation stays disabled. | The cooperative fixture has the host user's ambient privileges. Filesystem, network and process creation enforcement are unavailable in Rangkern. |
| Resource exhaustion | Bound manifests, policies, hashing, request encoding, and stream capture. Apply the lower of the manifest and trusted policy limits and enforce a monotonic deadline. | CPU, resident memory, disk, and aggregate descendant count or concurrency are outside these bounds. OS I/O and syscall completion can exceed a deadline. |
| Malformed or oversized response | Require matching version and IDs, one bounded JSON response, valid UTF-8, and the expected result or error shape. | A syntactically valid payload can still contain misleading content. |
| Escaped descendant | Supervise a dedicated process group, signal before reaping its leader and use a bounded cleanup poll. | Descendants that change group or session can survive. Process groups give lifecycle control without containment. |
| Prompt injection in adapter output | Keep results and diagnostics separate from security decision records. Treat adapter text as untrusted data. | A downstream agent can still be misled if it treats adapter results as instructions or authorization. |

Phase 3 evaluates policy and integrity on the cooperative fixture only. External activation requires independently verified artifact provenance and a demonstrated OS enforcement boundary. [Permissions](PERMISSIONS.md) · [Security](SECURITY.md)

## Phase 5B integration classes

- **Native in-process Rust.** Trust the reviewed binary and the launcher's selection. Treat repository metadata and requests as hostile inputs. Scope file reads with held descriptors, check transitive formats and bound work inside the process. The host process shares the consequences of a reader or memory-safety defect.
- **Reviewed first-party connector.** Trust review of the connector for its fixed operation. Establish the target and its loaded dependencies through independent identity and deployment policy. Treat application inputs, per-user settings, plugins and replies as untrusted. For a subprocess, require independently verified permissions and resource controls before starting it. For an existing application, require a mutually authenticated, scoped session and a fixed handler that validates its own authority. A compromised application with ambient privileges can act as a confused deputy even on loopback.
- **Third-party executable adapter.** Assume the executable, publisher update channel, manifest and output may be hostile until independently validated. Require provenance, trusted deployment, a launch binding to the approved executable, explicit permissions, and OS isolation designed for deliberate evasion and credential access. Phase 3 Gate B remains blocked.

An adversary able to change the artifact store, a dependency, or a launcher policy can invalidate a previous trust decision. Static signature checks and descriptor checks establish evidence at specific times. The current test executor launches by pathname. It leaves a race between its final identity check and the OS opening executable code. Group cleanup applies to members of the owned group and leaves same-user session changes and separately launched peers outside its guarantees. [Trusted execution design](TRUSTED_EXECUTION.md) · [Isolation matrix](ISOLATION_MATRIX.md)

## Phase 5E application session verification

Treat socket input, protocol frames, declared identities and application output as untrusted. The test launcher creates the connected endpoints and independently hands the same fresh grant to each peer. Possession of the credential is required to complete a nonce-bound handshake. Authentication, correlation, strict schemas and bounds precede result acceptance. A captured transcript fails on a fresh peer nonce, while a repeated request on the existing channel fails its sequence check. Revocation and expiry close the test session. A stalled application can delay its own cleanup. The Rust deadline bounds the host wait.

The bootstrap trusts the local test runner, installed test binary and reviewed fixture files. It does not validate independently signed running code, provide a trustworthy active-app chooser, obtain production user consent, or enforce OS isolation. Same-user access to bootstrap memory, code or inherited handles could defeat the demonstrated assumptions. Authentication does not grant permission to run Blender or bypass an external-execution gate. [Application bridge](APPLICATION_BRIDGE_SPEC.md) · [Blender fixture scope](BLENDER_CONNECTOR.md#reproduce-independently)

## Phase 5F SDK metadata and conformance

| Untrusted input or action | Boundary and remaining risk |
| --- | --- |
| Descriptor attempts to self-authorize | The descriptor carries requirements only. The offline report always leaves trust, authorization and execution false. |
| Schema fetches, paths or runtime selection | The CLI accepts an explicit descriptor file. Schema records are closed and contain no loader, executable or endpoint field. Documentation references are passive. |
| Excessive parsing or ambiguous types | Byte, depth, field and capability ceilings bound work. The parser rejects duplicate keys, unknown fields and invalid profile combinations. |
| Prompt injection in declared text or a generated plan | Treat description text, API documentation, plan files and connector output as untrusted data. A later generator requires review before its output can reach any trust policy or runtime. |
| Attaching to a publisher or same-user process | The conformance fixture uses a launcher-owned inherited descriptor and ephemeral credential. Provenance, production consent, hostile same-user isolation and endpoint authorization remain separate blocked work. |

The project-owned document fixture shares wire authentication and grant rules with Blender. Its fixed synthetic data exercises typed request and result boundaries without expanding production routes. [SDK specification](SDK_SPEC.md) · [Conformance](CONFORMANCE.md)

## Phase 6A–6B generator boundaries

| Threat | Control and remaining risk |
| --- | --- |
| Embedded instructions or code in help, documentation or source | Excerpts stay in the authored input. The extractor recognizes a narrow command-name grammar, and emitted source uses only validated identifiers. A human or agent reading the authored input still needs to treat it as untrusted data. |
| Authority escalation through metadata | The SDK records declared requirements. Output and rejection reports keep production authorization false. CLI and MCP drafts provide no production registration path. |
| Path traversal, overwrite or symlink substitution | The CLI has no output destination and returns only fixed relative member labels. A later tool that extracts files needs its own path and race policy. |
| Resource exhaustion or ambiguous interpretation | Fixed byte, depth, record, field and artifact limits bound processing. The generator rejects duplicate keys and tool-name collisions. Behavior and permissions stay unresolved without a matching declaration. |
| Secret or private data in authored material | Excerpts and free-form descriptions are excluded from output. Choose public identifiers and reference labels. The generator supplies no secret scanning or publisher identity. |

The offline pipeline requests no runtime, network, application or filesystem permissions for the generated integration. All previously blocked execution and activation gates still apply. [Generator specification](GENERATOR_SPEC.md)

## Phase 6C evidence and reasoning

| Threat | Boundary and limitation |
| --- | --- |
| Modified or stale evidence | Review rebuilds the packet from the selected evidence and verifies the SHA-256 packet ID. An adversary who changes the launcher-selected input and result together can create a new consistent pair. A digest supplies no source or publisher identity. |
| Fabricated or misleading claims | Closed schemas, required source IDs and line ranges, and exact behavior, permission and isolation constraints reject mechanical conflicts. Correct citations can still support a false interpretation. Review always reports factual claims unverified. |
| Prompt injection or credential disclosure | Prepare copies the authorized excerpt contents into the packet once per distinct normalized text. The human controls sharing. Review and emit use references, and structured command and authority fields are rejected. The validator provides neither a classifier for malicious prose nor a secret scanner. |
| Generated tool activation | Draft metadata remains outside host JSON, MCP and execution registries. The existing trust, authorization and isolation gates continue to apply. |

These controls establish deterministic review behavior for selected files. They confer no authority to control the application. [Analysis contract](AI_ANALYSIS_SPEC.md)

## Phase 6D recipe and fixture boundaries

| Threat | Control and remaining gap |
| --- | --- |
| Recipe substitution or command injection | Exact catalog equality and a closed parser. Typed source lowering uses fixed tokens and finite decoders. Plan labels establish link consistency, while source authenticity still requires independent review. |
| Executable or scope replacement | The harness pins source and the packaged tool version and checks path identity in its disposable scope. The tools reopen pathnames. The handoff has a race window and version output supplies no deployment provenance. |
| Credentials, helpers and backend output | A small explicit environment, fixed application flags and bounded pipe reads protect these fixtures. The tools retain the process's OS privileges. |
| Timeout or descendants | The test supervisor enforces a wall deadline, attempts group signaling and reaps the child. Monterey can deny group signaling, leaving a leader-only fallback. Descendant containment remains unverified. |
| Forged completion or authority | Bundle verification compares exact regenerated bytes. Compilation and conformance observations stay outside emitted status. Registration and deployment remain subject to independent policy. |

Start future production evaluation with a reviewed native read operation and a launcher-held resource descriptor. Consider authored application grants separately where authenticated peer identity and trusted bootstrap are available. External CLI and third-party gates remain blocked. [Trusted execution](TRUSTED_EXECUTION.md) · [Roadmap](ROADMAP.md)

## Phase 6E native pilot

| Threat | Control and remaining gap |
| --- | --- |
| Modified source or stale generated bundle | Exact regenerated artifact comparison and a separate checked source inventory. Review must cover coordinated edits to the source and its pin. |
| Forged lifecycle, recipe or registration | Closed catalog and plan schemas reject added claims and altered bindings. The ordinary source registry is the only production registration path. |
| Scope substitution | The launcher opens a no-follow directory and the session retains its descriptor. Replacing the launcher pathname cannot redirect an open session. Concurrent metadata changes remain possible under the existing reader model. |
| Native data exposure or external calls | The pilot returns a count or fixed error and uses the shared bounded reader. Instrumented CLI and MCP checks cover selected process and socket entry points on Monterey. The test supplies no universal OS sandbox claim. |

External activation is a separate threat model. The oversized Git launcher experienced Monterey group signaling denial with `EPERM` and required the leader signal fallback. Descendant containment remains unverified. [Activation assessment](PRODUCTION_ACTIVATION.md)

## Authorized application control

Separate source review, the installed publisher identity, the running peer and its actual loaded handler. Assume arbitrary untrusted payloads and a hostile consumer. The experimental bridge bounds and authenticates frames and independently checks app approval. The controlled fixture does not establish isolation from malicious same-user code. A timed-out mutation may already have taken effect. External execution and descendant-containment gates are independent. [Application trust](APPLICATION_TRUST_MODEL.md) · [Session revocation](SESSION_AUTHORIZATION.md)

## Deployment and human approval

Credential possession, a process's signing requirement and the actual interpreted handler are distinct. An inherited socket's peer metadata may change across a handoff. A test fixture's verified module bytes reduce one substitution opportunity. They do not cover interpreter startup, native extensions, environment interference, same-user process tampering or input automation. The application consent checkpoint requires a human and records only fixture-scope authorization. Production activation still depends on the full deployment threat model. [Trust chain](TRUSTED_DEPLOYMENT.md)
