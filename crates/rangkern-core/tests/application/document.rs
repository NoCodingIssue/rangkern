use std::{
    io::{Read, Write},
    os::unix::net::UnixStream,
    process::{Child, Command, Stdio},
    thread,
    time::{Duration, Instant},
};

use rangkern_core::adapter::sdk::Descriptor;
use serde::{Deserialize, Serialize, de::DeserializeOwned};

use crate::{
    bridge::{
        Access, Failure, Offer, REQUEST, RESPONSE, Rejection, Reply, ResultSchema, Scope, Session,
    },
    verify::{Empty, Peer, child_channel, terminal_vectors, timing, verify_denials},
};

const INFO: &str = "document.info";
const STATISTICS: &str = "document.statistics";
const SCRIPT: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../sdk/examples/document_service.py"
);
const DESCRIPTOR: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../sdk/examples/document.json"
));

#[derive(Deserialize, Serialize, Debug, Eq, PartialEq)]
#[serde(deny_unknown_fields)]
struct Info {
    characters: u16,
    lines: u16,
}

impl ResultSchema for Info {
    fn valid(&self) -> bool {
        self.lines <= self.characters && self.characters <= 10_000
    }
}

#[derive(Deserialize, Serialize, Debug, Eq, PartialEq)]
#[serde(deny_unknown_fields)]
struct Statistics {
    words: u16,
    lines: u16,
}

impl ResultSchema for Statistics {
    fn valid(&self) -> bool {
        self.words <= 10_000 && self.lines <= 10_000
    }
}

#[derive(Serialize)]
struct Options {
    include_blank_lines: bool,
}

struct Fixture(Child);

impl Fixture {
    fn start(offer: &Offer) -> (Self, UnixStream) {
        Self::start_mode(offer, false)
    }

    fn start_mode(offer: &Offer, scoped: bool) -> (Self, UnixStream) {
        let mut command = Command::new("python3");
        command
            .env_clear()
            .env("PATH", std::env::var_os("PATH").unwrap_or_default())
            .env("AF_TEST_SCOPED", if scoped { "1" } else { "0" })
            .args(["-I", "-B", SCRIPT])
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        let (mut child, socket) = child_channel(&mut command);
        offer.bootstrap(child.stdin.take().unwrap()).unwrap();
        (Self(child), socket)
    }

