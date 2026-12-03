"""Compile and execute only the two pinned Phase 6D generated fixtures."""

import argparse
from contextlib import closing
from dataclasses import dataclass, field
from hashlib import sha256
import json
from math import ceil
import os
from pathlib import Path
import selectors
import shutil
import signal
import sqlite3
from statistics import median
import struct
import subprocess
import sys
import tempfile
import time

from functional.supervisor import capture
from verify_generator import schema
from verify_native import NATIVE_ENV, ROOT, encode, native, run

GIT, SQLITE = "/usr/bin/git", "/usr/bin/sqlite3"
PINS = {
    "git": "21f3013d505a6ea88bee4090e5c70dd37ae48fe682443d8eb22df0652aad1707",
    "sqlite": "12e0bcf4292e2619481a3834b69ae33a05eb22e552f4cd0d89c3e5d78e54ceb7",
}
FILES = {
    "adapter.sdk.json", "capability-plan.json", "cli-spec.json", "mcp-tools.json",
    "connector/mod.rs", "recipe.json", "implementation-status.json", "tests/conformance.json",
    "SKILL.md", "README.md", "REVIEW.md", "bundle.json",
}
PROCESS_ERRORS = {"ok": 0, "scope_unavailable": 1, "timeout": 2, "output_limit": 3, "backend_failed": 4}


def build_fixture(binary, name, scratch):
    """Only the checked-in evidence, result and recipe can reach rustc."""
    evidence = ROOT / f"examples/analysis/{name}.evidence.json"
    result = ROOT / f"examples/analysis/{name}.result.json"
    recipe_file = ROOT / f"recipes/{name}-count-v1.json"
    review, _ = native(binary, "generate", "review", "--input", result, "--evidence", evidence, "--json")
    assert review["status"] == "draft_plan_ready"
    plan = review["plan"]
    plan["language"] = "rust"
    plan_file = scratch / f"{name}.plan.json"
    plan_file.write_bytes(encode(plan))
    recipe = json.loads(recipe_file.read_bytes())
    metadata, _ = native(binary, "generate", "plan", "--input", plan_file, "--recipe", recipe_file, "--json")
    assert metadata["recipe"] == recipe
    args = ("generate", "emit", "--plan", plan_file, "--recipe", recipe_file, "--json")
    data = run([binary, *args], env=NATIVE_ENV).stdout
    assert data == run([binary, *args], env=NATIVE_ENV).stdout
    bundle = json.loads(data)
    files = {item["path"]: item["content"] for item in bundle["files"]}
    assert set(files) == FILES and len(files) == len(bundle["files"])
    assert bundle["generator_revision"] == 4 and bundle["production_authorized"] is False
    assert bundle["total_bytes"] == sum(len(text.encode()) for text in files.values())
    assert json.loads(files["recipe.json"]) == recipe
    status = json.loads(files["implementation-status.json"])
    assert status["status"] == "implementation_available"
    assert all(status[key] is False for key in ("syntax_checked", "compiled", "functionally_tested",
                                                "conformance_verified", "trusted", "authorized", "production_enabled"))
    assert {item["path"]: item["bytes"] for item in json.loads(files["bundle.json"])["artifacts"]} == {
        key: len(text.encode()) for key, text in files.items() if key != "bundle.json"
    }
    ir = json.loads(files["capability-plan.json"])
    desc = json.loads(files["adapter.sdk.json"])
    assert ir["descriptor"] == desc == plan["descriptor"]
    assert ir["artifact_paths"] == list(files) and ir["analysis"]["production_authorized"] is False
    sdk_file = scratch / f"{name}.sdk.json"
    sdk_file.write_text(files["adapter.sdk.json"])
    sdk, _ = native(binary, "sdk", "validate", "--descriptor", sdk_file, "--json")
    assert sdk["valid"] and not sdk["executable"]
    cli = json.loads(files["cli-spec.json"])
    mcp = json.loads(files["mcp-tools.json"])
    checks = json.loads(files["tests/conformance.json"])
    [cap], [command], [tool], [case] = desc["capabilities"], cli["commands"], mcp["tools"], checks["cases"]
    assert cli["registered"] is mcp["registered"] is False
    assert cap["id"] == command["capability"] == tool["capability"] == case["capability"] == recipe["capability"]
    assert schema(cap["input"]) == tool["inputSchema"] == command["input_schema"]
    assert schema(cap["output"]) == tool["outputSchema"] == command["result_schema"]
    assert set(recipe["checks"]) <= set(case["required_checks"])
    assert cap["permissions"] == recipe["permissions"] and cap["isolation"] == recipe["isolation"]
    source = files["connector/mod.rs"].encode()
    assert sha256(source).hexdigest() == PINS[name]

    bundle_file = scratch / f"{name}.bundle.json"
    bundle_file.write_bytes(data)
    verify_args = ("generate", "verify", "--input", bundle_file, "--plan", plan_file, "--recipe", recipe_file, "--json")
    report, _ = native(binary, *verify_args)
    assert report == {"schema_version": 1, "canonical_match": True, "production_authorized": False}
    bundle["production_authorized"] = True
    bundle_file.write_bytes(encode(bundle))
    denied, _ = native(binary, *verify_args, code=2)
    assert denied["error"] == "invalid_artifact"
    bundle["production_authorized"] = False
    next(item for item in bundle["files"] if item["path"] == "connector/mod.rs")["content"] += " "
    bundle_file.write_bytes(encode(bundle))
    denied, _ = native(binary, *verify_args, code=2)
    assert denied["error"] == "invalid_artifact"
    bundle_file.write_bytes(data)

    work = scratch / f"{name}-build"
    work.mkdir()
    (work / "connector").mkdir()
    (work / "connector/mod.rs").write_bytes(source)
    shutil.copyfile(ROOT / "tests/functional/runner.rs", work / "runner.rs")
    executable = work / "reviewed-fixture"
    start = time.perf_counter()
    subprocess.run([shutil.which("rustc"), "--edition=2024", "-O", "runner.rs", "-o", executable],
                   cwd=work, check=True, timeout=30)
    print(f"{name}: {len(files)} files, {bundle['total_bytes']} artifact bytes, {len(data)} wire bytes, "
          f"{len(source)} Rust source bytes, fixture build {1000*(time.perf_counter()-start):.3f} ms")
    return executable, recipe, plan_file, recipe_file


