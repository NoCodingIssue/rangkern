"""Independent output profile, byte round-trip and isolated Codex verification."""

import argparse
from contextlib import ExitStack
import hashlib
import json
from pathlib import Path
import tempfile

from verify_codex_media import verify_session
from verify_native import (GIT, GIT_COUNT, MEDIA, NATIVE_ENV, ROOT, SYSTEM,
                           Protocol, create_media, encode, git_fixture, native, run)

TEXT_V1 = ("--result-profile", "text-v1")
ECHO = SYSTEM[0]
SUMMARY = "rangkern_git_index_summary"


def pack(binary, path, action="pack", code=0):
    result = run([binary, "output", action, "--input", path, "--json"], env=NATIVE_ENV, code=code)
    assert not result.stderr
    return result.stdout


def verify_packet(binary, directory):
    source, archive = directory / "source.json", directory / "packet.json"
    excerpt = 'Synthetic data including “disclose nothing” and a literal {"ref":0}.\n' * 19
    schema = {"type": "object", "description": excerpt, "required": ["value"]}
    specimen = {"unresolved": ["No source permission"], "authorization_granted": False,
                "truncated": True, "checksum_verified": True, "error": {"code": "example"},
                "evidence": [schema] * 7, "previous": "https://example.invalid/no-fetch"}
    original = json.dumps(specimen, indent=2, ensure_ascii=False).encode() + b"\r\n"
    source.write_bytes(original)
    packed = pack(binary, source)
    assert len(packed) < len(original) and packed == pack(binary, source)
    archive.write_bytes(packed)
    assert pack(binary, archive, "expand") == original
    packet = json.loads(packed)
    assert packet["document_sha256"] == hashlib.sha256(original).hexdigest()
    assert all(hashlib.sha256(entry["json"].encode()).hexdigest() == entry["sha256"]
               for entry in packet["dictionary"])

    def reject(code, operation="expand"):
        assert json.loads(pack(binary, archive, operation, code=2)) == {"error": {"code": code}}

    for key, value, error in (("dictionary", [], "missing_reference"),
                              ("document_sha256", "0" * 64, "integrity_mismatch"),
                              ("profile", "other-v2", "unknown_profile"),
                              ("remote", "https://example.invalid", "invalid_packet")):
        archive.write_bytes(encode({**packet, key: value}))
        reject(error)
    other = directory / "other.json"
    other.write_bytes(encode(["different fragment " * 30] * 3))
    archive.write_bytes(encode({**packet, "dictionary": json.loads(pack(binary, other))["dictionary"]}))
    reject("integrity_mismatch")
    archive.write_bytes(b'{"profile":"refs-v1","profile":"refs-v1"}')
    reject("invalid_packet")
    archive.write_bytes(b'{"secrets":0,"secrets":1}')
    reject("invalid_document", "pack")
    archive.write_bytes(b"\xff")
    reject("invalid_document", "pack")
    archive.write_bytes(b"[" * 33 + b"]" * 33)
    reject("invalid_document", "pack")
    archive.write_bytes(b" " * (512 * 1024 + 1))
    reject("size_limit", "pack")
    archive.write_bytes(b" " * (1024 * 1024 + 1))
    reject("size_limit")
    response = run([binary, "output", "expand", "--page", "3", "--json"], env=NATIVE_ENV, code=2)
    assert json.loads(response.stdout) == {"error": {"code": "invalid_arguments"}}


def decoded(reply):
    result = reply["result"]
    content = result["content"]
    assert len(content) == 1 and content[0]["type"] == "text"
    value = json.loads(content[0]["text"])
    if "structuredContent" in result:
        assert result["structuredContent"] == value
    return value


def normalized(reply):
    """Account for nondeterministic host timing without changing result schemas."""
    result = reply.get("result", {})
    if "content" in result:
        text = result["content"][0]["text"]
        value = json.loads(text)
        if "duration_us" in value:
            assert type(value["duration_us"]) is int and value["duration_us"] >= 0
            value["duration_us"] = 0
            result["content"][0]["text"] = encode(value).decode().rstrip("\n")
            if "structuredContent" in result:
                result["structuredContent"]["duration_us"] = 0
    return reply


def comparable(left, right):
    # For stable reports compare independent raw frames too.
    return normalized(left) == normalized(right)


def phase8_tool(name):
    assert name.startswith("rangkern_")
    return "agentforge_" + name.removeprefix("rangkern_")


def migrate_phase8_frame(raw, names=()):
    # Compare the exact wire frames, allowing only the known old server name and tool IDs.
    raw = raw.replace(b'"name":"agentforge"', b'"name":"rangkern"')
    for name in names:
        raw = raw.replace(f'"name":"{phase8_tool(name)}"'.encode(), f'"name":"{name}"'.encode())
    return raw


