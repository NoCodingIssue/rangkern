#![cfg(unix)]

use std::{
    ffi::OsStr,
    fs::{self, DirBuilder},
    io::Write,
    os::unix::{
        fs::{DirBuilderExt, symlink},
        net::UnixListener,
    },
    path::{Path, PathBuf},
    process::{self, Command, Stdio},
    sync::atomic::{AtomicUsize, Ordering},
    time::{SystemTime, UNIX_EPOCH},
};

use serde_json::{Value, json};

#[path = "fixtures/git_index.rs"]
mod git_index;

const OID: &str = "1234567890abcdef1234567890abcdef12345678";
const OTHER: &str = "abcdef1234567890abcdef1234567890abcdef12";
const CONFIG: &str = "[core]\n\trepositoryformatversion = 0\n\tbare = false\n";
const PRIVATE_MARKER: &str = "af-fixture-credential-marker";

struct Temp(PathBuf);

impl Temp {
    fn new() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        let root = std::env::temp_dir()
            .canonicalize()
            .unwrap()
            .join(format!("af-git-{}-{nonce}-{id}", process::id()));
        DirBuilder::new().mode(0o700).create(&root).unwrap();
        Self(root)
    }

    fn repository(&self, branch: &str) {
        self.make_dir(".git/objects");
        self.make_dir(".git/refs/heads");
        self.write(".git/config", CONFIG);
        self.write(".git/HEAD", format!("ref: refs/heads/{branch}\n"));
    }

    fn make_dir(&self, relative: &str) {
        fs::create_dir_all(self.0.join(relative)).unwrap();
    }

    fn write(&self, relative: &str, bytes: impl AsRef<[u8]>) {
        fs::write(self.0.join(relative), bytes).unwrap();
    }

    fn query(&self, workspace: impl AsRef<OsStr>, code: i32) -> Value {
        self.invoke(
            [
                OsStr::new("git"),
                OsStr::new("info"),
                OsStr::new("--workspace"),
                workspace.as_ref(),
                OsStr::new("--json"),
            ],
            b"",
            code,
        )
        .pop()
        .unwrap()
    }

    fn invoke<T: AsRef<OsStr>>(
        &self,
        args: impl IntoIterator<Item = T>,
        input: &[u8],
        code: i32,
    ) -> Vec<Value> {
        let mut child = Command::new(env!("CARGO_BIN_EXE_rangkern"))
            .current_dir(&self.0)
            .args(args)
            .env_clear()
            .env("PATH", "/af-no-executables")
            .env("GIT_DIR", self.0.join("outside-selected-repository"))
            .env("AF_DUMMY_CREDENTIAL", PRIVATE_MARKER)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        child.stdin.take().unwrap().write_all(input).unwrap();
        let result = child.wait_with_output().unwrap();
        assert_eq!(result.status.code(), Some(code), "{result:?}");
        assert!(result.stderr.is_empty(), "{result:?}");
        let text = String::from_utf8(result.stdout).unwrap();
        assert!(!text.contains(PRIVATE_MARKER));
        assert!(!text.contains(self.0.to_str().unwrap()));
        text.lines()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect()
    }
}

impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn error(result: &Value, code: &str, state: &str) {
    assert_eq!(result["error"], code, "{result}");
    assert_eq!(result["state"], state);
    assert!(result["object_id"].is_null());
}

#[test]
fn reads_nested_branch_from_launcher_relative_and_absolute_workspace_without_writing() {
    let folder = Temp::new();
    folder.repository("topic/salju");
    folder.make_dir(".git/refs/heads/topic");
    folder.write(".git/refs/heads/topic/salju", format!("{OID}\n"));
    folder.write(
        ".git/config",
        format!("{CONFIG}[remote \"origin\"]\n\turl = https://{PRIVATE_MARKER}@invalid.example/\n"),
    );
    let metadata = [".git/HEAD", ".git/config", ".git/refs/heads/topic/salju"];
    let before: Vec<_> = metadata
        .iter()
        .map(|path| fs::read(folder.0.join(path)).unwrap())
        .collect();
    for workspace in [Path::new("."), folder.0.as_path()] {
        let result = folder.query(workspace, 0);
        assert_eq!(result["capability"], "git.repository.info");
        assert_eq!(result["schema_version"], 1);
        assert_eq!(result["valid"], true);
        assert_eq!(result["state"], "branch");
        assert_eq!(result["branch"], "topic/salju");
        assert_eq!(result["head_reference"], "refs/heads/topic/salju");
        assert_eq!(result["object_id"], OID);
        assert_eq!(result["reference_storage"], "loose");
    }
    for (path, previous) in metadata.into_iter().zip(before) {
        assert_eq!(fs::read(folder.0.join(path)).unwrap(), previous);
    }
    assert!(!folder.0.join(".git/index").exists());
    assert!(!folder.0.join(".git/HEAD.lock").exists());
    assert!(!folder.0.join(".git/config.lock").exists());
}

