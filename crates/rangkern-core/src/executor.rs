use std::{
    ffi::OsStr,
    io::{self, Read, Write},
    os::{
        fd::OwnedFd,
        unix::{net::UnixStream, process::CommandExt},
    },
    path::Path,
    process::{Child, Command, ExitStatus, Stdio},
    thread,
    time::{Duration, Instant},
};

use crate::{ErrorCode, ExecutionStatus, Limits, output::Capture, protocol::Outcome};

#[allow(
    unsafe_code,
    reason = "Unix waitid, getpgrp and group signals have no std equivalent"
)]
mod unix_group;

const POLL_INTERVAL: Duration = Duration::from_millis(1);
const CLEANUP_TIMEOUT: Duration = Duration::from_millis(250);

/// Only trusted internal code selects the absolute executable and working directory.
pub(crate) fn execute(
    executable: &Path,
    directory: &Path,
    args: &[&OsStr],
    limits: Limits,
) -> Result<Outcome, ErrorCode> {
    execute_with_input(executable, directory, args, None, limits, Instant::now())
}

pub(crate) fn execute_with_input(
    executable: &Path,
    directory: &Path,
    args: &[&OsStr],
    input: Option<&[u8]>,
    limits: Limits,
    start: Instant,
) -> Result<Outcome, ErrorCode> {
    let timeout = limits.timeout()?;
    if !executable.is_absolute() || !directory.is_absolute() {
        return Err(ErrorCode::InvalidArguments);
    }
    if args.len() > 32 || args.iter().map(|arg| arg.len()).sum::<usize>() > 32 * 1024 {
        return Err(ErrorCode::ArgumentsTooLarge);
    }

    if input.is_some_and(|input| input.len() > 256 * 1024) {
        return Err(ErrorCode::ArgumentsTooLarge);
    }
    let (mut stdin, stdin_child) = match input.filter(|input| !input.is_empty()) {
        Some(input) => {
            let (pending, child) =
                PendingInput::new(input).map_err(|_| ErrorCode::ProcessIoFailed)?;
            (Some(pending), child)
        }
        None => (None, Stdio::null()),
    };
    let (mut stdout, stdout_child) =
        Stream::new(limits.stdout_bytes).map_err(|_| ErrorCode::ProcessIoFailed)?;
    let (mut stderr, stderr_child) =
        Stream::new(limits.stderr_bytes).map_err(|_| ErrorCode::ProcessIoFailed)?;
    let mut child = Command::new(executable)
        .process_group(0)
        .current_dir(directory)
        .args(args)
        .env_clear()
        .stdin(stdin_child)
        .stdout(stdout_child)
        .stderr(stderr_child)
        .spawn()
        .map_err(|_| ErrorCode::SpawnFailed)?;
    // The temporary Command has been dropped, closing its copies of the child sockets.

    let (exit, error) = match supervise(
        &mut child,
        &mut stdin,
        &mut stdout,
        &mut stderr,
        start,
        timeout,
    ) {
        Ok(exit) => {
            let error = if exit.success() {
                None
            } else if exit.code().is_some() {
                Some(ErrorCode::ChildExit)
            } else {
                Some(ErrorCode::ChildSignaled)
            };
            (Some(exit), error)
        }
        Err(error) => {
            drop(stdin.take());
            let (exit, cleaned_up) = cleanup(child);
            let error = if cleaned_up {
                error
            } else {
                ErrorCode::CleanupFailed
            };
            (exit, Some(error))
        }
    };

    let status = match error {
        None => ExecutionStatus::Succeeded,
        Some(ErrorCode::Timeout) => ExecutionStatus::TimedOut,
        Some(_) => ExecutionStatus::Failed,
    };
    let duration = start.elapsed();
    Ok(Outcome {
        status,
        exit_code: exit.and_then(|status| status.code()),
        duration,
        stdout: stdout.capture.finish(),
        stderr: stderr.capture.finish(),
        error,
    })
}

