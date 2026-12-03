use std::{
    env,
    io::{self, BufRead, BufReader, Write},
    path::Path,
    process::{Child, ChildStdin, ChildStdout, Command, Stdio},
    time::{Duration, Instant},
};

use serde_json::{Value, json};

const TEXT: &str = "Hello Rangkern";
const MODERN: &str = "2026-07-28";
const CLASSIC: &str = "2025-11-25";
const RUNS: usize = 50;

struct StdioClient {
    child: Child,
    input: ChildStdin,
    output: BufReader<ChildStdout>,
}

impl StdioClient {
    fn start(path: &Path) -> io::Result<Self> {
        let mut child = Command::new(path)
            .args(["mcp", "serve"])
            .env_clear()
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()?;
        Ok(Self {
            input: child.stdin.take().unwrap(),
            output: BufReader::new(child.stdout.take().unwrap()),
            child,
        })
    }

    fn exchange(&mut self, message: &[u8]) -> io::Result<(Duration, Vec<u8>)> {
        let start = Instant::now();
        self.input.write_all(message)?;
        let mut reply = Vec::new();
        self.output.read_until(b'\n', &mut reply)?;
        let elapsed = start.elapsed();
        let parsed: Value = serde_json::from_slice(&reply)?;
        if parsed.get("result").is_none() || parsed["result"]["isError"] == true {
            return Err(io::Error::other("fixture RPC failed"));
        }
        Ok((elapsed, reply))
    }

    fn stop(self) -> io::Result<()> {
        drop(self.input);
        if !{ self.child }.wait()?.success() {
            return Err(io::Error::other("server exit failed"));
        }
        Ok(())
    }
}

fn packet(value: Value) -> Vec<u8> {
    let mut bytes = serde_json::to_vec(&value).unwrap();
    bytes.push(b'\n');
    bytes
}

fn rpc(id: u32, method: &str, params: Value) -> Vec<u8> {
    packet(json!({"jsonrpc":"2.0", "id":id, "method":method, "params":params}))
}

fn report(label: &str, samples: &mut [Duration]) {
    samples.sort_unstable();
    let n = samples.len();
    let median = (samples[(n - 1) / 2] + samples[n / 2]) / 2;
    println!(
        "{label} n={n}: median={median:?}, p95={:?}",
        samples[(n * 95).div_ceil(100) - 1]
    );
}

fn samples(
    n: usize,
    mut call: impl FnMut(usize) -> io::Result<Duration>,
) -> io::Result<Vec<Duration>> {
    for warmup in 0..5 {
        call(warmup)?;
    }
    (5..n + 5).map(call).collect()
}

fn cli_request(path: &Path, bytes: &[u8]) -> io::Result<(Duration, usize)> {
    let start = Instant::now();
    let mut child = Command::new(path)
        .args(["request", "--json"])
        .env_clear()
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()?;
    child.stdin.take().unwrap().write_all(bytes)?;
    let result = child.wait_with_output()?;
    let elapsed = start.elapsed();
    let body: Value = serde_json::from_slice(&result.stdout)?;
    if !result.status.success() || body["stdout"] != TEXT {
        return Err(io::Error::other("CLI fixture failed"));
    }
    Ok((elapsed, result.stdout.len()))
}

fn modern_params() -> Value {
    json!({"_meta":{
        "io.modelcontextprotocol/protocolVersion":MODERN,
        "io.modelcontextprotocol/clientCapabilities":{}
    }})
}

fn main() -> io::Result<()> {
    let path = env::args_os()
        .nth(1)
        .ok_or_else(|| io::Error::other("pass the release executable path"))?;
    let path = Path::new(&path);
    let cli = packet(json!({
        "protocol_version":1, "capability":"system.echo", "arguments":{"text":TEXT}
    }));
    report(
        "CLI request and reap",
        &mut samples(RUNS, |_| Ok(cli_request(path, &cli)?.0))?,
    );
    println!(
        "CLI request/response bytes: {}/{}",
        cli.len(),
        cli_request(path, &cli)?.1
    );

    let ping = rpc(1, "ping", json!({}));
    let init = rpc(
        2,
        "initialize",
        json!({
            "protocolVersion":CLASSIC,"capabilities":{},
            "clientInfo":{"name":"rangkern-benchmark","version":"1"}
        }),
    );
    let discover = rpc(1, "server/discover", modern_params());
    let mut spawns = Vec::new();
    let mut first_replies = Vec::new();
    let mut initializations = Vec::new();
    let mut discoveries = Vec::new();
    for trial in 0..RUNS + 5 {
        let start = Instant::now();
        let mut client = StdioClient::start(path)?;
        let spawn_time = start.elapsed();
        client.exchange(&ping)?;
        let first_reply = start.elapsed();
        let (initialize, _) = client.exchange(&init)?;
        client.stop()?;
        let mut modern = StdioClient::start(path)?;
        let (discovery, response) = modern.exchange(&discover)?;
        modern.stop()?;
        if trial >= 5 {
            spawns.push(spawn_time);
            first_replies.push(first_reply);
            initializations.push(initialize);
            discoveries.push(discovery);
        }
        if trial == RUNS + 4 {
            println!(
                "Modern discovery request/response bytes: {}/{}",
                discover.len(),
                response.len()
            );
        }
    }
    report("MCP process spawn", &mut spawns);
    report("MCP spawn through first classic ping", &mut first_replies);
    report("Classic initialize on started server", &mut initializations);
    report(
        "Modern first discovery after spawn returns",
        &mut discoveries,
    );

    let mut client = StdioClient::start(path)?;
    client.exchange(&discover)?;
    report(
        "MCP tools/list",
        &mut samples(RUNS, |i| {
            let message = rpc(i as u32 + 2, "tools/list", modern_params());
            Ok(client.exchange(&message)?.0)
        })?,
    );
    let message = rpc(58, "tools/list", modern_params());
    println!(
        "MCP tools/list request/response bytes: {}/{}",
        message.len(),
        client.exchange(&message)?.1.len()
    );
    let mut engine = Vec::new();
    report(
        "MCP tools/call steady state",
        &mut samples(1000, |i| {
            let mut params = modern_params();
            params["name"] = json!("rangkern_system_echo");
            params["arguments"] = json!({"text":TEXT});
            let call = rpc(i as u32 + 59, "tools/call", params);
            let (latency, bytes) = client.exchange(&call)?;
            let parsed: Value = serde_json::from_slice(&bytes)?;
            assert_eq!(parsed["result"]["structuredContent"]["stdout"], TEXT);
            if i >= 5 {
                let micros = parsed["result"]["structuredContent"]["duration_us"]
                    .as_u64()
                    .unwrap();
                engine.push(Duration::from_micros(micros));
            }
            if i == 59 {
                println!(
                    "MCP tools/call request/response bytes: {}/{}",
                    call.len(),
                    bytes.len()
                );
            }
            Ok(latency)
        })?,
    );
    report("Reported in-core built-in execution", &mut engine);
    client.stop()
}
