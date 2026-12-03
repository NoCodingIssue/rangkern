# Experimental application bridge v1

The bridge is a test-only Rust host and an optional Python reference peer. Its transport, session policy, and schemas are separate from Rangkern host v1 and MCP. The production binary exposes no application connector or endpoint selector. Blender and the synthetic document service use the same transport. [Blender connector](BLENDER_CONNECTOR.md) · [SDK development](SDK_DEVELOPMENT.md)

The Phase 8.5 rename preserves the private v1 HMAC domain and the `agentforge.blender` and `agentforge.document` connector tokens. They are authenticated protocol constants shared by the Rust and Python fixtures. [Migration notes](REBRANDING.md)

## Authorization and local transport

The trusted fixture launcher creates a connected `AF_UNIX` stream socket pair and a separate anonymous bootstrap pipe. It passes one private socket descriptor and the pipe read end to the known test child. No path is bound and no service listens for connections. The launcher validates and sends the grant and then closes the bootstrap pipe. Socket EOF, an explicit stop, or expiry ends the session. Waiting on a socket elsewhere cannot grant authority to it.

| Candidate | Monterey decision |
| --- | --- |
| Preconnected Unix socket pair | Implemented in the test harness. It gives one local bidirectional connection without a persistent filesystem endpoint. Both peers independently authenticate its session. |
| Named Unix socket | A private directory and verified cleanup can limit endpoint access. A pathname and mode do not establish the peer's code identity, and stale or replaced names require a separate endpoint policy. Future use would still require a trusted bootstrap and channel authentication. |
| Pipes and application-owned services | Inherited pipes can bootstrap an owned child. They do not identify an already running application. An application-owned XPC service could bind a code requirement to an OS audit identity, with deployment, authorization and validation work specific to that service. |

Monterey `getpeereid` returned the process's effective UID and GID on both sides of the fixture pair. The SDK also declares peer PID and audit-token socket options. Only the Unix credentials were exercised. Neither UID, process name, PID nor socket path proves application or publisher identity. No Security.framework requirement was validated end to end for this connection. [Apple Code Signing Services](https://developer.apple.com/documentation/security/code-signing-services/) · [Guest attributes](https://developer.apple.com/documentation/security/guest-attribute-dictionary-keys)

## Bootstrap and grant

The private pipe carries 32 bytes of random session key, a 4-byte unsigned big-endian JSON byte length, and the exact grant JSON bytes. The length limit is 1,024 bytes. The grant is one strict object with these required fields.

| Field | v1 contract |
| --- | --- |
| `protocol_version`, `connector_version` | Integer `1` for the tested revision |
| `application`, `connector` | Launcher-approved identity tokens, matched by the peer against compiled or reviewed constants |
| `session` | 128 random bits represented as 32 lowercase hex characters |
| `capability` | One exact, allowlisted operation. Additional grants require a new session. |
| `ttl_ms` | 1–60,000 ms |
| `io_ms` | 1–10,000 ms per handshake or in-flight exchange |
| `max_requests` | 1–3,000, including authenticated operation rejections |