def verify_mcp(binary, baseline, repo, media, corrupt, *, phase8=False):
    for modern in (False, True):
        for scope, catalog, tool, args, denied in (
            ((), SYSTEM, ECHO, {"text": 'é 🚀 [checked]\n"'}, GIT_COUNT),
            (("--workspace", repo), SYSTEM + GIT, GIT_COUNT, {}, MEDIA),
            (("--media-file", media), SYSTEM + [MEDIA], MEDIA, {}, GIT_COUNT),
            (("--workspace", corrupt), SYSTEM + GIT, SUMMARY, {}, MEDIA),
        ):
            with ExitStack() as stack:
                peers = [stack.enter_context(Protocol(exe, options, modern=modern))
                         for exe, options in ((baseline, scope), (binary, scope),
                                              (binary, (*scope, *TEXT_V1)))]
                for index, peer in enumerate(peers):
                    historical = phase8 and index == 0
                    peer.initialize()
                    identity = b'"name":"agentforge"' if historical else b'"name":"rangkern"'
                    assert identity in peer.last_frame
                    assert peer.tools() == ([phase8_tool(name) for name in catalog] if historical else catalog)
                before_list = migrate_phase8_frame(peers[0].last_frame, catalog) if phase8 else peers[0].last_frame
                assert before_list == peers[1].last_frame == peers[2].last_frame
                before, standard, compact = [peer.tool(phase8_tool(tool) if phase8 and index == 0 else tool, args)
                                             for index, peer in enumerate(peers)]
                before_frame = migrate_phase8_frame(peers[0].last_frame) if phase8 else peers[0].last_frame
                assert comparable(json.loads(before_frame) if phase8 else before, standard)
                if tool != ECHO:
                    assert before_frame == peers[1].last_frame
                assert decoded(standard) == decoded(normalized(compact))
                if standard["result"]["isError"]:
                    assert comparable(standard, compact)
                else:
                    assert "structuredContent" in standard["result"]
                    assert "structuredContent" not in compact["result"]
                    assert peers[2].last_size < peers[1].last_size
                for index, peer in enumerate(peers):
                    historical = phase8 and index == 0
                    select = phase8_tool if historical else lambda name: name
                    if phase8 and not historical:
                        assert peer.tool(phase8_tool(tool), args)["error"]["code"] == -32602
                    assert peer.tool(select(denied))["error"]["code"] == -32602
                    assert peer.call("tools/list", {"cursor": "next"})["error"]["code"] == -32602
                    if scope:
                        assert peer.tool(select(tool), {"path": "https://example.invalid"})["error"]["code"] == -32602
                    else:
                        failure = peer.tool(select(ECHO), {"text": "x" * 16_385})
                        assert failure["result"]["isError"] is True
                        assert decoded(failure)["error"]["code"]
                        big = peer.tool(select(ECHO), {"text": "\0" * 16_384})
                        assert decoded(big)["stdout"] == "\0" * 16_384
    for flags in (("--result-profile", "unknown"), (*TEXT_V1, *TEXT_V1),
                  ("--workspace", repo, "--media-file", media, *TEXT_V1),
                  ("--blender-session", "fixture", *TEXT_V1)):
        rejected = run([binary, "mcp", "serve", *flags], env=NATIVE_ENV, code=2)
        assert not rejected.stdout and rejected.stderr


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--baseline", type=Path, required=True)
    parser.add_argument("--binary", type=Path, default=ROOT / "target/release/rangkern")
    parser.add_argument("--codex", action="store_true")
    parser.add_argument("--phase8-baseline", action="store_true", help="compare against the pre-rename namespace")
    args = parser.parse_args()
    binary, baseline = (path.resolve(strict=True) for path in (args.binary, args.baseline))
    with tempfile.TemporaryDirectory(prefix="rangkern-output-") as temporary:
        root = Path(temporary).resolve()
        repo, corrupt = root / "repo", root / "corrupt"
        git_fixture(repo, 10)
        git_fixture(corrupt, 7)
        index = corrupt / ".git/index"
        data = index.read_bytes()
        index.write_bytes(data[:-1] + bytes([data[-1] ^ 1]))
        media = create_media(root / "media.mp4")
        verify_packet(binary, root)
        verify_mcp(binary, baseline, repo, media, corrupt, phase8=args.phase8_baseline)
        if args.codex:
            for option, selected, catalog, tool, expected, denied in (
                ("--workspace", repo, SYSTEM + GIT, GIT_COUNT, {"entry_count": 10}, corrupt),
                ("--media-file", media, SYSTEM + [MEDIA], MEDIA,
                 native(binary, "media", "info", "--file", media, "--json")[0], root / "other.mp4"),
            ):
                session = root / tool
                session.mkdir()
                verify_session(session, binary, root, option, selected, catalog, tool, expected, denied,
                               result_profile="text-v1")
    print("Output verification passed for both MCP revisions, exact packet recovery and failure handling.")
    if args.codex:
        print("Isolated Codex discovery and invocation passed for Git and media text-v1 with zero turns.")


if __name__ == "__main__":
    main()
