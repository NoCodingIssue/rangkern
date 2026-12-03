use std::{
    env,
    fs::{self, DirBuilder},
    io::Write,
    os::unix::{fs::DirBuilderExt, net::UnixListener},
    path::PathBuf,
    process,
    sync::{
        Barrier,
        atomic::{AtomicUsize, Ordering},
    },
};

use super::*;

const SECRET_KEY: &str = "RANGKERN_TEST_SECRET";
const SECRET_VALUE: &str = "rangkern-test-dummy-secret";

fn fixture_args(test: &str) -> [&OsStr; 4] {
    [
        OsStr::new("--exact"),
        OsStr::new(test),
        OsStr::new("--nocapture"),
        OsStr::new("--ignored"),
    ]
}

fn invoke(test: &str, limits: Limits) -> Outcome {
    invoke_with(test, limits, &[])
}

fn invoke_with(test: &str, limits: Limits, extra: &[&OsStr]) -> Outcome {
    let mut args = fixture_args(test).to_vec();
    args.extend_from_slice(extra);
    execute(
        &env::current_exe().unwrap(),
        &env::temp_dir(),
        &args,
        limits,
    )
    .unwrap_or_else(|error| panic!("fixture failed: {error:?}"))
}

// These fixture modes are explicitly run by a separate test process.
#[test]
#[ignore = "trusted subprocess fixture"]
fn fixture_fast() {}

#[test]
#[ignore = "trusted subprocess fixture"]
fn fixture_streams() {
    let ready = Barrier::new(2);
    thread::scope(|scope| {
        scope.spawn(|| {
            let stderr = [b'B'; 8192];
            ready.wait();
            for _ in 0..128 {
                io::stderr().lock().write_all(&stderr).unwrap();
            }
        });
        let stdout = [b'A'; 8192];
        ready.wait();
        for _ in 0..128 {
            io::stdout().lock().write_all(&stdout).unwrap();
        }
    });
}

#[test]
#[ignore = "trusted subprocess fixture"]
fn fixture_sleep() {
    thread::sleep(Duration::from_secs(3));
}

#[test]
#[ignore = "trusted subprocess fixture"]
#[allow(
    clippy::zombie_processes,
    reason = "fixture intentionally leaves a bounded descendant holding the streams"
)]
fn fixture_inherited_streams() {
    let _nested = spawn_observed_descendant().unwrap();
    report_group();
    process::exit(0);
}

#[test]
#[ignore = "trusted subprocess fixture"]
fn fixture_live_group_leader() {
    let mut descendant = spawn_observed_descendant().unwrap();
    report_group();
    assert!(descendant.wait().unwrap().success());
}

fn report_group() {
    let group = unix_group::current_group();
    assert_eq!(u32::try_from(group).unwrap(), process::id());
    println!("descendant-started group={group}");
}

fn spawn_observed_descendant() -> io::Result<Child> {
    let socket = observer_argument();
    let mut command = Command::new(env::current_exe()?);
    command
        .args(fixture_args("executor::tests::fixture_observed_descendant"))
        .args([OsStr::new("--skip"), &socket]);
    if Path::new(&socket).file_name() == Some(OsStr::new("changed-group.sock")) {
        command.process_group(0);
    }
    command.spawn()
}

fn observer_argument() -> std::ffi::OsString {
    env::args_os()
        .find(|arg| arg.as_encoded_bytes().ends_with(b".sock"))
        .expect("fixture needs observer socket path")
}

#[test]
#[ignore = "trusted subprocess fixture"]
fn fixture_observed_descendant() {
    let mut observer = UnixStream::connect(observer_argument()).unwrap();
    writeln!(observer, "{}", unix_group::current_group()).unwrap();
    // Hold both inherited capture handles and the independent observer socket.
    // Natural exit is bounded and produces a distinct marker.
    thread::sleep(Duration::from_secs(3));
    writeln!(observer, "natural-exit").unwrap();
}

struct Observer {
    listener: UnixListener,
    socket: PathBuf,
    directory: PathBuf,
}

