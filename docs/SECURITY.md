# Security

## Implemented through Phase 7D–7F

The public CLI accepts a fixed grammar and a static registry of read-only capabilities. Doctor and `system.info` report compile-time OS and architecture. `system.echo` returns caller-supplied text literally. Inputs and explicit correlation IDs should contain data intended for the consumer of stdout. Diagnostics keep raw arguments and OS subprocess errors out of logs. Public capability commands run in process and read neither environment values nor credentials. Adapter inspection reads the explicitly named regular manifest file.

Serde and serde_json decode structured requests and handle JSON escaping and UTF-8. The Rust library JSON entry has a 128 KiB wire limit before decoding. Dispatcher validation covers protocol version, argument shape and size, capability IDs and resource budgets. Output is bounded per stream with independent truncation and UTF-8 indicators. UTF-8 replacement and JSON escaping can expand the serialized representation beyond the raw capture budget. A caller that closes stdout receives a write failure exit status if the process can report it. Stream bytes already sent to a reader can form an incomplete document after an I/O failure.

## Internal Unix executor

Trusted Rust code selects the absolute executable and working directory. The supervisor passes arguments as separate OS values, clears the child environment, and uses the null device for stdin. It limits argument count and size and drains stdout and stderr with separate nonblocking sockets. It captures bounded prefixes and discards excess. A deadline stops stream capture even if a descendant holds a descriptor open.

Each direct child starts as leader of a new group. On timeout or capture failure, the supervisor checks that the child is still waitable or running under its ownership using `waitid(..., WNOWAIT)`. It rejects group IDs that could select the supervisor's own group or broadcast, signals the dedicated group, and also stops the owned direct child. The supervisor postpones reaping until signaling is over. This relies on exclusive wait ownership and a host configuration that preserves waitable children. Another host reaper or altered SIGCHLD disposition violates that contract. Ownership errors fail closed. Group `ESRCH` means the target is absent. Permission and other signal failures are reported as `cleanup_failed`. Monterey can return `EPERM` when only an exited leader remains in the group. It is reported because it is indistinguishable from a permissions failure at the signal boundary.

The caller's reaping loop has a separate 250 ms budget. On expiry it returns a structured cleanup failure and tries to hand the child to a deferred waiter, which sends no signals. A kernel-stalled child may still be pending, and a thread creation failure can prevent deferred reaping. Spawn, OS syscall completion and scheduling are outside hard real-time control.

The child retains the invoking user's filesystem, network and process permissions. A descendant can leave the group by changing group or session and may survive a timeout. A descendant that closes its inherited output handles can also survive normal completion. The direct child is the only process the supervisor can reap. Signal acceptance is not a portable confirmation of every descendant's termination. Memory, CPU, disk, network and concurrency enforcement remain future work. Native supervisor behavior was verified on Intel macOS Monterey only.

