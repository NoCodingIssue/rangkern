"""Private test supervisor for fixed fixture commands and synthetic stress programs."""

from dataclasses import dataclass
import os
import selectors
import signal
import subprocess
import time


@dataclass(frozen=True)
class Completed:
    status: str
    output: bytes
    reaped: bool
    elapsed_ns: int
    cleanup: str


def capture(argv, cwd, env, timeout_ms, limits):
    assert os.path.isabs(argv[0])
    start = time.perf_counter_ns()
    deadline = time.monotonic() + timeout_ms / 1000
    child = subprocess.Popen(argv, cwd=cwd, env=env, stdin=subprocess.DEVNULL,
                             stdout=subprocess.PIPE, stderr=subprocess.PIPE,
                             start_new_session=True)
    buffers = [bytearray(), bytearray()]
    status = "ok"
    reaped = False
    cleanup = "exited"
    try:
        with selectors.DefaultSelector() as selector:
            selector.register(child.stdout, selectors.EVENT_READ, 0)
            selector.register(child.stderr, selectors.EVENT_READ, 1)
            while selector.get_map() and status == "ok":
                left = deadline - time.monotonic()
                events = selector.select(left) if left > 0 else ()
                if not events:
                    status = "timeout"
                    break
                for key, _ in events:
                    position = key.data
                    remaining = limits[position] - len(buffers[position])
                    block = os.read(key.fd, min(4096, remaining + 1))
                    if len(block) > remaining:
                        status = "output_limit"
                        break
                    if block:
                        buffers[position].extend(block)
                    else:
                        selector.unregister(key.fileobj)
        if status == "ok":
            try:
                code = child.wait(timeout=max(0, deadline - time.monotonic()))
                reaped = True
                if code:
                    status = "backend_failed"
            except subprocess.TimeoutExpired:
                status = "timeout"
    finally:
        if not reaped:
            try:
                os.killpg(child.pid, signal.SIGKILL)
                cleanup = "group_signaled"
            except ProcessLookupError:
                cleanup = "group_absent"
            except PermissionError:
                # On Monterey a very short-lived tool can exit before the
                # group signal and still report EPERM for the group.
                if child.poll() is None:
                    child.kill()
                    cleanup = "leader_signaled"
                else:
                    cleanup = "leader_exited"
            child.wait(timeout=2)
            reaped = True
        child.stdout.close()
        child.stderr.close()
    return Completed(status, bytes(buffers[0]) if status == "ok" else b"",
                     reaped, time.perf_counter_ns() - start, cleanup)
