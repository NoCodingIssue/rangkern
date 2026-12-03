# SDK development

Start with an integration profile and a single bounded operation. Define names and scalar records before implementing the operation. Choose the application's real scope and permission requirements independently of what the client requests. Reuse the existing authorization and transport contracts where appropriate. Metadata can be reviewed and validated without an installed application. [SDK contract](SDK_SPEC.md)

| Location | Purpose |
| --- | --- |
| `schemas/sdk-descriptor-v1.schema.json` | Language-independent descriptor shape |
| `crates/rangkern-core/src/adapter/sdk.rs` | Rust descriptor and typed record validator |
| `sdk/rust/application.rs` | Experimental Rust authenticated client, compiled only by conformance tests |
| `sdk/python/application_transport.py` | Optional standard-library application peer, with no Blender import |
| `sdk/conformance/session-v1.json` | Shared request and denial vectors |
| `sdk/examples/` | Reviewed JSON descriptors, synthetic document peer and generator planning example |
| `connectors/blender/` | Application-specific read-only scene handler and disposable verification setup |

## Example from a different application category

The document descriptor defines two operations over fixed dummy text. `document.info` takes `{}` and returns character and line counts. `document.statistics` takes `{"include_blank_lines":false}` and returns `{"words":4,"lines":2}`. A session granted `document.info` receives an authenticated `unauthorized_capability` rejection for `document.statistics`, even though both appear in offline discovery. [Document descriptor](../sdk/examples/document.json)

The Python fixture receives an already connected socket and private bootstrap through inherited test descriptors. Its handlers use a constant in-memory document. It opens no document or office application and exposes no network endpoint. The test launcher grants each operation separately and the Rust conformance host validates both the typed response and the SDK record constraints. [Document peer](../sdk/examples/document_service.py) · [Reproduction](CONFORMANCE.md)

An inventory watcher could use the same workflow without assuming multimedia concepts. For example, describe an `inventory.count` read-only operation over a launcher-approved snapshot, return a bounded integer record and install only a reviewed fixed handler in the inventory application. Choose its session or library integration independently and require structured errors for stale data. The descriptor is review evidence. A separate activation decision still needs publisher and running-peer identity, user authorization, trusted deployment and the controls from the relevant threat model. [Security](SECURITY.md)