impl Observer {
    fn new(detached: bool) -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let sequence = NEXT.fetch_add(1, Ordering::Relaxed);
        let directory = env::temp_dir().join(format!("af-{}-{sequence}", process::id()));
        DirBuilder::new().mode(0o700).create(&directory).unwrap();
        let socket = directory.join(if detached {
            "changed-group.sock"
        } else {
            "observe.sock"
        });
        let listener = UnixListener::bind(&socket).unwrap();
        listener.set_nonblocking(true).unwrap();
        Self {
            listener,
            socket,
            directory,
        }
    }

    fn accept(&self) -> UnixStream {
        let deadline = Instant::now() + Duration::from_millis(500);
        loop {
            match self.listener.accept() {
                Ok((stream, _)) => {
                    stream.set_nonblocking(true).unwrap();
                    return stream;
                }
                Err(error)
                    if error.kind() == io::ErrorKind::WouldBlock && Instant::now() < deadline =>
                {
                    thread::sleep(POLL_INTERVAL);
                }
                Err(error) => panic!("descendant did not connect: {error}"),
            }
        }
    }
}

impl Drop for Observer {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.socket);
        let _ = fs::remove_dir(&self.directory);
    }
}

fn observed_invocation(test: &str, detached: bool) -> (Outcome, UnixStream) {
    let observer = Observer::new(detached);
    let extra = [OsStr::new("--skip"), observer.socket.as_os_str()];
    let outcome = invoke_with(
        test,
        Limits {
            timeout_ms: 500,
            ..Limits::default()
        },
        &extra,
    );
    (outcome, observer.accept())
}

fn reported_group(outcome: &Outcome) -> libc::pid_t {
    let marker = "descendant-started group=";
    outcome
        .stdout
        .text
        .split_once(marker)
        .and_then(|(_, value)| value.lines().next())
        .and_then(|value| value.parse().ok())
        .expect("group leader did not report readiness")
}

fn read_observation(mut observer: UnixStream, timeout: Duration) -> String {
    let deadline = Instant::now() + timeout;
    let mut observation = Vec::new();
    let mut buffer = [0; 64];
    loop {
        assert!(Instant::now() < deadline, "observer did not reach EOF");
        match observer.read(&mut buffer) {
            Ok(0) => return String::from_utf8(observation).unwrap(),
            Ok(count) => {
                observation.extend_from_slice(&buffer[..count]);
                assert!(
                    observation.len() <= buffer.len(),
                    "unexpected fixture output"
                );
            }
            Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
                thread::sleep(POLL_INTERVAL);
            }
            Err(error) => panic!("observer read failed: {error}"),
        }
    }
}

fn assert_same_group_terminated(outcome: &Outcome, observer: UnixStream) {
    let observation = read_observation(observer, CLEANUP_TIMEOUT);
    let group = reported_group(outcome);
    assert_ne!(group, unix_group::current_group());
    // EOF on this independent channel plus the readiness record shows the
    // descendant quit before its natural exit, regardless of capture closure.
    assert_eq!(observation, format!("{group}\n"));
}

#[test]
#[ignore = "trusted subprocess fixture"]
fn fixture_invalid_bytes() {
    io::stdout().lock().write_all(b"prefix \xff\n").unwrap();
    io::stderr().lock().write_all(b"\xfe").unwrap();
    process::exit(7);
}

#[test]
#[ignore = "trusted subprocess fixture"]
fn fixture_secret() {
    if let Some(secret) = env::var_os(SECRET_KEY) {
        println!("{}", secret.to_string_lossy());
        process::exit(9);
    }
    println!("environment-cleared");
}

#[test]
#[ignore = "trusted subprocess fixture driver"]
fn environment_driver() {
    assert_eq!(env::var(SECRET_KEY).as_deref(), Ok(SECRET_VALUE));
    let outcome = invoke("executor::tests::fixture_secret", Limits::default());
    assert_eq!(outcome.status, ExecutionStatus::Succeeded);
    assert!(outcome.stdout.text.contains("environment-cleared"));
    assert!(!outcome.stdout.text.contains(SECRET_VALUE));
    assert!(!outcome.stderr.text.contains(SECRET_VALUE));
}

