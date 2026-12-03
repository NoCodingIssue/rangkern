# SDK conformance

The conformance suite works with reviewed fixtures only. Offline metadata inspection never executes an adapter. The reference application tests explicitly launch their reviewed fixture programs when requested. Python and Blender are optional test prerequisites and are outside the shipping runtime.

```sh
cargo test -p rangkern-core --test sdk_descriptor
cargo test -p rangkern-core --test application_bridge
cargo build --release --workspace
python3 -B tests/verify_sdk.py
python3 -B tests/verify_native.py
rtk bypass cargo test --release -p rangkern-core --test application_bridge document::document_conformance -- --exact --ignored --nocapture
```

The SDK tests cover valid descriptors and offline discovery, all seven profiles, revision mismatch, duplicate keys and capabilities, reserved namespaces, incompatible profile and session combinations, unknown fields, typed records, permission conflicts, byte limits and nesting. `verify_sdk.py` separately checks the public release format and authority denials with temporary files. `verify_native.py` verifies the existing host routes and both MCP revisions, including absence of SDK and connector tools from all three catalog modes.

The independent Rust socket peer checks authenticated framing, grants, wrong credentials, replay, typed replies, expiry, revocation, resource quotas, malformed and oversized payloads, partial frames, correlation and deadlines. The document peer checks both operations, the boolean option, separation of grants, authenticated structured errors and actual wire replies. It and Blender both load the same generic peer and exercise the same [session vectors](../sdk/conformance/session-v1.json). The vectors use `selected` for the approved capability and `ungranted` for a denied one. Terminal cases express raw malformed request bytes encoded as JSON strings. Each terminal case uses a fresh disposable session.

The Blender background and interactive checks retain their opt-in reproduction commands. Record the fixture version, descriptor digest, transport version and observations as independent evidence when preparing a future deployment. A passing conformance check is scoped to the observed fixture and contributes no deployment permission. [Blender verification](BLENDER_CONNECTOR.md) · [SDK development](SDK_DEVELOPMENT.md)

## Generator conformance

```sh
cargo test -p rangkern-core --test generator
cargo build --release --workspace
python3 -B tests/verify_generator.py
```

The independent release verifier compares emitted SDK, IR, CLI and MCP schemas across four synthetic categories. It checks the artifact inventory, production denials, evidence redaction and byte equality when the same input is selected under a different filename and working directory. It parses Python syntax and compiles metadata for reviewed Rust fixture scaffolds. The verifier neither imports nor executes generated connector code. Each draft includes `tests/conformance.json` with required type, grant, permission, isolation and resource checks for a future real handler. [Fixture inputs](../examples/generator) · [Generator workflow](GENERATOR_DEVELOPMENT.md)

## Analysis workflow conformance

```sh
cargo test -p rangkern-core --test analysis_workflow
python3 -B tests/verify_analysis.py
python3 -B tests/verify_analysis.py --local-oracles
```

The independent release verifier recomputes packet and excerpt digests, checks duplicate elimination, reviews the saved Git and SQLite results, validates both generated bundles, and checks stale results, reference ranges, disclosure and authority denials. The optional Monterey mode reproduces the observed Git and SQLite records in disposable fixtures and checks their recorded tool versions. The existing release protocol harness verifies MCP rejection of the new routes and generated tool names. [Analysis fixture provenance](RELEASE_PROVENANCE.md#evidence-and-generated-source)

## Functional connector conformance

```sh
cargo test -p rangkern-core --test functional_generation
python3 -B tests/verify_functional.py
```

The verifier checks catalog compatibility, inventory, SDK/IR/CLI/MCP schema correspondence, canonical regeneration and generated source digests. It compiles two pinned Rust sources and tests valid calls, malformed requests and output, missing scope, timeouts, errors, stdout and stderr caps, environment scrubbing and cleanup. It checks actual results with independent oracles. A passing schema check establishes only metadata validity. A passing functional fixture additionally demonstrates the expected operation and scoped cleanup in the tested environment. The harness uses private serial pipes with one request in flight. It has no public session or arbitrary bundle execution mode. [Functional connector contract](FUNCTIONAL_CONNECTOR_SPEC.md)

## Generated native production conformance

```sh
cargo build --release --workspace
python3 -B tests/verify_native_pilot.py --build-guard --codex
```

The harness regenerates the native bundle from evidence, compares the source and digest inventory, and checks the compiled guard in a private copy. It tests production CLI and both MCP revisions against temporary Git fixtures, including corrupted, missing, oversized, unsupported and replaced metadata. macOS interposer canaries verify the selected process-creation and socket entry points are blocked while both tested production paths succeed. This is targeted instrumentation. The optional Codex run uses a private home and wire relay, with zero model turns. [Native pilot reproduction](GENERATOR_DEVELOPMENT.md#evidence-to-production-native-pilot)

## Scoped application pilot

Run independent checks with the release binary and opt in to installed Blender verification using the controlled fixtures. The test driver verifies source digests and uses a fresh temporary instance. The interactive command opens disposable GUI instances. No test interacts with a user's open scene or automates approval UI.

```sh
python3 -B tests/verify_application_pilot.py
cargo test -p rangkern-core --test application_bridge document::scoped_document_conformance -- --ignored --exact
cargo test -p rangkern-core --test application_bridge blender::authorized_pilot_background -- --ignored --exact --nocapture
cargo test -p rangkern-core --test application_bridge blender::authorized_pilot_interactive -- --ignored --exact --nocapture
```

The independent Python checks regenerate a verified canonical bundle and compare the binding bytes used by Blender. They test approval replay, swapped scope, access, limits, bootstrap framing and timeout, recipe or artifact substitution, typed result rejection, and production denial. The Rust/Python transport vectors remain in use. [Phase 7G scope and results](PHASE_7G.md)

## Trusted deployment and manual consent

```sh
python3 -IB tests/verify_trusted_deployment.py
cargo test -p rangkern-core --test application_bridge blender::consent_panel_stays_inactive -- --ignored --exact --nocapture
```

The first command uses disposable files and a controlled Apple signed process for module substitution, consent state and dynamic peer verification. The second opens a disposable Blender window and tests pending-state client loss and premature data. Neither command clicks any UI control. The manual acceptance test has a separate expected decision guard and requires a person. [Exact user steps](PHASE_7H.md#manual-acceptance-checkpoint)

## Offline registry

```sh
python3 -B tests/verify_registry.py
```

The independent verifier compares bundled descriptor metadata and SHA-256 inventories with the source fixtures, compares native descriptions with actual scoped discovery in both MCP revisions, and tests false claims, invalid catalog shapes, path controls, version conflicts, canonical regeneration and production execution denial. Native and generation release regressions remain separate. [Registry security](REGISTRY_SECURITY.md)
