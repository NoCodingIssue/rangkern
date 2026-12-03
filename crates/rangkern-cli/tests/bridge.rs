use std::{
    io::{self, BufRead, BufReader, Read, Write},
    process::{Child, Command, ExitStatus, Stdio},
    sync::mpsc::{self, Receiver, SyncSender},
    thread,
    time::{Duration, Instant},
};

use serde_json::{Value, json};

#[cfg(unix)]
#[path = "bridge/media.rs"]
mod media;
#[cfg(unix)]
#[path = "bridge/scoped.rs"]
mod scoped;

const TIMEOUT: Duration = Duration::from_secs(8);
const INPUT_LIMIT: usize = 128 * 1024;
const OUTPUT_LIMIT: usize = 256 * 1024;
const SECRET: &str = "af-bridge-test-dummy-secret";
const CLASSIC: &str = "2025-11-25";
const MODERN: &str = "2026-07-28";

type WriteJob = (Vec<u8>, mpsc::Sender<io::Result<()>>);

struct Client {
    child: Child,
    writer: Option<SyncSender<WriteJob>>,
    stdout: Receiver<Vec<u8>>,
    stderr: Receiver<Vec<u8>>,
}

impl Client {
    fn start(args: &[&str]) -> Self {
        Self::launch(args, Stdio::piped())
    }

    fn launch(args: &[&str], output: Stdio) -> Self {
        let mut child = Command::new(env!("CARGO_BIN_EXE_rangkern"))
            .args(args)
            .env_clear()
            .env("RANGKERN_BRIDGE_TEST_SECRET", SECRET)
            .stdin(Stdio::piped())
            .stdout(output)
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let mut input = child.stdin.take().unwrap();
        let (writer, jobs) = mpsc::sync_channel::<WriteJob>(1);
        thread::spawn(move || {
            while let Ok((bytes, done)) = jobs.recv() {
                let _ = done.send(input.write_all(&bytes));
            }
        });
        let (stdout_tx, stdout) = mpsc::sync_channel(1);
        if let Some(output) = child.stdout.take() {
            thread::spawn(move || {
                let mut reader = BufReader::new(output);
                loop {
                    let mut line = Vec::new();
                    match (&mut reader)
                        .take((OUTPUT_LIMIT + 2) as u64)
                        .read_until(b'\n', &mut line)
                    {
                        Ok(0) | Err(_) => break,
                        Ok(_) if stdout_tx.send(line).is_ok() => {}
                        Ok(_) => break,
                    }
                }
            });
        }
        let (stderr_tx, stderr) = mpsc::channel();
        let error = child.stderr.take().unwrap();
        thread::spawn(move || {
            let mut bytes = Vec::new();
            let _ = error.take(4096).read_to_end(&mut bytes);
            let _ = stderr_tx.send(bytes);
        });
        Self {
            child,
            writer: Some(writer),
            stdout,
            stderr,
        }
    }

    fn send_raw(&self, bytes: Vec<u8>) -> io::Result<()> {
        let (done, reply) = mpsc::channel();
        self.writer
            .as_ref()
            .unwrap()
            .try_send((bytes, done))
            .unwrap();
        reply.recv_timeout(TIMEOUT).expect("stdin write deadline")
    }

    fn send(&self, value: Value) {
        let mut body = serde_json::to_vec(&value).unwrap();
        body.push(b'\n');
        self.send_raw(body).unwrap();
    }

    fn receive(&self) -> (Value, usize) {
        let bytes = self
            .stdout
            .recv_timeout(TIMEOUT)
            .expect("stdout reply deadline");
        assert!(bytes.ends_with(b"\n") && bytes.len() <= OUTPUT_LIMIT + 1);
        assert!(!String::from_utf8_lossy(&bytes).contains(SECRET));
        (serde_json::from_slice(&bytes).unwrap(), bytes.len())
    }

    fn response(&self) -> Value {
        self.receive().0
    }

    fn close(&mut self) {
        self.writer.take();
    }

    fn exit(&mut self, code: i32, stderr_empty: bool) {
        self.close();
        assert_eq!(self.wait().code(), Some(code));
        let stderr = self.stderr.recv_timeout(TIMEOUT).expect("stderr deadline");
        assert_eq!(stderr.is_empty(), stderr_empty, "{stderr:?}");
        assert!(!String::from_utf8_lossy(&stderr).contains(SECRET));
        assert!(matches!(
            self.stdout.recv_timeout(TIMEOUT),
            Err(mpsc::RecvTimeoutError::Disconnected)
        ));
    }

    fn wait(&mut self) -> ExitStatus {
        let deadline = Instant::now() + TIMEOUT;
        while Instant::now() < deadline {
            if let Some(status) = self.child.try_wait().unwrap() {
                return status;
            }
            thread::sleep(Duration::from_millis(5));
        }
        panic!("child exit deadline");
    }
}

