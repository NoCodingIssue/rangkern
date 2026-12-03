//! Standalone macOS test fixture. Build and sign only a temporary copy.
use std::{
    env, fs,
    io::{self, Read, Write},
    net::{Ipv4Addr, TcpListener, TcpStream},
    process::{Command, ExitCode, Stdio},
    thread,
    time::{Duration, Instant},
};

fn outcome<T>(result: io::Result<T>) {
    match result {
        Ok(_) => println!("allowed"),
        Err(error) => println!("errno={}", error.raw_os_error().unwrap_or(-1)),
    }
}

fn main() -> io::Result<ExitCode> {
    let mut args = env::args_os().skip(1);
    let mode = args.next();
    match mode.as_deref().and_then(|value| value.to_str()) {
        Some("ready") => println!("ready"),
        Some("read") => outcome(fs::read(args.next().expect("fixture file"))),
        Some("write") => outcome(fs::write(args.next().expect("fixture file"), b"probe")),
        Some("inherited-input") => {
            let mut bytes = [0; 16];
            io::stdin().read_exact(&mut bytes)?;
            println!("{}", bytes == *b"phase5b-fixture!");
        }
        Some("connect") => {
            let port = args.next().unwrap().to_str().unwrap().parse().unwrap();
            outcome(TcpStream::connect((Ipv4Addr::LOCALHOST, port)));
        }
        Some("listen") => outcome(TcpListener::bind((Ipv4Addr::LOCALHOST, 0))),
        Some("spawn") => outcome(Command::new("/usr/bin/true").status()),
        Some("inherit") => {
            let helper = env::current_exe()?.with_file_name("inherited");
            let status = Command::new(helper)
                .arg("read")
                .arg(args.next().expect("fixture file"))
                .status()?;
            return Ok(if status.success() {
                ExitCode::SUCCESS
            } else {
                ExitCode::FAILURE
            });
        }
        Some("environment") => println!("{}", env::var_os("AF_PHASE5B_DUMMY").is_some()),
        Some("sleep") => thread::sleep(Duration::from_secs(5)),
        Some("descendant") => {
            let helper = env::current_exe()?.with_file_name("inherited");
            let mut child = Command::new(helper)
                .arg("sleep")
                .stdin(Stdio::null())
                .spawn()?;
            println!("{}", child.id());
            child.wait()?;
        }
        Some("output") => io::stdout().write_all(&[b'x'; 64 * 1024])?,
        Some("address-space") => {
            let mut buffer = Vec::<u8>::new();
            println!("{}", buffer.try_reserve_exact(128 * 1024 * 1024).is_ok());
        }
        Some("cpu") => {
            let deadline = Instant::now() + Duration::from_secs(4);
            while Instant::now() < deadline {
                std::hint::spin_loop();
            }
        }
        _ => return Ok(ExitCode::FAILURE),
    }
    Ok(ExitCode::SUCCESS)
}