fn supervise(
    child: &mut Child,
    stdin: &mut Option<PendingInput<'_>>,
    stdout: &mut Stream,
    stderr: &mut Stream,
    start: Instant,
    timeout: Duration,
) -> Result<ExitStatus, ErrorCode> {
    loop {
        let remaining = timeout.saturating_sub(start.elapsed());
        if remaining.is_zero() {
            return Err(ErrorCode::Timeout);
        }

        // Read one chunk per stream per turn. The sockets are nonblocking, and
        // bytes beyond each cap are discarded while the descriptors are drained.
        let read_stdout = stdout
            .drain_chunk()
            .map_err(|_| ErrorCode::ProcessIoFailed)?;
        let read_stderr = stderr
            .drain_chunk()
            .map_err(|_| ErrorCode::ProcessIoFailed)?;
        let wrote = if let Some(input) = stdin {
            let progress = input
                .write_chunk()
                .map_err(|_| ErrorCode::ProcessIoFailed)?;
            if input.remaining.is_empty() {
                *stdin = None;
            }
            progress
        } else {
            false
        };
        // Reap only when we can return normally. A leader that exits while
        // descendants hold the streams open keeps its PID reserved until cleanup.
        if stdin.is_none()
            && stdout.eof
            && stderr.eof
            && let Some(exit) = child.try_wait().map_err(|_| ErrorCode::ProcessIoFailed)?
        {
            return Ok(exit);
        }
        if !read_stdout && !read_stderr && !wrote {
            thread::sleep(POLL_INTERVAL.min(remaining));
        }
    }
}

fn cleanup(mut child: Child) -> (Option<ExitStatus>, bool) {
    let deadline = Instant::now() + CLEANUP_TIMEOUT;
    let signaled = unix_group::kill_owned_group(&mut child, deadline).is_ok();

    loop {
        match child.try_wait() {
            Ok(Some(exit)) => return (Some(exit), signaled),
            Err(error) if error.raw_os_error() == Some(libc::ECHILD) => return (None, false),
            Ok(None) | Err(_) => {}
        }

        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            break;
        }
        thread::sleep(POLL_INTERVAL.min(remaining));
    }

    // Hand off only the direct-child wait. The caller receives cleanup_failed
    // promptly and no further signal can be sent by the deferred reaper.
    let _ = thread::Builder::new()
        .name("rangkern-child-reaper".into())
        .spawn(move || {
            let _ = child.wait();
        });
    (None, false)
}

struct PendingInput<'a> {
    writer: UnixStream,
    remaining: &'a [u8],
}

impl<'a> PendingInput<'a> {
    fn new(input: &'a [u8]) -> io::Result<(Self, Stdio)> {
        let (writer, reader) = UnixStream::pair()?;
        writer.set_nonblocking(true)?;
        Ok((
            Self {
                writer,
                remaining: input,
            },
            Stdio::from(OwnedFd::from(reader)),
        ))
    }

    fn write_chunk(&mut self) -> io::Result<bool> {
        let chunk = &self.remaining[..self.remaining.len().min(8192)];
        match self.writer.write(chunk) {
            Ok(0) => Err(io::ErrorKind::WriteZero.into()),
            Ok(count) => {
                self.remaining = &self.remaining[count..];
                Ok(true)
            }
            Err(error) if retryable(&error) => Ok(false),
            Err(error) => Err(error),
        }
    }
}

fn retryable(error: &io::Error) -> bool {
    matches!(
        error.kind(),
        io::ErrorKind::WouldBlock | io::ErrorKind::Interrupted
    )
}

struct Stream {
    reader: UnixStream,
    capture: Capture,
    eof: bool,
}

impl Stream {
    fn new(limit: usize) -> io::Result<(Self, Stdio)> {
        let (reader, writer) = UnixStream::pair()?;
        reader.set_nonblocking(true)?;
        Ok((
            Self {
                reader,
                capture: Capture::new(limit),
                eof: false,
            },
            Stdio::from(OwnedFd::from(writer)),
        ))
    }

    fn drain_chunk(&mut self) -> io::Result<bool> {
        if self.eof {
            return Ok(false);
        }
        let mut buffer = [0; 8192];
        match self.reader.read(&mut buffer) {
            Ok(0) => {
                self.eof = true;
                Ok(false)
            }
            Ok(count) => {
                self.capture.push(&buffer[..count]);
                Ok(true)
            }
            Err(error) if retryable(&error) => Ok(false),
            Err(error) => Err(error),
        }
    }
}

#[cfg(test)]
mod tests;