#[test]
fn captures_both_streams_without_exceeding_caps() {
    let limits = Limits {
        timeout_ms: 5_000,
        stdout_bytes: 112,
        stderr_bytes: 73,
    };
    let outcome = invoke("executor::tests::fixture_streams", limits);
    assert_eq!(outcome.status, ExecutionStatus::Succeeded);
    assert_eq!(outcome.exit_code, Some(0));
    assert_eq!(outcome.stdout.text.len(), limits.stdout_bytes);
    assert_eq!(outcome.stderr.text, "B".repeat(limits.stderr_bytes));
    assert!(outcome.stdout.truncated && outcome.stderr.truncated);
}

#[test]
fn times_out_kills_and_reaps_direct_child() {
    let limits = Limits {
        timeout_ms: 150,
        ..Limits::default()
    };
    let outcome = invoke("executor::tests::fixture_sleep", limits);
    assert_eq!(outcome.status, ExecutionStatus::TimedOut);
    assert_eq!(outcome.error, Some(ErrorCode::Timeout));
    assert_eq!(outcome.exit_code, None);
    assert!(outcome.duration >= Duration::from_millis(150));
    assert!(outcome.duration < Duration::from_secs(2));
}

#[test]
fn inherited_streams_do_not_extend_the_deadline() {
    let (outcome, observer) =
        observed_invocation("executor::tests::fixture_inherited_streams", false);
    assert_eq!(outcome.status, ExecutionStatus::TimedOut);
    assert_eq!(outcome.exit_code, Some(0));
    assert!(outcome.duration < Duration::from_secs(2));
    assert_same_group_terminated(&outcome, observer);
}

#[test]
fn timeout_terminates_live_leader_and_descendant() {
    let (outcome, observer) =
        observed_invocation("executor::tests::fixture_live_group_leader", false);
    assert_eq!(outcome.status, ExecutionStatus::TimedOut);
    assert_eq!(outcome.error, Some(ErrorCode::Timeout));
    assert_eq!(outcome.exit_code, None);
    assert_same_group_terminated(&outcome, observer);
}

#[test]
fn changed_group_cannot_keep_supervisor_waiting_for_streams() {
    let (outcome, observer) =
        observed_invocation("executor::tests::fixture_inherited_streams", true);
    // Some kernels, including Monterey, return EPERM when no group member
    // can receive a signal. Cleanup must report that ambiguity and still reap.
    assert!(matches!(
        (outcome.status, outcome.error),
        (ExecutionStatus::TimedOut, Some(ErrorCode::Timeout))
            | (ExecutionStatus::Failed, Some(ErrorCode::CleanupFailed))
    ));
    assert_eq!(outcome.exit_code, Some(0));
    assert!(outcome.duration < Duration::from_secs(2));
    let observation = read_observation(observer, Duration::from_secs(4));
    let (group, exit) = observation.split_once('\n').unwrap();
    assert_ne!(
        group.parse::<libc::pid_t>().unwrap(),
        reported_group(&outcome)
    );
    assert_eq!(exit, "natural-exit\n");
}

#[test]
fn repeated_completion_and_cleanup_leave_a_usable_supervisor() {
    let timeout = Limits {
        timeout_ms: 60,
        ..Limits::default()
    };
    for _ in 0..5 {
        let completed = invoke("executor::tests::fixture_fast", Limits::default());
        assert_eq!(completed.status, ExecutionStatus::Succeeded);
        assert_eq!(completed.exit_code, Some(0));
        assert!(completed.stdout.text.contains("test result: ok. 1 passed"));

        let timed_out = invoke("executor::tests::fixture_sleep", timeout);
        assert_eq!(timed_out.status, ExecutionStatus::TimedOut);
        assert_eq!(timed_out.exit_code, None);
        assert!(
            timed_out.duration
                < timeout.timeout().unwrap() + CLEANUP_TIMEOUT + Duration::from_secs(1)
        );
    }
}

