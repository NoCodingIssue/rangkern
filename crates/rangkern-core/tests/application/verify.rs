use std::{
    io::{Read, Write},
    os::{
        fd::AsRawFd,
        unix::{net::UnixStream, process::CommandExt},
    },
    process::{Child, Command, Stdio},
    thread,
    time::{Duration, Instant},
};

use hmac::{Hmac, Mac};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use crate::bridge::{
    Access, CHALLENGE, FINISH, Failure, HELLO, IntegerRange, MAX_FRAME, Offer, READY, REQUEST,
    RESPONSE, Rejection, Reply, ResultSchema, Scope, Session,
};

pub(super) fn child_channel(command: &mut Command) -> (Child, UnixStream) {
    let (parent, child) = UnixStream::pair().unwrap();
    let fd = child.as_raw_fd();
    command
        .env("AF_TEST_SOCKET_FD", fd.to_string())
        .stdin(Stdio::piped());
    // SAFETY: the test retains this socket until spawn returns. fcntl runs
    // on its owned child descriptor without changing flags in the parent.
    unsafe {
        command.pre_exec(move || {
            if libc::fcntl(fd, libc::F_SETFD, 0) < 0 {
                return Err(std::io::Error::last_os_error());
            }
            Ok(())
        });
    }
    (
        command.spawn().expect("launch reviewed reference fixture"),
        parent,
    )
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Vectors {
    version: u32,
    denials: Vec<Denial>,
    terminal_payloads: Vec<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Denial {
    operation: Operation,
    arguments: Value,
    error: Rejection,
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum Operation {
    Selected,
    Ungranted,
}

fn shared_vectors() -> Vectors {
    let vectors: Vectors = serde_json::from_str(include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../sdk/conformance/session-v1.json"
    )))
    .unwrap();
    assert_eq!(vectors.version, 1);
    vectors
}

pub(super) fn terminal_vectors() -> Vec<String> {
    shared_vectors().terminal_payloads
}

pub(super) fn verify_denials<R: ResultSchema>(session: &mut Session, selected: &str) {
    for vector in shared_vectors().denials {
        let capability = match vector.operation {
            Operation::Selected => selected,
            Operation::Ungranted => "fixture.ungranted",
        };
        let payload =
            serde_json::to_vec(&json!({"capability":capability,"arguments":vector.arguments}))
                .unwrap();
        assert!(
            matches!(session.exchange::<R>(&payload), Ok(Reply::Error { error }) if error == vector.error)
        );
    }
}

#[derive(Deserialize, Debug, Eq, PartialEq)]
#[serde(deny_unknown_fields)]
struct Echo {
    count: u16,
}

impl ResultSchema for Echo {
    fn valid(&self) -> bool {
        self.count <= 20
    }
}

#[derive(Serialize)]
pub(super) struct Empty {}

const BODY: &[u8] = br#"{"status":"ok","result":{"count":2}}"#;

fn offer(ttl: u32, timeout: u32, count: u16) -> Offer {
    Offer::new(
        "fixture",
        "fixture.reference",
        "fixture.count",
        ttl,
        timeout,
        count,
    )
    .unwrap()
}

// Deliberately independent wire construction for the test peer. Production
// code cannot reach this peer or modify the reader's authorization.
pub(super) struct Peer {
    pub(super) socket: UnixStream,
    pub(super) offer: Offer,
}

impl Peer {
    pub(super) fn read(&mut self, nonces: &[u8]) -> (u8, u64, Vec<u8>) {
        let mut prefix = [0; 4];
        self.socket.read_exact(&mut prefix).unwrap();
        let size = u32::from_be_bytes(prefix) as usize;
        assert!((41..=MAX_FRAME).contains(&size));
        let mut frame = vec![0; size];
        self.socket.read_exact(&mut frame).unwrap();
        let (fields, tag) = frame.split_at(size - 32);
        assert!(
            self.sign(nonces, &[prefix.as_slice(), fields].concat()) == tag,
            "independent peer rejected authentication"
        );
        (
            fields[0],
            u64::from_be_bytes(fields[1..9].try_into().unwrap()),
            fields[9..].to_vec(),
        )
    }

    fn sign(&self, nonces: &[u8], frame: &[u8]) -> [u8; 32] {
        let data = [
            b"AgentForge application v1\0".as_slice(),
            &self.offer.context,
            &[nonces.len() as u8],
            nonces,
            frame,
        ]
        .concat();
        let mut signer = Hmac::<Sha256>::new_from_slice(&self.offer.key).unwrap();
        signer.update(&data);
        signer.finalize().into_bytes().into()
    }

    pub(super) fn frame(&self, nonces: &[u8], kind: u8, id: u64, payload: &[u8]) -> Vec<u8> {
        let mut bytes = [
            ((41 + payload.len()) as u32).to_be_bytes().as_slice(),
            &[kind],
            &id.to_be_bytes(),
            payload,
        ]
        .concat();
        bytes.extend(self.sign(nonces, &bytes));
        bytes
    }

    fn write(&mut self, nonces: &[u8], kind: u8, id: u64, payload: &[u8]) {
        let data = self.frame(nonces, kind, id, payload);
        // Fragment consecutive records across OS writes.
        for part in data.chunks(7) {
            self.socket.write_all(part).unwrap();
        }
    }

    fn serve_handshake(&mut self) -> Vec<u8> {
        let (kind, id, mut client) = self.read(&[]);
        assert_eq!((kind, id, client.len()), (HELLO, 0, 32));
        let server = [0xbb; 32];
        self.write(&client, CHALLENGE, 0, &server);
        client.extend_from_slice(&server);
        assert_eq!(self.read(&client), (FINISH, 0, vec![]));
        self.write(&client, READY, 0, &[]);
        client
    }

    pub(super) fn connect(&mut self, client: [u8; 32]) -> Vec<u8> {
        self.write(&[], HELLO, 0, &client);
        let (kind, id, reply) = self.read(&client);
        assert_eq!((kind, id, reply.len()), (CHALLENGE, 0, 32));
        let context = [client.as_slice(), &reply].concat();
        self.write(&context, FINISH, 0, &[]);
        assert_eq!(self.read(&context), (READY, 0, vec![]));
        context
    }
}

#[test]
fn bootstrap_is_a_private_fixed_key_and_a_bounded_separate_grant() {
    let first = offer(900, 200, 5);
    let mut wire = Vec::new();
    first.bootstrap(&mut wire).unwrap();
    let second = offer(900, 200, 5);
    assert!(first.key != second.key && first.context != second.context);
    assert!(wire[..32] == first.key);
    let len = u32::from_be_bytes(wire[32..36].try_into().unwrap()) as usize;
    assert_eq!(wire.len(), 36 + len);
    let grant: serde_json::Value = serde_json::from_slice(&wire[36..]).unwrap();
    assert_eq!(grant["application"], "fixture");
    assert_eq!(grant["capability"], "fixture.count");
    assert_eq!(grant["max_requests"], 5);
    assert!(grant.get("key").is_none());
}

#[cfg(target_os = "macos")]
#[test]
fn monterey_peer_credentials_supply_unix_ids_only() {
    use std::os::fd::AsRawFd;
    let (a, b) = UnixStream::pair().unwrap();
    // SAFETY: these process credential queries have no pointer arguments.
    let current = unsafe { [libc::geteuid(), libc::getegid()] };
    for endpoint in [a, b] {
        let (mut uid, mut gid) = (0, 0);
        // SAFETY: live socket and two writable, correctly typed credential outputs.
        assert_eq!(
            unsafe { libc::getpeereid(endpoint.as_raw_fd(), &mut uid, &mut gid) },
            0
        );
        assert_eq!([uid, gid], current);
    }
}

fn with_peer(
    offer: Offer,
    service: impl FnOnce(Peer) + Send,
    client: impl FnOnce(UnixStream, Offer),
) {
    let (a, b) = UnixStream::pair().unwrap();
    b.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
    b.set_write_timeout(Some(Duration::from_secs(3))).unwrap();
    thread::scope(|scope| {
        let copy = offer.clone();
        let bg = scope.spawn(move || {
            service(Peer {
                socket: b,
                offer: copy,
            })
        });
        client(a, offer);
        bg.join().unwrap();
    });
}

#[test]
fn verified_grant_fragmented_frame_repeat_budget_and_revocation() {
    with_peer(
        offer(5000, 1000, 2),
        |mut peer| {
            let context = peer.serve_handshake();
            for id in 1..=2 {
                let (kind, actual, body) = peer.read(&context);
                assert_eq!((kind, actual), (REQUEST, id));
                assert_eq!(body, br#"{"capability":"fixture.count","arguments":{}}"#);
                peer.write(&context, RESPONSE, id, BODY);
            }
            assert_eq!(peer.socket.read(&mut [0]).unwrap(), 0);
        },
        |socket, offer| {
            let mut session = Session::authenticate(socket, offer).unwrap();
            for _ in 0..2 {
                assert_eq!(
                    session.invoke::<Echo>(&Empty {}).unwrap(),
                    Reply::Ok {
                        result: Echo { count: 2 }
                    }
                );
            }
            assert_eq!(session.invoke::<Echo>(&Empty {}), Err(Failure::Limit));
            assert_eq!(session.invoke::<Echo>(&Empty {}), Err(Failure::Revoked));
        },
    );
}

#[test]
fn wrong_credential_and_substituted_grant_are_rejected() {
    for credential in [true, false] {
        with_peer(
            offer(5000, 1000, 1),
            move |mut peer| {
                let (_, _, client) = peer.read(&[]);
                if credential {
                    peer.offer.key[0] ^= 1;
                } else {
                    peer.offer.context[0] ^= 1;
                }
                peer.write(&client, CHALLENGE, 0, &[0x11; 32]);
            },
            |socket, offer| {
                assert!(matches!(
                    Session::authenticate(socket, offer),
                    Err(Failure::Authentication)
                ));
            },
        );
    }
}

#[test]
fn authenticated_transcript_rejects_scope_substitution() {
    let original = Offer::with_scope(
        "fixture",
        "fixture.reference",
        "fixture.set",
        5000,
        1000,
        1,
        Some(Scope {
            version: 1,
            resource: "fixture-resource",
            access: Access::Mutating,
            integer_range: Some(IntegerRange {
                field: "value",
                min: 10,
                max: 120,
            }),
        }),
    )
    .unwrap();
    let mut bootstrap = Vec::new();
    original.bootstrap(&mut bootstrap).unwrap();
    let grant = std::str::from_utf8(&bootstrap[36..]).unwrap();
    let extra = grant.replace("\"max\":120", "\"max\":121");
    assert_ne!(grant, extra);
    with_peer(
        original,
        |mut peer| {
            let (_, _, nonce) = peer.read(&[]);
            peer.offer.context = Sha256::digest(extra.as_bytes()).into();
            peer.write(&nonce, CHALLENGE, 0, &[0x43; 32]);
        },
        |socket, offer| {
            assert!(matches!(
                Session::authenticate(socket, offer),
                Err(Failure::Authentication)
            ));
        },
    );
}

#[test]
fn replayed_handshake_cannot_authenticate_a_new_connection() {
    let grant = offer(5000, 1000, 4);
    let (left, right) = UnixStream::pair().unwrap();
    let captured = {
        let mut peer = Peer {
            socket: right,
            offer: grant.clone(),
        };
        let handle = thread::spawn(move || {
            let (_, _, nonce) = peer.read(&[]);
            let capture = peer.frame(&nonce, CHALLENGE, 0, &[0xa2; 32]);
            peer.socket.write_all(&capture).unwrap();
            let context = [nonce, vec![0xa2; 32]].concat();
            peer.read(&context);
            peer.write(&context, READY, 0, &[]);
            capture
        });
        assert!(Session::authenticate(left, grant.clone()).is_ok());
        handle.join().unwrap()
    };
    with_peer(
        grant,
        |mut peer| {
            peer.read(&[]);
            peer.socket.write_all(&captured).unwrap();
        },
        |socket, offer| {
            assert!(matches!(
                Session::authenticate(socket, offer),
                Err(Failure::Authentication)
            ));
        },
    );
}

#[test]
fn replayed_response_and_signed_identifier_mismatch_close_session() {
    for replay in [false, true] {
        with_peer(
            offer(5000, 1000, 4),
            move |mut p| {
                let ctx = p.serve_handshake();
                p.read(&ctx);
                if replay {
                    p.write(&ctx, RESPONSE, 1, BODY);
                    p.read(&ctx);
                }
                p.write(&ctx, RESPONSE, if replay { 1 } else { 2 }, BODY);
            },
            |socket, offer| {
                let mut session = Session::authenticate(socket, offer).unwrap();
                if replay {
                    assert!(session.invoke::<Echo>(&Empty {}).is_ok());
                }
                assert_eq!(session.invoke::<Echo>(&Empty {}), Err(Failure::Correlation));
                assert_eq!(session.invoke::<Echo>(&Empty {}), Err(Failure::Revoked));
            },
        );
    }
}

#[test]
fn malformed_and_unexpected_signed_results_fail_closed() {
    let bad: &[&[u8]] = &[
        b"\xff",
        br#"{"status": "ok",}"#,
        br#"{"status":"ok","status":"ok","result":{"count":2}}"#,
        br#"{"status":"ok","result":{"count":2,"count":1}}"#,
        br#"{"status":"ok","result":[2]}"#,
        br#"{"status":"ok","result":{"count":true}}"#,
        br#"{"status":"ok","result":{"count":21}}"#,
        br#"{"status":"ok","result":{"count":2,"text":"arbitrary content"}}"#,
        br#"{"status":"ok","result":{"count":2},"grant":"extra"}"#,
        br#"{"status":"error","error":"unknown application text"}"#,
    ];
    for payload in bad {
        with_peer(
            offer(5000, 1000, 1),
            |mut p| {
                let context = p.serve_handshake();
                p.read(&context);
                p.write(&context, RESPONSE, 1, payload);
            },
            |socket, offer| {
                let mut session = Session::authenticate(socket, offer).unwrap();
                assert_eq!(session.invoke::<Echo>(&Empty {}), Err(Failure::Schema));
            },
        );
    }
}

#[test]
fn oversized_prefix_and_mid_frame_disconnection_are_terminal() {
    for oversized in [false, true] {
        with_peer(
            offer(5000, 1000, 1),
            move |mut p| {
                let ctx = p.serve_handshake();
                p.read(&ctx);
                let prefix = if oversized { MAX_FRAME + 1 } else { 120 };
                p.socket.write_all(&(prefix as u32).to_be_bytes()).unwrap();
                if !oversized {
                    p.socket.write_all(b"stub").unwrap();
                }
            },
            |socket, offer| {
                let mut session = Session::authenticate(socket, offer).unwrap();
                let expected = if oversized {
                    Failure::Framing
                } else {
                    Failure::Disconnected
                };
                assert_eq!(session.invoke::<Echo>(&Empty {}), Err(expected));
            },
        );
    }
}

#[test]
fn fixed_deadline_spans_partial_reads_from_unresponsive_application() {
    with_peer(
        offer(5000, 100, 1),
        |mut p| {
            let ctx = p.serve_handshake();
            p.read(&ctx);
            p.socket.write_all(&[0, 0, 0, 100, RESPONSE]).unwrap();
            thread::sleep(Duration::from_millis(300));
        },
        |socket, offer| {
            let mut s = Session::authenticate(socket, offer).unwrap();
            let started = Instant::now();
            assert_eq!(s.invoke::<Echo>(&Empty {}), Err(Failure::Timeout));
            assert!(started.elapsed() < Duration::from_secs(2));
        },
    );
}

#[test]
fn both_expiration_and_local_revocation_disconnect_the_peer() {
    for expired in [false, true] {
        with_peer(
            offer(250, 200, 1),
            |mut p| {
                p.serve_handshake();
                assert_eq!(p.socket.read(&mut [0]).unwrap(), 0);
            },
            |socket, offer| {
                let mut s = Session::authenticate(socket, offer).unwrap();
                if expired {
                    thread::sleep(Duration::from_millis(300));
                } else {
                    s.revoke();
                }
                let error = if expired {
                    Failure::Expired
                } else {
                    Failure::Revoked
                };
                assert_eq!(s.invoke::<Echo>(&Empty {}), Err(error));
            },
        );
    }
}

#[test]
fn forbidden_grant_metadata_and_resource_bounds_are_refused() {
    for (app, ttl, io, count) in [
        ("/path", 900, 900, 1),
        ("app", 60_001, 900, 1),
        ("app", 1, 10_001, 1),
        ("app", 10, 10, 3001),
    ] {
        assert!(Offer::new(app, "test", "test.one", ttl, io, count).is_err());
    }
}

pub(super) fn timing(mut samples: Vec<Duration>) -> (f64, f64) {
    samples.sort();
    let n = samples.len();
    let median = (samples[(n - 1) / 2].as_secs_f64() + samples[n / 2].as_secs_f64()) * 500.0;
    let p95 = samples[(n * 95).div_ceil(100) - 1].as_secs_f64() * 1000.0;
    (median, p95)
}

#[test]
fn independent_local_ipc_round_trip_measurement() {
    let mut samples = Vec::new();
    let mut auth = Vec::new();
    for _ in 0..30 {
        with_peer(
            offer(5000, 1000, 2),
            |mut p| {
                let context = p.serve_handshake();
                p.read(&context);
                p.write(&context, RESPONSE, 1, BODY);
            },
            |socket, offer| {
                let start = Instant::now();
                let mut s = Session::authenticate(socket, offer).unwrap();
                auth.push(start.elapsed());
                let start = Instant::now();
                assert!(s.invoke::<Echo>(&Empty {}).is_ok());
                samples.push(start.elapsed());
            },
        );
    }
    println!(
        "independent Unix IPC auth median/p95 ms {:?}; request/reply {:?}",
        timing(auth),
        timing(samples)
    );
}
