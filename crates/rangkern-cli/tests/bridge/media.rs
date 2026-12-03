use super::*;
use std::{
    fs,
    os::unix::fs::{FileExt, symlink},
    path::{Path, PathBuf},
    sync::atomic::{AtomicUsize, Ordering},
    time::{SystemTime, UNIX_EPOCH},
};

const MEDIA: &str = "rangkern_media_container_info";

struct Temp(PathBuf);

impl Temp {
    fn new() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir()
            .canonicalize()
            .unwrap()
            .join(format!("af-media-{}-{stamp}-{n}", std::process::id()));
        fs::create_dir(&path).unwrap();
        Self(path)
    }

    fn media(&self, name: &str, ticks: u32) -> PathBuf {
        let file = self.0.join(name);
        fs::write(&file, specimen(ticks)).unwrap();
        file
    }
}

impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn atom(kind: &[u8; 4], payload: &[u8]) -> Vec<u8> {
    [
        (8 + payload.len() as u32).to_be_bytes().as_slice(),
        kind,
        payload,
    ]
    .concat()
}

fn specimen(ticks: u32) -> Vec<u8> {
    let mut mvhd = [0; 100];
    mvhd[12..16].copy_from_slice(&1000u32.to_be_bytes());
    mvhd[16..20].copy_from_slice(&ticks.to_be_bytes());
    let mut tkhd = [0; 84];
    tkhd[15] = 1;
    let mut mdhd = [0; 24];
    mdhd[15] = 1;
    let mut hdlr = [0; 24];
    hdlr[8..12].copy_from_slice(b"vide");
    let mdia = atom(
        b"mdia",
        &[atom(b"mdhd", &mdhd), atom(b"hdlr", &hdlr)].concat(),
    );
    let trak = atom(b"trak", &[atom(b"tkhd", &tkhd), mdia].concat());
    [
        atom(b"ftyp", b"isom\0\0\0\0"),
        atom(b"moov", &[atom(b"mvhd", &mvhd), trak].concat()),
        atom(b"mdat", &[3; 32]),
    ]
    .concat()
}

fn command(path: &Path, code: i32) -> Value {
    let output = Command::new(env!("CARGO_BIN_EXE_rangkern"))
        .env_clear()
        .args(["media", "info", "--file"])
        .arg(path)
        .arg("--json")
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(code));
    assert!(output.stderr.is_empty());
    let wire = String::from_utf8(output.stdout).unwrap();
    assert!(wire.len() < 16 * 1024 && !wire.contains(path.to_str().unwrap()));
    serde_json::from_str(&wire).unwrap()
}

fn start(path: &Path) -> Client {
    Client::start(&["mcp", "serve", "--media-file", path.to_str().unwrap()])
}

fn modern(client: &Client, id: i64, method: &str, mut params: Value) -> Value {
    params["_meta"] = modern_meta(MODERN);
    client.send(rpc(id, method, params));
    let response = client.response();
    assert_eq!(response["id"], id);
    response
}

fn media(client: &Client, id: i64) -> Value {
    modern(
        client,
        id,
        "tools/call",
        json!({"name":MEDIA,"arguments":{}}),
    )["result"]
        .clone()
}

#[test]
fn launcher_media_authorization_and_cli_json_fail_closed() {
    let tmp = Temp::new();
    let file = tmp.media("source.mp4", 1250);
    let before = fs::read(&file).unwrap();
    let report = command(&file, 0);
    assert_eq!(report["capability"], "media.container.info");
    assert_eq!(report["media"]["movie_duration_ms"], 1250);
    assert!(report["media"]["metadata_bytes_read"].as_u64().unwrap() < 160);
    assert_eq!(fs::read(&file).unwrap(), before);
    let link = tmp.0.join("link");
    symlink(&file, &link).unwrap();
    assert_eq!(command(&link, 2)["error"], "unsafe_entry");
    fs::remove_file(&link).unwrap();
    fs::hard_link(&file, link).unwrap();
    assert_eq!(command(&file, 2)["error"], "unsafe_entry");
    assert_eq!(command(&tmp.0, 2)["error"], "unsafe_entry");
    assert_eq!(
        command(&tmp.0.join("../source.mp4"), 2)["error"],
        "file_denied"
    );
    assert_eq!(
        command(Path::new("relative.mp4"), 2)["error"],
        "file_denied"
    );
    let huge = tmp.0.join("huge.mp4");
    fs::File::create(&huge)
        .unwrap()
        .set_len(64 * 1024 * 1024 * 1024 + 1)
        .unwrap();
    assert_eq!(command(&huge, 2)["error"], "file_too_large");
}