def identity(path):
    stat = path.lstat()
    return stat.st_dev, stat.st_ino, stat.st_mode


@dataclass
class Binding:
    root: Path
    selected: Path
    tracked: dict
    argv: list
    environment: dict
    cleanup: set = field(default_factory=set)

    def __call__(self, timeout_ms, stdout_bytes, stderr_bytes):
        try:
            if (not self.selected.is_relative_to(self.root)
                or any(path.is_symlink() or identity(path) != expected
                       for path, expected in self.tracked.items())):
                return "scope_unavailable", b"", 0
        except OSError:
            return "scope_unavailable", b"", 0
        result = capture(self.argv, self.root, self.environment, timeout_ms, (stdout_bytes, stderr_bytes))
        assert result.reaped
        self.cleanup.add(result.cleanup)
        return result.status, result.output, result.elapsed_ns


class Connector:
    def __init__(self, binary, recipe, cwd):
        self.child = subprocess.Popen([binary], env=NATIVE_ENV, cwd=cwd, stdin=subprocess.PIPE,
                                      stdout=subprocess.PIPE, stderr=subprocess.PIPE, start_new_session=True)
        self.recipe = recipe
        self.buffer = bytearray()

    def __enter__(self):
        return self

    def __exit__(self, exc_type, *_):
        self.child.stdin.close()
        try:
            assert self.child.wait(timeout=2) == 0
            assert not self.child.stderr.read(513)
        except BaseException:
            if self.child.poll() is None:
                os.killpg(self.child.pid, signal.SIGKILL)
                self.child.wait(timeout=2)
            if exc_type is None:
                raise
        finally:
            self.child.stdout.close()
            self.child.stderr.close()

    def line(self):
        deadline = time.monotonic() + 3
        while b"\n" not in self.buffer:
            with selectors.DefaultSelector() as selector:
                selector.register(self.child.stdout, selectors.EVENT_READ)
                assert selector.select(max(0, deadline-time.monotonic())), "connector reply deadline"
            block = os.read(self.child.stdout.fileno(), 512 - len(self.buffer))
            assert block, "closed connector or oversized reply"
            self.buffer.extend(block)
        line, _, self.buffer = self.buffer.partition(b"\n")
        return line.split(b"\t")

    def request(self, backend, capability=None, args=b"{}"):
        name = (capability or self.recipe["capability"]).encode()
        start = time.perf_counter_ns()
        self.child.stdin.write(struct.pack(">BH", len(name), len(args)) + name + args)
        self.child.stdin.flush()
        fields = self.line()
        real_backend = 0
        called = fields[0] == b"invoke"
        if called:
            limits = self.recipe["limits"]
            expected = [self.recipe["binding"], self.recipe["scope"], limits["timeout_ms"],
                        limits["stdout_bytes"], limits["stderr_bytes"]]
            assert fields == [b"invoke", *(str(item).encode() for item in expected)]
            status, data, real_backend = backend(*expected[2:])
            assert len(data) <= 1024
            self.child.stdin.write(struct.pack(">BH", PROCESS_ERRORS[status], len(data)) + data)
            self.child.stdin.flush()
            fields = self.line()
        assert len(fields) == 5 and fields[0] == b"done"
        return json.loads(fields[1]), fields[1], called, [int(n) for n in fields[2:]], real_backend, time.perf_counter_ns() - start


