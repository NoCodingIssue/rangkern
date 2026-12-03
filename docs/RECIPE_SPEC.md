# Reviewed implementation recipes

A recipe is a data-only contract for an offline code generation template and a separately implemented backend binding. Phase 6D accepts recipe v1. The CLI reads a launcher-selected file of up to 8 KiB with up to ten JSON container levels. The parsed closed record must exactly match a reviewed entry compiled into the project catalog. JSON formatting and object member order can vary. Unknown fields, duplicate keys, changed values and unknown entries fail closed.

| Record | Meaning |
| --- | --- |
| `recipe_version`, `id`, `revision`, `status` | Format version and fixed catalog identity. The status records implementation availability. |
| `profile`, `application_id`, `application_version` | Required SDK integration profile and exact application version. |
| `capability`, `capability_version`, `behavior` | Exact reviewed operation identity and behavior. |
| `binding`, `scope` | Opaque backend key and resource kind: directory, file, or application session. |
| `arguments`, `decoder`, `result` | The legacy count variants use an empty JSON object input and one bounded integer result. The application record variant pins its typed schema separately. |
| `permissions`, `isolation`, `limits` | Required SDK permissions, isolation controls, deadline, and input, stdout and stderr ceilings. |
| `evidence`, `errors`, `checks` | Required evidence labels, stable failure codes and independent conformance requirements. |

The original external CLI binder checks the SDK descriptor against the recipe. It requires the external CLI profile and adapter transport 1, the pinned application version at both ends of the version range, and exact limits, behavior, permission and isolation lists. The operation must have the listed version, an empty input record and exactly the required integer output field and range. All required evidence labels must occur in the plan's links for that capability. These label checks establish consistency. Use the Phase 6C review workflow and source inspection to verify provenance and semantics.

Two decoding primitives are available. `nul_records` counts NUL-terminated nonempty binary records and permits an empty stream. This preserves record counts for non-UTF-8 byte sequences. `single_tagged_line` accepts exactly one LF-terminated UTF-8 line with a catalog-fixed prefix and suffix and nonempty content free of control characters. It returns one. A missing terminator, malformed record or unexpected line fails closed. Output ceilings and result bounds are checked before returning a count. Raw records and paths are excluded from responses.

The recipe declares an input transformation with zero caller-supplied backend arguments. The project-owned fixture binding constructs fixed application flags and independently selects the scoped resource. No recipe field can carry executable paths, arbitrary argv, environment overrides, shell expressions, endpoints or executable code. A new functional recipe requires a reviewed catalog change, a reviewed binding and independent conformance fixtures. Recipe membership cannot grant trust, permissions or activation. [Connector specification](FUNCTIONAL_CONNECTOR_SPEC.md) · [Reviewed Git recipe](../recipes/git-count-v1.json) · [Reviewed SQLite recipe](../recipes/sqlite-count-v1.json)

## Native in-process variant

Phase 6E adds the optional `native` candidate identity record and `native_count` decoder to recipe v1. The native variant binds one operation to host schema revision 1 and a typed Rust callback. It keeps the same exact-catalog, argument, version, permissions, evidence and result checks. Public registration and scope are reviewed independently. Legacy external CLI recipe bytes and fixture behavior stay unchanged. [Native binding contract](NATIVE_BINDING_SPEC.md)

## Authenticated application record variant

Phase 7G adds a reviewed `application` record, `scope: "session"` and `decoder.kind: "application_record"` to the offline catalog. The `application` record pins the SDK input and output fields and the authenticated session TTL and quota. The recipe binds one Python plan to `authenticated_local_ipc` with application-session revision 1 and an exact effect, permission list and resource ceilings. The generated `connector/operation.json` records the closed operation identity, effect and typed request and result schemas. The optional Python validator currently handles required bounded integers and Booleans. It invokes only a callable supplied by reviewed application code. The recipe cannot name code, launch the application, or approve a session. Legacy bundles retain their bytes. [Reviewed frame recipe](../recipes/blender-frame-v1.json) · [Fixture trust](APPLICATION_TRUST_MODEL.md)
