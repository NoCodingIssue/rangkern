# Phase 6 generator design

Phase 5F introduced the SDK descriptor and a version 1 planning example. Phase 6A–6B keeps both formats and adds a v2 authored input envelope and validated IR. The descriptor carries the application identity and version range, capabilities, typed input and result schemas, permissions, resources and session requirements. The v1 companion retains proposed transport selection, unsupported features, handler obligations and vector references. The v2 IR records how each operation relates to evidence and what review remains. [Phase 5F plan](../sdk/examples/document.plan.json) · [Generator contract](GENERATOR_SPEC.md)

| Stage | Implementation |
| --- | --- |
| Evidence intake | The launcher selects a bounded JSON file and can supply an SDK file alongside a v1 plan. Inline evidence carries an explicit kind and label. |
| Candidate extraction | The analyzer extracts command names from one supported help pattern and accepts explicit operation-to-evidence links. Other prose and source remain unresolved. |
| IR and semantic validation | Strict document types, SDK validation, namespace checks and evidence links produce a normalized versioned review record. |
| Permission and compatibility analysis | The plan distinguishes declared requirements and recognized revisions from independent source, deployment and isolation verification. |
| Artifact planning and emission | Fixed filenames and Rust and Python templates project typed records into review-only definitions, stubs, conformance requirements and documentation. |
| Artifact validation and review | The emitter reparses JSON, validates the SDK, checks paths and inventory, and returns a review report. Independent fixtures test equivalence, syntax and deterministic output. |

The analysis module never executes evidence. Emission consumes validated IR and uses only checked tokens in source templates. CLI and MCP definitions remain data. Actual handlers, trusted endpoint and artifact selection, security controls, and registry integration would require separately approved work. The generator is called only from the offline developer command. Agent clients can prepare and revise input using the same local workflow. [Developer workflow](GENERATOR_DEVELOPMENT.md) · [Security](SECURITY.md)

Phase 6C adds a preparation and review path before authored v2 plan validation. The packet carries deduplicated evidence, stable references and launcher constraints. An external person or agent returns a structured proposal. The local validator checks it against the rebuilt packet. It can return a draft plan and retains analysis-specific notes in the review response. The emitter and authorization boundaries stay separate from reasoning. [Portable agent workflow](AI_AGENT_WORKFLOW.md)

Phase 6D inserts an optional catalog match after plan validation. The emitter uses the matched recipe to select a bounded decoder and fixed invocation token. The reusable source template delegates execution to a callback. Only the independent fixture harness binds those tokens to approved application invocations. The offline verifier compares canonical bytes without touching the backend. [Recipe contract](RECIPE_SPEC.md) · [Connector specification](FUNCTIONAL_CONNECTOR_SPEC.md)
