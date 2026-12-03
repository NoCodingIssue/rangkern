# Generic MCP client

Use the [example launch object](config.example.json) to configure a local stdio subprocess. Set the absolute Rangkern release path as command and `["mcp","serve"]` as separate arguments. Keep stdout reserved for the protocol. Close stdin for normal shutdown. The client should set its own read and process deadlines.

A modern client can discover tools directly without a handshake. Its method list and per-request metadata are documented in the [MCP profile](../../docs/MCP_SPEC.md).

```json
{"jsonrpc":"2.0","id":1,"method":"server/discover","params":{"_meta":{"io.modelcontextprotocol/protocolVersion":"2026-07-28","io.modelcontextprotocol/clientCapabilities":{}}}}
```

A classic client should initialize using `2025-11-25`, accept the returned revision, send `notifications/initialized`, and then call `tools/list`. Both paths expose the same tools. The [portable skill](rangkern/SKILL.md) documents how an agent should select and use them.