    fn finish(&mut self) {
        let deadline = Instant::now() + Duration::from_secs(4);
        loop {
            if let Some(status) = self.0.try_wait().unwrap() {
                assert!(status.success());
                return;
            }
            assert!(Instant::now() < deadline, "document fixture exit deadline");
            thread::sleep(Duration::from_millis(5));
        }
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        if self.0.try_wait().ok().flatten().is_none() {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }
}

fn grant(capability: &'static str, requests: u16) -> Offer {
    Offer::new(
        "document-fixture",
        "agentforge.document",
        capability,
        12_000,
        3000,
        requests,
    )
    .unwrap()
}

fn payload<R: DeserializeOwned>(reply: Reply<R>) -> R {
    match reply {
        Reply::Ok { result } => result,
        Reply::Error { .. } => panic!("expected a verified document result"),
    }
}

#[test]
#[ignore = "opt-in cross-language fixture requires Python 3, outside the core runtime"]
fn document_conformance() {
    let descriptor = Descriptor::parse(DESCRIPTOR).unwrap();
    let discovered = serde_json::to_value(&descriptor).unwrap();
    let ids = discovered["capabilities"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["id"].as_str().unwrap())
        .collect::<Vec<_>>();
    assert_eq!(ids, [INFO, STATISTICS]);

    let offer = grant(INFO, 5);
    let (mut fixture, socket) = Fixture::start(&offer);
    let mut info = Session::authenticate(socket, offer).unwrap();
    verify_denials::<Info>(&mut info, INFO);
    let report = payload(info.invoke::<Info>(&Empty {}).unwrap());
    assert_eq!(
        report,
        Info {
            characters: 23,
            lines: 3
        }
    );
    descriptor.validate_input(INFO, b"{}").unwrap();
    descriptor
        .validate_output(INFO, &serde_json::to_vec(&report).unwrap())
        .unwrap();
    assert_eq!(
        info.exchange::<Info>(
            br#"{"capability":"document.statistics","arguments":{"include_blank_lines":true}}"#
        )
        .unwrap(),
        Reply::Error {
            error: Rejection::UnauthorizedCapability
        }
    );
    fixture.finish();
    assert_eq!(info.invoke::<Info>(&Empty {}), Err(Failure::Limit));

    let offer = grant(STATISTICS, 100);
    let started = Instant::now();
    let (mut fixture, socket) = Fixture::start(&offer);
    let startup = started.elapsed();
    let started = Instant::now();
    let mut stats = Session::authenticate(socket, offer).unwrap();
    let authentication = started.elapsed();
    verify_denials::<Statistics>(&mut stats, STATISTICS);
    assert_eq!(
        stats.invoke::<Statistics>(&Empty {}).unwrap(),
        Reply::Error {
            error: Rejection::InvalidArguments
        }
    );
    let mut samples = Vec::new();
    for i in 0..55 {
        let args = Options {
            include_blank_lines: i % 2 == 0,
        };
        descriptor
            .validate_input(STATISTICS, &serde_json::to_vec(&args).unwrap())
            .unwrap();
        let started = Instant::now();
        let result = payload(stats.invoke::<Statistics>(&args).unwrap());
        if i >= 5 {
            samples.push(started.elapsed());
        }
        assert_eq!(
            result,
            Statistics {
                words: 4,
                lines: if args.include_blank_lines { 3 } else { 2 }
            }
        );
        descriptor
            .validate_output(STATISTICS, &serde_json::to_vec(&result).unwrap())
            .unwrap();
    }
    stats.revoke();
    fixture.finish();
    println!(
        "document startup {:.3} ms auth {:.3} ms stats median/p95 ms {:?}",
        startup.as_secs_f64() * 1000.0,
        authentication.as_secs_f64() * 1000.0,
        timing(samples)
    );

    for raw in terminal_vectors() {
        let offer = grant(INFO, 3);
        let (mut fixture, socket) = Fixture::start(&offer);
        socket
            .set_read_timeout(Some(Duration::from_secs(3)))
            .unwrap();
        let mut writer = Peer { offer, socket };
        let context = writer.connect([0x42; 32]);
        let record = writer.frame(&context, REQUEST, 1, raw.as_bytes());
        writer.socket.write_all(&record).unwrap();
        assert_eq!(writer.socket.read(&mut [0]).unwrap(), 0);
        fixture.finish();
    }

    let offer = grant(INFO, 3);
    let (mut fixture, socket) = Fixture::start(&offer);
    socket
        .set_read_timeout(Some(Duration::from_secs(3)))
        .unwrap();
    let mut writer = Peer { offer, socket };
    let context = writer.connect([0x55; 32]);
    let record = writer.frame(
        &context,
        REQUEST,
        1,
        br#"{"capability":"document.info","arguments":{}}"#,
    );
    for chunk in record.chunks(7) {
        writer.socket.write_all(chunk).unwrap();
    }
    let (kind, sequence, bytes) = writer.read(&context);
    assert_eq!((kind, sequence), (RESPONSE, 1));
    let response = payload(serde_json::from_slice::<Reply<Info>>(&bytes).unwrap());
    assert_eq!(
        response,
        Info {
            characters: 23,
            lines: 3
        }
    );
    println!(
        "independent document.info wire response {} bytes",
        bytes.len() + 45
    );
    writer.socket.write_all(&record).unwrap();
    assert_eq!(writer.socket.read(&mut [0]).unwrap(), 0);
    fixture.finish();
}

#[test]
#[ignore = "opt-in scoped conformance requires Python 3 for the independent document peer"]
fn scoped_document_conformance() {
    let offer = Offer::with_scope(
        "document-fixture",
        "agentforge.document",
        INFO,
        12_000,
        3000,
        2,
        Some(Scope {
            version: 1,
            resource: "fixture-text",
            access: Access::ReadOnly,
            integer_range: None,
        }),
    )
    .unwrap();
    let (mut fixture, socket) = Fixture::start_mode(&offer, true);
    let mut session = Session::authenticate(socket, offer).unwrap();
    assert_eq!(
        payload(session.invoke::<Info>(&Empty {}).unwrap()),
        Info {
            characters: 23,
            lines: 3
        }
    );
    assert_eq!(
        session
            .exchange::<Info>(br#"{"capability":"document.statistics","arguments":{}}"#)
            .unwrap(),
        Reply::Error {
            error: Rejection::UnauthorizedCapability
        }
    );
    fixture.finish();
    assert_eq!(session.invoke::<Info>(&Empty {}), Err(Failure::Limit));
}
