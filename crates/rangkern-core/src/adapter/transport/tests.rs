use super::*;
use std::{
    env,
    path::PathBuf,
    process::{Command, Stdio},
    sync::OnceLock,
    thread,
    time::Duration,
};

const MANIFEST: &[u8] = include_bytes!("../../../../../examples/adapters/echo/adapter.json");
const SECRET: &str = "RANGKERN_ADAPTER_TEST_SECRET";

pub(crate) fn fixture() -> &'static Path {
    static FIXTURE: OnceLock<PathBuf> = OnceLock::new();
    FIXTURE.get_or_init(|| {
        let path = env::current_exe().unwrap();
        let fixture = path.ancestors().find_map(|parent| {
            let candidate = parent.join("examples/rangkern-reference-adapter");
            candidate.is_file().then_some(candidate)
        }).expect("Cargo example missing: build --example rangkern-reference-adapter before a --lib-only test run");
        // The first execution on Monterey can take longer than test deadlines.
        let outcome = crate::executor::execute(&fixture, &env::temp_dir(), &[OsStr::new("warm")],
            Limits { timeout_ms: 3000, ..Limits::default() }).unwrap();
        assert_eq!(outcome.exit_code, Some(0));
        fixture
    })
}

fn manifest(timeout_ms: u32) -> Manifest {
    let mut data: serde_json::Value = serde_json::from_slice(MANIFEST).unwrap();
    data["resource_limits"]["timeout_ms"] = timeout_ms.into();
    Manifest::parse(&serde_json::to_vec(&data).unwrap()).unwrap()
}

fn text(value: &str) -> Fields {
    Fields(BTreeMap::from([(
        "text".into(),
        Value::String(value.into()),
    )]))
}

fn run(
    mode: &str,
    capability: &str,
    arguments: &Fields,
    limits: &Manifest,
) -> Result<Reply, TransportError> {
    exchange(
        Some(TrustedFixture {
            executable: fixture(),
            directory: &env::temp_dir(),
            args: &[OsStr::new(mode)],
            _seal: FixtureSeal::Reviewed,
            #[cfg(target_os = "macos")]
            approval: None,
        }),
        limits,
        1,
        "req-1",
        capability,
        arguments,
    )
}

fn fails(result: Result<Reply, TransportError>, expected: TransportError) {
    assert_eq!(result.err(), Some(expected));
}

#[test]
fn reference_adapter_round_trip_preserves_literal_text_and_reports_target() {
    let manifest = manifest(3000);
    let literal = "quote \"; | &雪\n\0";
    let echo = run("", "example.echo", &text(literal), &manifest).unwrap();
    assert_eq!(echo.response.status, Status::Ok);
    assert_eq!(
        echo.response.result.unwrap().0["text"],
        Value::String(literal.into())
    );
    let info = run("", "example.info", &Fields::default(), &manifest).unwrap();
    let result = info.response.result.unwrap().0;
    assert_eq!(result["os"], Value::String(env::consts::OS.into()));
    assert_eq!(result["arch"], Value::String(env::consts::ARCH.into()));
}

#[test]
fn rejects_untrusted_manifest_and_unenforced_permissions() {
    let manifest = manifest(3000);
    fails(
        exchange(
            None,
            &manifest,
            1,
            "req-1",
            "example.info",
            &Fields::default(),
        ),
        TransportError::Untrusted,
    );
    for (field, value) in [
        ("required_permissions", serde_json::json!(["network"])),
        (
            "execution",
            serde_json::json!({"mode":"one_request_per_process","isolation":"os_sandbox"}),
        ),
    ] {
        let mut data: serde_json::Value = serde_json::from_slice(MANIFEST).unwrap();
        data[field] = value;
        let manifest = Manifest::parse(&serde_json::to_vec(&data).unwrap()).unwrap();
        fails(
            run("", "example.info", &Fields::default(), &manifest),
            TransportError::PermissionsUnavailable,
        );
    }
}

