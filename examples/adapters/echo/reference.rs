// Cargo example used exclusively by the transport test driver.
#![deny(unsafe_code)]

use std::{
    env,
    io::{self, Read, Write},
    process::{self, Command},
    thread,
    time::Duration,
};

use serde_json::{Value, json};

const MAX_INPUT: u64 = 256 * 1024;

fn main() -> io::Result<()> {
    let mut args = env::args().skip(1);
    let mode = args.next().unwrap_or_default();
    if mode == "mark-start" {
        std::fs::File::create_new("phase3-fixture-started")?;
    }
    match mode.as_str() {
        "warm" => return Ok(()),
        "hold" | "no-read" => {
            thread::sleep(Duration::from_secs(4));
            return Ok(());
        }
        #[cfg(unix)]
        "broken-stdin" => {
            close_fixture_stdin();
            thread::sleep(Duration::from_secs(4));
            return Ok(());
        }
        _ => {}
    }
    let mut input = Vec::new();
    io::stdin().take(MAX_INPUT + 1).read_to_end(&mut input)?;
    if input.len() as u64 > MAX_INPUT {
        process::exit(8);
    }
    let request: Value = serde_json::from_slice(&input)?;
    let id = &request["request_id"];
    let capability = &request["capability"];
    let mut response = json!({
        "protocol_version": 1, "request_id": id, "capability": capability, "status":"ok"
    });
    if request["protocol_version"] != 1 {
        response["status"] = json!("error");
        response["error"] =
            json!({"code":"unsupported_protocol","message":"Protocol version 1 is required."});
    } else {
        match capability.as_str() {
            Some("example.echo") => {
                response["result"] = json!({"text":request["arguments"]["text"]})
            }
            Some("example.info") => {
                response["result"] = json!({"os":env::consts::OS,"arch":env::consts::ARCH})
            }
            _ => {
                response["status"] = json!("error");
                response["error"] =
                    json!({"code":"unknown_capability","message":"Capability is unavailable."});
            }
        }
    }

    match mode.as_str() {
        "mismatch-id" => response["request_id"] = json!("unsolicited"),
        "mismatch-capability" => response["capability"] = json!("other.echo"),
        "version" => response["protocol_version"] = json!(99),
        "adapter-error" => {
            response.as_object_mut().unwrap().remove("result");
            response["status"] = json!("error");
            response["error"] = json!({"code":"fixture_error","message":"Controlled error."});
        }
        "malformed" => return io::stdout().write_all(b"{"),
        "duplicate" => return io::stdout().write_all(br#"{"protocol_version":1,"request_id":"req-1","capability":"example.info","status":"ok","result":{"value":1,"value":2}}"#),
        "oversized" => return io::stdout().write_all(&[b'X'; 32 * 1024]),
        "invalid-utf8" => return io::stdout().write_all(b"\xff"),
        "slow" => thread::sleep(Duration::from_secs(4)),
        "nonzero" => process::exit(7),
        "stderr" => io::stderr().write_all(&[b'D'; 4096])?,
        "secret" => {
            if env::var_os("RANGKERN_ADAPTER_TEST_SECRET").is_some() {
                process::exit(9);
            }
        }
        "retain" => start_handle_holder()?,
        _ => {}
    }
    let mut out = io::stdout().lock();
    serde_json::to_writer(&mut out, &response)?;
    out.write_all(b"\n")?;
    if mode == "extra" {
        out.write_all(b"{}\n")?;
    }
    out.flush()
}

#[allow(
    clippy::zombie_processes,
    reason = "bounded fixture descendant deliberately keeps stdout open"
)]
fn start_handle_holder() -> io::Result<()> {
    let _holder = Command::new(env::current_exe()?).arg("hold").spawn()?;
    Ok(())
}

#[cfg(unix)]
#[allow(
    unsafe_code,
    reason = "test fixture closes its own stdin socket before sleeping"
)]
fn close_fixture_stdin() {
    // SAFETY: This isolated process exclusively owns descriptor 0 and the
    // fixture has not used std::io::stdin() on this branch.
    unsafe { libc::close(libc::STDIN_FILENO) };
}