def git_scope(root, env):
    selected = root / "repository"
    selected.mkdir()
    git = [GIT, "--no-pager", "-C", selected, "-c", "core.hooksPath=/dev/null",
           "-c", "core.fsmonitor=false", "-c", "core.untrackedCache=false"]
    run([*git, "init", "-q"], env=env)
    for name in ("first", "with space", "third"):
        (selected / name).write_text("synthetic")
    run([*git, "add", "--", "first", "with space", "third"], env=env)
    oid = run([*git, "hash-object", "-w", "--stdin"], input_bytes=b"fixture merge\n", env=env).stdout.strip()
    stages = b"".join(b"100644 " + oid + b" " + str(stage).encode() + b"\tmerge-path\n" for stage in (1, 2, 3))
    run([*git, "update-index", "--index-info"], input_bytes=stages, env=env)
    raw = run([*git, "ls-files", "--stage", "-z", "--"], env=env).stdout
    paths = [entry.split(b"\t", 1)[1] for entry in raw.split(b"\0") if entry]
    assert len(paths) == 6 and len(set(paths)) == 4
    index, config = selected / ".git/index", selected / ".git/config"
    tracked = {path: identity(path) for path in (root, selected, selected / ".git", index, config)}
    binding = Binding(root, selected, tracked, [*git, "ls-files", "--cached", "-z", "--"], env)
    return binding, {"entry_count": len(paths)}, {path: path.read_bytes() for path in (index, config)}


def sqlite_scope(root, env):
    selected = root / "readonly.db"
    with closing(sqlite3.connect(selected)) as db:
        db.execute("CREATE TABLE fixture (value TEXT)")
        db.commit()
    with closing(sqlite3.connect(selected.as_uri() + "?mode=ro", uri=True)) as db:
        rows = db.execute("PRAGMA database_list").fetchall()
    assert len(rows) == 1 and rows[0][1] == "main"
    tracked = {path: identity(path) for path in (root, selected)}
    return Binding(root, selected, tracked,
                   [SQLITE, "-batch", "-init", "/dev/null", "-readonly", selected, ".databases"], env),         {"database_count": len(rows)}, {selected: selected.read_bytes()}


def report_times(values, scale):
    ranked = sorted(values)
    return f"{median(values)/scale:.3f}/{ranked[ceil(len(ranked)*.95)-1]/scale:.3f}"


def scope_contents(root):
    return {path.relative_to(root): sha256(path.read_bytes()).digest()
            for path in root.rglob("*") if path.is_file()}