#[test]
fn validates_request_mapping_version_and_encoded_size_before_spawn() {
    let manifest = manifest(3000);
    let fixture = TrustedFixture {
        executable: Path::new("/never-selected"),
        directory: Path::new("/"),
        args: &[],
        _seal: FixtureSeal::Reviewed,
        #[cfg(target_os = "macos")]
        approval: None,
    };
    fails(
        exchange(
            Some(fixture),
            &manifest,
            99,
            "req-1",
            "example.info",
            &Fields::default(),
        ),
        TransportError::UnsupportedProtocol,
    );
    fails(
        run("", "example.missing", &Fields::default(), &manifest),
        TransportError::UnknownCapability,
    );
    fails(
        run("", "example.echo", &Fields::default(), &manifest),
        TransportError::InvalidRequest,
    );
    fails(
        run("", "example.info", &text("extra"), &manifest),
        TransportError::InvalidRequest,
    );
    fails(
        run("", "example.echo", &text(&"\0".repeat(50_000)), &manifest),
        TransportError::RequestTooLarge,
    );
}

#[test]
fn rejects_mismatched_incomplete_oversized_and_unsolicited_responses() {
    let manifest = manifest(3000);
    for (mode, error) in [
        ("mismatch-id", TransportError::MismatchedRequestId),
        ("mismatch-capability", TransportError::MismatchedCapability),
        ("version", TransportError::UnsupportedProtocol),
        ("malformed", TransportError::InvalidResponse),
        ("duplicate", TransportError::InvalidResponse),
        ("extra", TransportError::InvalidResponse),
        ("oversized", TransportError::OversizedResponse),
        ("invalid-utf8", TransportError::InvalidUtf8),
    ] {
        fails(
            run(mode, "example.info", &Fields::default(), &manifest),
            error,
        );
    }
}

#[test]
fn separates_adapter_errors_stderr_and_process_exit() {
    let manifest = manifest(3000);
    let error = run(
        "adapter-error",
        "example.info",
        &Fields::default(),
        &manifest,
    )
    .unwrap();
    assert_eq!(error.response.status, Status::Error);
    assert_eq!(error.response.error.unwrap().code, "fixture_error");
    let diagnostics = run("stderr", "example.info", &Fields::default(), &manifest).unwrap();
    assert_eq!(diagnostics.response.status, Status::Ok);
    assert!(diagnostics.stderr.truncated);
    assert_eq!(diagnostics.stderr.text, "D".repeat(1024));
    fails(
        run("nonzero", "example.info", &Fields::default(), &manifest),
        TransportError::Process(ErrorCode::ChildExit),
    );
}

#[test]
fn aborts_slow_adapter_blocked_stdin_and_inherited_stdout_on_deadline() {
    let manifest = manifest(220);
    for mode in ["slow", "retain", "no-read"] {
        let arguments = text(&"\0".repeat(40_000));
        let start = Instant::now();
        let actual = run(mode, "example.echo", &arguments, &manifest).err();
        assert_eq!(
            actual,
            Some(TransportError::Process(ErrorCode::Timeout)),
            "{mode}"
        );
        assert!(start.elapsed() < Duration::from_secs(2), "{mode}");
    }
}

#[test]
fn handles_partial_stdin_and_broken_pipe() {
    let manifest = manifest(1000);
    let large = text(&"\0".repeat(40_000));
    // The same large request reaches the reader completely, then produces a
    // response beyond the fixture manifest's independent stdout budget.
    fails(
        run("", "example.echo", &large, &manifest),
        TransportError::OversizedResponse,
    );
    fails(
        run("broken-stdin", "example.echo", &large, &manifest),
        TransportError::Process(ErrorCode::ProcessIoFailed),
    );
}

#[test]
fn reports_startup_failure_without_leaking_the_path() {
    let nonexistent = fixture().join("child");
    let manifest = manifest(3000);
    fails(
        exchange(
            Some(TrustedFixture {
                executable: &nonexistent,
                directory: &env::temp_dir(),
                args: &[],
                _seal: FixtureSeal::Reviewed,
                #[cfg(target_os = "macos")]
                approval: None,
            }),
            &manifest,
            1,
            "req-1",
            "example.info",
            &Fields::default(),
        ),
        TransportError::Process(ErrorCode::SpawnFailed),
    );
}

