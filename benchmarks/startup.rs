// Compile with: rustc --edition 2024 -O benchmarks/startup.rs -o /tmp/rangkern-startup
// Run with: /tmp/rangkern-startup ./target/release/rangkern [--phase1 | --phase2 <manifest> | --phase3 <manifest>]
use std::{
    env, io,
    path::Path,
    process::{Command, Stdio},
    time::{Duration, Instant},
};

const SAMPLES: usize = 50;
const WARMUPS: usize = 5;

fn run(executable: &Path, args: &[&str]) -> io::Result<Duration> {
    let start = Instant::now();
    let status = Command::new(executable)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()?;
    let elapsed = start.elapsed();
    if !status.success() {
        return Err(io::Error::other(format!("{args:?} exited with {status}")));
    }
    Ok(elapsed)
}

fn ms(duration: Duration) -> f64 {
    duration.as_secs_f64() * 1_000.0
}

fn main() -> io::Result<()> {
    let mut args = env::args_os().skip(1);
    let usage = || {
        io::Error::other(
            "usage: rangkern-startup <path-to-executable> [--phase1 | --phase2 <manifest> | --phase3 <manifest>]",
        )
    };
    let executable = args.next().ok_or_else(usage)?;
    let (phase1, manifest, phase3) = match args.next() {
        None => (false, None, false),
        Some(flag) if flag == "--phase1" && args.next().is_none() => (true, None, false),
        Some(flag) if flag == "--phase2" || flag == "--phase3" => {
            let path = args
                .next()
                .and_then(|arg| arg.into_string().ok())
                .ok_or_else(usage)?;
            if args.next().is_some() {
                return Err(usage());
            }
            (true, Some(path), flag == "--phase3")
        }
        _ => return Err(usage()),
    };
    let executable = Path::new(&executable);
    println!(
        "First launch (--version): {:.3} ms",
        ms(run(executable, &["--version"])?)
    );

    let baseline: &[(&str, &[&str])] = &[
        ("--version", &["--version"]),
        ("doctor", &["doctor"]),
        ("doctor --json", &["doctor", "--json"]),
    ];
    let phase1_cases: &[(&str, &[&str])] = &[
        ("capabilities", &["capabilities"]),
        ("capabilities --json", &["capabilities", "--json"]),
        (
            "run system.echo",
            &["run", "system.echo", "--text", "Hello Rangkern", "--json"],
        ),
        ("run system.info", &["run", "system.info", "--json"]),
    ];
    let phase2_cases: &[(&str, &[&str])] = match manifest.as_deref() {
        Some(path) => &[
            (
                "adapters validate --json",
                &["adapters", "validate", "--manifest", path, "--json"],
            ),
            (
                "adapters describe --json",
                &["adapters", "describe", "--manifest", path, "--json"],
            ),
        ],
        None => &[],
    };
    let phase3_cases: &[(&str, &[&str])] = match manifest.as_deref().filter(|_| phase3) {
        Some(path) => &[
            ("security status --json", &["security", "status", "--json"]),
            (
                "security check --json",
                &["security", "check", "--manifest", path, "--json"],
            ),
        ],
        None => &[],
    };
    let cases = baseline
        .iter()
        .chain(if phase1 { phase1_cases } else { &[] })
        .chain(phase2_cases)
        .chain(phase3_cases);
    for &(label, args) in cases {
        for _ in 0..WARMUPS {
            run(executable, args)?;
        }
        let mut durations = (0..SAMPLES)
            .map(|_| run(executable, args))
            .collect::<io::Result<Vec<_>>>()?;
        durations.sort_unstable();
        let median = (ms(durations[(SAMPLES - 1) / 2]) + ms(durations[SAMPLES / 2])) / 2.0;
        let p95 = ms(durations[(SAMPLES * 95).div_ceil(100) - 1]);
        println!(
            "{label} ({SAMPLES} samples): min={:.3} ms, median={median:.3} ms, p95={p95:.3} ms",
            ms(durations[0])
        );
    }
    Ok(())
}
