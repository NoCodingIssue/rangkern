use std::{
    fs::{self, DirBuilder},
    io::{BufRead, BufReader, Read, Write},
    os::unix::{fs::DirBuilderExt, net::UnixStream},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::mpsc::{self, Receiver},
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use crate::{
    bridge::{
        Access, Failure, IntegerRange, Offer, REQUEST, RESPONSE, Rejection, Reply, ResultSchema,
        Scope, Session,
    },
    verify::{Empty, Peer, child_channel, terminal_vectors, timing, verify_denials},
};

const BLENDER: &str = "/Applications/Blender.app/Contents/MacOS/Blender";
const SCRIPT: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../connectors/blender/verify_fixture.py"
);
const CAPABILITY: &str = "blender.scene.info";
const TIMELINE: &str = "blender.timeline.frame.set";
const PROJECT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");
const CHECKSUMS: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../connectors/blender/fixture.sha256"
));

fn pin_fixture(root: &Path) {
    for line in CHECKSUMS.lines() {
        let (expected, path) = line.split_once("  ").unwrap();
        let source = Path::new(PROJECT).join(path);
        const MAX_SOURCE_BYTES: usize = 64 * 1024;
        assert!(source.symlink_metadata().unwrap().is_file());
        let mut bytes = Vec::new();
        fs::File::open(source)
            .unwrap()
            .take((MAX_SOURCE_BYTES + 1) as u64)
            .read_to_end(&mut bytes)
            .unwrap();
        assert!(bytes.len() <= MAX_SOURCE_BYTES);
        assert!(
            verified_bytes(&bytes, expected),
            "fixture integrity failure"
        );
        let destination = root.join(path);
        fs::create_dir_all(destination.parent().unwrap()).unwrap();
        fs::write(destination, bytes).unwrap();
    }
    fs::write(root.join("fixture.sha256"), CHECKSUMS).unwrap();
}

fn verified_bytes(bytes: &[u8], expected: &str) -> bool {
    format!("{:x}", Sha256::digest(bytes)) == expected
}

#[test]
fn reviewed_fixture_rejects_substituted_source() {
    let (digest, path) = CHECKSUMS.lines().next().unwrap().split_once("  ").unwrap();
    let mut bytes = fs::read(Path::new(PROJECT).join(path)).unwrap();
    assert!(verified_bytes(&bytes, digest));
    bytes.push(b' ');
    assert!(!verified_bytes(&bytes, digest));
    let wrong = CHECKSUMS
        .lines()
        .nth(1)
        .unwrap()
        .split_once("  ")
        .unwrap()
        .0;
    assert!(!verified_bytes(&bytes[..bytes.len() - 1], wrong));
}

#[derive(Clone, Copy, Deserialize, Serialize, Debug, Eq, PartialEq)]
#[serde(rename_all = "snake_case")]
enum Engine {
    Eevee,
    Cycles,
    Workbench,
    Other,
}

#[derive(Deserialize, Serialize, Debug, Eq, PartialEq)]
#[serde(deny_unknown_fields)]
struct SceneInfo {
    blender_version: String,
    scene_available: bool,
    objects: u16,
    meshes: u16,
    armatures: u16,
    cameras: u16,
    lights: u16,
    frame_start: i32,
    frame_end: i32,
    frame_current: i32,
    render_engine: Engine,
    resolution_x: u32,
    resolution_y: u32,
    resolution_percentage: u8,
    active_camera: bool,
}

impl ResultSchema for SceneInfo {
    fn valid(&self) -> bool {
        let mut components = self.blender_version.split('.');
        let mut version = [0u16; 3];
        for item in &mut version {
            let Some(component) = components.next() else {
                return false;
            };
            if component.len() > 5 || !component.bytes().all(|byte| byte.is_ascii_digit()) {
                return false;
            }
            let Ok(part) = component.parse() else {
                return false;
            };
            *item = part;
        }
        components.next().is_none()
            && version[..2] == [3, 6]
            && self.scene_available
            && self.objects <= 4096
            && [self.meshes, self.armatures, self.cameras, self.lights]
                .into_iter()
                .map(u32::from)
                .sum::<u32>()
                <= u32::from(self.objects)
            && (1..=65_536).contains(&self.resolution_x)
            && (1..=65_536).contains(&self.resolution_y)
            && (1..=100).contains(&self.resolution_percentage)
            && self.frame_start <= self.frame_end
            && [self.frame_start, self.frame_end, self.frame_current]
                .into_iter()
                .all(|f| (-1_048_574..=1_048_574).contains(&f))
    }
}