#[test]
#[ignore = "trusted transport environment driver invoked by parent test"]
fn secret_driver() {
    assert_eq!(env::var(SECRET).as_deref(), Ok("dummy-test-secret"));
    let result = run(
        "secret",
        "example.info",
        &Fields::default(),
        &manifest(3000),
    )
    .unwrap();
    assert_eq!(result.response.status, Status::Ok);
    assert!(result.stderr.text.is_empty());
}

#[test]
fn adapter_cannot_read_inherited_secret() {
    let mut child = Command::new(env::current_exe().unwrap())
        .args([
            "--exact",
            "adapter::transport::tests::secret_driver",
            "--ignored",
        ])
        .env(SECRET, "dummy-test-secret")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(8);
    while Instant::now() < deadline {
        if let Some(status) = child.try_wait().unwrap() {
            assert!(status.success(), "{status}");
            return;
        }
        thread::sleep(Duration::from_millis(10));
    }
    let _ = child.kill();
    let cleanup = Instant::now() + Duration::from_millis(250);
    while Instant::now() < cleanup && child.try_wait().unwrap().is_none() {
        thread::sleep(Duration::from_millis(1));
    }
    panic!("environment driver timed out");
}

#[test]
#[ignore = "opt-in release adapter round-trip and JSON benchmark"]
fn benchmark_adapter() {
    use std::hint::black_box;

    fn measure(samples: usize, mut call: impl FnMut() -> Duration) -> (Duration, Duration) {
        for _ in 0..5 {
            call();
        }
        let mut results: Vec<_> = (0..samples).map(|_| call()).collect();
        results.sort_unstable();
        (
            (results[(samples - 1) / 2] + results[samples / 2]) / 2,
            results[(samples * 95).div_ceil(100) - 1],
        )
    }

    let fixture = fixture();
    let manifest = manifest(3000);
    let arguments = text("Hello Rangkern");
    let limits = manifest.0.resource_limits.unwrap();
    let request = encode(1, "req-1", "example.echo", &arguments, limits).unwrap();
    let direct_call = || {
        let mut child = Command::new(fixture)
            .env_clear()
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        child.stdin.take().unwrap().write_all(&request).unwrap();
        let result = child.wait_with_output().unwrap();
        assert!(result.status.success(), "{result:?}");
        result.stdout
    };
    let response = direct_call();
    let encode_result = measure(1000, || {
        let start = Instant::now();
        black_box(encode(1, "req-1", "example.echo", black_box(&arguments), limits).unwrap());
        start.elapsed()
    });
    let decode_result = measure(1000, || {
        let start = Instant::now();
        black_box(decode(black_box(&response), "req-1", "example.echo").unwrap());
        start.elapsed()
    });
    let direct = measure(50, || {
        let start = Instant::now();
        black_box(direct_call());
        start.elapsed()
    });
    let round_trip = measure(50, || {
        let start = Instant::now();
        black_box(run("", "example.echo", &arguments, &manifest).unwrap());
        start.elapsed()
    });
    let mut short = serde_json::to_value(&manifest).unwrap();
    short["resource_limits"]["timeout_ms"] = 75.into();
    let short = Manifest::parse(&serde_json::to_vec(&short).unwrap()).unwrap();
    let cleanup = measure(50, || {
        let start = Instant::now();
        fails(
            run("no-read", "example.echo", &arguments, &short),
            TransportError::Process(ErrorCode::Timeout),
        );
        start.elapsed().saturating_sub(Duration::from_millis(75))
    });
    println!(
        "wire encode median/p95: {:?} / {:?}",
        encode_result.0, encode_result.1
    );
    println!(
        "wire decode median/p95: {:?} / {:?}",
        decode_result.0, decode_result.1
    );
    println!("direct fixture median/p95: {:?} / {:?}", direct.0, direct.1);
    println!(
        "round trip median/p95: {:?} / {:?}",
        round_trip.0, round_trip.1
    );
    println!(
        "engine median delta: {:.3} ms",
        (round_trip.0.as_secs_f64() - direct.0.as_secs_f64()) * 1000.0
    );
    println!(
        "timeout cleanup median/p95: {:?} / {:?}",
        cleanup.0, cleanup.1
    );
}
