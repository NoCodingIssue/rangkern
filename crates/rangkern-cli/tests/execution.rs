use std::{env, process::Command};

use serde_json::Value;

fn invoke(args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_rangkern"))
        .args(args)
        .env_clear()
        .env("RANGKERN_TEST_SECRET", "dummy-private-value")
        .output()
        .unwrap()
}

fn json(args: &[&str], exit: i32) -> Value {
    let output = invoke(args);
    assert_eq!(output.status.code(), Some(exit), "{args:?}");
    assert!(output.stderr.is_empty());
    assert!(output.stdout.ends_with(b"\n"));
    assert!(!String::from_utf8_lossy(&output.stdout).contains("dummy-private-value"));
    serde_json::from_slice(&output.stdout).unwrap()
}

#[test]
fn discovers_and_describes_capabilities() {
    let output = invoke(&["capabilities"]);
    assert!(output.status.success());
    let stdout = String::from_utf8(output.stdout).unwrap();
    assert!(stdout.starts_with("system.echo\t") && stdout.contains("\nsystem.info\t"));

    let catalog = json(&["capabilities", "--json"], 0);
    assert_eq!(catalog["protocol_version"], 1);
    assert_eq!(catalog["capabilities"].as_array().unwrap().len(), 2);
    let description = json(&["describe", "system.echo", "--json"], 0);
    assert_eq!(description["capability"], catalog["capabilities"][0]);
}

#[test]
fn runs_read_only_builtins_with_json() {
    let literal = "$(printf test); & | > \" \\ 雪\n";
    let response = json(&["run", "system.echo", "--text", literal, "--json"], 0);
    assert_eq!(response["status"], "succeeded");
    assert_eq!(response["stdout"], literal);
    assert!(response["exit_code"].is_null());
    assert_eq!(response["stderr"], "");

    let response = json(&["run", "system.info", "--json"], 0);
    assert_eq!(response["status"], "succeeded");
    assert_eq!(
        response["stdout"],
        format!("os={}\narch={}\n", env::consts::OS, env::consts::ARCH)
    );
}

#[test]
fn json_rejections_use_stable_errors() {
    for (args, code) in [
        (&["describe", "missing", "--json"][..], "unknown_capability"),
        (&["run", "missing", "--json"], "unknown_capability"),
        (&["run", "/bin/sh", "--json"], "invalid_capability"),
        (&["run", "system.echo", "--json"], "invalid_arguments"),
        (
            &["run", "system.info", "--bad", "--json"],
            "invalid_arguments",
        ),
        (&["capabilities", "--json", "--extra"], "invalid_arguments"),
    ] {
        let response = json(args, 2);
        assert_eq!(response["error"]["code"], code);
    }
}

#[cfg(unix)]
#[test]
fn closed_stdout_preserves_io_failure_code() {
    let (reader, writer) = std::io::pipe().unwrap();
    drop(reader);
    let output = Command::new(env!("CARGO_BIN_EXE_rangkern"))
        .args(["run", "system.info", "--json"])
        .stdout(writer)
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&output.stderr).contains("output failed"));
}
