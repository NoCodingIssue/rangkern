# Application trust model

Application-owned control grants a specific reviewed operation over one resource in a particular running application instance. Keep application product and version, connector ID and code revision, publisher provenance, running peer, key possession, user consent, operation scope, and OS isolation as separate claims.

## Trust chain and Monterey evidence

| Verify | Phase 7G evidence | Production requirement |
| --- | --- | --- |
| Application artifact and publisher | `codesign -dv` reported Blender Foundation Developer ID and team `68UA947AUU`. Strict verification rejected the installed bundle and reported added Python bytecode under sealed resources | Verify a designated requirement against a clean artifact and approved publisher before use |
| Reviewed connector bytes | The fixture verifies the five file digests compiled into the test driver, then copies the same verified bytes into a private temporary tree | Trust the review and deployment chain. Protect the selected files and loaded dependencies against same-user replacement |
| Running peer | Preconnected Unix stream pair with an inherited endpoint, bootstrap pipe and mutual HMAC | Bind peer evidence to a verified process instance and prove that instance runs the reviewed connector |
| Peer attributes | A local socketpair returned UID, GID, creator PID, and a 32-byte audit token on Monterey | Treat these as OS observations. Establish their semantics for the actual handoff and combine them with code requirements and trusted connector loading |
| Consent and grant | One-use synthetic application approval, scope bound by HMAC, timer dispatch and independent conformance | Obtain actual informed application-side consent, including a separate mutation grant, and verify the user-visible revoke behavior |
| OS isolation | Test launch uses factory startup, disabled auto-execution, private directories and fixed fixture arguments | The application runs with its normal permissions. Review app-owned risk independently from executable adapter isolation |

macOS Security.framework provides dynamic guest code lookup and code requirement evaluation. No verified chain ties a socket endpoint here to a running Blender instance and the Python code it loaded. Signature display and an executable's signature cannot authenticate a dynamically loaded Python module, its import resolution, or application state. File digests and private directories detect substitution before the fixture copies its bytes. Code with the same UID could still change the copied tree before import, inspect scoped process memory, or interfere with the app. The fixture does not claim resistance to hostile same-user code. [Apple code signing services](https://developer.apple.com/documentation/security/code-signing-services/) · [Dynamic guest lookup](https://developer.apple.com/documentation/security/seccodecopyguestwithattributes(_:_:_:_:))

## Future deployment chain

1. Select a known application instance through an application-owned UI. Verify the running product, publisher and supported version with reviewed platform evidence.
2. Verify reviewed connector bytes and trusted loading, including dependencies and provenance. Establish how the executable identity and application code in memory relate.
3. Establish a private, purpose-specific transport tied to the selected peer. Verify the descriptor handoff and deliver a fresh credential without argv, exposed files, or logs. Reject the connection if a required link cannot be established.
4. Ask for application-side consent. Bind approval to the session, exact operation, resource and limits. Authenticate and enforce this grant at dispatch.
5. Revoke on expiry, resource replacement, application exit, user action or loss of peer trust. Keep a local audit record of the decision without secrets or private scene details.

The fixture demonstrates steps 3–5 under controlled conditions and leaves production authorization blocked. This model applies to a future OBS scene, FreeCAD document, or custom API when the application can independently supply an equivalent resource identity, connector loading and consent mechanism. Those applications were not tested. [Session authorization](SESSION_AUTHORIZATION.md) · [Production activation](PRODUCTION_ACTIVATION.md)

## Phase 7H Monterey trust audit

Strict, deep strict and direct executable checks identify 574 added `__pycache__/*.pyc` resources. Gatekeeper rejects the bundle. The observed signing metadata remains Blender Foundation Developer ID team `68UA947AUU`. The output identifies added files. It does not establish who created them or whether further nested problems would surface after the seal issue is resolved.

On the controlled inherited socketpair, the peer PID and audit token referred to the creator before I/O and changed to the running `/bin/cat` peer after its reply. `SecCodeCopyGuestWithAttributes` plus `SecCodeCheckValidity` passed its exact Apple signing requirement and rejected another identity. This verifies a narrow kernel-to-process building block. It does not prove future descriptor ownership, Blender's loaded Python connector, or user consent. [Deployment contract](TRUSTED_DEPLOYMENT.md) · [Audit reproduction](PHASE_7H.md)