#[test]
fn distinguishes_detached_and_unborn_head() {
    let folder = Temp::new();
    folder.repository("main");
    let unborn = folder.query(".", 0);
    assert_eq!(unborn["state"], "unborn");
    assert_eq!(unborn["unborn"], true);
    assert_eq!(unborn["branch"], "main");
    assert!(unborn["object_id"].is_null());
    folder.write(".git/HEAD", format!("{}\n", OID.to_ascii_uppercase()));
    let detached = folder.query(".", 0);
    assert_eq!(detached["state"], "detached");
    assert_eq!(detached["detached"], true);
    assert_eq!(detached["unborn"], false);
    assert!(detached["branch"].is_null() && detached["head_reference"].is_null());
    assert_eq!(detached["object_id"], OID);
    assert_eq!(detached["reference_storage"], "head");
}

#[test]
fn resolves_packed_heads_and_honors_loose_precedence() {
    let folder = Temp::new();
    folder.repository("main");
    let pack = format!(
        "# pack-refs with: peeled fully-peeled sorted\n{OID} refs/heads/main\n{OID} refs/tags/version\n^{OTHER}\n"
    );
    folder.write(".git/packed-refs", &pack);
    assert_eq!(folder.query(".", 0)["reference_storage"], "packed");
    assert_eq!(folder.query(".", 0)["object_id"], OID);
    folder.write(".git/refs/heads/main", format!("{OTHER}\n"));
    assert_eq!(folder.query(".", 0)["reference_storage"], "loose");
    assert_eq!(folder.query(".", 0)["object_id"], OTHER);
    fs::remove_file(folder.0.join(".git/refs/heads/main")).unwrap();
    folder.write(
        ".git/packed-refs",
        format!("{pack}{OTHER} refs/heads/main\n"),
    );
    error(&folder.query(".", 2), "invalid_packed_refs", "invalid");
    folder.write(".git/packed-refs", format!("{OTHER} refs/heads/main"));
    error(&folder.query(".", 2), "invalid_packed_refs", "invalid");
}

#[test]
fn malformed_heads_references_and_object_ids_are_rejected() {
    let folder = Temp::new();
    folder.repository("main");
    folder.write(".git/HEAD", "ref:refs/heads/main\n");
    error(&folder.query(".", 2), "invalid_head", "invalid");
    for reference in [
        "refs/heads/../private",
        "refs/heads/.hidden",
        "refs/heads/f.lock",
        "refs/heads/a@{b",
        "refs/heads/a\\outside",
        "refs/heads/a//b",
    ] {
        folder.write(".git/HEAD", format!("ref: {reference}\n"));
        error(&folder.query(".", 2), "invalid_reference", "invalid");
    }
    for id in [
        "short",
        "zzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzz",
        "0000000000000000000000000000000000000000",
    ] {
        folder.write(".git/HEAD", format!("{id}\n"));
        error(&folder.query(".", 2), "invalid_object_id", "invalid");
    }
    folder.write(".git/HEAD", "ref: refs/heads/main\n");
    folder.write(".git/refs/heads/main", format!("{OID}\n{OTHER}\n"));
    error(&folder.query(".", 2), "invalid_object_id", "invalid");
    folder.write(".git/refs/heads/main", "ref: refs/heads/other\n");
    error(
        &folder.query(".", 2),
        "symbolic_reference_chain",
        "unsupported",
    );
}

#[test]
fn requires_workspace_and_never_searches_for_parent_repository() {
    let folder = Temp::new();
    folder.repository("main");
    folder.make_dir("nested");
    error(&folder.query("nested", 2), "not_repository", "missing");
    error(&folder.query("nested/..", 2), "workspace_denied", "denied");
    error(
        &folder.query("nonexistent", 2),
        "workspace_denied",
        "denied",
    );
    error(&folder.query("", 2), "workspace_denied", "denied");
    error(
        &folder.invoke(["git", "info", "--json"], b"", 2)[0],
        "invalid_arguments",
        "invalid",
    );
}

