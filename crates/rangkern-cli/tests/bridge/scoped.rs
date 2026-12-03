use super::*;
use std::{
    fs::{self, DirBuilder},
    os::unix::fs::{DirBuilderExt, symlink},
    path::{Path, PathBuf},
    sync::atomic::{AtomicUsize, Ordering},
    time::{SystemTime, UNIX_EPOCH},
};

const GIT: &str = "rangkern_git_repository_info";
const SUMMARY: &str = "rangkern_git_index_summary";
const CONFLICTS: &str = "rangkern_git_index_conflicts";
const COUNT: &str = "rangkern_git_index_count";

#[path = "../fixtures/git_index.rs"]
mod git_index;
const OID: &str = "1234567890abcdef1234567890abcdef12345678";
const OTHER: &str = "abcdef1234567890abcdef1234567890abcdef12";

struct Fixture(PathBuf);

impl Fixture {
    fn new() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        let root = std::env::temp_dir()
            .canonicalize()
            .unwrap()
            .join(format!("af-mcp-{}-{stamp}-{id}", std::process::id()));
        DirBuilder::new().mode(0o700).create(&root).unwrap();
        Self(root)
    }

    fn repository(&self, name: &str, oid: &str) -> PathBuf {
        let path = self.0.join(name);
        fs::create_dir_all(path.join(".git/objects")).unwrap();
        fs::create_dir_all(path.join(".git/refs/heads")).unwrap();
        fs::write(
            path.join(".git/config"),
            "[core]\nrepositoryformatversion = 0\n",
        )
        .unwrap();
        fs::write(path.join(".git/HEAD"), "ref: refs/heads/main\n").unwrap();
        fs::write(path.join(".git/refs/heads/main"), format!("{oid}\n")).unwrap();
        path
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn launch(path: &Path) -> Client {
    Client::start(&["mcp", "serve", "--workspace", path.to_str().unwrap()])
}

fn modern(client: &Client, id: i64, method: &str, mut params: Value) -> Value {
    params["_meta"] = modern_meta(MODERN);
    client.send(rpc(id, method, params));
    let response = client.response();
    assert_eq!(response["id"], id);
    response
}

fn git(client: &Client, id: i64, is_error: bool) -> Value {
    let response = modern(client, id, "tools/call", json!({"name":GIT,"arguments":{}}));
    let result = &response["result"];
    assert_eq!(result["resultType"], "complete");
    assert_eq!(result["isError"], is_error);
    let info = &result["structuredContent"];
    let text: Value = serde_json::from_str(result["content"][0]["text"].as_str().unwrap()).unwrap();
    assert_eq!(text, *info);
    info.clone()
}

fn snapshot(root: &Path) -> Vec<(PathBuf, Option<Vec<u8>>)> {
    let mut entries = Vec::new();
    for entry in fs::read_dir(root).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            entries.extend(snapshot(&path));
            entries.push((path, None));
        } else {
            entries.push((path.clone(), Some(fs::read(path).unwrap())));
        }
    }
    entries.sort();
    entries
}

#[test]
fn scoped_registry_and_git_results_match_across_revisions_without_writes() {
    let fixture = Fixture::new();
    let repo = fixture.repository("repo", OID);
    let before = snapshot(&repo);
    let mut client = launch(&repo);
    init(&client, CLASSIC);
    initialized(&client);
    client.send(rpc(2, "tools/list", json!({})));
    let classic = client.response();
    let current = modern(&client, 3, "tools/list", json!({}));
    let tools = classic["result"]["tools"].as_array().unwrap();
    assert_eq!(classic["result"]["tools"], current["result"]["tools"]);
    assert_eq!(
        tools
            .iter()
            .map(|tool| tool["name"].as_str().unwrap())
            .collect::<Vec<_>>(),
        [
            "rangkern_system_echo",
            "rangkern_system_info",
            GIT,
            SUMMARY,
            CONFLICTS,
            COUNT
        ]
    );
    assert_eq!(
        tools[2]["inputSchema"],
        json!({"type":"object","properties":{},"additionalProperties":false})
    );
    client.send(rpc(4, "tools/call", json!({"name":GIT,"arguments":{}})));
    let reply = client.response();
    assert_eq!(reply["result"]["isError"], false);
    let info = git(&client, 5, false);
    assert_eq!(reply["result"]["structuredContent"], info);
    assert_eq!(info["object_id"], OID);
    assert_eq!(info["reference_storage"], "loose");
    assert!(!reply.to_string().contains(repo.to_str().unwrap()));
    for name in ["rangkern_system_echo", "rangkern_system_info"] {
        let args = if name.ends_with("echo") {
            json!({"text":"literal"})
        } else {
            json!({})
        };
        let response = modern(
            &client,
            6,
            "tools/call",
            json!({"name":name,"arguments":args}),
        );
        assert_eq!(response["result"]["isError"], false);
    }
    client.exit(0, true);
    assert_eq!(before, snapshot(&repo));
}

