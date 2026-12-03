# Production activation assessment

Phase 6E registers one reviewed native read operation. External execution and experimental application sessions stay disabled. Each profile needs an independently reviewed threat model and enforcement suited to its authority.

| Profile | Satisfied evidence | Remaining activation requirements |
| --- | --- | --- |
| Native Rust | Static checked source, typed generated operation, bounded parser, immutable launcher descriptor, both MCP revisions, independent oracle and protocol tests | Any next operation requires its own scope, data and conformance review. Runtime process privileges and non-atomic metadata changes remain part of the deployment model. |
| Application-owned IPC and APIs · Gate 5E-C | Experimental authenticated Blender and synthetic document tests with bounded messages and lifecycle checks in controlled environments | Trusted bootstrap to the intended running instance, publisher and peer identity, user consent, revocable scoped grants, effective cancellation and data constraints. Other application APIs need their own equivalent controls. |
| Trusted external executables · Gate 5B-B | Fixed reviewed arguments, bounded pipes, cleared environment and direct-child cleanup in disposable Git and SQLite tests. Monterey App Sandbox fixture evidence remains scoped to that experiment. | Executable and dependency provenance, safe launch handoff, actual filesystem and network policy, resource enforcement, race handling and complete lifecycle requirements. |
| Third-party adapters · Gate 3B | Offline manifest and policy evaluation and controlled fixture tests | Enforced isolation and complete runtime policy for untrusted executables, independent verification, safe registration and deployment controls. |
| Native libraries, existing MCP clients and GUI automation | Offline profile metadata and scaffold generation | Profile-specific trust and enforcement. None is production enabled through this lifecycle. |

In Phase 6D the oversized Apple Git 2.37.1 stdout test encountered Monterey process-group signaling denial with `EPERM`. The supervisor sent a signal to the direct child and reaped it, recording `leader_signaled`. Controlled sleeping children demonstrated group signaling separately. Direct-child cleanup supplies no evidence of complete descendant containment for the Git launcher. Containment remains unverified in the current deployment, so the existing execution gates remain blocked. [Functional connector conformance](CONFORMANCE.md#functional-connector-conformance) · [Monterey execution assessment](TRUSTED_EXECUTION.md)

A later application-control pilot could use an authenticated, explicitly approved Blender session to set a single timeline frame on a launcher-selected disposable scene. Limit authority to that scene and an approved frame interval, require a revocable grant and verified peer bootstrap, and evaluate main-thread dispatch, expiry, cancellation and user consent. Treat script evaluation, rendering, external assets, file writes and other scene changes as outside the operation. Assess that proposed app-owned path under Gate 5E-C before registering it. [Experimental Blender connector](BLENDER_CONNECTOR.md) · [Application bridge contract](APPLICATION_BRIDGE_SPEC.md)

## Phase 7G result

The disposable Blender pilot adds independent playhead operation and scope conformance plus reusable approval enforcement. Production read-only and mutation remain blocked. The Monterey bundle failed strict signature verification. Running connector identity, same-user bootstrap integrity and actual user authorization remain unverified. A narrower next step is to verify a trusted application-owned loading and peer-attestation path on a clean installation, then demonstrate visible consent and revocation in a separate approved session. [Phase 7G](PHASE_7G.md) · [Application trust chain](APPLICATION_TRUST_MODEL.md)

## Phase 7H result

The installed bundle seal failure persists. The audit-token probe demonstrates an Apple signed process check on Monterey, and the disposable Blender panel passed human rejection, approval and revocation. The full Blender running-code and loading chain remains unverified. Production read-only and mutation stay blocked. Keep the supported scope to already registered native and offline functionality until separately approved trust and consent evidence is available. [Trusted deployment](TRUSTED_DEPLOYMENT.md) · [Blocker matrix](PHASE_7H.md)
