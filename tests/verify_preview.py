"""Exercise the documented preview from a checkout or an extracted package."""

import argparse
from hashlib import sha1
import json
import os
from pathlib import Path
import struct
import subprocess
import tempfile


CLASSIC = "2025-11-25"
MODERN = "2026-07-28"
SYSTEM = ["rangkern_system_echo", "rangkern_system_info"]
GIT = [
    "rangkern_git_repository_info", "rangkern_git_index_summary",
    "rangkern_git_index_conflicts", "rangkern_git_index_count",
]
MEDIA = "rangkern_media_container_info"


def run(binary, *args, data=b"", code=0):
    env = {"PATH": ""}
    if os.name == "nt":
        env["SystemRoot"] = os.environ["SystemRoot"]
    result = subprocess.run([binary, *args], input=data, capture_output=True, env=env, timeout=15)
    assert result.returncode == code, (args[:2], result.returncode, result.stderr)
    return result.stdout, result.stderr


def report(binary, *args, **kwargs):
    output, errors = run(binary, *args, "--json", **kwargs)
    assert not errors
    return json.loads(output)


def fixtures(root):
    repository = root / "repo"
    git = repository / ".git"
    (git / "refs/heads").mkdir(parents=True)
    (git / "objects").mkdir()
    (git / "HEAD").write_bytes(b"ref: refs/heads/main\n")
    (git / "config").write_bytes(b"[core]\nrepositoryformatversion = 0\nbare = false\n")
    index = b"DIRC" + struct.pack(">II", 2, 1)
    index += struct.pack(">10I20sH", 0, 0, 0, 0, 0, 0, 0o100644, 0, 0, 0,
                         sha1(b"blob 0\0").digest(), 8)
    index += b"demo.txt" + bytes(2)
    (git / "index").write_bytes(index + sha1(index).digest())

    def box(kind, payload):
        return struct.pack(">I4s", len(payload) + 8, kind) + payload

    def timing(size):
        body = bytearray(size)
        struct.pack_into(">II", body, 12, 1000, 2000)
        return body

    track_header = bytearray(84)
    struct.pack_into(">I", track_header, 12, 1)
    handler = bytearray(24)
    handler[8:12] = b"vide"
    track = box(b"tkhd", track_header) + box(b"mdia", box(b"mdhd", timing(24)) + box(b"hdlr", handler))
    movie = box(b"mvhd", timing(100)) + box(b"trak", track)
    media = root / "headers.mp4"
    media.write_bytes(box(b"ftyp", b"isom" + bytes(4) + b"isom") + box(b"moov", movie) + box(b"mdat", b""))
    return repository, media


def mcp(binary, scope, names, tool, arguments, expected):
    for version in (CLASSIC, MODERN):
        for profile in ("default", "text-v1"):
            requests = []
            request_id = 0

            def request(method, params=None, *, notification=False):
                nonlocal request_id
                message = {"jsonrpc": "2.0", "method": method, "params": dict(params or {})}
                if version == MODERN:
                    message["params"]["_meta"] = {"io.modelcontextprotocol/protocolVersion": MODERN,
                                                   "io.modelcontextprotocol/clientCapabilities": {}}
                if not notification:
                    request_id += 1
                    message["id"] = request_id
                requests.append(json.dumps(message) + "\n")

            if version == CLASSIC:
                request("initialize", {"protocolVersion": CLASSIC, "capabilities": {},
                                       "clientInfo": {"name": "preview-verifier", "version": "1"}})
                request("notifications/initialized", notification=True)
            else:
                request("server/discover")
            request("tools/list")
            request("tools/call", {"name": tool, "arguments": arguments})
            request("tools/call", {"name": tool, "arguments": {"path": "other"}})
            request("tools/call", {"name": "rangkern_blender_scene_info", "arguments": {}})
            options = () if profile == "default" else ("--result-profile", profile)
            output, errors = run(binary, "mcp", "serve", *scope, *options,
                                 data="".join(requests).encode())
            assert not errors
            replies = list(map(json.loads, output.splitlines()))
            assert [reply["id"] for reply in replies] == list(range(1, 6))
            first, listing, call, denied_path, denied_external = replies
            if version == CLASSIC:
                assert first["result"]["protocolVersion"] == CLASSIC
            else:
                assert first["result"]["supportedVersions"] == [MODERN, CLASSIC]
            assert [value["name"] for value in listing["result"]["tools"]] == names
            result = call["result"]
            assert not result["isError"]
            decoded = json.loads(result["content"][0]["text"])
            if profile == "default":
                assert result["structuredContent"] == decoded
            else:
                assert "structuredContent" not in result
            if "duration_us" in decoded:
                assert type(decoded.pop("duration_us")) is int
            assert decoded == expected
            assert denied_path.get("error", {}).get("code") == -32602 or denied_path["result"]["isError"]
            assert denied_external["error"]["code"] == -32602