#[test]
fn scoped_reads_packed_detached_and_unborn_states_after_startup() {
    let fixture = Fixture::new();
    let repo = fixture.repository("repo", OID);
    let mut client = launch(&repo);
    assert_eq!(git(&client, 1, false)["object_id"], OID);
    fs::write(
        repo.join(".git/packed-refs"),
        format!("{OTHER} refs/heads/main\n"),
    )
    .unwrap();
    assert_eq!(git(&client, 2, false)["object_id"], OID);
    fs::remove_file(repo.join(".git/refs/heads/main")).unwrap();
    let packed = git(&client, 3, false);
    assert_eq!(packed["object_id"], OTHER);
    assert_eq!(packed["reference_storage"], "packed");
    fs::remove_file(repo.join(".git/packed-refs")).unwrap();
    assert_eq!(git(&client, 4, false)["state"], "unborn");
    fs::write(repo.join(".git/HEAD"), format!("{OID}\n")).unwrap();
    let detached = git(&client, 5, false);
    assert_eq!(detached["state"], "detached");
    assert_eq!(detached["object_id"], OID);
    client.exit(0, true);
}

#[test]
fn scoped_rejects_nonempty_and_missing_arguments_and_scope_change_methods() {
    let fixture = Fixture::new();
    let repo = fixture.repository("repo", OID);
    let other = fixture.repository("other", OTHER);
    let mut client = launch(&repo);
    for (id, field) in ["path", "workspace", "executable", "environment", "command"]
        .into_iter()
        .enumerate()
    {
        let response = modern(
            &client,
            id as i64,
            "tools/call",
            json!({"name":GIT,"arguments":{(field):other}}),
        );
        assert_eq!(response["error"]["code"], -32602);
        assert!(!response.to_string().contains(other.to_str().unwrap()));
    }
    for (id, params) in [
        json!({"name":GIT}),
        json!({"name":GIT,"arguments":null}),
        json!({"name":GIT,"arguments":[]}),
        json!({"name":GIT,"arguments":{},"workspace":other}),
        json!({"name":"example.echo","arguments":{}}),
    ]
    .into_iter()
    .enumerate()
    {
        assert_eq!(
            modern(&client, 10 + id as i64, "tools/call", params)["error"]["code"],
            -32602
        );
    }
    assert_eq!(
        modern(&client, 20, "workspace/set", json!({"workspace":other}))["error"]["code"],
        -32601
    );
    assert_eq!(git(&client, 21, false)["object_id"], OID);
    client.exit(0, true);
}

#[test]
fn invalid_workspace_exits_before_reading_stdin() {
    let fixture = Fixture::new();
    let repo = fixture.repository("repo", OID);
    let linked = fixture.0.join("linked");
    symlink(&repo, &linked).unwrap();
    let redirected = fixture.0.join("redirected");
    fs::create_dir(&redirected).unwrap();
    fs::write(redirected.join(".git"), "gitdir: ../repo/.git\n").unwrap();
    for path in [
        Path::new("repo"),
        &fixture.0,
        &linked,
        &redirected,
        &fixture.0.join("missing"),
        &repo.join("../repo"),
    ] {
        let mut client = launch(path);
        assert_eq!(client.wait().code(), Some(2));
        client.exit(2, false);
    }
}

