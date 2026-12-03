# Rangkern integration lifecycle v1

This lifecycle is a review vocabulary for native, executable, IPC, API, library, MCP and future GUI integrations. It leaves SDK v1, evidence v1, authored plan v2, recipe v1 and bundle v1 unchanged. Advancement requires evidence from the component authorized to decide that state.

| State | Required evidence or decision |
| --- | --- |
| Evidence collected | Launcher-selected source excerpts and source identifiers. Packet digests record content integrity. |
| Analysis proposed | A separate result cites the packet and marks uncertainty. |
| Plan validated | Local validation checks evidence references, data types, resources and declared requirements. |
| Recipe bound | Exact reviewed catalog match for the implementation profile and capability contract. |
| Artifacts generated | Deterministic bytes with an exact artifact inventory. |
| Bundle verified | Independent regeneration or comparison verifies artifact identity and consistency. |
| Source reviewed | A reviewer approves exact implementation, binding and test sources under the profile's threat model. |
| Compiled | The ordinary toolchain compiles reviewed bytes. |
| Functionally tested | Controlled execution checks a known case and structured failures. |
| Conformance verified | Independent outcomes and security boundary tests meet the stated requirements. |
| Explicitly registered | A project-controlled static registration or separately approved deployment policy names the reviewed operation. |
| Launcher authorized | The trusted launcher supplies the resource scope and any required grants. |
| Production enabled | The applicable runtime allowlist and resource checks admit the invocation. |
| Revoked or disabled | Exit drops the scope and revokes the session. Removing static registration in a reviewed build disables the operation for future deployments. |

Review, compilation and conformance may be repeated on pre-production candidates. The order above describes the decisions required for production. Bundles, descriptors, recipes and analysis results cannot grant or attest to trusted lifecycle states. Offline verification never changes production authorization. A source digest binds bytes to a reviewed inventory. Publisher identity, approval of the deployment and launcher authorization need their own evidence. [Native binding contract](NATIVE_BINDING_SPEC.md) · [Activation assessment](PRODUCTION_ACTIVATION.md)

## Developer checklist

1. Select relevant evidence and record known scope constraints. Retain citations and unresolved questions.
2. Check the typed input, output, errors, permissions and declared resource limits against the SDK.
3. Select a reviewed recipe, or send a reviewed catalog and backend change through source review. Regenerate and verify the entire bundle.
4. Independently compare successful outputs and verify denial, malformed input, resource limits, cleanup and scope retention as applicable.
5. Approve any static registration as a separate source change. Verify the reviewed source inventory and compile through the ordinary workspace.
6. Select scope at launch and verify exact production entry points. Record deployment requirements and how the grant ends.

The SQLite CLI fixture reaches tested conformance for its scoped test operation. It still requires executable provenance, isolation and a safe launch handoff for production. The experimental document and Blender peers demonstrate the local IPC contract and consent-related design work. Trusted app identity and production bootstrap remain open. [Blocked application examples](PRODUCTION_ACTIVATION.md) · [Verification walkthrough](GENERATOR_DEVELOPMENT.md#evidence-to-production-native-pilot)

## Application-owned fixture track

The Blender frame recipe adds independently checked request and result conformance through generated typed data. The test driver verifies reviewed source digests and uses a private copy. Fixture conformance advances the tested implementation state only. Production registration requires a verified running peer and connector-loading chain, application-side approval, a revocable grant and application-specific scope enforcement. [Application trust](APPLICATION_TRUST_MODEL.md) · [Consent and grant](SESSION_AUTHORIZATION.md)