impl Drop for Client {
    fn drop(&mut self) {
        self.close();
        if self.child.try_wait().ok().flatten().is_none() {
            let _ = self.child.kill();
            let deadline = Instant::now() + Duration::from_millis(250);
            while Instant::now() < deadline && self.child.try_wait().ok().flatten().is_none() {
                thread::sleep(Duration::from_millis(5));
            }
        }
    }
}

fn rpc(id: i64, method: &str, params: Value) -> Value {
    json!({"jsonrpc":"2.0","id":id,"method":method,"params":params})
}

fn modern_meta(version: &str) -> Value {
    json!({
        "io.modelcontextprotocol/protocolVersion":version,
        "io.modelcontextprotocol/clientCapabilities":{},
        "io.modelcontextprotocol/clientInfo":{"name":"af-test-client","version":"1"}
    })
}

fn init(client: &Client, version: &str) {
    client.send(rpc(
        1,
        "initialize",
        json!({
            "protocolVersion":version,"capabilities":{},
            "clientInfo":{"name":"af-test-client","version":"1"}
        }),
    ));
    let response = client.response();
    assert_eq!(response["id"], 1);
    assert_eq!(response["result"]["protocolVersion"], CLASSIC);
    assert_eq!(response["result"]["capabilities"], json!({"tools":{}}));
}

fn initialized(client: &Client) {
    client.send(json!({"jsonrpc":"2.0","method":"notifications/initialized"}));
}

#[test]
fn stdin_dispatch_round_trips_literal_and_applies_existing_limits() {
    let mut client = Client::start(&["request", "--json"]);
    client.send(json!({
        "protocol_version":1,"request_id":"job-42","capability":"system.echo",
        "arguments":{"text":"雪\n; hello"},"limits":{"stdout_bytes":4}
    }));
    client.close();
    let result = client.response();
    assert_eq!(result["request_id"], "job-42");
    assert_eq!(result["stdout"], "雪\n");
    assert_eq!(result["stdout_truncated"], true);
    client.exit(0, true);
}