def conformance(name, executable, recipe, root, binding, expected, snapshot):
    limits = recipe["limits"]
    failure = lambda status, output=b"": lambda *_: (status, output, 0)
    contents = scope_contents(root)
    with Connector(executable, recipe, root) as peer:
        def request_error(error, backend, **kwargs):
            reply, _, called, *_ = peer.request(backend, **kwargs)
            assert reply == {"error": error}
            return called

        def blocked(*_):
            raise AssertionError("rejected request reached the backend")

        assert not request_error("unknown_capability", blocked, capability="unknown.command")
        for arg in (b'{"path":"/x"}', b'{"argv":[";"]}', b'{"endpoint":"fake"}',
                    b'{"x":1,"x":2}', b'[]', b'{', b'{\xff}', b' '*18+b'{}'):
            assert not request_error("invalid_arguments", blocked, args=arg)
        assert peer.request(binding, args=b' { \t }\n')[0] == expected
        for status in ("timeout", "output_limit", "backend_failed", "scope_unavailable"):
            assert request_error(status, failure(status))
        if name == "git":
            def sleeping_backend(timeout_ms, stdout_bytes, stderr_bytes):
                r = capture([sys.executable, "-I", "-S", "-c", "import time; time.sleep(2)"],
                            root, binding.environment, min(timeout_ms, 80), (stdout_bytes, stderr_bytes))
                assert r.reaped
                return r.status, r.output, r.elapsed_ns

            assert request_error("timeout", sleeping_backend)
        assert request_error("output_limit", failure("ok", b"x" * 513))
        for raw in (b'{"count":"wrong"}', b"wrong", b"x\0\0"):
            assert request_error("invalid_output", failure("ok", raw))
        if name == "sqlite":
            assert request_error("invalid_output", failure("ok", b"main: \xff r/o\n"))
            assert request_error("invalid_output", failure("ok", b"main: dummy r/w\n"))
            assert request_error("invalid_output", failure("ok", b"main: dummy r/o\naux: dummy r/o\n"))
        else:
            assert peer.request(failure("ok", b"x\xff\0"))[0] == {"entry_count":1}
            assert peer.request(failure("ok"))[0] == {"entry_count":0}

        replacement = binding.selected.with_name("scope-replacement")
        binding.selected.rename(replacement)
        try:
            binding.selected.symlink_to(replacement)
            assert request_error("scope_unavailable", binding)
        finally:
            binding.selected.unlink()
            replacement.rename(binding.selected)

        direct, validation, wait, normalize, e2e, times = [], [], [], [], [], []
        for i in range(35):
            def application():
                status, _, ns = binding(limits["timeout_ms"], limits["stdout_bytes"], limits["stderr_bytes"])
                assert status == "ok"
                return ns

            def connector():
                reply, raw, called, stages, _, elapsed = peer.request(binding)
                assert reply == expected and called
                return raw, stages, elapsed

            if i % 2:
                (raw, stages, elapsed), base = connector(), application()
            else:
                base, (raw, stages, elapsed) = application(), connector()
            if i >= 5:
                direct.append(base)
                validation.append(stages[0])
                wait.append(stages[1])
                normalize.append(stages[2])
                e2e.append(elapsed)
                times.append(len(raw))
        assert len(set(times)) == 1
    assert all(path.read_bytes() == data for path, data in snapshot.items())
    assert scope_contents(root) == contents
    if name == "sqlite":
        assert list(root.glob("readonly.db*")) == [binding.selected]
    print(f"{name}: {expected}, {times[0]} response bytes, direct {report_times(direct,1e6)} ms, "
          f"connector {report_times(e2e,1e6)} ms, backend wait {report_times(wait,1e6)} ms, "
          f"validation {report_times(validation,1e3)} us, normalize {report_times(normalize,1e3)} us; reaped")


def git_output_limit(executable, recipe, root, env):
    root.mkdir()
    binding, _, _ = git_scope(root, env)
    git = binding.argv[:-4]
    oid = run([*git, "hash-object", "-w", "--stdin"], input_bytes=b"output fixture\n", env=env).stdout.strip()
    entries = b"".join(b"100644 " + oid + f"\tlong-fixture-name-{i:03}\n".encode() for i in range(40))
    run([*git, "update-index", "--index-info"], input_bytes=entries, env=env)
    binding.tracked = {path: identity(path) for path in binding.tracked}
    contents = scope_contents(root)
    with Connector(executable, recipe, root) as peer:
        assert peer.request(binding)[0] == {"error":"output_limit"}
    assert scope_contents(root) == contents
    print(f"Actual oversized Git output rejected and reaped without scope writes, cleanup {sorted(binding.cleanup)}")


