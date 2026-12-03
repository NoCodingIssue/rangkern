# Agent integration

Build `target/release/rangkern` with `cargo build --release --workspace`. Use its absolute path in a client configuration so the client starts the reviewed binary. The adapter and trust gates remain closed to external execution.

## One-shot JSON

Run `rangkern request --json` and send one host execution protocol v1 object, then close stdin. The interface reads at most 128 KiB plus one byte for overflow detection, requires EOF to delimit a valid request, and rejects extra values, malformed JSON, ambiguous keys, invalid UTF-8, and unsupported versions. Reading a short request can block until the sender finishes or closes stdin. Set a deadline in the caller if it cannot guarantee EOF.

```sh
printf '%s\n' '{"protocol_version":1,"request_id":"job-42","capability":"system.echo","arguments":{"text":"Hello Rangkern"}}' | rangkern request --json
```

The result, limits, status, errors and exit codes are the existing host v1 contract. Correlate requests with `request_id`. Read `stdout` and truncation flags from the JSON object. Data echoed into `stdout` can include arbitrary caller text. Only `system.echo` and `system.info` are exposed by this bridge. [Host protocol](ARCHITECTURE.md)

## Persistent MCP connection

Launch `rangkern mcp serve` to expose echo and system info. To enable the native Git metadata and index tools, set an absolute repository path in the launch configuration. Start a new server session to select another workspace. Inspect the tool catalog before calling a tool, and check both JSON-RPC `error` and tool `isError`. `structuredContent` carries the host v1 result for system tools and the matching CLI result schema for Git tools. Call each Git tool with `arguments: {}`. A missing index is a structured failure with no counts. [MCP profile](MCP_SPEC.md) · [Index reports](PHASE_5C.md)

On a workspace-scoped session, use `{"name":"rangkern_git_index_count","arguments":{}}` in `tools/call` for the compact index record count. The launcher chooses the repository and the tool exposes neither filenames nor workspace changes. Both MCP revisions support the new tool. The isolated Codex 0.172.0 test verified classic discovery and invocation without a model turn. [Native pilot reproduction](GENERATOR_DEVELOPMENT.md#evidence-to-production-native-pilot)

Select a media file with `--media-file` to enable `rangkern_media_container_info`. It takes `arguments: {}` and returns the same header report as the one-shot CLI. To select another file, change the launcher configuration and start a new session. Use separate server registrations if both Git and media scopes are needed. [Media profile](MEDIA_SPEC.md)

For example, use one of these configurations with an absolute path to the reviewed binary. The scoped configuration requires a supported Unix repository and a workspace path with no symlink components. The launcher authorizes access to that directory for this session. The binary runs with its ordinary OS permissions. [Workspace security](SECURITY.md)

Unscoped Codex configuration

```toml
[mcp_servers.rangkern]
command = "/absolute/path/to/rangkern"
args = ["mcp", "serve"]
```

Workspace-scoped Codex configuration

```toml
[mcp_servers.rangkern]
command = "/absolute/path/to/rangkern"
args = ["mcp", "serve", "--workspace", "/absolute/selected/repository"]
```

Media-file-scoped Codex configuration

```toml
[mcp_servers.rangkern_media]
command = "/absolute/path/to/rangkern"
args = ["mcp", "serve", "--media-file", "/absolute/selected/video.mp4"]
```

- [Codex](../integrations/codex/README.md)
- [Claude Code](../integrations/claude-code/README.md)
- [Hermes Agent](../integrations/hermes/README.md)
- [Generic MCP and portable skill](../integrations/generic-mcp/README.md)

These examples are packaged for review and manual use. Isolated Codex app-server tests verified scoped discovery, invocation and path-argument rejection for repository metadata, both index tools and the media tool. Claude Code and Hermes remain **UNVERIFIED**. [Git scope](SECURITY.md#git-metadata-scope) · [Git index verification](PHASE_5C.md) · [Media scope](SECURITY.md#media-file-scope)

The Phase 5E Blender experiment has no client configuration. A future launcher could resolve a non-secret session reference to a previously approved local session, with no endpoint or key in model-visible arguments. This interface is a design candidate pending Gate 5E-C. [Bridge contract](APPLICATION_BRIDGE_SPEC.md) · [Blender verifier](BLENDER_CONNECTOR.md)

## Choosing an output representation

Use `git index-count` when the task asks only for the number of index records. Use the index summary for checksum status, unique paths or stage breakdowns. Keep the standard MCP profile for a client that reads `structuredContent`. A launcher can append `--result-profile text-v1` for a client verified to parse the full JSON TextContent success block. The profile keeps the original scope and errors. Codex CLI 0.172.0 was tested through an isolated app-server with zero model turns. [MCP result profiles](MCP_SPEC.md#result-profiles)

Offline transfer consumers can use `output pack` and `output expand` for repetitive JSON when their full workflow benefits. The expanded bytes retain complete review and evidence information. Select files explicitly and keep untrusted application content separate from agent instructions. [Offline packet workflow](OUTPUT_OPTIMIZATION.md)
