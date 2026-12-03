# Local trust and permissions

Phase 3 requires a trusted policy for the controlled fixture pipeline. The public CLI offers status and manifest inspection with default denial. It does not load local policy, enroll artifacts, launch adapters, or persist audit records.

## Trusted policy v1

The internal parser accepts at most 16 KiB of UTF-8 JSON with eight container levels. Required fields are `schema_version` (1), `adapter_id`, `adapter_version`, `manifest_sha256`, `artifact`, `executable_sha256`, and `grants`. Hashes are exactly 64 lowercase hexadecimal digits. `manifest_sha256` covers the original file bytes, including whitespace. `artifact` is a relative path under a root independently selected by trusted host code. Components allow ASCII letters, digits, periods, underscores and hyphens. Empty components, traversal, absolute references and symlinks fail validation or verification.

A grant requires an exact `capability` ID, `permissions` array, `limits` object, and boolean `require_os_sandbox`. Unknown fields, duplicate keys, duplicate grants or permissions, invalid limits, wildcard IDs and unknown permissions are rejected. An empty grant list denies every capability.

| Typed permission | Manifest v1 declaration |
| --- | --- |
| `filesystem.read` | `filesystem_read` |
| `filesystem.write` | `filesystem_write` |
| `process.execute` | `subprocess` |
| `network.access` | `network` |
| `environment.read` | Reserved in policy. Manifest v1 has no matching declaration. |
| `application.control` | Reserved in policy. Manifest v1 has no matching declaration. |

Authorization requires a read-only capability in the exact trusted manifest and a grant for that exact ID. Every declared permission needs a grant. A request cannot introduce a permission absent from the manifest. Capability IDs scope all grants. Filesystem path and network endpoint scopes are deferred until they can be enforced. Effective timeout, stdin, stdout and stderr ceilings are the component-wise minimum of the manifest and trusted grant. Requests may narrow them. A request above any ceiling fails before spawn.

## Decision states and enforcement

- **Valid** means the manifest parsed and passed schema and namespace checks.
- **Compatible** means the platform and protocol can be resolved. The controlled pipeline checks the specific requested version.
- **Trusted** means local ID/version bindings and both digests matched. It makes no statement about publisher identity or code safety.
- **Authorized** means the exact capability, permissions and budgets satisfy policy.
- **Executable** means the controlled fixture is eligible for launch after the enforcement check. It does not guarantee process startup or successful execution. Public inspection always reports false.

Any declared permission or sandbox requirement needs OS enforcement and is rejected because Rangkern has no verified sandbox backend. The cooperative reference case uses an empty permission set and an explicit test policy. Host-side stream limits and the wall deadline are enforced by the existing executor. Filesystem, network, CPU, memory and process creation restrictions remain unavailable. [Threat model](THREAT_MODEL.md)

Security decisions carry a fixed code, validated capability ID where resolved, the five states, and effective limits where available. They omit request IDs, paths, policy contents, arguments, environment values and output streams. Decision records are returned in memory to the controlled pipeline or in public read-only inspection JSON.
