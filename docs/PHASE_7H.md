# Phase 7H · Trusted deployment and human authorization

The local Phase 7G baseline was verified. The retained release is **1,712,384 bytes**, SHA-256 `ac446d49c7e9dfa9df9154be621f33f6a5b3f3c70523a102b6089b89db420d4d`. It agrees with the paired Phase 7G measurement. The terminal's 1,712,888-byte observation preceded the retained final build. Phase 7H rebuilds to the same bytes, with Fat LTO and the same linked libraries and dependencies.

## Installed artifact audit

```sh
codesign --verify --strict --verbose=4 /Applications/Blender.app
codesign -d --verbose=4 /Applications/Blender.app
spctl --assess --type execute --verbose=4 /Applications/Blender.app
codesign --verify --deep --strict --verbose=4 /Applications/Blender.app
codesign --verify --strict --verbose=4 /Applications/Blender.app/Contents/MacOS/Blender
```

Strict and Gatekeeper checks exited 1 with `/Applications/Blender.app: a sealed resource is missing or invalid`. Strict and deep strict reported exactly 574 `file added:` entries, all `.pyc` files under Python `__pycache__` directories. The direct executable check reported the same additions and failure for its path. The diagnostics contained zero `file missing:` and zero `file modified:` entries, and no separate nested signing failure. Deep verification stopped at the seal error, so nested signature validity remains unresolved. The evidence identifies additional resources and gives no attribution for their creation. It does not establish malicious modification.

