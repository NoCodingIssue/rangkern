# Rangkern MCP stdio profile

`rangkern mcp serve` runs as a local client-launched process. It reads and writes newline-delimited UTF-8 JSON-RPC 2.0. Both revisions share the same session registry and dispatch. The server advertises only the `tools` capability.

| Revision | Startup | Supported request methods |
| --- | --- | --- |
| `2025-11-25` | Client sends `initialize`, accepts the returned revision, and sends `notifications/initialized` | `initialize`, `ping`, `tools/list`, `tools/call` |
| `2026-07-28` | Each request supplies version and client capabilities in `params._meta`. Discovery is optional for callers. | `server/discover`, `tools/list`, `tools/call` |

Classic negotiation returns `2025-11-25`, including when the client offers another classic revision. A client that cannot accept that proposal should disconnect. Classic ping works before and after initialization and returns an empty object. Tools require the initialized notification. Modern success results use `resultType: "complete"` and include server identity in result metadata. Optional client identity never grants authority. Modern ping returns method not found because the revision removed it. [Classic lifecycle](https://modelcontextprotocol.io/specification/2025-11-25/basic/lifecycle) · [Modern versioning](https://modelcontextprotocol.io/specification/2026-07-28/basic/versioning) · [Discovery](https://modelcontextprotocol.io/specification/2026-07-28/server/discover) · [SDK migration notes](https://ts.sdk.modelcontextprotocol.io/v2/migration/support-2026-07-28)

This profile has a single tools page with no cursor. It omits optional caching hints and subscriptions. HTTP, SSE, remote authentication, server-initiated requests, prompts, resources, tasks, sampling, and elicitation are outside the profile. Server output is MCP JSON only.

## Tool names and parameters

The Rangkern pre-release migration changes server identity to `rangkern` and adopts the single `rangkern_` tool prefix. Reconnect and rediscover the catalog after updating the launcher executable. Application capability identifiers, scopes, argument types and result profiles retain their existing contracts. [Migration notes](REBRANDING.md)

| MCP tool | Capability | Availability | Arguments |
| --- | --- | --- | --- |
| `rangkern_system_echo` | `system.echo` | All sessions | Required string `text` of at most 16,384 UTF-8 bytes |
| `rangkern_system_info` | `system.info` | All sessions | No arguments |
| `rangkern_git_repository_info` | `git.repository.info` | Workspace-scoped sessions | Explicit empty object `{}` |
| `rangkern_git_index_summary` | `git.index.summary` | Workspace-scoped sessions | Explicit empty object `{}` |
| `rangkern_git_index_conflicts` | `git.index.conflicts` | Workspace-scoped sessions | Explicit empty object `{}` |
| `rangkern_git_index_count` | `git.index.count` | Workspace-scoped sessions | Explicit empty object `{}` |
| `rangkern_media_container_info` | `media.container.info` | Media-file-scoped sessions | Explicit empty object `{}` |

Names are exact, case-sensitive ASCII identifiers chosen by an allowlist. System tool input schemas are derived from the core registry. JSON Schema `maxLength` describes a code-point limit. The dispatcher independently enforces the stricter UTF-8 byte limit. By default system calls return the host execution v1 envelope in `structuredContent` and its serialized JSON in one TextContent block. Dispatcher validation failures set `isError: true` with a stable host error code. Treat echoed text as caller-owned data. [Classic tools](https://modelcontextprotocol.io/specification/2025-11-25/server/tools) · [Modern tools](https://modelcontextprotocol.io/specification/2026-07-28/server/tools)

Launch `rangkern mcp serve --workspace /absolute/selected/repository` to add the four Git tools to the two system tools. On Unix, startup opens and validates the selected repository before reading stdin. Scope failure exits with status 2, empty stdout and a fixed stderr diagnostic. The server holds the workspace descriptor until termination. Requests and protocol metadata cannot set or change it. `tools/list` and `tools/call` use the same scope decision. [Workspace security](SECURITY.md)

For the Git tools, an omitted `arguments` member, a non-object value, or any argument field is invalid and returns JSON-RPC `-32602`. Invocation uses the native reader and by default returns the corresponding CLI schema in `structuredContent` with its JSON in a TextContent block. If a metadata check fails during a session, the result sets `isError: true` and includes the reader's stable error code. A missing or unsupported index is a tool error, and discovery still reflects the workspace grant. Index reports contain counts and include neither filename details nor working-tree state. [Git metadata scope](SECURITY.md#git-metadata-scope) · [Index reports](PHASE_5C.md)

The count tool adds a compact `{"entry_count":6}` success shape with the actual index record count. It includes merge-stage records. The tool is absent from default and media sessions. Neither its public capability ID nor its offline draft ID is accepted in unscoped host JSON. [Native binding](NATIVE_BINDING_SPEC.md)

Launch `rangkern mcp serve --media-file /absolute/selected/video.mp4` to add the media tool to the two system tools. Both scope flags cannot be supplied together. The server establishes the regular-file descriptor before reading stdin and holds it until shutdown. A scope failure exits 2 with a fixed stderr diagnostic and empty stdout. Format and metadata errors occur on invocation and use the one-shot media schema with `isError: true`. Like Git, media requires an explicit empty object. File paths, URLs, and any other argument field return `-32602`. [Media profile](MEDIA_SPEC.md)

The experimental application bridge is outside MCP. There is no `--blender-session` launcher flag or `rangkern_blender_scene_info` tool. Any future application-scoped catalog may list only the operations approved for that session. Production registration requires independent bootstrap and authorization verification. [Application bridge](APPLICATION_BRIDGE_SPEC.md)

## Result profiles

Standard replies retain the legacy `content` and `structuredContent`. Add `--result-profile text-v1` after any scope flag to return only the full JSON TextContent for successful tools. The profile preserves `isError: false`, protocol metadata, schemas, tool names and arguments. Errors retain standard tool or JSON-RPC shapes. The current tools publish no `outputSchema`. A tool that publishes one must retain its conforming structured result. Launchers choose the profile once. Unknown or repeated profiles and conflicting scopes are rejected. Clients using `structuredContent` should keep the standard profile. Neither request metadata nor tool arguments select a profile. [Classic tools](https://modelcontextprotocol.io/specification/2025-11-25/server/tools) · [Modern tools](https://modelcontextprotocol.io/specification/2026-07-28/server/tools)

## Limits and failure handling

- One request at a time, with no background queue. The server accepts at most 4,096 tool invocations per monotonic one-second window per process.
- Input frames are at most 128 KiB before LF and JSON nesting is capped at 32 levels. Output is capped at 256 KiB before LF, including escaping and any emitted result representations. Serialization completes before writing a frame. Oversized responses are replaced with a small internal-error response.
- IDs are integers representable in 64-bit signed or unsigned form, or strings up to 128 UTF-8 bytes. Clients correlate IDs and follow the reuse rule of their selected revision. Classic request IDs are unique within the session. Modern IDs are unique while a request is outstanding. The server keeps no ID history. Null is reserved for errors whose request ID cannot be identified and is rejected on requests.
- Supported requests require object parameters when present. Duplicate keys anywhere, malformed JSON, invalid UTF-8, and non-object messages are rejected. Request batches are outside the profile. Notifications produce no response and cannot call a tool. Well-formed unsolicited responses are ignored. The server emits no requests or progress notifications.
- JSON-RPC codes are `-32700` for parse or framing errors, `-32600` for invalid envelopes, duplicate keys or excessive nesting, `-32601` for unknown methods, `-32602` for invalid parameters or unknown tools, `-32603` for internal response failures, `-32002` for incomplete classic initialization, and `-32000` for rate limiting. Unsupported modern revisions receive `-32022` with the supported revisions. Numeric and string IDs are echoed in matching replies.
- A malformed line can be followed by a valid line. An oversized or unterminated frame produces a terminal parse error and closes the server. EOF on a frame boundary exits normally. A closed or failed output pipe terminates the process without printing logs to stdout.
- The server uses blocking stdio with no hard I/O deadline. A client that stops reading stdout may block the server on the current response. A client should read replies, close stdin to shut down, and enforce its own process deadline.

Rangkern maintains one active request, with bounded frame and response buffers. Decoded objects and transient argument or result representations can use more memory than their wire length. The scoped Git and media readers perform bounded metadata reads using launcher-held descriptors. Stdio exposes no network listener, tool-selected filesystem path, credential lookup, subprocess creation, or adapter registration. Terminal channel failures produce one fixed stderr line. [Classic stdio](https://modelcontextprotocol.io/specification/2025-11-25/basic/transports) · [Modern stdio](https://modelcontextprotocol.io/specification/2026-07-28/basic/transports/stdio) · [Security](SECURITY.md)

## SDK decision

The official Rust `rmcp` SDK covers both revisions, implements wider features, and uses Tokio for transport I/O. It provides maintained codecs and reduces the amount of custom protocol logic. A candidate build or Monterey deployment of that SDK, its binary size, and its RSS were outside this comparison. This profile uses the existing Serde dependencies and synchronous stdio so it has no added runtime or asynchronous I/O stack. Maintain the bounded codec and regression tests together when expanding protocol coverage. [Official Rust SDK](https://github.com/modelcontextprotocol/rust-sdk)

## Application control status

Phase 7G's Blender scene and frame operations are available in isolated conformance fixtures. The server rejects `--blender-session` and both proposed tool names across the existing protocol revisions and result profiles. Runtime registration still requires verified peer identity, human consent and operation authorization. [Activation status](PHASE_7G.md)