#[test]
fn preserves_nonzero_status_and_flags_invalid_utf8() {
    let outcome = invoke("executor::tests::fixture_invalid_bytes", Limits::default());
    assert_eq!(outcome.status, ExecutionStatus::Failed);
    assert_eq!(outcome.error, Some(ErrorCode::ChildExit));
    assert_eq!(outcome.exit_code, Some(7));
    assert!(outcome.stdout.text.contains("prefix �"));
    assert_eq!(outcome.stderr.text, "�");
    assert!(outcome.stdout.invalid_utf8 && outcome.stderr.invalid_utf8);
    assert!(!outcome.stdout.truncated && !outcome.stderr.truncated);
}

#[test]
fn strips_parent_secret_environment() {
    let mut driver = Command::new(env::current_exe().unwrap())
        .args(fixture_args("executor::tests::environment_driver"))
        .env(SECRET_KEY, SECRET_VALUE)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        if let Some(status) = driver.try_wait().unwrap() {
            assert!(status.success(), "{status:?}");
            return;
        }
        if Instant::now() >= deadline {
            let _ = driver.kill();
            let deadline = Instant::now() + CLEANUP_TIMEOUT;
            while Instant::now() < deadline && driver.try_wait().unwrap().is_none() {
                thread::sleep(POLL_INTERVAL);
            }
            panic!("environment fixture exceeded its deadline");
        }
        thread::sleep(POLL_INTERVAL);
    }
}

#[test]
fn rejects_relative_selection_and_reports_spawn_errors() {
    let result = execute(
        Path::new("unknown"),
        &env::temp_dir(),
        &[],
        Limits::default(),
    );
    assert!(matches!(result, Err(ErrorCode::InvalidArguments)));

    let not_a_program = env::current_exe().unwrap().join("child");
    let result = execute(&not_a_program, &env::temp_dir(), &[], Limits::default());
    assert!(matches!(result, Err(ErrorCode::SpawnFailed)));
}

#[test]
#[ignore = "manual release-mode benchmark"]
fn benchmark_executor() {
    fn measure(mut sample: impl FnMut() -> Duration) -> (Duration, Duration) {
        for _ in 0..5 {
            sample();
        }
        let mut samples: Vec<_> = (0..50).map(|_| sample()).collect();
        samples.sort_unstable();
        ((samples[24] + samples[25]) / 2, samples[47])
    }

    let path = env::current_exe().unwrap();
    let directory = env::temp_dir();
    let args = fixture_args("executor::tests::fixture_fast");
    let direct = measure(|| {
        let start = Instant::now();
        let output = Command::new(&path)
            .current_dir(&directory)
            .args(args)
            .env_clear()
            .stdin(Stdio::null())
            .output()
            .unwrap();
        assert!(output.status.success());
        start.elapsed()
    });
    let supervised = measure(|| {
        let start = Instant::now();
        let outcome = execute(&path, &directory, &args, Limits::default())
            .unwrap_or_else(|error| panic!("benchmark failed: {error:?}"));
        assert_eq!(outcome.status, ExecutionStatus::Succeeded);
        start.elapsed()
    });
    let timeout = Limits {
        timeout_ms: 60,
        ..Limits::default()
    };
    let cleanup_time = measure(|| {
        let outcome = invoke("executor::tests::fixture_sleep", timeout);
        assert_eq!(outcome.status, ExecutionStatus::TimedOut);
        outcome.duration.saturating_sub(timeout.timeout().unwrap())
    });
    println!("direct median/p95: {:?} / {:?}", direct.0, direct.1);
    println!(
        "timeout cleanup median/p95: {:?} / {:?}",
        cleanup_time.0, cleanup_time.1
    );
    println!(
        "supervised median/p95: {:?} / {:?}",
        supervised.0, supervised.1
    );
    println!(
        "median delta: {:.3} ms",
        (supervised.0.as_secs_f64() - direct.0.as_secs_f64()) * 1_000.0
    );
}
