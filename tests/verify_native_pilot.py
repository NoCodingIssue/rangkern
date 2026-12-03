"""Review, regenerate and verify the statically registered native count pilot."""

import argparse
from hashlib import sha1, sha256
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile

from verify_codex_media import verify_session
from verify_generator import schema
from verify_native import (GIT, GIT_COUNT, NATIVE_ENV, Protocol, ROOT, SYSTEM,
                           encode, git_fixture, native, run, tool_path, verify_tool)

RECIPE = ROOT / "recipes/native-index-count-v1.json"
EVIDENCE = ROOT / "examples/analysis/native-index.evidence.json"
ANALYSIS = ROOT / "examples/analysis/native-index.result.json"
SOURCE = "src/registered/git_index_count.rs"
INVENTORY = "registered-native.sha256"
CRATE = ROOT / "crates/rangkern-core"
FILES = {"adapter.sdk.json", "capability-plan.json", "cli-spec.json", "mcp-tools.json",
         "connector/mod.rs", "recipe.json", "implementation-status.json", "tests/conformance.json",
         "SKILL.md", "README.md", "REVIEW.md", "bundle.json"}


def emit_verified(binary, root):
    packet, packet_bytes = native(binary, "generate", "prepare", "--input", EVIDENCE, "--json")
    assert packet["packet_id"] == json.loads(ANALYSIS.read_bytes())["packet_id"]
    review, review_bytes = native(binary, "generate", "review", "--input", ANALYSIS,
                                  "--evidence", EVIDENCE, "--json")
    assert review["status"] == "draft_plan_ready" and review["production_authorized"] is False
    plan = root / "native.plan.json"
    plan.write_bytes(encode(review["plan"]))
    metadata, _ = native(binary, "generate", "plan", "--input", plan, "--recipe", RECIPE, "--json")
    assert metadata["recipe"] == json.loads(RECIPE.read_bytes())
    options = ("generate", "emit", "--plan", plan, "--recipe", RECIPE, "--json")
    raw = run([binary, *options], env=NATIVE_ENV).stdout
    assert raw == run([binary, *options], env=NATIVE_ENV).stdout
    bundle = json.loads(raw)
    files = {item["path"]: item["content"] for item in bundle["files"]}
    assert len(files) == len(bundle["files"]) == 12 and set(files) == FILES
    assert bundle["total_bytes"] == sum(len(text.encode()) for text in files.values())
    assert bundle["production_authorized"] is False
    assert {item["path"]: item["bytes"] for item in json.loads(files["bundle.json"])["artifacts"]} == {
        path: len(text.encode()) for path, text in files.items() if path != "bundle.json"
    }
    descriptor = json.loads(files["adapter.sdk.json"])
    assert descriptor == review["plan"]["descriptor"]
    [capability] = descriptor["capabilities"]
    status = json.loads(files["implementation-status.json"])
    assert status["registration_candidate"] == metadata["recipe"]["native"]
    assert status["registration_candidate"]["mcp_tool"] == GIT_COUNT
    assert status["registration_candidate"]["public_capability"] == "git.index.count"
    assert all(status[key] is False for key in ("compiled", "functionally_tested", "conformance_verified",
                                                "trusted", "authorized", "production_enabled"))
    for path, entries, input_key, output_key in (
        ("cli-spec.json", "commands", "input_schema", "result_schema"),
        ("mcp-tools.json", "tools", "inputSchema", "outputSchema"),
    ):
        spec = json.loads(files[path])
        assert spec["registered"] is False
        [entry] = spec[entries]
        assert entry["capability"] == capability["id"]
        assert entry[input_key] == schema(capability["input"])
        assert entry[output_key] == schema(capability["output"])
    source = files["connector/mod.rs"].encode()
    assert source == (CRATE / SOURCE).read_bytes()
    assert (CRATE / INVENTORY).read_text() == f"{sha256(source).hexdigest()}  {SOURCE}\n"

    bundle_file = root / "native.bundle.json"
    bundle_file.write_bytes(raw)
    verify = ("generate", "verify", "--input", bundle_file, "--plan", plan, "--recipe", RECIPE, "--json")
    assert native(binary, *verify)[0] == {"schema_version": 1, "canonical_match": True,
                                         "production_authorized": False}
    for field, replacement in (("connector/mod.rs", source.decode() + " "),
                               ("implementation-status.json", '{"production_enabled":true}')):
        altered = json.loads(raw)
        next(item for item in altered["files"] if item["path"] == field)["content"] = replacement
        bundle_file.write_bytes(encode(altered))
        assert native(binary, *verify, code=2)[0]["error"] == "invalid_artifact"
    bundle_file.write_bytes(raw)
    print(f"Native evidence workflow: {packet_bytes} B packet, {review_bytes} B review, "
          f"12 files, {bundle['total_bytes']} B artifacts, {len(raw)} B bundle, {len(source)} B registered source")