def verify(binary, resources, scratch):
    version, errors = run(binary, "--version")
    assert version.splitlines() == [b"rangkern 0.1.0"] and not errors
    help_text, errors = run(binary, "--help")
    assert b"rangkern mcp serve" in help_text and not errors
    assert report(binary, "doctor")["status"] == "ok"
    assert report(binary, "run", "system.echo", "--text", "Hello Rangkern")["stdout"] == "Hello Rangkern"
    info = report(binary, "run", "system.info")
    assert info["status"] == "succeeded"
    execution = report(binary, "security", "status")
    assert execution["default_policy"] == "deny" and not execution["external_adapter_execution"]
    denied = report(binary, "request", data=b'{"protocol_version":1,"capability":"blender.scene.info"}', code=2)
    assert denied["error"]["code"] == "unknown_capability"
    denied_output, denied_errors = run(binary, "mcp", "serve", "--blender-session", "fixture", code=2)
    assert not denied_output and b"fixture" not in denied_errors
    print("Version, help, system operations and production execution denials passed")

    descriptor = resources / "sdk/examples/document.json"
    sdk = report(binary, "sdk", "validate", "--descriptor", descriptor)
    assert sdk["valid"] and sdk["protocol_compatible"] and not sdk["executable"]
    evidence = resources / "examples/preview/stocktool.evidence.json"
    result = resources / "examples/preview/stocktool.result.json"
    packet = report(binary, "generate", "prepare", "--input", evidence)
    review = report(binary, "generate", "review", "--input", result, "--evidence", evidence)
    assert review["packet_id"] == packet["packet_id"] and review["status"] == "draft_plan_ready"
    assert not review["production_authorized"]
    plan, bundle = scratch / "plan.json", scratch / "bundle.json"
    plan.write_text(json.dumps(review["plan"]), encoding="utf-8")
    emit = ("generate", "emit", "--plan", plan, "--json")
    blob, errors = run(binary, *emit)
    assert not errors and run(binary, *emit) == (blob, b"")
    assert json.loads(blob)["generator_revision"] == 3
    bundle.write_bytes(blob)
    assert report(binary, "generate", "verify", "--input", bundle, "--plan", plan)["canonical_match"]
    packed, errors = run(binary, "output", "pack", "--input", evidence, "--json")
    assert not errors
    packet_file = scratch / "packed.json"
    packet_file.write_bytes(packed)
    assert run(binary, "output", "expand", "--input", packet_file, "--json") == (evidence.read_bytes(), b"")
    print("SDK, saved evidence review, deterministic bundle, canonical verification and output round-trip passed")

    assert report(binary, "registry", "list")["entries"]
    assert report(binary, "registry", "search", "--query", "document")["entries"]
    verify_artifact = ("registry", "verify-artifact", "--id", "document", "--version", "1.0.0",
                       "--artifact", "sdk/examples/document.json", "--input", descriptor)
    repo, media = fixtures(scratch)
    # Compare stable result fields by using the native scoped readers in MCP.
    if os.name == "posix":
        artifact = report(binary, *verify_artifact)
        assert artifact["digest_verified"] and not artifact["production_authorized"]
        assert report(binary, "git", "info", "--workspace", repo)["state"] == "unborn"
        count = report(binary, "git", "index-count", "--workspace", repo)
        assert count == {"entry_count": 1}
        media_report = report(binary, "media", "info", "--file", media)
        assert media_report["media"]["movie_duration_ms"] == 2000 and media_report["media"]["video_tracks"] == 1
        mcp(binary, ("--workspace", repo), SYSTEM + GIT, GIT[-1], {}, count)
        mcp(binary, ("--media-file", media), SYSTEM + [MEDIA], MEDIA, {}, media_report)
        print("Git, MP4, registry artifact digest and both scoped MCP revisions and profiles passed")
    else:
        assert report(binary, *verify_artifact, code=2)["error"] == "unsupported_platform"
        assert report(binary, "git", "info", "--workspace", repo, code=2)["error"] == "scope_unavailable"
        assert report(binary, "media", "info", "--file", media, code=2)["error"] == "scope_unavailable"
        for flag, path in (("--workspace", repo), ("--media-file", media)):
            assert not run(binary, "mcp", "serve", flag, path, code=2)[0]
        print("Non-Unix registry, Git, MP4 and scoped MCP fail-closed checks passed")
    assert type(info.pop("duration_us")) is int
    mcp(binary, (), SYSTEM, SYSTEM[1], {}, info)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", required=True, type=Path)
    parser.add_argument("--resources", type=Path, default=Path(__file__).resolve().parents[1])
    args = parser.parse_args()
    with tempfile.TemporaryDirectory(prefix="rangkern-preview-") as temporary:
        verify(args.binary.resolve(strict=True), args.resources.resolve(strict=True), Path(temporary).resolve())


if __name__ == "__main__":
    main()
