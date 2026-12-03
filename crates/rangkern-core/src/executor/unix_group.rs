use std::{io, mem::MaybeUninit, process::Child, time::Instant};

pub(super) fn current_group() -> libc::pid_t {
    // SAFETY: getpgrp reads the calling process's group and takes no pointers.
    unsafe { libc::getpgrp() }
}

/// Signal the dedicated group from CommandExt::process_group(0) before reaping
/// its leader. The supervisor must be the exclusive waiter for this child.
pub(super) fn kill_owned_group(child: &mut Child, deadline: Instant) -> io::Result<()> {
    let pid = libc::pid_t::try_from(child.id()).map_err(io::Error::other)?;
    if pid <= 1 || pid == current_group() {
        return Err(io::Error::other("invalid supervised process group"));
    }

    // A child that has exited still reserves its PID until it is reaped.
    // WNOWAIT validates ownership without consuming the exit status. If the
    // host has already reaped the child (ECHILD), send no signal.
    retry_interrupted(deadline, || {
        let mut info = MaybeUninit::<libc::siginfo_t>::uninit();
        // SAFETY: the pointer refers to aligned writable siginfo_t storage.
        // We never read the storage, including when WNOHANG leaves it untouched.
        let result = unsafe {
            libc::waitid(
                libc::P_PID,
                pid as libc::id_t,
                info.as_mut_ptr(),
                libc::WEXITED | libc::WNOHANG | libc::WNOWAIT,
            )
        };
        check(result)
    })?;

    let group_result = retry_interrupted(deadline, || {
        // SAFETY: -pid selects only the dedicated group verified above.
        // Its numeric ID cannot be reused while the child PID remains owned.
        ignore_no_target(check(unsafe { libc::kill(-pid, libc::SIGKILL) }))
    });

    // The child might have left the original group. Also target the owned
    // direct child, even when group signaling failed for another member.
    let child_result = retry_interrupted(deadline, || ignore_no_target(child.kill()));
    group_result.and(child_result)
}

fn check(result: libc::c_int) -> io::Result<()> {
    if result == 0 {
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    }
}

fn ignore_no_target(result: io::Result<()>) -> io::Result<()> {
    match result {
        Err(error) if error.raw_os_error() == Some(libc::ESRCH) => Ok(()),
        other => other,
    }
}

fn retry_interrupted(
    deadline: Instant,
    mut operation: impl FnMut() -> io::Result<()>,
) -> io::Result<()> {
    loop {
        match operation() {
            Err(error)
                if error.kind() == io::ErrorKind::Interrupted && Instant::now() < deadline => {}
            result => return result,
        }
    }
}