def verify_build_guard(root):
    # Check the already compiled workspace build script in a private copy.
    build = Path(os.environ.get("CARGO_TARGET_DIR", ROOT / "target")) / "release/build"
    candidates = [*build.glob("rangkern-core-*/build-script-build"),
                  *build.glob("rangkern-core/*/out/build_script_build")]
    assert candidates, "build the workspace release before testing the source guard"
    program = max(candidates, key=lambda path: path.stat().st_mtime_ns)
    crate = root / "registration"
    source = crate / SOURCE
    source.parent.mkdir(parents=True)
    output = crate / "out"
    output.mkdir()
    original = (CRATE / SOURCE).read_bytes()
    pin = (CRATE / INVENTORY).read_text()
    source.write_bytes(original)
    (crate / INVENTORY).write_text(pin)
    env = {**NATIVE_ENV, "OUT_DIR": str(output)}

    def execute():
        return subprocess.run([program], cwd=crate, env=env, capture_output=True, timeout=10)

    assert execute().returncode == 0
    copied = output / "registered_git_index_count.rs"
    assert copied.read_bytes() == original
    source.write_bytes(original + b" ")
    assert execute().returncode != 0 and copied.read_bytes() == original
    source.write_bytes(original)
    (crate / INVENTORY).write_text(pin.replace(pin[:64], "0" * 64))
    assert execute().returncode != 0 and copied.read_bytes() == original
    print("Actual Cargo source guard rejected modified source and stale inventory in a private copy")


def isolated_env(root):
    if sys.platform != "darwin":
        return NATIVE_ENV
    source = ROOT / "tests/native/no_external_io.c"
    library, canary = root / "deny-external-io.dylib", root / "external-io-canary"
    clang = tool_path("clang")
    run([clang, "-dynamiclib", "-Wall", "-Werror", source, "-o", library])
    run([clang, "-DCANARY", "-Wall", "-Werror", source, "-o", canary])
    env = {**NATIVE_ENV, "DYLD_INSERT_LIBRARIES": str(library)}
    for operation in ("spawn", "socket"):
        run([canary, operation], env=NATIVE_ENV)
        run([canary, operation], env=env, code=97)
    print("macOS interposer canaries confirmed process creation and socket calls fail closed")
    return env