#[test]
fn stdin_rejects_malformed_duplicate_trailing_and_external_requests() {
    for (input, code) in [
        (b"{".as_slice(), "invalid_request"),
        (b"{\"capability\":\"\xff\"}", "invalid_request"),
        (br#"{"protocol_version":1,"protocol_version":1,"capability":"system.info"}"#, "invalid_request"),
        (br#"{"protocol_version":1,"capability":"system.echo","arguments":{"text":"x","text":"y"}}"#, "invalid_request"),
        (br#"{"protocol_version":1,"capability":"system.info"} {}"#, "invalid_request"),
        (br#"{"protocol_version":9,"capability":"system.info"}"#, "unsupported_protocol_version"),
        (br#"{"protocol_version":1,"capability":"example.echo","arguments":{"text":"x"}}"#, "unknown_capability"),
    ] {
        let mut client = Client::start(&["request","--json"]);
        client.send_raw(input.to_vec()).unwrap();
        client.close();
        assert_eq!(client.response()["error"]["code"], code);
        client.exit(2, true);
    }
}

#[test]
fn stdin_oversize_is_rejected_without_waiting_for_eof() {
    let mut client = Client::start(&["request", "--json"]);
    client.send_raw(vec![b' '; INPUT_LIMIT + 1]).unwrap();
    assert_eq!(client.response()["error"]["code"], "request_too_large");
    client.exit(2, true);
}

#[test]
fn classic_negotiation_requires_initialized_and_supports_ping_and_tools() {
    let mut client = Client::start(&["mcp", "serve"]);
    client.send(rpc(-1, "ping", json!({})));
    assert_eq!(
        client.response(),
        json!({"jsonrpc":"2.0","id":-1,"result":{}})
    );
    init(&client, "1900-01-01");
    client.send(rpc(2, "tools/list", json!({})));
    assert_eq!(client.response()["error"]["code"], -32002);
    initialized(&client);
    client.send(rpc(3, "tools/list", json!({})));
    let result = client.response();
    let tools = result["result"]["tools"].as_array().unwrap();
    assert_eq!(tools.len(), 2);
    assert_eq!(tools[0]["name"], "rangkern_system_echo");
    assert_eq!(tools[0]["inputSchema"]["required"], json!(["text"]));
    assert_eq!(
        tools[0]["inputSchema"]["properties"]["text"]["maxLength"],
        16384
    );
    assert_eq!(tools[1]["name"], "rangkern_system_info");
    assert_eq!(tools[1]["inputSchema"]["additionalProperties"], false);

    client.send(json!({"jsonrpc":"2.0","id":"tool-1","method":"tools/call",
        "params":{"name":"rangkern_system_echo","arguments":{"text":"literal ; & 雪\n"}}}));
    let reply = client.response();
    assert_eq!(reply["id"], "tool-1");
    let result = &reply["result"];
    assert_eq!(result["isError"], false);
    let structured = &result["structuredContent"];
    assert_eq!(structured["stdout"], "literal ; & 雪\n");
    assert_eq!(
        serde_json::from_str::<Value>(result["content"][0]["text"].as_str().unwrap()).unwrap(),
        *structured
    );
    client.exit(0, true);
}

#[test]
fn modern_discovery_and_stateless_requests_enforce_revision_and_metadata() {
    let mut client = Client::start(&["mcp", "serve"]);
    let params = json!({"_meta":modern_meta(MODERN)});
    client.send(rpc(1, "tools/list", params.clone()));
    let tools = client.response();
    assert_eq!(tools["result"]["resultType"], "complete");
    assert_eq!(tools["result"]["tools"].as_array().unwrap().len(), 2);
    client.send(rpc(2, "server/discover", params.clone()));
    let discovery = client.response();
    assert_eq!(
        discovery["result"]["supportedVersions"],
        json!([MODERN, CLASSIC])
    );
    assert_eq!(discovery["result"]["capabilities"], json!({"tools":{}}));
    assert_eq!(
        discovery["result"]["_meta"]["io.modelcontextprotocol/serverInfo"]["name"],
        "rangkern"
    );
    client.send(rpc(
        3,
        "server/discover",
        json!({"_meta":modern_meta("1900-01-01")}),
    ));
    let error = client.response();
    assert_eq!(error["error"]["code"], -32022);
    assert_eq!(
        error["error"]["data"]["supported"],
        json!([MODERN, CLASSIC])
    );
    client.send(rpc(
        4,
        "tools/list",
        json!({"_meta":{"io.modelcontextprotocol/protocolVersion":MODERN}}),
    ));
    assert_eq!(client.response()["error"]["code"], -32602);
    client.send(rpc(
        5,
        "tools/list",
        json!({"_meta":{"io.modelcontextprotocol/clientCapabilities":{}}}),
    ));
    assert_eq!(client.response()["error"]["code"], -32602);
    client.send(rpc(6, "ping", params));
    assert_eq!(client.response()["error"]["code"], -32601);
    client.send(rpc(
        7,
        "tools/call",
        json!({"_meta":modern_meta(MODERN),"name":"rangkern_system_info"}),
    ));
    let response = client.response();
    assert_eq!(response["result"]["resultType"], "complete");
    assert_eq!(
        response["result"]["structuredContent"]["status"],
        "succeeded"
    );
    client.exit(0, true);
}

#[test]
fn classifies_tool_errors_external_denial_and_invalid_arguments() {
    let mut client = Client::start(&["mcp", "serve"]);
    init(&client, CLASSIC);
    initialized(&client);
    for tool in ["example.echo", "rangkern_example_echo", "/bin/sh"] {
        client.send(rpc(9, "tools/call", json!({"name":tool})));
        let response = client.response();
        assert_eq!(response["error"]["code"], -32602);
        assert_eq!(response["error"]["message"], "Unknown tool");
    }
    client.send(rpc(
        10,
        "tools/call",
        json!({"name":"rangkern_system_echo","arguments":[]}),
    ));
    assert_eq!(client.response()["error"]["code"], -32602);
    client.send(rpc(
        11,
        "tools/call",
        json!({"name":"rangkern_system_echo","arguments":{"text":25}}),
    ));
    let result = client.response();
    assert_eq!(result["result"]["isError"], true);
    assert_eq!(
        result["result"]["structuredContent"]["error"]["code"],
        "invalid_arguments"
    );
    client.send(rpc(
        12,
        "tools/call",
        json!({"name":"rangkern_system_echo","arguments":{"text":"雪".repeat(5500)}}),
    ));
    assert_eq!(
        client.response()["result"]["structuredContent"]["error"]["code"],
        "arguments_too_large"
    );
    client.send(rpc(13, "resources/list", json!({})));
    assert_eq!(client.response()["error"]["code"], -32601);
    client.exit(0, true);
}

#[test]
fn rejects_malformed_ambiguous_invalid_utf8_and_invalid_envelopes_then_continues() {
    let mut client = Client::start(&["mcp", "serve"]);
    for (bytes, code) in [
        (b"{\n".as_slice(),-32700),
        (b"{\"jsonrpc\":\"2.0\",\"method\":\"\xff\"}\n",-32700),
        (b"{\"jsonrpc\":\"2.0\",\"id\":1,\"id\":2,\"method\":\"ping\"}\n",-32600),
        (b"{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"tools/call\",\"params\":{\"arguments\":{\"text\":\"a\",\"text\":\"b\"}}}\n",-32600),
        (b"{\"jsonrpc\":\"2.0\",\"id\":null,\"method\":\"ping\"}\n",-32600),
        (b"{\"jsonrpc\":\"2.0\",\"id\":2.25,\"method\":\"ping\"}\n",-32600),
        (b"{\"jsonrpc\":\"1.0\",\"id\":1,\"method\":\"ping\"}\n",-32600),
        (b"[]\n",-32600),
    ] {
        client.send_raw(bytes.to_vec()).unwrap();
        let response=client.response();
        assert!(response["id"].is_null());
        assert_eq!(response["error"]["code"],code);
    }
    let depth = format!("{}0{}\n", "[".repeat(33), "]".repeat(33));
    client.send_raw(depth.into_bytes()).unwrap();
    assert_eq!(client.response()["error"]["code"], -32600);
    client.send(json!({"jsonrpc":"2.0","id":"x".repeat(129),"method":"ping"}));
    assert_eq!(client.response()["error"]["code"], -32600);
    client.send(rpc(10, "ping", json!({})));
    assert_eq!(client.response()["result"], json!({}));
    client.exit(0, true);
}

#[test]
fn notifications_never_dispatch_and_unsolicited_responses_are_ignored() {
    let mut client = Client::start(&["mcp", "serve"]);
    init(&client, CLASSIC);
    initialized(&client);
    client
        .send(json!({"jsonrpc":"2.0","method":"notifications/cancelled","params":{"requestId":3}}));
    client.send(
        json!({"jsonrpc":"2.0","method":"tools/call","params":{"name":"rangkern_system_info"}}),
    );
    client.send(json!({"jsonrpc":"2.0","method":"unknown"}));
    client.send(json!({"jsonrpc":"2.0","id":91,"result":{}}));
    client.send(json!({"jsonrpc":"2.0","id":null,"error":{"code":-32700,"message":"parse"}}));
    for id in 2..8 {
        client.send(rpc(id, "ping", json!({})));
        assert_eq!(client.response()["id"], id);
    }
    client.exit(0, true);
}

#[test]
fn mcp_rejects_oversize_without_delimiter_and_unterminated_eof() {
    let mut client = Client::start(&["mcp", "serve"]);
    client.send_raw(vec![b' '; INPUT_LIMIT + 1]).unwrap();
    assert_eq!(client.response()["error"]["code"], -32700);
    client.exit(1, false);

    let mut client = Client::start(&["mcp", "serve"]);
    client
        .send_raw(b"{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"ping\"}".to_vec())
        .unwrap();
    client.close();
    assert_eq!(client.response()["error"]["message"], "Incomplete message");
    client.exit(1, false);
}

#[test]
fn worst_case_escaping_keeps_response_within_output_cap() {
    let mut client = Client::start(&["mcp", "serve"]);
    let text = "\0".repeat(16384);
    client.send(rpc(
        1,
        "tools/call",
        json!({"_meta":modern_meta(MODERN),
        "name":"rangkern_system_echo","arguments":{"text":text}}),
    ));
    let (reply, size) = client.receive();
    assert!(size > 128 * 1024 && size <= OUTPUT_LIMIT + 1);
    assert_eq!(reply["result"]["structuredContent"]["stdout"], text);
    client.exit(0, true);
}

#[cfg(unix)]
#[test]
fn closed_mcp_stdout_is_a_terminal_write_failure() {
    let (reader, writer) = io::pipe().unwrap();
    drop(reader);
    let mut client = Client::launch(&["mcp", "serve"], Stdio::from(writer));
    client.send(rpc(1, "ping", json!({})));
    client.exit(1, false);
}

#[test]
fn shell_syntax_is_literal_and_cannot_start_a_process() {
    use std::{
        env, fs, process,
        time::{SystemTime, UNIX_EPOCH},
    };

    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let marker = env::temp_dir().join(format!("af-mcp-marker-{}-{nonce}", process::id()));
    let text = format!("$(/usr/bin/touch '{}')", marker.display());
    let mut client = Client::start(&["mcp", "serve"]);
    client.send(rpc(
        1,
        "tools/call",
        json!({"_meta":modern_meta(MODERN),
        "name":"rangkern_system_echo","arguments":{"text":text}}),
    ));
    assert_eq!(
        client.response()["result"]["structuredContent"]["stdout"],
        text
    );
    client.exit(0, true);
    if marker.exists() {
        let _ = fs::remove_file(marker);
        panic!("echo ran a subprocess");
    }
}