Signature display exited 0 and reported `org.blenderfoundation.blender`, x86_64, hardened runtime, Developer ID Application: Stichting Blender Foundation and team `68UA947AUU`. The quarantine attribute is present. The failed seal and Gatekeeper checks prevent accepting this installed artifact. The audit left the bundle and security settings in place. [Clean reference procedure](TRUSTED_DEPLOYMENT.md#clean-reference-if-separately-approved)

## Trust-chain and activation matrix

| Gate or control | Result | Evidence or remaining condition |
| --- | --- | --- |
| 7H-A · Integrity and provenance audit | **PASS** | Reproducible seal, signature metadata, Gatekeeper and official distribution metadata findings |
| Running-peer primitive | **Verified on a controlled process** | Socket PID and audit token updated after the inherited peer performed I/O. Security.framework accepted the exact Apple `com.apple.cat` requirement and rejected an alternate identity with `-67050` |
| Project dependency integrity | **Fixture verified** | Read and check fixed source bytes before load. Runtime tests reject substituted project connector and dependency contents, aliasing and preloaded modules |
| 7H-B · Trusted bootstrap and running identity | **BLOCKED** | Clean approved Blender artifact, trusted initial script and interpreter, and a verified same-user-safe connector handoff or equivalent deployment integrity remain unresolved |
| 7H-C · Actual human authorization | **PASS within verified fixture scope** | A person rejected one disposable session, then approved and revoked a fresh one. The driver verified the authenticated reply, subsequent denial and cleanup |
| 7H-D · Read-only production activation | **BLOCKED** | Requires complete original Phase 5E-C evidence including the trusted running connector and actual user approval before public registration |
| 7H-E · Mutation production activation | **BLOCKED** | Requires read-only production activation and separately verified mutation consent and scene safety |
| 5E-C, 5B-B, 3B | **BLOCKED** | Original application and executable prerequisites continue to apply |

Both MCP catalogs and result profiles retain existing behavior. There is no new CLI or MCP application session. Conditional Blender Codex protocol testing is gated. Zero model turns were used. [Independent verification](CONFORMANCE.md#trusted-deployment-and-manual-consent)

## Manual acceptance checkpoint

Use the existing Blender installation only for this disposable test. Keep your normal Blender projects out of the fixture. The test launches a separate factory-started window, uses private temporary settings, and leaves the production interface disabled. It may create Blender's own quit recovery file inside the temporary directory, which the fixture removes during cleanup. Run the commands from the checkout in a visible macOS desktop session. The expectation variable belongs to the test driver and never chooses a decision in Blender.

1. Verify rejection first.

   ```sh
   AF_MANUAL_CONSENT=reject cargo test -p rangkern-core --test application_bridge blender::manual_read_only_consent -- --ignored --exact --nocapture
   ```

   In the disposable window, hover over the 3D Viewport, press `N`, and select the **Rangkern** sidebar tab. Widen it if any terms are clipped. Within 90 seconds, check the app and factory scene, capability `blender.scene.info`, read-only access, no frame interval, the 40-second lifetime, and the four-request quota. Click **Reject Session**. The terminal should report `Rejected without bootstrap or operation.` The window exits.

2. Verify approval and revocation in a fresh window.

   ```sh
   AF_MANUAL_CONSENT=approve cargo test -p rangkern-core --test application_bridge blender::manual_read_only_consent -- --ignored --exact --nocapture
   ```

   Open the same panel and check the same terms. Click **Approve Read-only Session**. Wait for the terminal to report `Scene info verified.` Then click **Revoke Access** in the panel within the same 40-second grant. The terminal should report `Verified the grant, scene info, application-side revocation and cleanup.` The driver authenticates and independently verifies the scene reply. It checks that the next request fails after revocation.

The operator is the human test participant. A no-click run expires at its deadline. Automated calls to Blender operators or buttons cannot demonstrate human consent. If either run fails, keep the failure and report the step; an independent rerun is a separate observation. No mutation approval or test is part of this checkpoint. [Consent model](SESSION_AUTHORIZATION.md)

Phase 8 documentation and distribution design can build on the deployment contract. The recommended release scope is the existing registered native and offline capabilities, subject to a separate release decision. Broad application control and adapter activation stay gated. [Deployment profiles](TRUSTED_DEPLOYMENT.md)

## QA and affected performance

Full Cargo formatting, check, Clippy with warnings denied, tests and release build passed. The workspace recorded **169 passed, 0 failed, 23 ignored**. The two new opt-ins are the no-click GUI smoke and the human acceptance driver. The GUI smoke passed for both absent and premature clients. The affected scoped Blender background fixture passed its legacy operations and lifecycle checks. Both manual cases passed separately with the recorded retries below. Independent release verification passed for the native tools, SDK, both generators, assisted analysis, functional fixtures, native source guard, both MCP revisions and output optimization. The generated timeline binding remained exactly 491 bytes and passed canonical regeneration. The normalized bundle-failure diagnostics matched before and after the fixture runs.

| Observation | Result |
| --- | ---: |
| Warm CLI startup median / p95, retained versus rebuilt | 4.789 / 5.915 ms versus 4.833 / 6.378 ms |
| CLI peak RSS, retained versus rebuilt | 1,040 / 1,032 KiB |
| Pipe bootstrap read and close median / p95 | 21.671 / 29.260 µs |
| Synthetic consent transition median / p95 | 0.525 / 0.565 µs approval, 0.405 / 0.444 µs revoke |
| Disposable GUI launch to pending panel | 2.241–2.250 s |
| Pending GUI disconnect or premature input through process exit | 3.146–3.167 s |
| Background Blender read-only handshake and median RTT | 15.172 ms and 6.430 ms |
| Background scoped connector revoke through cleanup | 100.693 ms |

CLI timings used 5 warmups and 30 interleaved samples per arm. The binaries are identical, so the timing and RSS differences are sampling variation. The boot microbenchmark starts with data and EOF already in the pipe. Synthetic consent times exclude application activation and human decision time. GUI cleanup includes Blender startup scheduling and quit. The successful manual run measured consent handling, authentication and read latency. It exercised explicit revocation without timing the human decision. The clean-reference DMG was never mounted or installed. [Raw startup samples](../benchmarks/results/phase7h-startup.json)

## Manual checkpoint execution log

The first rejection attempt opened the disposable Blender window. The driver did not receive a human decision. It ended after 92.91 seconds with an unexpected-event panic while waiting for `AF_DECISION`. That version of the driver did not report the terminal state. This attempt provides no evidence of a human rejection or approval.

The driver now distinguishes a terminal event before approval, checks that the untouched channel reached EOF, waits for Blender to exit, and verifies removal of its temporary directory. The same cleanup check runs after an explicit rejection or verified post-revocation denial. The approval window, grant lifetime, quota, read-only scope and app-side controls are unchanged.

| Manual attempt | Observation |
| --- | --- |
| Reject retry 1 | The driver reached shutdown after 47.84 seconds, but macOS returned `EINVAL` while setting a read timeout on the socket. No successful rejection verification was recorded. The driver now reaps the child, checks removal of its temporary directory and reads EOF from the nonblocking socket. |
| Reject retry 2 | The human clicked **Reject Session**. Blender reported explicit rejection. The driver sent neither bootstrap nor operation, verified EOF, and confirmed clean exit and directory removal. The run passed in 47.33 seconds. |
| Approve attempt 1 | The human approved, and the authenticated `blender.scene.info` reply matched the independent scene snapshot. The app then reported `session_closed` before the driver observed explicit revocation. The fixture was cleaned up. This run did not pass the revocation check. |
| Approve retry | The human approved a fresh read-only grant and explicitly clicked **Revoke Access** after the authenticated scene read. The typed reply matched the independent snapshot. The next scene read returned `Failure::Disconnected`. Blender exited successfully and its temporary directory was removed. The run passed in 36.74 seconds. |

The successful grant authorized only `blender.scene.info` on the disposable scene, with 40 seconds and four requests. The final operator run measured 1.917 ms consent handling, 16.159 ms authentication and 6.891 ms for the scene read. The separate background Blender expiry test let a 400 ms authenticated grant lapse and verified `Failure::Expired` on the next call. The independent Rust expiry and socket-disconnect test passed. These expiry checks are separate from the human revocation result.

The installed Python cache inventory was unchanged across the manual runs. Strict code-signing verification still reported 574 additional resources and the quarantine attribute remained present. Production trust requirements and tool catalogs remain unchanged. No reference bundle was installed. [Deployment contract](TRUSTED_DEPLOYMENT.md)
