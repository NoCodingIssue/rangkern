# Application session authorization

The Phase 7G fixture extends the experimental application session grant with an optional scope v1 record. Existing unscoped fixture grants retain their bytes. A scoped grant names one exact application and connector, session, capability and resource. It has authenticated TTL, I/O and request budgets. The application independently supplies its one-use approval before authentication. No generated artifact or request can grant authority. [Authenticated transport](APPLICATION_BRIDGE_SPEC.md)

| Scope field | Contract |
| --- | --- |
| `version` | Exact integer `1` |
| `resource` | Bounded opaque local identifier. The connector binds it to a retained application resource and rechecks its identity |
| `access` | `read_only` or `mutating`. The connector independently marks mutating operations and rejects access mismatches |
| `integer_range` | Null for read-only. Mutation requires a field name and inclusive signed 32-bit bounds |

The peer requires exact scope and capability agreement, and enforces the lower of approved and offered expiry. The approval also caps I/O and request quota. A scope mismatch cannot enlarge the grant. A valid claim consumes the approval before processing protocol traffic. Repeating a captured handshake against a fresh session does not satisfy the new transcript, and reusing the same in-memory approval fails. Reused client credentials delivered with freshly minted approval would be a bootstrap failure, which remains the responsibility of trusted deployment.

The main-thread connector checks the current resource before servicing at most one request per timer callback. An explicit stop closes the connection and clears pending work. The fixture checks a queued frame that arrives before local revocation and is still pending when the stop runs. Once the app enters a mutation, disconnect, timeout or expiry can suppress the reply without undoing work. A timeout leaves the outcome uncertain. Reauthorization and a fresh independent read are required before automatic retry would be safe. The bridge does not cancel an executing bpy call.

## Proposed application consent UI

Show the verified app and connector version, requester identity from verified local bootstrap, the selected scene or resource with a local-only label, the exact operation, what changes, the frame interval, lifetime and request limit. Use an application-owned read-only action and a separate mutation approval. Keep the connector inactive until the displayed grant has been approved. Provide a persistent indicator with a stop control and expire the indicator with the grant. Changing scene, loading a file, or changing grants requires a fresh approval.

The UI design is a deployment prerequisite. Fixtures create synthetic approvals in memory. No consent dialog was automated and no actual user authorization was recorded. Scoped data and mutation remain outside production MCP. [Fixture verification](PHASE_7G.md)

## Phase 7H disposable consent interface

The Blender sidebar panel shows the app, factory scene, `blender.scene.info`, read-only access, frame interval, 40-second lifetime, four-request quota and revocation control. Pending requests hold only the application socket endpoint. The app starts no connector and reads no key or grant until the approval action. Rejection, client loss, early client data or expiration closes the pending channel. The app samples scene identity before offering decisions, handles file load invalidation, and uses the existing main-thread connector after approval. Revoke stops the connector and closes its channel. The pending decision window is 90 seconds.

The reusable `PendingConsent` state machine separates app-supplied start and stop callbacks from the Blender panel. The pilot presents only the read-only request. A future mutation request must display a separate capability, approved frame interval and mutation consent. Manual acceptance verified a human rejection, approval and explicit revocation in separate disposable sessions. This establishes consent in the fixture. Production user presence and loaded-code trust still need their own verification. [Manual acceptance evidence](PHASE_7H.md#manual-checkpoint-execution-log)
