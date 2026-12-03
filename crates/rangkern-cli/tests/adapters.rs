use std::{
    env, fs,
    path::{Path, PathBuf},
    process::{self, Command, Output},
    time::{SystemTime, UNIX_EPOCH},
};

use serde_json::{Value, json};

const MANIFEST: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../examples/adapters/echo/adapter.json"
);

fn invoke(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_rangkern"))
        .env_clear()
        .args(args)
        .output()
        .unwrap()
}

fn json_output(out: Output, code: i32) -> Value {
    assert_eq!(out.status.code(), Some(code), "{out:?}");
    assert!(out.stderr.is_empty());
    assert!(out.stdout.ends_with(b"\n"));
    serde_json::from_slice(&out.stdout).unwrap()
}

#[test]
fn read_only_commands_separate_validity_compatibility_and_authority() {
    let plain = invoke(&["adapters", "validate", "--manifest", MANIFEST]);
    assert!(plain.status.success());
    assert!(
        String::from_utf8(plain.stdout)
            .unwrap()
            .contains("Executable: false")
    );
    let validate = json_output(
        invoke(&["adapters", "validate", "--manifest", MANIFEST, "--json"]),
        0,
    );
    let describe = json_output(
        invoke(&["adapters", "describe", "--manifest", MANIFEST, "--json"]),
        0,
    );
    assert_eq!(validate["adapter_id"], "example");
    for report in [&validate, &describe] {
        assert_eq!(report["valid"], true);
        for field in ["trusted", "authorized", "executable"] {
            assert_eq!(report[field], false);
        }
        assert!(report["compatible"].is_boolean());
    }
    assert_eq!(
        describe["manifest"]["capabilities"][0]["id"],
        "example.echo"
    );
    assert!(validate.get("manifest").is_none());
    let rejected = json_output(
        invoke(&["run", "example.echo", "--text", "hello", "--json"]),
        2,
    );
    assert_eq!(rejected["error"]["code"], "unknown_capability");
}

struct TempFile(PathBuf);

impl TempFile {
    fn new(input: &[u8]) -> Self {
        use std::io::Write;
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path = env::temp_dir().join(format!("af-inspect-{}-{nonce}.json", process::id()));
        fs::File::create_new(&path)
            .unwrap()
            .write_all(input)
            .unwrap();
        Self(path)
    }
}

impl Drop for TempFile {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

#[test]
fn inspection_rejects_executable_fields_and_special_inputs() {
    let mut data: Value = serde_json::from_slice(&fs::read(MANIFEST).unwrap()).unwrap();
    data["executable"] = json!("/this-path-must-not-be-launched");
    let file = TempFile::new(&serde_json::to_vec(&data).unwrap());
    let report = json_output(
        invoke(&[
            "adapters",
            "describe",
            "--manifest",
            file.0.to_str().unwrap(),
            "--json",
        ]),
        2,
    );
    assert_eq!(report["error"]["code"], "invalid_shape");
    assert_eq!(report["executable"], false);
    assert!(!report.to_string().contains("must-not-be-launched"));
    let regular_parent = Path::new(MANIFEST).parent().unwrap().to_str().unwrap();
    let report = json_output(
        invoke(&[
            "adapters",
            "validate",
            "--manifest",
            regular_parent,
            "--json",
        ]),
        1,
    );
    assert_eq!(report["error"]["code"], "file_unreadable");
    let usage = json_output(invoke(&["adapters", "install", "--json"]), 2);
    assert_eq!(usage["error"]["code"], "invalid_arguments");
}

#[test]
fn security_inspection_reports_unavailable_isolation_and_no_launch_authority() {
    let status = json_output(invoke(&["security", "status", "--json"]), 0);
    assert_eq!(status["default_policy"], "deny");
    assert_eq!(status["external_adapter_execution"], false);
    assert_eq!(status["public_policy_loading"], false);
    assert_eq!(
        status["execution_classes"],
        json!({
            "native_in_process":true,
            "reviewed_first_party":false,
            "third_party_executable":false
        })
    );
    for control in [
        "filesystem",
        "network",
        "process_creation",
        "cpu",
        "memory",
        "os_sandbox",
    ] {
        assert_eq!(status["isolation"][control], false);
    }

    let check = json_output(
        invoke(&["security", "check", "--manifest", MANIFEST, "--json"]),
        0,
    );
    let decision = &check["decision"];
    assert_eq!(decision["valid"], true);
    for field in ["trusted", "authorized", "executable"] {
        assert_eq!(decision[field], false);
    }
    let reason = if decision["compatible"] == true {
        "missing_policy"
    } else {
        "incompatible"
    };
    assert_eq!(decision["code"], reason);
    assert!(decision["effective_limits"].is_null());
    assert!(check["manifest_error"].is_null());
    assert_eq!(check["isolation"], status["isolation"]);
}

#[test]
fn proposed_connectors_and_external_execution_are_unavailable_from_cli() {
    for capability in [
        "git.repository.status",
        "git.repository.diff_summary",
        "ffmpeg.media.inspect",
        "blender.scene.info",
        "blender.render.preview",
        "example.echo",
    ] {
        let report = json_output(invoke(&["run", capability, "--json"]), 2);
        let expected = if capability == "git.repository.diff_summary" {
            "invalid_capability"
        } else {
            "unknown_capability"
        };
        assert_eq!(report["error"]["code"], expected);
    }
    let report = json_output(invoke(&["adapters", "execute", "--json"]), 2);
    assert_eq!(report["error"]["code"], "invalid_arguments");
}

#[test]
fn security_inspection_rejects_oversized_and_non_regular_inputs() {
    let large = TempFile::new(&vec![b' '; 64 * 1024 + 1]);
    let report = json_output(
        invoke(&[
            "security",
            "check",
            "--manifest",
            large.0.to_str().unwrap(),
            "--json",
        ]),
        2,
    );
    assert_eq!(report["manifest_error"], "too_large");
    assert_eq!(report["decision"]["code"], "invalid_manifest");
    let directory = Path::new(MANIFEST).parent().unwrap().to_str().unwrap();
    let report = json_output(
        invoke(&["security", "check", "--manifest", directory, "--json"]),
        1,
    );
    assert_eq!(report["manifest_error"], "file_unreadable");
    let report = json_output(invoke(&["security", "approve", "--json"]), 2);
    assert_eq!(report["error"]["code"], "invalid_arguments");
}