#[test]
fn scope_survives_workspace_rename_and_path_replacement_until_session_exit() {
    let fixture = Fixture::new();
    let repo = fixture.repository("repo", OID);
    let mut client = launch(&repo);
    assert_eq!(git(&client, 1, false)["object_id"], OID);
    let moved = fixture.0.join("moved");
    fs::rename(&repo, &moved).unwrap();
    fixture.repository("repo", OTHER);
    assert_eq!(git(&client, 2, false)["object_id"], OID);
    fs::write(moved.join(".git/HEAD"), format!("{OID}\n")).unwrap();
    assert_eq!(git(&client, 3, false)["state"], "detached");
    client.exit(0, true);
    let mut replacement = launch(&repo);
    assert_eq!(git(&replacement, 1, false)["object_id"], OTHER);
    replacement.exit(0, true);
}

#[test]
fn scoped_revalidates_unsafe_metadata_entries_after_startup() {
    let fixture = Fixture::new();
    let repo = fixture.repository("repo", OID);
    let other = fixture.repository("other", OTHER);
    let head = repo.join(".git/HEAD");
    let mut client = launch(&repo);
    assert_eq!(git(&client, 1, false)["object_id"], OID);
    fs::remove_file(&head).unwrap();
    symlink(other.join(".git/HEAD"), &head).unwrap();
    assert_eq!(git(&client, 2, true)["error"], "unsafe_entry");
    fs::remove_file(&head).unwrap();
    fs::hard_link(other.join(".git/HEAD"), &head).unwrap();
    assert_eq!(git(&client, 3, true)["error"], "unsafe_entry");
    fs::remove_file(&head).unwrap();
    fs::create_dir(&head).unwrap();
    assert_eq!(git(&client, 4, true)["error"], "unsafe_entry");
    fs::remove_dir(&head).unwrap();
    fs::write(&head, "ref: refs/heads/../private\n").unwrap();
    assert_eq!(git(&client, 5, true)["error"], "invalid_reference");
    client.exit(0, true);
}

#[test]
fn scoped_retains_json_and_mcp_frame_limits() {
    let fixture = Fixture::new();
    let repo = fixture.repository("repo", OID);
    let mut client = launch(&repo);
    assert_eq!(git(&client, 1, false)["object_id"], OID);
    let nested = format!("{}0{}\n", "[".repeat(33), "]".repeat(33));
    client.send_raw(nested.into_bytes()).unwrap();
    assert_eq!(client.response()["error"]["code"], -32600);
    let _ = client.send_raw(vec![b' '; INPUT_LIMIT + 1]);
    assert_eq!(client.response()["error"]["code"], -32700);
    client.exit(1, false);
}

#[test]
fn scoped_index_tools_validate_arguments_and_keep_the_original_directory() {
    let fixture = Fixture::new();
    let repo = fixture.repository("repository", OID);
    fs::write(repo.join(".git/index"), git_index::index(true)).unwrap();
    let mut client = launch(&repo);
    init(&client, CLASSIC);
    initialized(&client);
    for (id, (tool, key)) in [(SUMMARY, "entries"), (CONFLICTS, "unmerged_paths")]
        .into_iter()
        .enumerate()
    {
        let args = json!({"name":tool,"arguments":{}});
        client.send(rpc(40 + id as i64, "tools/call", args.clone()));
        let classic = client.response();
        let current = modern(&client, 50 + id as i64, "tools/call", args);
        let result = &current["result"];
        let data = &result["structuredContent"];
        let text: Value =
            serde_json::from_str(result["content"][0]["text"].as_str().unwrap()).unwrap();
        assert_eq!(*data, text);
        assert_eq!(*data, classic["result"]["structuredContent"]);
        assert_eq!(data["checksum_verified"], true);
        assert!(data["counts"][key].as_u64().unwrap() > 0);
        for (offset, params) in [
            json!({"name":tool}),
            json!({"name":tool,"arguments":{"path":repo}}),
            json!({"name":tool,"arguments":{"workspace":repo}}),
            json!({"name":tool,"arguments":{"command":"stub"}}),
            json!({"name":tool,"arguments":{"executable":"stub"}}),
            json!({"name":tool,"arguments":{"environment":{}}}),
        ]
        .into_iter()
        .enumerate()
        {
            let response = modern(
                &client,
                60 + (10 * id + offset) as i64,
                "tools/call",
                params,
            );
            assert_eq!(response["error"]["code"], -32602);
            assert!(!response.to_string().contains(repo.to_str().unwrap()));
        }
    }
    let moved = fixture.0.join("moved");
    fs::rename(&repo, &moved).unwrap();
    fixture.repository("repository", OTHER);
    fs::write(repo.join(".git/index"), git_index::index(false)).unwrap();
    let response = modern(
        &client,
        90,
        "tools/call",
        json!({"name":SUMMARY,"arguments":{}}),
    );
    assert_eq!(
        response["result"]["structuredContent"]["counts"]["entries"],
        7
    );
    fs::remove_file(moved.join(".git/index")).unwrap();
    let response = modern(
        &client,
        91,
        "tools/call",
        json!({"name":CONFLICTS,"arguments":{}}),
    );
    assert_eq!(response["result"]["isError"], true);
    assert_eq!(
        response["result"]["structuredContent"]["error"],
        "missing_index"
    );
    client.exit(0, true);

    let mut unscoped = Client::start(&["mcp", "serve"]);
    for (id, tool) in [SUMMARY, CONFLICTS].into_iter().enumerate() {
        let response = modern(
            &unscoped,
            id as i64,
            "tools/call",
            json!({"name":tool,"arguments":{}}),
        );
        assert_eq!(response["error"]["message"], "Unknown tool");
    }
    unscoped.exit(0, true);
}