The Rust test host uses the Unix CSPRNG and RustCrypto HMAC-SHA-256. The reference peer uses the embedded Python standard library `secrets`, `hashlib` and `hmac`. RustCrypto verifies the full tag through its MAC API. Python uses `compare_digest`. Each test offer uses a fresh 256-bit key. Keys stay in process memory and the anonymous bootstrap pipe. The socket FD number in the test environment is non-secret. The experiment supplies no key persistence, memory-erasure guarantee, or publisher identity. [HMAC](https://www.rfc-editor.org/rfc/rfc2104) · [RustCrypto HMAC](https://docs.rs/hmac/0.12.1/hmac/)

## Frames and authentication

Each frame is `length:u32be | kind:u8 | sequence:u64be | payload | tag:32 bytes`. The length counts all bytes after its own prefix, including the tag, and must be 41–4,096. An application payload is therefore at most 4,055 bytes. The HMAC input is the concatenation of `AgentForge application v1` followed by NUL, SHA-256 of the exact grant bytes, a one-byte nonce-context length, the nonce context, and the frame bytes from its length prefix through its payload. Payload bytes are authenticated directly. The receiver authenticates before interpreting any payload and uses constant-time tag verification.

| Kind | Direction | Sequence | Payload | Nonce context in HMAC |
| ---: | --- | ---: | --- | --- |
| 1 · hello | Host → app | 0 | Fresh 32-byte host nonce | Empty |
| 2 · challenge | App → host | 0 | Fresh 32-byte app nonce | Host nonce |
| 3 · finish | Host → app | 0 | Empty | Host nonce then app nonce |
| 4 · ready | App → host | 0 | Empty | Both nonces |
| 5 · request | Host → app | 1 upward | Typed JSON request | Both nonces |
| 6 · response | App → host | Same as request | Typed JSON result or rejection | Both nonces |

The app enters request handling after a valid finish. The host enters it after a valid ready. A wrong tag, direction, kind, sequence or transcript ends the connection. A replayed frame from another handshake has a different nonce context. A repeated request or response within a session fails the expected sequence check. The one in-flight request rule bounds state. The protocol authenticates bytes and possession of the grant key. It supplies no encryption and depends on the trusted transport and bootstrap for confidentiality and correct peer selection.

## Requests, deadlines and failure

Request payloads are UTF-8 objects with exactly `capability` and typed `arguments`. Blender scene info and document info require an empty object. Document statistics requires a Boolean `include_blank_lines` field. Replies are `{"status":"ok","result":{…}}` or `{"status":"error","error":"…"}`. Results are validated against an operation-specific type and semantic ranges after authentication. Rejections are `unauthorized_capability`, `invalid_arguments`, `limit_exceeded` or `application_unavailable`. Malformed framing, payloads and authentication failures close the session. The launcher controls all grants and selects the reviewed handler.

The v1 JSON profile permits objects and scalar values at up to six levels, with no duplicate keys or arrays. Each side uses its own monotonic clock. The Rust deadline spans a whole handshake or request and checks remaining time across partial reads and writes. The peer bounds handshake time, partial frames and blocked replies. During Blender stalls Rust can time out independently. While no Blender callback is running, Blender-side cleanup waits for its event loop or process exit. No hard upper bound is claimed for a bpy call already in progress. The app handles at most one request per timer callback, two reads and one write. All buffers have fixed upper bounds independent of data sizes claimed by the peer.

Owner revocation shuts down the socket and forbids further calls. The app closes on expiry, scene invalidation, quota or explicit stop. A new grant needs a fresh socket and credential. Protecting same-user process memory, trusted code loading, endpoint selection for a preexisting process, user consent, and OS-enforced isolation remain separate security requirements. [Threat model](THREAT_MODEL.md)

## Reuse

An application connector supplies fixed identity, an explicit capability table, an application-owned authorization lifecycle, and deterministic argument and result validators. Product details and event-loop scheduling live outside the transport in `sdk/rust/application.rs` and `sdk/python/application_transport.py`. Both fixtures consume the common session vectors. The v1 wire framing, authentication transcript, grant and sequence semantics are preserved. Future integrations require an approved API, verifiable peer identity, and bounded operation grants. [Shared vectors and reproduction](CONFORMANCE.md)

## Scoped grants in Phase 7G

An optional `scope` record carries a versioned resource ID, access type and integer constraint. The grant's exact bytes already feed the HMAC transcript, including this field. The application consumes its own one-use approval and checks the permitted scope, capability and budgets. Legacy fixture grants remain compatible. The owned bootstrap read now closes the pipe and enforces one monotonic deadline against partial records, missing EOF and trailing bytes. The scope rejection code is `scope_violation`; capability and schema violations keep their existing codes. [Scope contract](SESSION_AUTHORIZATION.md)

The app-owned grant implementation was exercised in Blender and the synthetic document peer. No production listener, launcher or public transport registration was introduced. [Trust chain](APPLICATION_TRUST_MODEL.md)