The CLI forbids Rust unsafe code. Core denies it by default and allows a narrowly scoped Unix FFI module for `getpgrp`, `waitid`, and group signaling via `libc`. See [Rust CommandExt](https://doc.rust-lang.org/std/os/unix/process/trait.CommandExt.html) and [Darwin kill(2)](https://developer.apple.com/library/archive/documentation/System/Conceptual/ManPages_iPhoneOS/man2/kill.2.html).

## Adapter trust boundary

Manifest fields are untrusted declarations. Inspection reads a bounded regular file and validates schema, names, duplicates, compatibility, and limits before presenting metadata. The schema has no executable, environment, install hook, or script fields. The catalog cannot grant trust or permissions. Public inspection always reports `trusted`, `authorized`, and `executable` as false. `run` still dispatches only the built-in registry.

The reference launch path is sealed to tests. Its security pipeline validates the manifest and negotiated protocol, matches the adapter identity and exact manifest digest against trusted policy, verifies the artifact, evaluates the exact capability grant, intersects resource ceilings, and rejects unavailable isolation before launch. The existing transport validates the reply and performs bounded process cleanup. Decision records remain in memory and omit raw paths, arguments, stdout, stderr, and secrets. [Permissions](PERMISSIONS.md)

### Executable integrity

The controlled Monterey path accepts regular, executable, thin native 64-bit Mach-O files up to 16 MiB. It rejects set-ID or group/world-writable files, symlink components, traversal, unsupported references and mismatched SHA-256. The verifier streams bytes from an opened descriptor, compares device, inode, size, mode, owner and timestamps against the path, keeps the descriptor open, and rechecks shortly before spawn. The OS still loads the binary by path. This leaves a time-of-check/time-of-use gap, including parent-directory changes or same-user writes after the final check. Hashes identify reviewed bytes relative to a trusted local policy. Publisher identity, trusted policy storage, and load-by-verified-handle are unresolved external activation prerequisites. [RustCrypto SHA-256](https://docs.rs/sha2/0.10.9/sha2/)

### Isolation feasibility on Monterey

Phase 5B tested a temporary ad hoc signed App Sandbox app and bundled helper on Intel Monterey. The test-only app enforced the tested file and loopback restrictions and allowed a launcher-provided file descriptor. It could still spawn a child. `RLIMIT_CPU` terminated a CPU-bound fixture, and the tested `RLIMIT_AS` setting failed. The shipping CLI uses its existing native boundaries and does not launch that app. `security status --json` adds `execution_classes`. Only `native_in_process` is enabled, and the preexisting isolation fields retain their meanings. [Test details](PHASE_5B.md) · [Isolation matrix](ISOLATION_MATRIX.md)

- **Filesystem and network.** Apple App Sandbox controls access through entitlements, with separate network permissions and documented child inheritance. The fixture verified only the documented app and bundled helper arrangement used in the experiment. Monterey's local manual marks the available `sandbox-exec` utility deprecated. Rangkern does not depend on it. [Apple App Sandbox](https://developer.apple.com/documentation/security/app-sandbox) · [Apple sandbox entitlements](https://developer.apple.com/library/archive/documentation/Miscellaneous/Reference/EntitlementKeyReference/Chapters/EnablingAppSandbox.html)
- **Process creation and descendants.** The verified Unix process group controls lifecycle within the group. It cannot block process creation or prevent a descendant from moving to a different group or session. An adapter can access facilities available to its host user. [Darwin kill(2)](https://developer.apple.com/library/archive/documentation/System/Conceptual/ManPages_iPhoneOS/man2/kill.2.html)
- **Environment.** The fixture executor clears inherited environment values and tests that a dummy secret is absent. Credential stores, files, and handles need independent protection.
- **CPU and memory.** Monterey exposes `getrlimit` and `setrlimit`. The host reported unlimited CPU time and address space for the invoking shell. These per-process controls do not provide a demonstrated multi-process memory or CPU boundary in Rangkern. The wall-clock deadline and byte caps remain the enforced resource controls. [Apple setrlimit(2)](https://developer.apple.com/library/archive/documentation/System/Conceptual/ManPages_iPhoneOS/man2/setrlimit.2.html)
- **Portability.** Linux Landlock offers restrictions tied to the running kernel ABI. Windows AppContainer provides an isolation boundary and Job Objects provide process-group resource management. Neither backend is implemented or verified in Rangkern. [Linux Landlock](https://docs.kernel.org/next/userspace-api/landlock.html) · [Windows application isolation](https://learn.microsoft.com/en-us/windows/security/book/application-security-application-isolation) · [Windows Job Objects](https://learn.microsoft.com/en-us/windows/win32/procthread/job-objects)

The status API reports filesystem, network, process creation, CPU, memory and OS sandbox enforcement as unavailable. It reports environment clearing and process-group supervision for the verified Intel Monterey target. External activation remains disabled. No administrator privileges, security-control changes or heavyweight runtime were used. [Threat model](THREAT_MODEL.md)

### Application connector authorization

First-party review covers the connector code. Independent target provenance, trusted deployment and a verified launch handoff are separate requirements. The proposed contract binds each typed operation to an exact launcher grant, scope and enforceable ceilings. Application-owned IPC requires its own mutual authentication, scope and reply validation. An ad hoc signature binds the checked local code but supplies no independent publisher identity. A same-identifier replacement can satisfy an identifier-only requirement. [Trusted execution](TRUSTED_EXECUTION.md) · [Apple designated code requirements](https://developer.apple.com/documentation/technotes/tn3127-inside-code-signing-requirements)

## Agent ingress

The JSON request and default MCP bridges expose `system.echo` and `system.info` by fixed, read-only allowlist. A Git scope adds the repository and index tools. A separate media scope adds the read-only media tool. Client identity and protocol metadata cannot enroll adapters, load policy, change scope, or grant authority. Tools run in process. Input and output wire caps, duplicate-key rejection, a nesting limit for MCP, bounded IDs, and the per-process tool-call rate limit constrain traffic. Security declarations retain their Phase 3 meaning. Rangkern opens no network listener and reads no inherited secrets for these operations. Echo and tool outputs are caller-facing data. Stderr reports terminal stdio and scope setup failures without paths or request payloads. Blocking pipe I/O still depends on the client. [MCP limits](MCP_SPEC.md)

## Git metadata scope

The launcher selects the authorized workspace explicitly. The one-shot CLI accepts relative paths anchored at its working directory and absolute paths anchored at the filesystem root. MCP requires an absolute path. Selection rejects parent-directory components, empty paths, and symlinks in components. The reader never searches ancestors for a repository. MCP validates the supported Git layout and metadata before reading protocol input. On failure it exits without starting a session. A caller with permission to launch arbitrary commands still controls its own launch arguments.

Inside the selected workspace, the Unix reader uses descriptor-relative `fstatat` with `AT_SYMLINK_NOFOLLOW` and read-only `openat` with `O_NOFOLLOW`, `O_NONBLOCK`, and `O_CLOEXEC`. It verifies type, device and inode after open, refuses cross-device entries and multiply linked metadata files, and bounds all content reads. It compares file size and timestamps around reads to detect ordinary concurrent writes. A regular `.git` redirection file is identified by type and never opened. Unsupported systems fail closed.

No Git subprocess, environment lookup, credential store, network connection, hook, global config, index, or object read is used. The reader examines the bounded local config for repository format and layout keys. Unrelated values such as remote URLs are ignored and excluded from output and diagnostics. The working tree and metadata are left unwritten. Ordinary operating-system atime updates may still occur.

MCP holds the workspace directory descriptor until the session ends. If the workspace is renamed or moved on the same filesystem, the session follows the opened directory. A replacement at the original path cannot redirect the session. Metadata descendants are opened relative to the held workspace on each call. Safe changes inside that workspace, including replacement of its `.git` directory with another supported layout, can be reflected in later results. Moving away metadata can make later results fail. Separate reads do not form an atomic repository snapshot. A concurrent writer or same-device mount can affect later lookups. A racing path replacement can still cause an attempted nonblocking open before its type is rechecked.

The workspace flag authorizes one code path. OS sandbox isolation would independently constrain the whole process. Descriptor checks enforce the reader's access rules while the process retains normal OS permissions and has no hard filesystem I/O deadline. Default MCP and the unscoped execution request cannot reach Git inspection. Non-Unix builds reject MCP workspace setup. [Launcher-scoped architecture](ARCHITECTURE.md#launcher-scoped-git-inspection) · [Workspace-scoped MCP](MCP_SPEC.md)

### Index input and races

Index operations read the fixed `.git/index` name via the descriptor. The bounded reader allocates the initial checked file size and checks for growth or shrinkage and changes in size, timestamps or link count. Index buffers are capped at 8 MiB with one extra byte used to detect growth. A v2 parser limits entries, path bytes, optional extension count and payload sizes. It processes paths only as bytes for validation and counting. It follows no index path, symlink target, gitlink, extension reference or object. SHA-1 verifies the Git trailer against observed bytes. A writer with metadata access can create a different index and its matching checksum.

An atomic replacement can yield a complete old or new file or a structured race error. The reader has no repository-wide snapshot, and filesystem metadata checks can miss some races. In-place modification with a recomputed checksum or a same-device mount remains within the existing workspace trust assumptions. Indexed names, filesystem paths, and raw metadata are absent from both new result schemas and diagnostics. [Limits and behavior](PHASE_5C.md)

## Media file scope

The launcher selects one absolute file. Unix directory traversal and leaf opening use the same no-follow, descriptor-relative implementation as Git. Selection rejects parent traversal and symlink components, and enforces regular-file type, one link and the same device as the opened parent. Ancestry can traverse mounted filesystems, as it can for a launcher-selected Git directory. The file descriptor remains open until the command or session ends. Media requests cannot supply filenames, URLs, or a new scope.

Positioned reads use checked offsets and fixed buffers. No sample, external reference or tag is interpreted as a path or executable instruction. The reader performs no media writes, process creation, or networking. The parser inspects only its documented header profile, so protection and file-reference features in opaque boxes may go undetected.

A rename keeps a session attached to the originally opened inode. Unlinking it or adding another hardlink causes rejection on the next check. The size, device, inode and change and modification timestamps are checked around each scan, and a short read is treated as a possible race. Metadata checks cannot establish an atomic snapshot or rule out concurrent same-file changes. The OS may update atime. The authorized descriptor constrains these reads while Rangkern retains its normal OS permissions. [Media profile](MEDIA_SPEC.md)

## Experimental application IPC

The test-only bridge binds a fresh HMAC-SHA-256 credential to launcher-supplied identity, one capability, a session ID and resource limits. A private inherited bootstrap pipe supplies key and grant to one disposable child, while a preconnected Unix socket pair carries protocol frames. Both peers validate nonce-bound authentication and sequence numbers. Ephemeral private descriptors eliminate named-endpoint lookup in the fixture. The grant can end on deadline, quota, scope invalidation or explicit revocation. [Application bridge contract](APPLICATION_BRIDGE_SPEC.md)

Session authentication establishes possession of the shared key. Publisher identity, trusted deployment and user approval of a particular running application are separate checks. The test assumes an intact launcher, fixture, executable and OS. It provides no proof against malicious same-user code that can alter reviewed scripts, inherit descriptors or inspect process memory. Blender executes with its ordinary OS permissions. The production gate remains blocked, so no public command or MCP session activates the experiment. [Blender lifecycle](BLENDER_CONNECTOR.md) · [Threat model](THREAT_MODEL.md)

## Offline SDK descriptors

The SDK reads one explicitly selected regular descriptor file and caps parsing at 64 KiB, ten JSON levels, 32 capabilities and 32 fields per operation record. The shared manifest reader uses normal OS path resolution and checks the opened file type. It supplies neither a stable snapshot against concurrent edits nor application identity. The validator rejects duplicate keys, unknown fields, unsupported execution requirements and permission combinations that conflict with the declared behavior. Its error reports omit input data and filesystem paths. `sdk describe` echoes validated metadata, including untrusted description text. [SDK limits and schema](SDK_SPEC.md)

Protocol compatibility and structural validity are offline facts. Permission and isolation declarations describe requirements. Only a separate trust and authorization decision can grant execution. Neither SDK command connects to declared applications, resolves remote references, loads libraries or launches processes. Phase 5E-C, Phase 5B-B and Phase 3B remain blocked. [Trust boundaries](THREAT_MODEL.md) · [Conformance](CONFORMANCE.md)

## Offline generator

The generator reuses the bounded SDK reader and schema. Input references remain data. Evidence excerpts do not enter emitted templates, and only validated identifiers enter Rust or Python source. The generated SDK retains declared requirements and receives no execution grant. Project-owned fixture checks parse or compile scaffold syntax without running generated code. [Generator contract](GENERATOR_SPEC.md)

The output boundary is one bounded JSON bundle on stdout. Artifact names are fixed relative labels, and a destination option is rejected before selection or file access. Production host JSON and MCP retain their existing registries. The launcher must authorize any later integration under the existing security gates. [Threat model](THREAT_MODEL.md) · [Generator verification](CONFORMANCE.md)

## Evidence and analysis review

The launcher selects the original evidence and the result as separate files. Preparation includes the explicitly supplied excerpts in its packet. Review rebuilds that packet, verifies its ID, checks citations and enforces the selected capability constraints and SDK requirements. Review and emission omit raw evidence content. Packet integrity provides no provenance, publisher identity or semantic proof. An analysis result cannot authorize actions or register generated tools. [Analysis contract](AI_ANALYSIS_SPEC.md) · [Threat model](THREAT_MODEL.md)

## Functional recipes

Recipe files can select only project-reviewed records. Closed schemas deny runtime directives and changed requirements. Generated source has no process or arbitrary path access. A backend callback must supply authorization, scoped resource selection and lifecycle enforcement independently. The fixture harness checks pinned source before compiling, provides fixed argv and a small environment, and bounds captured output. This temporary environment supplies no OS sandbox or hostile-code containment. The public CLI and MCP still deny connector execution and registration. [Recipe contract](RECIPE_SPEC.md) · [Functional connector contract](FUNCTIONAL_CONNECTOR_SPEC.md)

## Native static registration

The count pilot compiles a generated source artifact pinned by the reviewed inventory. Registry source controls capability exposure. Runtime permission comes from the launcher-selected workspace descriptor, and request arguments cannot supply a path or enroll a binding. The operation shares the native Git reader and its bounds and file identity checks. Static review and a source checksum supply no OS isolation, executable publisher identity or atomic filesystem snapshot. [Native binding](NATIVE_BINDING_SPEC.md) · [Activation assessment](PRODUCTION_ACTIVATION.md)

## Phase 7 performance changes

Borrowed MCP parameters preserve object typing, strict duplicate-key decoding, unknown-field rejection and the explicit empty scoped-argument rule. Response reuse remains session-local and enforces the existing wire ceiling before writing. It keeps at most 16 KiB of capacity after a response. Offline bundle comparison checks every canonical byte and its final newline. The build-time generated source digest guard, resource grants, execution denial and scope checks remain independent of benchmarks and compiler settings. [Profiling and compatibility](OPTIMIZATION_DECISIONS.md)

## Output presentation

Text-only MCP success presentation is a launcher setting applied after the existing scope, policy and typed argument checks. Invocation errors keep both representations. The server retains its request and response limits and existing tool catalogs. Offline reference packets use strict parsing and byte, depth, dictionary and expansion ceilings. References resolve exclusively inside the current file and cannot load resources or register adapters. Digests detect inconsistent bytes and grant no trust. A JSON string containing instructions remains untrusted content through packing and expansion. [Output contract](OUTPUT_OPTIMIZATION.md)

## Planned security boundaries

- Verify application-specific permissions before spawn and fail closed when required controls are unavailable.
- Enforce OS isolation, process-tree cleanup and worker-wide resource controls before enabling adapters that require them.
- Validate and bound adapter schemas and streams. Sanitize diagnostics and redact sensitive fields before returning or logging data.
- Verify package provenance and integrity before offering future registry installation.

## Phase 7G application authorization fixture

A scoped fixture uses a private bootstrap pipe with a deadline, a preconnected Unix stream, mutual HMAC, and an application-owned single-use approval. The authenticated grant binds one operation, resource and optional frame interval. The fixture verifies reviewed code and generated data before launch. Existing production dispatch denies both Blender operations. Monterey signature and peer observations did not establish a trusted loaded connector or human consent. [Application trust model](APPLICATION_TRUST_MODEL.md)

## Phase 7H fixture deployment

The disposable consent driver pins the project module inventory and verifies source digests before copying. Its fixture loader checks and executes the same in-memory source bytes, rejecting path aliasing and preloaded project-module substitutions. The Blender executable, interpreter, initial script and user consent still require independent trust. The fixture adds no public application tool, endpoint or launcher command. [Trust audit](APPLICATION_TRUST_MODEL.md) · [Deployment contract](TRUSTED_DEPLOYMENT.md)

## Offline registry metadata

Compiled native registration, conformance evidence, caller-supplied metadata and runtime grants are separate. Registry verification compares explicit local inputs and returns no production authorizations. Existing adapter execution, application trust and launcher scope gates still apply. [Registry boundary](REGISTRY_SECURITY.md)