#[test]
fn concurrent_index_replacement_returns_verified_counts_or_a_metadata_error() {
    let fixture = Fixture::new();
    let repo = fixture.repository("repository", OID);
    let index = repo.join(".git/index");
    fs::write(&index, git_index::index(false)).unwrap();
    let mut client = launch(&repo);
    let first = modern(
        &client,
        1,
        "tools/call",
        json!({"name":SUMMARY,"arguments":{}}),
    );
    assert_eq!(first["result"]["structuredContent"]["counts"]["entries"], 0);
    let writer = thread::spawn(move || {
        let pending = index.with_file_name("pending-index");
        for index_version in [true, false].into_iter().cycle().take(60) {
            fs::write(&pending, git_index::index(index_version)).unwrap();
            fs::rename(&pending, &index).unwrap();
            thread::sleep(Duration::from_micros(100));
        }
    });
    for id in 2..62 {
        let response = modern(
            &client,
            id,
            "tools/call",
            json!({"name":SUMMARY,"arguments":{}}),
        );
        let result = &response["result"];
        let data = &result["structuredContent"];
        if result["isError"] == false {
            assert_eq!(data["checksum_verified"], true);
            assert!(matches!(data["counts"]["entries"].as_u64(), Some(0 | 7)));
        } else {
            assert!(
                matches!(
                    data["error"].as_str(),
                    Some("metadata_changed" | "unsafe_entry")
                ),
                "{data}"
            );
            assert!(data["counts"].is_null());
        }
    }
    writer.join().unwrap();
    client.exit(0, true);
}

#[test]
fn proposed_connectors_are_absent_and_denied_by_json_and_both_mcp_modes() {
    let fixture = Fixture::new();
    let repo = fixture.repository("repo", OID);
    let mut direct = Client::start(&["mcp", "serve"]);
    let mut scoped = launch(&repo);
    for (index, capability) in [
        "git.repository.status",
        "git.repository.diff_summary",
        "ffmpeg.media.inspect",
        "blender.scene.info",
        "blender.render.preview",
    ]
    .into_iter()
    .enumerate()
    {
        let mut host = Client::start(&["request", "--json"]);
        host.send(json!({"protocol_version":1,"capability":capability}));
        host.close();
        let expected = if capability == "git.repository.diff_summary" {
            "invalid_capability"
        } else {
            "unknown_capability"
        };
        assert_eq!(host.response()["error"]["code"], expected);
        host.exit(2, true);

        let tool = format!("rangkern_{}", capability.replace('.', "_"));
        for client in [&direct, &scoped] {
            let id = (2 * index) as i64;
            let catalog = modern(client, id, "tools/list", json!({}));
            assert!(
                catalog["result"]["tools"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .all(|entry| entry["name"] != tool)
            );
            let reply = modern(
                client,
                id + 1,
                "tools/call",
                json!({"name":tool,"arguments":{}}),
            );
            assert_eq!(reply["error"]["code"], -32602);
        }
    }
    direct.exit(0, true);
    scoped.exit(0, true);
}
