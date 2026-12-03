# Phase 7G · Authorized application control pilot

The verified Phase 7D–7F baseline is the retained local checkpoint. Its 1,674,472-byte release matched SHA-256 `d3da809a4b44b46e661965c4fd3400d769624c2fc79f76fa34a1d1a55e4bb4b7`. The baseline commit preserves the prior benchmark and release verification harnesses.

## Audit and implementation

The Phase 5E/5F bridge already separated transport from operations. The Rust and Python frame formats, HMAC transcript, nonce and sequence correlation, authenticated rejection, deadlines and quotas are reusable. The original private pipe relied on its fixture writer completing it. Phase 7G bounds the entire read and closes the pipe. Approval and scoped grants are new. Legacy single-operation fixture grants remain compatible. The document fixture verifies the same policy outside Blender. [Bridge contract](APPLICATION_BRIDGE_SPEC.md) · [Session policy](SESSION_AUTHORIZATION.md)

The checked-in `timeline.binding.json` is the exact generated `connector/operation.json` used to check typed inputs and results inside Blender. `tests/verify_application_pilot.py` reproduces evidence preparation and review, recipe binding, deterministic emission and canonical verification. The compiled test driver verifies reviewed source and artifact digests, then launches the verified temporary copy. `blender.scene.info` returns only its original bounded report. `blender.timeline.frame.set` rejects unsuited scenes and requires a separate grant. In the disposable frame fixture, 7 → 120 changes the frame, 120 → 120 returns `changed: false`, and 121 is rejected. [Recipe contract](RECIPE_SPEC.md) · [Blender profile](BLENDER_CONNECTOR.md)

## Production authorization

The inspected Blender signature lists the expected publisher, but the bundle fails strict validation. Unix UID/GID, socket creator PID and an audit token were retrieved locally. Their availability does not prove the running application executes the reviewed Python connector. The fixture bootstrap does not resist hostile same-user code. Scoped simulation exercised the approval and revoke state machine. Actual human approval and production peer identity remain unverified. Application consent and OS isolation remain separate. No Blender scope, host capability or MCP tool was registered. Protocol-level Codex integration was outside the blocked pilot. [Trust evidence and remaining chain](APPLICATION_TRUST_MODEL.md)

## Independent verification and gates

| Gate | Result |
| --- | --- |
| 7G-A · Universal session authorization | PASS within the controlled fixture scope |
| 7G-B · Real application conformance | PASS in disposable Blender 3.6.23 / Python 3.10 background and interactive fixtures |
| 7G-C · Read-only production activation | BLOCKED on trusted running-peer and connector loading, strict artifact validation, and actual user consent |
| 7G-D · Mutation production activation | BLOCKED. Read-only prerequisites and separate independently verified mutation consent are required |
| 5E-C, 5B-B, 3B | BLOCKED |

The scoped test verifies authentication, a one-use approval, replay and scope substitution rejection, strict inputs and results, timeout behavior, app disconnect, revocation, scene replacement and file-load invalidation. An independent probe verifies that a queued authenticated request remains unexecuted after local stop. An already executing bpy operation might complete after a timeout. Full process descendant containment remains unverified for the unrelated external executable path.

Phase 8 registry and distribution work remains a separate decision. Production application-control claims still require a clean verified artifact, a trusted running-peer and connector-loading chain, and an independent human consent and revocation test. [Activation prerequisites](PRODUCTION_ACTIVATION.md)

The final release digest is `ac446d49c7e9dfa9df9154be621f33f6a5b3f3c70523a102b6089b89db420d4d`. Full Cargo formatting, check, Clippy with warnings denied, tests and release build passed. The workspace suite has 169 passed, zero failed and 21 ignored. The three new opt-in entries run installed Blender in background or GUI mode and the scoped Python document reference. The other 18 previously ignored entries retain their existing requirements. [Verification commands](CONFORMANCE.md#scoped-application-pilot)

Independent release checks covered Git, MP4, SDK, deterministic and AI-assisted generation, functional Git and SQLite fixtures, native source tamper and stale-inventory rejection, and both MCP revisions and output profiles. The frame workflow produced 13 artifacts totaling 10,244 bytes, including the 491-byte typed binding. The bundle explicitly declines production authorization. [Output and native benchmarks](PERFORMANCE.md#phase-7g--session-pilot-measurement)

## Background and interactive observations

The first background development run rejected the factory scene because Blender had instantiated a sequencer. The fixture was corrected to remove it. A later load case saved a copy in the temporary tree so the authorized scene could remain unsaved before exercising the load hook. The final background run passed both operations, revocation with queued work, unsafe scene rejection, real file-load and scene substitution, and the deliberately injected handshake timeout.

An initial GUI series passed the operation checks in all three attempts. A later run's file observer failed in three attempts because it compared across the application's normal quit recovery write. The final run checked files before stop and allowed only Blender's `quit.blend` in its private temporary root after quit. All three attempts then passed both operations, for six completed first handshakes and zero handshake timeouts in that series. The recovery file was removed with the fixture directory. Neither handler created a file during operation. The historical Phase 5F handshake timeout remains part of the record. [Timing and RSS](PERFORMANCE.md#disposable-blender-3623-observations)

All six affected opt-in conformance tests passed separately, covering both scoped Blender modes, both legacy Blender modes, and both document reference modes. Five historical release generation paths also matched the retained baseline byte for byte. The installed Blender Python bytecode file inventory was unchanged after the tests.