#[test]
fn rejects_symlinked_workspace_git_directory_and_reference_components() {
    let source = Temp::new();
    let folder = Temp::new();
    source.repository("main");
    source.write(".git/refs/heads/main", format!("{OID}\n"));

    symlink(&source.0, folder.0.join("linked")).unwrap();
    error(&folder.query("linked", 2), "workspace_denied", "denied");
    symlink(source.0.join(".git"), folder.0.join(".git")).unwrap();
    error(&folder.query(".", 2), "unsafe_entry", "denied");
    fs::remove_file(folder.0.join(".git")).unwrap();

    folder.repository("nested/main");
    symlink(
        source.0.join(".git/refs/heads"),
        folder.0.join(".git/refs/heads/nested"),
    )
    .unwrap();
    error(&folder.query(".", 2), "unsafe_entry", "denied");
    fs::remove_file(folder.0.join(".git/HEAD")).unwrap();
    symlink(source.0.join(".git/HEAD"), folder.0.join(".git/HEAD")).unwrap();
    error(&folder.query(".", 2), "unsafe_entry", "denied");
}

#[test]
fn rejects_hardlinked_and_nonregular_metadata() {
    let source = Temp::new();
    let folder = Temp::new();
    source.repository("main");
    folder.repository("main");
    let head = folder.0.join(".git/HEAD");
    fs::remove_file(&head).unwrap();
    fs::hard_link(source.0.join(".git/HEAD"), &head).unwrap();
    error(&folder.query(".", 2), "unsafe_entry", "denied");
    fs::remove_file(&head).unwrap();
    let _socket = UnixListener::bind(&head).unwrap();
    error(&folder.query(".", 2), "unsafe_entry", "denied");
}

#[test]
fn caps_head_config_and_packed_metadata() {
    let folder = Temp::new();
    folder.repository("main");
    folder.write(".git/HEAD", vec![b'x'; 2049]);
    error(&folder.query(".", 2), "metadata_too_large", "denied");
    folder.write(".git/HEAD", "ref: refs/heads/main\n");
    folder.write(".git/config", vec![b'x'; 65537]);
    error(&folder.query(".", 2), "metadata_too_large", "denied");
    folder.write(".git/config", CONFIG);
    folder.write(".git/packed-refs", vec![b'x'; 1024 * 1024 + 1]);
    error(&folder.query(".", 2), "metadata_too_large", "denied");
}

#[test]
fn unsupported_layouts_and_formats_have_explicit_results() {
    let folder = Temp::new();
    folder.write(".git", format!("gitdir: ../../{PRIVATE_MARKER}\n"));
    error(&folder.query(".", 2), "unsupported_layout", "unsupported");
    fs::remove_file(folder.0.join(".git")).unwrap();
    folder.write("HEAD", "ref: refs/heads/main\n");
    folder.make_dir("objects");
    folder.make_dir("refs");
    error(&folder.query(".", 2), "unsupported_layout", "unsupported");
    folder.repository("main");
    folder.write(".git/commondir", "../..\n");
    error(&folder.query(".", 2), "unsupported_layout", "unsupported");
    fs::remove_file(folder.0.join(".git/commondir")).unwrap();
    for config in [
        "[core]\nrepositoryFormatVersion=1\n[extensions]\nobjectFormat=sha256\n",
        "[core]\nrepositoryformatversion=0\n[extensions]\nrefStorage=reftable\n",
        "[core]\nrepositoryformatversion=0\n[includeIf \"gitdir:private/\"]\n path=../private\n",
        "[core]\nrepositoryformatversion=0\n[core] # ]\nrepositoryformatversion=1\n",
    ] {
        folder.write(".git/config", config);
        error(&folder.query(".", 2), "unsupported_format", "unsupported");
    }
    folder.write(
        ".git/config",
        "[core]\nrepositoryformatversion=0\nworktree=../../private\n",
    );
    error(&folder.query(".", 2), "unsupported_layout", "unsupported");
}