def supervisor_checks(root, env):
    # These stress children are fixed test programs. The production CLI has no route to them.
    prefix = [sys.executable, "-I", "-S", "-c"]
    for script, timeout, limits, status in (
        ("import time; time.sleep(2)", 80, (16, 16), "timeout"),
        ("import os; os.write(1,b'x'*1024)", 1000, (16, 16), "output_limit"),
        ("import os; os.write(2,b'x'*1024)", 1000, (16, 16), "output_limit"),
        ("raise SystemExit(7)", 1000, (16, 16), "backend_failed"),
    ):
        r = capture([*prefix, script], root, env, timeout, limits)
        assert r.reaped and r.status == status and r.output == b""
        if status == "timeout":
            assert r.cleanup == "group_signaled"
    key = "RANGKERN_SYNTHETIC_UNINHERITED"
    previous = os.environ.get(key)
    os.environ[key] = "test-secret"
    try:
        r = capture([*prefix, f"import os; assert {key!r} not in os.environ"], root, env, 1000, (16, 16))
        assert r.status == "ok" and r.reaped and not r.output
    finally:
        if previous is None:
            del os.environ[key]
        else:
            os.environ[key] = previous
    print("Fixed stress children reaped after timeout, stream caps and failure; environment sentinel absent")


def production_denials(binary, scratch, fixture_args):
    plan, recipe = fixture_args
    for capability in ("generate.verify", "git-cli.index.count", "sqlite-cli.database.count"):
        request = encode({"protocol_version":1, "capability":capability, "arguments":{}})
        response = run([binary, "request", "--json"], input_bytes=request, env=NATIVE_ENV, code=2)
        assert json.loads(response.stdout)["error"]["code"] in ("invalid_capability", "unknown_capability")
    for operation in ("run", "activate", "register"):
        report, _ = native(binary, "generate", operation, "--plan", plan, "--recipe", recipe, "--json", code=2)
        assert report["error"] == "invalid_arguments"
    changed = scratch / "unreviewed.json"
    recipe_object = json.loads(recipe.read_bytes())
    for key, value, error in (
        ("recipe_version", 42, "unreviewed_recipe"),
        ("binding", "unknown-binding", "unreviewed_recipe"),
        ("command", "echo no", "invalid_recipe"),
        ("executable", "../bin/tool", "invalid_recipe"),
        ("environment", {"PATH":"/dummy"}, "invalid_recipe"),
        ("endpoint", "/tmp/other", "invalid_recipe"),
        ("arguments", "shell", "unreviewed_recipe"),
        ("status", "conformance_verified", "unreviewed_recipe"),
        ("production_authorized", True, "invalid_recipe"),
    ):
        changed.write_bytes(encode({**recipe_object, key:value}))
        reply, _ = native(binary, "generate", "emit", "--plan", plan, "--recipe", changed, "--json", code=2)
        assert reply["error"] == error and reply["production_authorized"] is False


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, default=ROOT / "target/release/rangkern")
    args = parser.parse_args()
    binary = args.binary.resolve(strict=True)
    with tempfile.TemporaryDirectory(prefix="rangkern-functional-") as temporary:
        scratch = Path(temporary).resolve(strict=True)
        env = {"PATH":"/rangkern-no-executables", "HOME":str(scratch), "LC_ALL":"C",
               "GIT_CONFIG_NOSYSTEM":"1", "GIT_CONFIG_GLOBAL":"/dev/null", "GIT_OPTIONAL_LOCKS":"0"}
        for name, tool, create in (("git", GIT, git_scope), ("sqlite", SQLITE, sqlite_scope)):
            pinned = json.loads((ROOT/f"examples/analysis/{name}.evidence.json").read_bytes())["evidence"][-1]["content"]
            assert run([tool, "--version"], env=env).stdout.decode() == pinned
            root = scratch / name
            root.mkdir()
            executable, recipe, plan, recipe_file = build_fixture(binary, name, scratch)
            binding, result, snapshot = create(root, env)
            conformance(name, executable, recipe, root, binding, result, snapshot)
            production_denials(binary, scratch, (plan, recipe_file))
            if name == "git":
                git_output_limit(executable, recipe, scratch / "git-oversized", env)
        supervisor_checks(scratch, env)
    assert not scratch.exists()
    print("Functional Git and SQLite fixtures passed; workspace removed")


if __name__ == "__main__":
    main()