#[test]
fn mcp_scopes_are_separate_and_both_revisions_enforce_empty_arguments() {
    let tmp = Temp::new();
    let file = tmp.media("fixture.mp4", 1);
    let mut client = start(&file);
    init(&client, CLASSIC);
    initialized(&client);
    client.send(rpc(2, "tools/list", json!({})));
    let classic_list = client.response()["result"]["tools"].clone();
    let current = modern(&client, 3, "tools/list", json!({}));
    assert_eq!(classic_list, current["result"]["tools"]);
    assert_eq!(
        classic_list
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v["name"].as_str().unwrap())
            .collect::<Vec<_>>(),
        ["rangkern_system_echo", "rangkern_system_info", MEDIA]
    );
    client.send(rpc(4, "tools/call", json!({"name":MEDIA,"arguments":{}})));
    let classic = client.response()["result"].clone();
    let current = media(&client, 5);
    assert_eq!(classic["structuredContent"], current["structuredContent"]);
    assert_eq!(
        serde_json::from_str::<Value>(current["content"][0]["text"].as_str().unwrap()).unwrap(),
        current["structuredContent"]
    );
    assert_eq!(current["structuredContent"], command(&file, 0));
    for (n, args) in [
        json!({"path":file}),
        json!({"file":file}),
        json!({"url":"file:///dummy"}),
        json!({"workspace":file}),
        json!({"command":"ignored"}),
        json!({"executable":"ignored"}),
        json!({"environment":{}}),
        Value::Null,
        json!([]),
    ]
    .into_iter()
    .enumerate()
    {
        let reply = modern(
            &client,
            20 + n as i64,
            "tools/call",
            json!({"name":MEDIA,"arguments":args}),
        );
        assert_eq!(reply["error"]["code"], -32602);
    }
    assert_eq!(
        modern(&client, 30, "tools/call", json!({"name":MEDIA}))["error"]["code"],
        -32602
    );
    for tool in [
        "rangkern_git_repository_info",
        "rangkern_git_index_summary",
        "example.echo",
    ] {
        assert_eq!(
            modern(
                &client,
                31,
                "tools/call",
                json!({"name":tool,"arguments":{}})
            )["error"]["message"],
            "Unknown tool"
        );
    }
    assert_eq!(
        modern(&client, 32, "workspace/set", json!({"path":file}))["error"]["code"],
        -32601
    );
    client.exit(0, true);
    let mut ignored = Client::start(&["mcp", "serve"]);
    assert_eq!(
        modern(
            &ignored,
            1,
            "tools/call",
            json!({"name":MEDIA,"arguments":{}})
        )["error"]["message"],
        "Unknown tool"
    );
    ignored.exit(0, true);
    let mut both = Client::start(&[
        "mcp",
        "serve",
        "--workspace",
        tmp.0.to_str().unwrap(),
        "--media-file",
        file.to_str().unwrap(),
    ]);
    assert_eq!(both.wait().code(), Some(2));
    both.exit(2, false);
    let mut bad = start(&tmp.0);
    assert_eq!(bad.wait().code(), Some(2));
    bad.exit(2, false);
    let mut host = Client::start(&["request", "--json"]);
    host.send(
        json!({"protocol_version":1,"capability":"media.container.info","arguments":{"path":file}}),
    );
    host.close();
    assert_eq!(host.response()["error"]["code"], "unknown_capability");
    host.exit(2, true);
}

#[test]
fn media_descriptor_pins_the_file_and_rejects_unlinked_or_unsafe_changes() {
    let tmp = Temp::new();
    let file = tmp.media("source.mp4", 1200);
    let mut client = start(&file);
    assert_eq!(
        media(&client, 1)["structuredContent"]["media"]["movie_duration_ms"],
        1200
    );
    let moved = tmp.0.join("renamed.mp4");
    fs::rename(&file, &moved).unwrap();
    tmp.media("source.mp4", 2000);
    assert_eq!(
        media(&client, 2)["structuredContent"]["media"]["movie_duration_ms"],
        1200
    );
    let mut new = start(&file);
    assert_eq!(
        media(&new, 1)["structuredContent"]["media"]["movie_duration_ms"],
        2000
    );
    new.exit(0, true);
    fs::remove_file(moved).unwrap();
    let removed = media(&client, 3);
    assert_eq!(removed["isError"], true);
    assert_eq!(removed["structuredContent"]["error"], "unsafe_entry");
    client.exit(0, true);
}

#[test]
fn concurrent_fixed_field_updates_return_whole_values_or_race_errors() {
    let tmp = Temp::new();
    let file = tmp.media("mutable.mp4", 1250);
    let mut client = start(&file);
    assert_eq!(media(&client, 1)["isError"], false);
    let writer = fs::OpenOptions::new().write(true).open(&file).unwrap();
    let writer = thread::spawn(move || {
        for ticks in [1250u32, 2500].into_iter().cycle().take(150) {
            // ftyp(16), moov header(8), mvhd header(8), then duration at 16.
            writer.write_all_at(&ticks.to_be_bytes(), 48).unwrap();
            thread::sleep(Duration::from_micros(75));
        }
    });
    for id in 2..52 {
        let report = media(&client, id)["structuredContent"].clone();
        if report["status"] == "ok" {
            assert!(matches!(
                report["media"]["movie_duration_ticks"].as_u64(),
                Some(1250 | 2500)
            ));
        } else {
            assert_eq!(report["error"], "file_changed");
        }
    }
    writer.join().unwrap();
    client.exit(0, true);
}
