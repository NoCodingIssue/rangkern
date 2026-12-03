// This transport is private to the reviewed fixtures in verify_functional.py.
#[path = "connector/mod.rs"]
mod connector;

use std::{
    io::{self, Read, Write},
    time::{Duration, Instant},
};

use connector::{Error, Scope};

fn main() -> io::Result<()> {
    let mut input = io::stdin().lock();
    let mut output = io::stdout().lock();
    let mut header = [0; 3];
    while input.read(&mut header[..1])? == 1 {
        input.read_exact(&mut header[1..])?;
        let name_size = usize::from(header[0]);
        let arg_size = usize::from(u16::from_be_bytes([header[1], header[2]]));
        if name_size > 64 || arg_size > 1024 {
            return Err(io::Error::from(io::ErrorKind::InvalidData));
        }
        let mut name = [0; 64];
        let mut arguments = [0; 1024];
        input.read_exact(&mut name[..name_size])?;
        input.read_exact(&mut arguments[..arg_size])?;
        let name = std::str::from_utf8(&name[..name_size]).unwrap_or_default();

        let start = Instant::now();
        let mut validation = Duration::ZERO;
        let mut backend = Duration::ZERO;
        let mut backend_return = None;
        let result = connector::dispatch(name, &arguments[..arg_size], |invocation| {
            let entered = Instant::now();
            validation = entered - start;
            let result = (|| {
                let scope = match invocation.scope {
                    Scope::Directory => "directory",
                    Scope::File => "file",
                };
                writeln!(
                    output,
                    "invoke\t{}\t{scope}\t{}\t{}\t{}",
                    invocation.binding,
                    invocation.timeout_ms,
                    invocation.stdout_bytes,
                    invocation.stderr_bytes
                )
                .map_err(|_| Error::BackendFailed)?;
                output.flush().map_err(|_| Error::BackendFailed)?;
                let mut header = [0; 3];
                input
                    .read_exact(&mut header)
                    .map_err(|_| Error::BackendFailed)?;
                let size = usize::from(u16::from_be_bytes([header[1], header[2]]));
                if size > 1024 {
                    return Err(Error::OutputLimit);
                }
                let mut bytes = vec![0; size];
                input
                    .read_exact(&mut bytes)
                    .map_err(|_| Error::BackendFailed)?;
                match header[0] {
                    0 => Ok(bytes),
                    1 => Err(Error::ScopeUnavailable),
                    2 => Err(Error::Timeout),
                    3 => Err(Error::OutputLimit),
                    _ => Err(Error::BackendFailed),
                }
            })();
            let returned = Instant::now();
            backend_return = Some(returned);
            backend = returned - entered;
            result
        });
        let finish = Instant::now();
        let normalize = if let Some(returned) = backend_return {
            finish - returned
        } else {
            validation = finish - start;
            Duration::ZERO
        };
        let reply = match result {
            Ok(record) => format!("{{\"{}\":{}}}", record.field, record.count),
            Err(error) => format!("{{\"error\":\"{}\"}}", error.code()),
        };
        writeln!(
            output,
            "done\t{reply}\t{}\t{}\t{}",
            validation.as_nanos(),
            backend.as_nanos(),
            normalize.as_nanos()
        )?;
        output.flush()?;
    }
    Ok(())
}
