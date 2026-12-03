use std::{env, process::Command};

fn rangkern() -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_rangkern"));
    command.env_clear();
    command
}

#[test]
fn help_lists_supported_invocations() {
    let output = rangkern().arg("--help").output().unwrap();
    assert!(output.status.success());
    let stdout = String::from_utf8(output.stdout).unwrap();
    for usage in ["--help", "--version", "doctor [--json]"] {
        assert!(stdout.contains(usage), "{stdout}");
    }
    assert!(output.stderr.is_empty());
}

#[test]
fn version_matches_cargo_package() {
    let output = rangkern().arg("--version").output().unwrap();
    assert!(output.status.success());
    assert_eq!(
        output.stdout,
        concat!("rangkern ", env!("CARGO_PKG_VERSION"), "\n").as_bytes()
    );
    assert!(output.stderr.is_empty());
}

#[test]
fn doctor_reports_target() {
    let output = rangkern().arg("doctor").output().unwrap();
    assert!(output.status.success());
    let stdout = String::from_utf8(output.stdout).unwrap();
    assert!(stdout.contains("Status: ok"));
    assert!(stdout.contains(&format!("OS: {}", env::consts::OS)));
    assert!(stdout.contains(&format!("Architecture: {}", env::consts::ARCH)));
    assert!(output.stderr.is_empty());
}

#[test]
fn doctor_json_uses_stable_fields_and_excludes_environment_values() {
    let marker = "rangkern-test-secret-marker";
    let output = rangkern()
        .args(["doctor", "--json"])
        .env("RANGKERN_TEST_SECRET", marker)
        .output()
        .unwrap();
    assert!(output.status.success());
    assert_eq!(
        String::from_utf8(output.stdout).unwrap(),
        format!(
            "{{\"schema_version\":1,\"status\":\"ok\",\"os\":\"{}\",\"arch\":\"{}\"}}\n",
            env::consts::OS,
            env::consts::ARCH
        )
    );
    assert!(output.stderr.is_empty());
}

#[test]
fn invalid_arguments_are_usage_errors() {
    for args in [
        &[][..],
        &["unknown"],
        &["doctor", "--unknown"],
        &["doctor", "--json", "--json"],
        &["--help", "doctor"],
        &["--json", "doctor"],
    ] {
        let output = rangkern().args(args).output().unwrap();
        assert_eq!(output.status.code(), Some(2), "{args:?}");
        assert!(output.stdout.is_empty());
        assert!(
            String::from_utf8(output.stderr)
                .unwrap()
                .contains("rangkern --help")
        );
    }
}

#[cfg(unix)]
#[test]
fn invalid_utf8_argument_returns_usage_error_without_echoing_it() {
    use std::{ffi::OsStr, os::unix::ffi::OsStrExt};

    let output = rangkern().arg(OsStr::from_bytes(b"\xff")).output().unwrap();
    assert_eq!(output.status.code(), Some(2));
    assert!(output.stdout.is_empty());
    assert!(String::from_utf8(output.stderr).is_ok());
}