#[test]
fn v1_and_default_mcp_cannot_select_git_or_an_external_adapter() {
    let folder = Temp::new();
    folder.repository("main");
    for capability in ["git.repository.info", "example.echo"] {
        let request = json!({"protocol_version":1, "capability":capability});
        let result = folder.invoke(
            ["request", "--json"],
            &serde_json::to_vec(&request).unwrap(),
            2,
        );
        assert_eq!(result[0]["error"]["code"], "unknown_capability");
    }
    let metadata = json!({"io.modelcontextprotocol/protocolVersion":"2026-07-28","io.modelcontextprotocol/clientCapabilities":{}});
    let calls = [
        json!({"jsonrpc":"2.0","id":1,"method":"tools/list","params":{"_meta":metadata}}),
        json!({"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"_meta":metadata,"name":"rangkern_git_repository_info"}}),
    ];
    let data = calls.map(|request| request.to_string()).join("\n") + "\n";
    let result = folder.invoke(["mcp", "serve"], data.as_bytes(), 0);
    assert_eq!(
        result[0]["result"]["tools"]
            .as_array()
            .unwrap()
            .iter()
            .map(|tool| tool["name"].as_str().unwrap())
            .collect::<Vec<_>>(),
        ["rangkern_system_echo", "rangkern_system_info"]
    );
    assert_eq!(result[1]["error"]["code"], -32602);
}

#[test]
fn index_cli_distinguishes_missing_and_empty_and_reports_counts_only() {
    let folder = Temp::new();
    folder.repository("main");
    let query = |action, code| {
        folder
            .invoke(["git", action, "--workspace", ".", "--json"], b"", code)
            .remove(0)
    };
    let missing = query("index-summary", 2);
    assert_eq!(missing["state"], "missing");
    assert_eq!(missing["error"], "missing_index");
    assert_eq!(missing["checksum_verified"], false);
    assert!(missing["counts"].is_null());
    folder.write(".git/index", git_index::index(false));
    let empty = query("index-summary", 0);
    assert_eq!(empty["checksum_verified"], true);
    assert_eq!(empty["index_version"], 2);
    assert_eq!(empty["counts"]["entries"], 0);

    let bytes = git_index::index(true);
    folder.write(".git/index", &bytes);
    symlink("/phase5c-no-such-target", folder.0.join("link")).unwrap();
    fs::create_dir(folder.0.join("sub")).unwrap();
    fs::write(
        folder.0.join("sub/.git"),
        "gitdir: /phase5c-no-such-target\n",
    )
    .unwrap();
    let summary = query("index-summary", 0);
    assert_eq!(summary["capability"], "git.index.summary");
    assert_eq!(
        summary["counts"],
        json!({"entries":7,"paths":5,"stage_zero":4,
        "unmerged_paths":1,"regular_files":4,"executable_files":1,"symlinks":1,"gitlinks":1})
    );
    let conflicts = query("conflicts", 0);
    assert_eq!(conflicts["capability"], "git.index.conflicts");
    assert_eq!(
        conflicts["counts"],
        json!({"unmerged_paths":1,"stage_1":1,"stage_2":1,"stage_3":1,"truncated":false})
    );
    assert_eq!(fs::read(folder.0.join(".git/index")).unwrap(), bytes);
    assert!(!folder.0.join(".git/index.lock").exists());
}

#[test]
fn index_cli_rejects_unsafe_metadata_and_does_not_expose_host_v1_calls() {
    let folder = Temp::new();
    let source = Temp::new();
    folder.repository("main");
    source.write("fixture", git_index::index(false));
    let path = folder.0.join(".git/index");
    let query = || {
        folder
            .invoke(
                ["git", "index-summary", "--workspace", ".", "--json"],
                b"",
                2,
            )
            .remove(0)
    };
    symlink(source.0.join("fixture"), &path).unwrap();
    assert_eq!(query()["error"], "unsafe_entry");
    fs::remove_file(&path).unwrap();
    fs::hard_link(source.0.join("fixture"), &path).unwrap();
    assert_eq!(query()["error"], "unsafe_entry");
    fs::remove_file(&path).unwrap();
    fs::create_dir(&path).unwrap();
    assert_eq!(query()["error"], "unsafe_entry");
    fs::remove_dir(&path).unwrap();
    fs::File::create(&path)
        .unwrap()
        .set_len(8 * 1024 * 1024 + 1)
        .unwrap();
    assert_eq!(query()["error"], "metadata_too_large");
    let result = folder.invoke(["git", "conflicts", "--json"], b"", 2);
    assert_eq!(result[0]["error"], "invalid_arguments");
    for capability in ["git.index.summary", "git.index.conflicts"] {
        let request = json!({"protocol_version":1,"capability":capability});
        let result = folder.invoke(
            ["request", "--json"],
            &serde_json::to_vec(&request).unwrap(),
            2,
        );
        assert_eq!(result[0]["error"]["code"], "unknown_capability");
    }
}