def verify_operation(binary, root, env):
    repo = root / "repo"
    git = git_fixture(repo, 7)
    oracle = git("ls-files", "--stage", "-z")
    assert oracle.count(b"\0") == 7
    assert len({row.split(b"\t", 1)[1] for row in oracle.split(b"\0") if row}) == 5
    index = repo / ".git/index"
    original = index.read_bytes()
    expected = {"entry_count": 7}
    cli = ("git", "index-count", "--workspace", repo, "--json")

    def check(expected_report, code=0):
        assert native(binary, *cli, env=env, code=code)[0] == expected_report

    check(expected)
    assert index.read_bytes() == original and not index.with_suffix(".lock").exists()
    relative = subprocess.run([binary, "git", "index-count", "--workspace", ".", "--json"],
                              cwd=repo, env=env, check=True, capture_output=True, timeout=10)
    assert json.loads(relative.stdout) == expected
    for capability in ("git.index.count", "gitnative.index.count", "git-cli.index.count", "blender.scene.info"):
        reply, _ = native(binary, "request", "--json", input_bytes=encode({
            "protocol_version": 1, "capability": capability, "arguments": {}
        }), code=2, env=env)
        assert reply["error"]["code"] in {"unknown_capability", "invalid_capability"}
    denied = run([binary, "mcp", "serve", "--blender-session", "fixture"], code=2, env=env)
    assert not denied.stdout and b"fixture" not in denied.stderr
    link = root / "repo-link"
    link.symlink_to(repo, target_is_directory=True)
    for path, error in ((link, "workspace_denied"), (root, "not_repository"),
                        (root / "missing", "workspace_denied")):
        assert native(binary, "git", "index-count", "--workspace", path, "--json",
                      code=2, env=env)[0] == {"error": error}

    for modern in (False, True):
        with Protocol(binary, ("--workspace", repo), modern=modern, env=env) as peer:
            peer.initialize()
            assert peer.tools() == SYSTEM + GIT
            listing = peer.call("tools/list")["result"]["tools"][-1]
            assert listing["inputSchema"] == {"type":"object","properties":{},"additionalProperties":False}
            verify_tool(peer.tool(GIT_COUNT), expected)
            for args in (None, [], {"path":str(root)}, {"command":"dummy"}, {"permission":"filesystem_write"}):
                params = {"name":GIT_COUNT}
                if args is not None:
                    params["arguments"] = args
                assert peer.call("tools/call", params)["error"]["code"] == -32602

            # Exercise the same reader on failures after authorization.
            index.unlink()
            verify_tool(peer.tool(GIT_COUNT), {"error":"missing_index"})
            check({"error":"missing_index"}, code=2)
            empty = b"DIRC\0\0\0\x02\0\0\0\0"
            index.write_bytes(empty + sha1(empty).digest())
            verify_tool(peer.tool(GIT_COUNT), {"entry_count":0})
            with index.open("wb") as stream:
                stream.truncate(8 * 1024 * 1024 + 1)
            check({"error":"metadata_too_large"}, code=2)
            verify_tool(peer.tool(GIT_COUNT), {"error":"metadata_too_large"})
            header = original[:7] + bytes([3]) + original[8:-20]
            index.write_bytes(header + sha1(header).digest())
            verify_tool(peer.tool(GIT_COUNT), {"error":"unsupported_index_version"})
            index.write_bytes(original[:-1] + bytes([original[-1] ^ 1]))
            check({"error":"index_checksum_mismatch"}, code=2)
            verify_tool(peer.tool(GIT_COUNT), {"error":"index_checksum_mismatch"})
            index.write_bytes(original)
            config = repo / ".git/config"
            config_before = config.read_bytes()
            config.write_text("[core]\nrepositoryformatversion = 9\n")
            verify_tool(peer.tool(GIT_COUNT), {"error":"unsupported_format"})
            config.write_bytes(config_before)

            held = root / "held"
            repo.rename(held)
            git_fixture(repo, 9)
            try:
                check({"entry_count":9})
                verify_tool(peer.tool(GIT_COUNT), expected)
            finally:
                repo.rename(root / f"replacement-{modern}")
                held.rename(repo)
        with Protocol(binary, modern=modern, env=env) as unscoped:
            unscoped.initialize()
            assert unscoped.tools() == SYSTEM
            assert unscoped.tool(GIT_COUNT)["error"]["code"] == -32602
    assert index.read_bytes() == original
    print("Native CLI and both MCP revisions: oracle, scope, descriptor retention and failure cases passed")
    return repo, expected


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, default=ROOT / "target/release/rangkern")
    parser.add_argument("--build-guard", action="store_true", help="test the compiled release source guard")
    parser.add_argument("--codex", action="store_true", help="isolated app-server test without model turns")
    args = parser.parse_args()
    binary = args.binary.resolve(strict=True)
    with tempfile.TemporaryDirectory(prefix="rangkern-native-pilot-") as temporary:
        root = Path(temporary).resolve(strict=True)
        emit_verified(binary, root)
        if args.build_guard:
            verify_build_guard(root)
        repo, expected = verify_operation(binary, root, isolated_env(root))
        if args.codex:
            codex = root / "codex-verification"
            codex.mkdir()
            verify_session(codex, binary, root, "--workspace", repo, SYSTEM + GIT, GIT_COUNT,
                           expected, root / "replacement-True")
            print("Codex app-server: classic MCP discovery, native count, path rejection, zero model turns")
    assert not root.exists()


if __name__ == "__main__":
    main()