struct Fixture {
    child: Child,
    root: PathBuf,
    messages: Receiver<String>,
    input: Option<UnixStream>,
}

impl Fixture {
    fn launch(count: u16, action: &str, ui: bool) -> Self {
        Self::launch_mode(count, action, ui, "legacy")
    }

    fn launch_mode(count: u16, action: &str, ui: bool, mode: &str) -> Self {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = std::env::temp_dir().join(format!("af-blender-{}-{stamp}", std::process::id()));
        DirBuilder::new().mode(0o700).create(&root).unwrap();
        for name in ["config", "scripts", "data"] {
            fs::create_dir(root.join(name)).unwrap();
        }
        let script = if mode == "legacy" {
            PathBuf::from(SCRIPT)
        } else {
            pin_fixture(&root);
            if mode == "consent" {
                root.join("connectors/blender/consent_fixture.py")
            } else {
                root.join("connectors/blender/verify_fixture.py")
            }
        };
        let mut command = Command::new(BLENDER);
        command
            .env_clear()
            .env("HOME", &root)
            .env("TMPDIR", &root)
            .env("BLENDER_USER_CONFIG", root.join("config"))
            .env("BLENDER_USER_SCRIPTS", root.join("scripts"))
            .env("BLENDER_USER_DATAFILES", root.join("data"))
            .env("AF_TEST_OBJECTS", count.to_string())
            .env("AF_TEST_ACTION", action)
            .env("AF_TEST_MODE", mode)
            .env("PYTHONDONTWRITEBYTECODE", "1")
            .current_dir(&root)
            .stdout(Stdio::piped())
            .stderr(fs::File::create(root.join("blender-test-stderr.log")).unwrap());
        if mode == "consent" {
            let digest = format!("{:x}", Sha256::digest(CHECKSUMS.as_bytes()));
            command.env("AF_TEST_INVENTORY_SHA256", digest);
        }
        if !ui {
            command.arg("--background");
        }
        command
            .args([
                "--factory-startup",
                "--disable-autoexec",
                "--python-exit-code",
                "1",
                "--python",
            ])
            .arg(script);
        let (mut process, parent) = child_channel(&mut command);
        let stdout = process.stdout.take().unwrap();
        let (send, messages) = mpsc::channel();
        thread::spawn(move || {
            for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                if line.starts_with("AF_") && send.send(line).is_err() {
                    break;
                }
            }
        });
        Self {
            child: process,
            root,
            messages,
            input: Some(parent),
        }
    }

    fn message(&self, marker: &str) -> String {
        self.wait_for(marker, Duration::from_secs(18))
    }

    fn wait_for(&self, marker: &str, timeout: Duration) -> String {
        let line = self.next_event(marker, timeout);
        line.strip_prefix(marker).unwrap().into()
    }

    fn next_event(&self, marker: &str, timeout: Duration) -> String {
        self.messages.recv_timeout(timeout).unwrap_or_else(|err| {
            let detail = fs::File::open(self.root.join("blender-test-stderr.log"))
                .ok()
                .map(|file| {
                    let mut bytes = Vec::new();
                    let _ = file.take(2048).read_to_end(&mut bytes);
                    String::from_utf8_lossy(&bytes).into_owned()
                })
                .unwrap_or_default();
            panic!("Blender fixture waiting for {marker}: {err}; {detail}");
        })
    }

    fn activate(&mut self, offer: &Offer, ui: bool) -> (UnixStream, SceneInfo) {
        let expected: SceneInfo = serde_json::from_str(&self.message("AF_READY ")).unwrap();
        (self.bootstrap(offer, ui), expected)
    }

    fn bootstrap(&mut self, offer: &Offer, ui: bool) -> UnixStream {
        offer.bootstrap(self.child.stdin.take().unwrap()).unwrap();
        assert_eq!(
            self.message("AF_ACTIVE "),
            if ui { "false" } else { "true" }
        );
        self.input.take().unwrap()
    }

    fn stats(&mut self) -> Value {
        let observed = serde_json::from_str(&self.message("AF_STATS ")).unwrap();
        self.wait_exit();
        observed
    }

    fn wait_exit(&mut self) {
        let until = Instant::now() + Duration::from_secs(10);
        loop {
            if let Some(status) = self.child.try_wait().unwrap() {
                assert!(status.success(), "{status}");
                break;
            }
            assert!(Instant::now() < until, "fixture failed to close");
            thread::sleep(Duration::from_millis(10));
        }
    }

    fn rss(&self) -> u32 {
        let data = Command::new("/bin/ps")
            .args(["-o", "rss=", "-p", &self.child.id().to_string()])
            .output()
            .unwrap();
        assert!(data.status.success());
        String::from_utf8(data.stdout)
            .unwrap()
            .trim()
            .parse()
            .unwrap()
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        if self.child.try_wait().ok().flatten().is_none() {
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn grant(max: u16) -> Offer {
    Offer::new(
        "blender",
        "agentforge.blender",
        CAPABILITY,
        40_000,
        8000,
        max,
    )
    .unwrap()
}

fn snapshot(s: &mut Session, expected: &SceneInfo) {
    let Reply::Ok { result } = s.invoke::<SceneInfo>(&Empty {}).unwrap() else {
        panic!("expected scene report");
    };
    assert_eq!(&result, expected);
}

fn series(stats: &Value, field: &str) -> (f64, f64) {
    timing(
        stats[field]
            .as_array()
            .unwrap()
            .iter()
            .map(|n| Duration::from_nanos(n.as_u64().unwrap()))
            .collect(),
    )
}

fn benchmark(count: u16, ui: bool) {
    let startup = Instant::now();
    let mut fixture = Fixture::launch(count, "none", ui);
    let offer = grant(1100);
    let (channel, expected) = fixture.activate(&offer, ui);
    let startup = startup.elapsed();
    let idle = fixture.rss();
    let authenticated = Instant::now();
    let mut session = Session::authenticate(channel, offer).unwrap();
    let authenticated = authenticated.elapsed();
    assert_eq!(expected.objects, count);
    assert_eq!(
        (
            expected.meshes,
            expected.cameras,
            expected.armatures,
            expected.lights
        ),
        (1, 1, 1, 1)
    );
    assert_eq!(
        (
            expected.frame_start,
            expected.frame_end,
            expected.frame_current
        ),
        (2, 31, 7)
    );
    assert!(expected.active_camera);
    let descriptor = rangkern_core::adapter::sdk::Descriptor::parse(include_bytes!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../sdk/examples/blender.json"
    )))
    .unwrap();
    descriptor.validate_input(CAPABILITY, b"{}").unwrap();
    descriptor
        .validate_output(CAPABILITY, &serde_json::to_vec(&expected).unwrap())
        .unwrap();
    verify_denials::<SceneInfo>(&mut session, CAPABILITY);
    for _ in 0..5 {
        snapshot(&mut session, &expected);
    }
    let mut samples = Vec::new();
    for _ in 0..50 {
        let t = Instant::now();
        snapshot(&mut session, &expected);
        samples.push(t.elapsed());
    }
    let mut observed_rss = vec![idle, fixture.rss()];
    for _ in 0..if ui { 2 } else { 4 } {
        for _ in 0..100 {
            snapshot(&mut session, &expected);
        }
        observed_rss.push(fixture.rss());
    }
    session.revoke();
    let stats = fixture.stats();
    let payload = serde_json::to_string(&expected).unwrap();
    // Successful response adds the JSON envelope plus the 45-byte wire overhead.
    let bytes = format!(r#"{{"status":"ok","result":{payload}}}"#).len() + 45;
    println!(
        "Blender {} {count} objs startup {:.3} ms auth {:.3} ms RTT {:?} inspection {:?} timer gap {:?} callback {:?} response {bytes} bytes process RSS KiB {observed_rss:?}",
        if ui { "interactive" } else { "background" },
        startup.as_secs_f64() * 1000.0,
        authenticated.as_secs_f64() * 1000.0,
        timing(samples),
        series(&stats, "inspection_ns"),
        series(&stats, "schedule_ns"),
        series(&stats, "pump_ns")
    );
    if count == 4 {
        println!("scene result {payload}");
    }
}

fn lifecycle(action: &str, ui: bool) {
    let mut fixture = Fixture::launch(4, action, ui);
    let offer = grant(20);
    let (channel, expected) = fixture.activate(&offer, ui);
    let mut session = Session::authenticate(channel, offer).unwrap();
    snapshot(&mut session, &expected);
    fixture.stats();
    assert_eq!(
        session.invoke::<SceneInfo>(&Empty {}),
        Err(Failure::Disconnected)
    );
    println!("Blender {action}: session closed and timer/load hook cleared");
}

fn malformed_request(payload: Option<&[u8]>) {
    let mut fixture = Fixture::launch(4, "none", false);
    let offer = grant(10);
    let (channel, _) = fixture.activate(&offer, false);
    channel
        .set_read_timeout(Some(Duration::from_secs(4)))
        .unwrap();
    channel
        .set_write_timeout(Some(Duration::from_secs(4)))
        .unwrap();
    let mut peer = Peer {
        socket: channel,
        offer,
    };
    let transcript = peer.connect([0x56; 32]);
    let request = br#"{"capability":"blender.scene.info","arguments":{}}"#;
    if let Some(bytes) = payload {
        peer.socket
            .write_all(&peer.frame(&transcript, REQUEST, 1, bytes))
            .unwrap();
    } else {
        let frame = peer.frame(&transcript, REQUEST, 1, request);
        peer.socket.write_all(&frame).unwrap();
        let (kind, sequence, _) = peer.read(&transcript);
        assert_eq!((kind, sequence), (RESPONSE, 1));
        peer.socket.write_all(&frame).unwrap();
    }
    assert_eq!(peer.socket.read(&mut [0]).unwrap(), 0);
    fixture.stats();
}

fn application_denial_and_expiry() {
    let mut fixture = Fixture::launch(4, "none", false);
    let offer = grant(1);
    let (channel, _) = fixture.activate(&offer, false);
    let mut wrong = offer;
    wrong.key[0] ^= 1;
    assert!(matches!(
        Session::authenticate(channel, wrong),
        Err(Failure::Disconnected)
    ));
    fixture.stats();

    let mut fixture = Fixture::launch(4, "none", false);
    fixture.message("AF_READY ");
    let offer = Offer::new("blender", "agentforge.blender", CAPABILITY, 400, 250, 1).unwrap();
    let channel = fixture.bootstrap(&offer, false);
    let mut session = Session::authenticate(channel, offer).unwrap();
    fixture.stats();
    assert_eq!(
        session.invoke::<SceneInfo>(&Empty {}),
        Err(Failure::Expired)
    );
    println!("Blender closed an unauthenticated peer and revoked an idle expired grant");
}

#[test]
#[ignore = "opt-in test launches the installed Blender 3.6.23 fixture on Monterey"]
fn installed_blender_reference() {
    assert!(Path::new(BLENDER).is_file());
    for count in [4, 128, 1024] {
        benchmark(count, false);
    }
    for action in ["stop", "replace", "load"] {
        lifecycle(action, false);
    }
    malformed_request(None);
    for payload in terminal_vectors() {
        malformed_request(Some(payload.as_bytes()));
    }
    malformed_request(Some(b"\xff"));
    application_denial_and_expiry();
    let mut fixture = Fixture::launch(4097, "none", false);
    let offer = grant(2);
    let (channel, _) = fixture.activate(&offer, false);
    let mut session = Session::authenticate(channel, offer).unwrap();
    assert_eq!(
        session.invoke::<SceneInfo>(&Empty {}).unwrap(),
        Reply::Error {
            error: Rejection::LimitExceeded
        }
    );
    session.revoke();
    fixture.stats();
}

#[test]
#[ignore = "opt-in interactive test launches a separate disposable Blender window"]
fn installed_blender_interactive() {
    assert!(Path::new(BLENDER).is_file());
    benchmark(128, true);
    for action in ["stop", "replace"] {
        lifecycle(action, true);
    }
}

#[derive(Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
struct FrameReport {
    previous_frame: i32,
    current_frame: i32,
    changed: bool,
}

impl ResultSchema for FrameReport {
    fn valid(&self) -> bool {
        self.changed == (self.previous_frame != self.current_frame)
            && (10..=120).contains(&self.current_frame)
            && (-1_048_574..=1_048_574).contains(&self.previous_frame)
    }
}

fn scoped(timeline: bool, count: u16, io: u32) -> Offer {
    Offer::with_scope(
        "blender",
        "agentforge.blender",
        if timeline { TIMELINE } else { CAPABILITY },
        40_000,
        io,
        count,
        Some(Scope {
            version: 1,
            resource: "fixture-scene",
            access: if timeline {
                Access::Mutating
            } else {
                Access::ReadOnly
            },
            integer_range: timeline.then_some(IntegerRange {
                field: "frame",
                min: 10,
                max: 120,
            }),
        }),
    )
    .unwrap()
}

fn frame(session: &mut Session, number: i32, previous: i32) {
    assert_eq!(
        session
            .invoke::<FrameReport>(&json!({"frame":number}))
            .unwrap(),
        Reply::Ok {
            result: FrameReport {
                previous_frame: previous,
                current_frame: number,
                changed: previous != number
            }
        }
    );
}

fn pilot_files(root: &Path) -> Vec<(PathBuf, [u8; 32])> {
    fn walk(path: &Path, files: &mut Vec<(PathBuf, [u8; 32])>) {
        for entry in fs::read_dir(path).unwrap() {
            let entry = entry.unwrap();
            let path = entry.path();
            if entry.file_type().unwrap().is_dir() {
                walk(&path, files);
            } else if entry.file_name() != "blender-test-stderr.log" {
                assert!(entry.file_type().unwrap().is_file());
                files.push((path.clone(), Sha256::digest(fs::read(path).unwrap()).into()));
            }
        }
    }
    let mut files = Vec::new();
    walk(root, &mut files);
    files.sort_unstable();
    files
}

fn pilot(ui: bool) {
    let start = Instant::now();
    let mut fixture = Fixture::launch_mode(4, "none", ui, "scoped_info");
    let offer = scoped(false, 20, 8000);
    let (socket, expected) = fixture.activate(&offer, ui);
    let ready = start.elapsed();
    let start = Instant::now();
    let mut read_only = Session::authenticate(socket, offer).unwrap();
    let auth = start.elapsed();
    let mut reads = Vec::new();
    for _ in 0..12 {
        let start = Instant::now();
        snapshot(&mut read_only, &expected);
        reads.push(start.elapsed());
    }
    assert_eq!(
        read_only
            .exchange::<SceneInfo>(
                br#"{"capability":"blender.timeline.frame.set","arguments":{"frame":120}}"#
            )
            .unwrap(),
        Reply::Error {
            error: Rejection::UnauthorizedCapability
        }
    );
    let scene_bytes = serde_json::to_vec(&expected).unwrap().len();
    read_only.revoke();
    assert_eq!(fixture.stats()["frame"], 7);
    println!(
        "Scoped read-only setup/auth {:.3}/{:.3} ms RTT {:?} result {scene_bytes} bytes",
        ready.as_secs_f64() * 1000.0,
        auth.as_secs_f64() * 1000.0,
        timing(reads)
    );

    let start = Instant::now();
    let mut fixture = Fixture::launch_mode(4, "none", ui, "timeline");
    let offer = scoped(true, 32, 8000);
    let (socket, expected) = fixture.activate(&offer, ui);
    assert_eq!(expected.frame_current, 7);
    let ready = start.elapsed();
    let before = fixture.rss();
    let files_before = pilot_files(&fixture.root);
    let start = Instant::now();
    let mut session = Session::authenticate(socket, offer).unwrap();
    let auth = start.elapsed();
    let warmed = fixture.rss();
    assert_eq!(
        session
            .invoke::<FrameReport>(&json!({"frame":121}))
            .unwrap(),
        Reply::Error {
            error: Rejection::ScopeViolation
        }
    );
    for malformed in [
        json!({"frame":true}),
        json!({"frame":120.0}),
        json!({"frame":"120"}),
        json!({"frame":120,"path":"fixture"}),
        json!({"frame":120,"python":"fixture"}),
    ] {
        assert_eq!(
            session.invoke::<FrameReport>(&malformed).unwrap(),
            Reply::Error {
                error: Rejection::InvalidArguments
            }
        );
    }
    let result = session
        .invoke::<FrameReport>(&json!({"frame":120}))
        .unwrap();
    let Reply::Ok { result } = result else {
        panic!("expected changed frame");
    };
    assert_eq!(
        result,
        FrameReport {
            previous_frame: 7,
            current_frame: 120,
            changed: true
        }
    );
    let frame_bytes = serde_json::to_vec(&result).unwrap().len();
    frame(&mut session, 120, 120);
    let mut times = Vec::new();
    let mut previous = 120;
    for index in 0..20 {
        let next = if index % 2 == 0 { 10 } else { 120 };
        let start = Instant::now();
        frame(&mut session, next, previous);
        times.push(start.elapsed());
        previous = next;
    }
    let after = fixture.rss();
    assert!(
        pilot_files(&fixture.root) == files_before,
        "file change before connector stop"
    );
    let start = Instant::now();
    session.revoke();
    let stats = fixture.stats();
    let cleanup = start.elapsed();
    assert_eq!(stats["frame"], 120);
    let recovery = fixture.root.join("quit.blend");
    let recovered_on_quit = recovery.is_file();
    assert!(ui || !recovered_on_quit);
    let mut final_files = pilot_files(&fixture.root);
    final_files.retain(|(path, _)| *path != recovery);
    assert!(
        final_files == files_before,
        "unexpected file change during cleanup"
    );
    println!(
        "Timeline setup/auth {:.3}/{:.3} ms RTT {:?} main-thread {:?} timer gap {:?} RSS pre-auth/auth/final {before}/{warmed}/{after} KiB cleanup {:.3} ms result {frame_bytes} bytes GUI recovery file {recovered_on_quit}",
        ready.as_secs_f64() * 1000.0,
        auth.as_secs_f64() * 1000.0,
        timing(times),
        series(&stats, "inspection_ns"),
        series(&stats, "schedule_ns"),
        cleanup.as_secs_f64() * 1000.0
    );
}

#[test]
#[ignore = "opt-in bounded playhead conformance launches installed Blender 3.6.23 in background"]
fn authorized_pilot_background() {
    pilot(false);
    for action in ["unsafe", "replace", "load", "busy"] {
        let mut fixture = Fixture::launch_mode(4, action, false, "timeline");
        let offer = scoped(true, 5, if action == "busy" { 150 } else { 8000 });
        let (socket, _) = fixture.activate(&offer, false);
        if action == "busy" {
            assert!(matches!(
                Session::authenticate(socket, offer),
                Err(Failure::Timeout)
            ));
            assert_eq!(fixture.stats()["frame"], 7);
            continue;
        }
        let mut session = Session::authenticate(socket, offer).unwrap();
        if action == "unsafe" {
            assert_eq!(
                session
                    .invoke::<FrameReport>(&json!({"frame":120}))
                    .unwrap(),
                Reply::Error {
                    error: Rejection::ApplicationUnavailable
                }
            );
            session.revoke();
            assert_eq!(fixture.stats()["frame"], 7);
        } else {
            frame(&mut session, 120, 7);
            fixture.stats();
            assert_eq!(
                session.invoke::<FrameReport>(&json!({"frame":10})),
                Err(Failure::Disconnected)
            );
        }
        println!("Timeline fixture {action} control passed");
    }
    let mut fixture = Fixture::launch_mode(4, "queued", false, "timeline");
    let offer = scoped(true, 5, 8000);
    let (socket, _) = fixture.activate(&offer, false);
    socket
        .set_read_timeout(Some(Duration::from_secs(4)))
        .unwrap();
    let mut peer = Peer { socket, offer };
    let transcript = peer.connect([0x37; 32]);
    let first = peer.frame(
        &transcript,
        REQUEST,
        1,
        br#"{"capability":"blender.timeline.frame.set","arguments":{"frame":120}}"#,
    );
    let queued = peer.frame(
        &transcript,
        REQUEST,
        2,
        br#"{"capability":"blender.timeline.frame.set","arguments":{"frame":10}}"#,
    );
    peer.socket.write_all(&[first, queued].concat()).unwrap();
    assert_eq!(peer.read(&transcript).1, 1);
    assert_eq!(fixture.stats()["frame"], 120);
    match peer.socket.read(&mut [0]) {
        Ok(0) => {}
        Err(error) if error.kind() == std::io::ErrorKind::ConnectionReset => {}
        other => panic!("queued request escaped revocation: {other:?}"),
    }
}

#[test]
#[ignore = "opt-in bounded playhead conformance launches separate disposable Blender GUI instances"]
fn authorized_pilot_interactive() {
    let mut passed = 0;
    for run in 1..=3 {
        println!("Interactive scoped pilot attempt {run}");
        let success = std::panic::catch_unwind(|| pilot(true)).is_ok();
        println!("Interactive scoped pilot attempt {run} passed={success}");
        passed += usize::from(success);
    }
    assert_eq!(passed, 3);
}

#[test]
#[ignore = "opt-in GUI smoke opens a disposable consent panel without approving it"]
fn consent_panel_stays_inactive() {
    for (premature, expected) in [
        (false, "client_disconnected"),
        (true, "premature_client_data"),
    ] {
        let started = Instant::now();
        let mut fixture = Fixture::launch_mode(4, "none", true, "consent");
        let _: SceneInfo = serde_json::from_str(&fixture.message("AF_READY ")).unwrap();
        let ready = started.elapsed();
        let mut socket = fixture.input.take().unwrap();
        socket.set_nonblocking(true).unwrap();
        assert_eq!(
            socket.read(&mut [0]).unwrap_err().kind(),
            std::io::ErrorKind::WouldBlock
        );
        let released = Instant::now();
        if premature {
            socket.write_all(b"x").unwrap();
        } else {
            drop(socket);
        }
        assert_eq!(fixture.message("AF_TERMINAL "), format!("\"{expected}\""));
        fixture.wait_exit();
        println!(
            "Consent fixture ready {:.3} ms, {expected} cleanup {:.3} ms",
            ready.as_secs_f64() * 1000.0,
            released.elapsed().as_secs_f64() * 1000.0
        );
    }
}

#[test]
#[ignore = "requires a person to use the disposable Blender consent panel"]
fn manual_read_only_consent() {
    let expected = std::env::var("AF_MANUAL_CONSENT")
        .expect("select approve or reject as expected manual result");
    assert!(matches!(expected.as_str(), "approve" | "reject"));
    let mut fixture = Fixture::launch_mode(4, "none", true, "consent");
    let baseline: SceneInfo = serde_json::from_str(&fixture.message("AF_READY ")).unwrap();
    println!(
        "In the disposable Blender window, open the 3D Viewport sidebar with N and select Rangkern."
    );
    let event = fixture.next_event("AF_DECISION ", Duration::from_secs(95));
    let mut socket = fixture.input.take().unwrap();
    let Some(decision) = event.strip_prefix("AF_DECISION ") else {
        if let Some(reason) = event.strip_prefix("AF_TERMINAL ") {
            verify_ungranted_shutdown(fixture, &mut socket);
            panic!(
                "No human consent decision. Fixture closed without bootstrap or operation. Terminal state {reason}"
            );
        }
        panic!("Unexpected fixture event before the consent decision");
    };
    if expected == "reject" {
        assert_eq!(decision, "\"rejected\"");
        assert_eq!(fixture.message("AF_TERMINAL "), "\"rejected\"");
        println!(
            "Blender reported an explicit rejection. Checking the untouched channel and cleanup."
        );
        verify_ungranted_shutdown(fixture, &mut socket);
        println!("Rejected without bootstrap or operation.");
        return;
    }
    assert_eq!(decision, "\"approved\"");
    let offer = scoped(false, 4, 8000);
    offer
        .bootstrap(fixture.child.stdin.take().unwrap())
        .unwrap();
    let consent_ms: f64 = serde_json::from_str(&fixture.message("AF_ACTIVE ")).unwrap();
    let started = Instant::now();
    let mut session = Session::authenticate(socket, offer).unwrap();
    let authentication = started.elapsed();
    let started = Instant::now();
    snapshot(&mut session, &baseline);
    println!(
        "Scene info verified. Consent handling {consent_ms:.3} ms, authentication {:.3} ms, read-only round trip {:.3} ms.",
        authentication.as_secs_f64() * 1000.0,
        started.elapsed().as_secs_f64() * 1000.0
    );
    println!("Click Revoke Access within the same 40-second grant.");
    let terminal = fixture.wait_for("AF_TERMINAL ", Duration::from_secs(45));
    if terminal != "\"revoked\"" {
        verify_manual_cleanup(fixture);
        panic!("Explicit human revocation was not observed. Terminal state {terminal}");
    }
    assert_eq!(
        session.invoke::<SceneInfo>(&Empty {}),
        Err(Failure::Disconnected)
    );
    verify_manual_cleanup(fixture);
    println!("Verified the grant, scene info, application-side revocation and cleanup.");
}

fn verify_ungranted_shutdown(fixture: Fixture, socket: &mut UnixStream) {
    verify_manual_cleanup(fixture);
    socket.set_nonblocking(true).unwrap();
    assert_eq!(socket.read(&mut [0]).unwrap(), 0);
}

fn verify_manual_cleanup(mut fixture: Fixture) {
    fixture.wait_exit();
    let root = fixture.root.clone();
    drop(fixture);
    assert!(
        !root.exists(),
        "disposable consent directory remains after cleanup"
    );
}
