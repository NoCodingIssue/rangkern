"""Independent release checks. All Git and MP4 fixtures live in a temporary directory."""

import argparse
from collections import Counter
from decimal import Decimal
from hashlib import sha1
import json
import os
from pathlib import Path
import selectors
import shutil
import struct
import subprocess
import tempfile


ROOT = Path(__file__).resolve().parent.parent
CLASSIC, MODERN = "2025-11-25", "2026-07-28"
META = {"io.modelcontextprotocol/protocolVersion": MODERN,
        "io.modelcontextprotocol/clientCapabilities": {}}
SYSTEM = ["rangkern_system_echo", "rangkern_system_info"]
GIT_COUNT = "rangkern_git_index_count"
GIT = ["rangkern_git_repository_info", "rangkern_git_index_summary",
       "rangkern_git_index_conflicts", GIT_COUNT]
MEDIA = "rangkern_media_container_info"
NATIVE_ENV = {"PATH": "/rangkern-qa-no-executables"}
FIXTURE_ENV = {"PATH": os.defpath, "GIT_CONFIG_NOSYSTEM": "1",
               "GIT_CONFIG_GLOBAL": os.devnull, "GIT_OPTIONAL_LOCKS": "0"}


def encode(data):
    return json.dumps(data, separators=(",", ":")).encode() + b"\n"


def tool_path(name):
    path = shutil.which(name)
    if path is None:
        raise RuntimeError(f"{name} is required for independent verification")
    return path


def run(argv, *, input_bytes=b"", env=FIXTURE_ENV, code=0):
    result = subprocess.run(argv, input=input_bytes, capture_output=True, env=env, timeout=30)
    assert result.returncode == code, (argv[:3], result.returncode, result.stderr[:400])
    return result


def native(binary, *args, code=0, input_bytes=b"", env=NATIVE_ENV):
    result = run([binary, *args], input_bytes=input_bytes, env=env, code=code)
    assert not result.stderr and result.stdout.count(b"\n") == 1
    return json.loads(result.stdout), len(result.stdout)


class Protocol:
    def __init__(self, binary, scope=(), modern=True, env=NATIVE_ENV):
        self.child = subprocess.Popen([binary, "mcp", "serve", *scope], env=env,
                                      stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                                      stderr=subprocess.PIPE)
        self.modern = modern
        self.seq = 0
        self.selector = selectors.DefaultSelector()
        self.selector.register(self.child.stdout, selectors.EVENT_READ)
        self.last_size = 0
        self.last_frame = b""
        self.sent_bytes = 0
        self.received_bytes = 0

    def __enter__(self):
        return self

    def __exit__(self, exc_type, exc, traceback):
        self.selector.close()
        self.child.stdin.close()
        try:
            code = self.child.wait(timeout=10)
        except subprocess.TimeoutExpired:
            self.child.kill()
            self.child.wait()
            raise
        finally:
            with self.child.stdout, self.child.stderr:
                stdout, stderr = self.child.stdout.read(), self.child.stderr.read()
        if exc_type is None:
            assert code == 0 and stdout == stderr == b"", (code, stdout[:200], stderr[:200])

    def send(self, message):
        frame = encode(message)
        self.child.stdin.write(frame)
        self.sent_bytes += len(frame)
        self.child.stdin.flush()

    def call(self, method, params=None):
        self.seq += 1
        params = dict(params or {})
        if self.modern:
            params["_meta"] = META
        self.send({"jsonrpc": "2.0", "id": self.seq, "method": method, "params": params})
        assert self.selector.select(10), f"No response to {method}"
        line = self.child.stdout.readline(256 * 1024 + 2)
        assert line.endswith(b"\n") and len(line) <= 256 * 1024 + 1
        self.last_frame = line
        self.last_size = len(line)
        self.received_bytes += len(line)
        reply = json.loads(line)
        assert reply["jsonrpc"] == "2.0" and reply["id"] == self.seq
        if self.modern and "result" in reply:
            assert reply["result"]["resultType"] == "complete"
        return reply

    def initialize(self):
        if self.modern:
            discovery = self.call("server/discover")["result"]
            assert discovery["supportedVersions"] == [MODERN, CLASSIC]
        else:
            params = {"protocolVersion": CLASSIC, "capabilities": {},
                      "clientInfo": {"name": "independent-verifier", "version": "1"}}
            assert self.call("initialize", params)["result"]["protocolVersion"] == CLASSIC
            self.send({"jsonrpc": "2.0", "method": "notifications/initialized"})

    def tools(self):
        return [tool["name"] for tool in self.call("tools/list")["result"]["tools"]]

    def tool(self, name, arguments=None):
        return self.call("tools/call", {"name": name, "arguments": arguments or {}})


def verify_tool(reply, expected):
    result = reply["result"]
    assert result["isError"] == bool(expected.get("error"))
    assert result["structuredContent"] == expected == json.loads(result["content"][0]["text"])


def git_fixture(directory, entries):
    directory.mkdir()
    git = tool_path("git")
    identity = {"GIT_AUTHOR_NAME": "Fixture", "GIT_AUTHOR_EMAIL": "fixture@example.invalid",
                "GIT_COMMITTER_NAME": "Fixture", "GIT_COMMITTER_EMAIL": "fixture@example.invalid"}

    def command(*args, data=b""):
        return run([git, "-C", directory, "-c", "core.hooksPath=/dev/null", *args],
                   input_bytes=data, env={**FIXTURE_ENV, **identity}).stdout

    command("init", "--quiet", "--initial-branch=main", "--template=")
    oid = command("hash-object", "-w", "--stdin", data=b"fixture\n").strip()
    tree = command("mktree").strip()
    commit = command("commit-tree", tree, "-m", "fixture").strip()
    rows = [b"100644 " + oid + b" 0\t" + f"file{i:06}".encode() + b"\0"
            for i in range(entries - 7)]
    special = [(b"100644", b"nonutf8-\xff", 0), (b"100755", b"exec", 0),
               (b"120000", b"link", 0), (b"160000", b"gitlink", 0)]
    special.extend((b"100644", b"conflict", stage) for stage in (1, 2, 3))
    for mode, name, stage in special:
        rows.append(b"%s %s %d\t%s\0" % (mode, commit if mode == b"160000" else oid, stage, name))
    command("-c", "index.threads=2", "update-index", "--index-version", "2",
            "-z", "--index-info", data=b"".join(rows))
    return command


def git_counts(rows):
    modes, stages, paths, conflicts = Counter(), Counter(), set(), set()
    for row in rows.split(b"\0"):
        if not row:
            continue
        fields, path = row.split(b"\t", 1)
        mode, _, stage = fields.split()
        modes[mode] += 1
        stages[stage] += 1
        paths.add(path)
        if stage != b"0":
            conflicts.add(path)
    return ({"entries": sum(stages.values()), "paths": len(paths), "stage_zero": stages[b"0"],
             "unmerged_paths": len(conflicts), "regular_files": modes[b"100644"],
             "executable_files": modes[b"100755"], "symlinks": modes[b"120000"],
             "gitlinks": modes[b"160000"]},
            {"unmerged_paths": len(conflicts), "stage_1": stages[b"1"], "stage_2": stages[b"2"],
             "stage_3": stages[b"3"], "truncated": False})


def verify_git(binary, root):
    for entries in (100, 1_000, 10_000):
        repo = root / f"git-{entries}"
        git = git_fixture(repo, entries)
        index = repo / ".git/index"
        before = index.read_bytes()
        assert before[:8] == b"DIRC\0\0\0\x02" and sha1(before[:-20]).digest() == before[-20:]
        expected = git_counts(git("ls-files", "--stage", "-z"))
        assert git_counts(git("ls-files", "--unmerged", "-z"))[1] == expected[1]
        git_info = native(binary, "git", "info", "--workspace", repo, "--json")[0]
        assert git_info["state"] == "unborn"
        reports = [git_info]
        for command, counts in zip(("index-summary", "conflicts"), expected):
            report = native(binary, "git", command, "--workspace", repo, "--json")[0]
            assert report["checksum_verified"] and report["counts"] == counts
            reports.append(report)
        assert index.read_bytes() == before and not index.with_suffix(".lock").exists()
    return repo, reports


def create_media(path, tracks=(1, 1), *, fast=True, fragmented=False, seconds=1):
    video, audio = tracks
    assert video in (0, 1) and audio in (0, 1, 2) and video + audio > 0
    ffmpeg = tool_path("ffmpeg")
    args = [ffmpeg, "-hide_banner", "-loglevel", "error", "-nostdin", "-filter_threads", "1"]
    if video:
        args += ["-f", "lavfi", "-i", "color=c=black:s=32x32:r=10"]
    if audio:
        args += ["-f", "lavfi", "-i", "sine=frequency=440:sample_rate=48000"]
    if video:
        args += ["-map", "0:v:0", "-c:v", "mpeg4"]
    for _ in range(audio):
        args += ["-map", f"{video}:a:0"]
    if audio:
        args += ["-c:a", "aac"]
    if fragmented or fast:
        args += ["-movflags", "+frag_keyframe+empty_moov" if fragmented else "+faststart"]
    run([*args, "-threads", "1", "-t", str(seconds), "-f", "mp4", path])
    return path


def probe(path):
    argv = [tool_path("ffprobe"), "-v", "error", "-protocol_whitelist", "file", "-show_entries",
            "format=duration,size,nb_streams:format_tags=major_brand:stream=codec_type", "-of", "json", path]
    result = run(argv)
    report = json.loads(result.stdout)
    fmt = report["format"]
    types = Counter(stream["codec_type"] for stream in report["streams"])
    selected = {"size": int(fmt["size"]), "brand": fmt["tags"]["major_brand"],
                "duration_ms": int(Decimal(fmt["duration"]) * 1000), "tracks": fmt["nb_streams"],
                "video": types["video"], "audio": types["audio"],
                "other": fmt["nb_streams"] - types["video"] - types["audio"]}
    return selected, len(result.stdout)


def media_fields(report):
    data = report["media"]
    assert report["status"] == "ok" and report["error"] is None
    return dict(zip(("size", "brand", "duration_ms", "tracks", "video", "audio", "other"),
                    (data[key] for key in ("file_bytes", "major_brand", "movie_duration_ms", "tracks",
                                          "video_tracks", "audio_tracks", "other_tracks"))))


def sparse_copy(original, destination, payload):
    shutil.copyfile(original, destination)
    with destination.open("r+b") as file:
        file.seek(0, os.SEEK_END)
        file.write(struct.pack(">I4sQ", 1, b"mdat", 16 + payload))
        file.truncate(file.tell() + payload)
    return destination


def movie_version_one(original, destination):
    data = original.read_bytes()
    end = data.rfind(b"moov") - 4
    assert end > data.rfind(b"mdat") and end + struct.unpack_from(">I", data, end)[0] == len(data)
    header = end + 8
    length, kind = struct.unpack_from(">I4s", data, header)
    assert kind == b"mvhd" and length == 108
    old = data[header + 8:header + length]
    assert old[0] == 0
    created, changed, scale, dur = struct.unpack_from(">4I", old, 4)
    new = b"\x01" + old[1:4] + struct.pack(">QQIQ", created, changed, scale, dur) + old[20:]
    moov = struct.pack(">I4s", len(data) - end + 12, b"moov")
    destination.write_bytes(data[:end] + moov + struct.pack(">I4s", len(new) + 8, b"mvhd")
                            + new + data[header + length:])
    return destination


def verify_media(binary, root):
    front = create_media(root / "front.mp4")
    late = create_media(root / "late.mp4", (1, 2), fast=False)
    assert front.read_bytes().find(b"moov") < front.read_bytes().find(b"mdat")
    assert late.read_bytes().find(b"mdat") < late.read_bytes().find(b"moov")
    audio = create_media(root / "audio.mp4", (0, 1))
    video = create_media(root / "video.mp4", (1, 0))
    v1 = movie_version_one(late, root / "v1.mp4")
    large = sparse_copy(late, root / "extended-mdat.mp4", 32 * 1024 * 1024)
    for path in (front, late, audio, video, v1, large):
        before = path.stat()
        original = path.read_bytes() if path != large else None
        report = native(binary, "media", "info", "--file", path, "--json")[0]
        selected, _ = probe(path)
        actual = media_fields(report)
        assert abs(actual.pop("duration_ms") - selected.pop("duration_ms")) <= 1
        assert actual == selected and str(path) not in json.dumps(report)
        assert report["media"]["metadata_bytes_read"] < 1024
        assert path.stat().st_mtime_ns == before.st_mtime_ns and path.stat().st_size == before.st_size
        if original is not None:
            assert path.read_bytes() == original
    fragmented = create_media(root / "fragmented.mp4", fragmented=True)
    assert native(binary, "media", "info", "--file", fragmented, "--json", code=2)[0]["error"] == "fragmented"

    unknown = root / "unknown-duration.mp4"
    data = bytearray(front.read_bytes())
    movie_payload = data.index(b"mvhd") + 4
    assert data[movie_payload] == 0
    struct.pack_into(">I", data, movie_payload + 16, 0xffffffff)
    unknown.write_bytes(data)
    result = native(binary, "media", "info", "--file", unknown, "--json")[0]["media"]
    assert result["movie_duration_ticks"] is None and result["movie_duration_ms"] is None
    scale = root / "invalid-timescale.mp4"
    struct.pack_into(">I", data, movie_payload + 12, 0)
    scale.write_bytes(data)
    assert native(binary, "media", "info", "--file", scale, "--json", code=2)[0]["error"] == "invalid_timescale"
    fifo = root / "fifo.mp4"
    os.mkfifo(fifo)
    assert native(binary, "media", "info", "--file", fifo, "--json", code=2)[0]["error"] == "unsafe_entry"
    alias = root / "parent-alias"
    alias.symlink_to(root, target_is_directory=True)
    assert native(binary, "media", "info", "--file", alias / front.name, "--json", code=2)[0]["error"] == "file_denied"
    return front, native(binary, "media", "info", "--file", front, "--json")[0]


def verify_protocol(binary, repo, git_reports, media=None):
    for modern in (False, True):
        scopes = [((), SYSTEM), (("--workspace", repo), SYSTEM + GIT)]
        if media:
            scopes.append((("--media-file", media[0]), SYSTEM + [MEDIA]))
        for selection, names in scopes:
            with Protocol(binary, selection, modern) as peer:
                peer.initialize()
                assert peer.tools() == names
                assert peer.tool("example.echo")["error"]["code"] == -32602
                assert peer.tool("rangkern_blender_scene_info")["error"]["code"] == -32602
                assert peer.tool("rangkern_document_info")["error"]["code"] == -32602
                assert peer.tool("rangkern_sdk_validate")["error"]["code"] == -32602
                assert peer.tool("rangkern_generate_emit")["error"]["code"] == -32602
                assert peer.tool("rangkern_generate_prepare")["error"]["code"] == -32602
                assert peer.tool("rangkern_generate_review")["error"]["code"] == -32602
                assert peer.tool("rangkern_generate_verify")["error"]["code"] == -32602
                assert peer.tool("rangkern_git_cli_index_count")["error"]["code"] == -32602
                assert peer.tool("rangkern_sqlite_cli_database_count")["error"]["code"] == -32602
                assert peer.tool("rangkern_stocktool_count_items")["error"]["code"] == -32602
                if GIT[0] in names:
                    for name, report in zip(GIT[:-1], git_reports):
                        verify_tool(peer.tool(name), report)
                    verify_tool(peer.tool(GIT_COUNT), {"entry_count": git_reports[1]["counts"]["entries"]})
                else:
                    assert peer.tool(GIT_COUNT)["error"]["code"] == -32602
                if media and MEDIA in names:
                    verify_tool(peer.tool(MEDIA), media[1])
                    assert peer.last_size < 16 * 1024
                    for field in ("file", "path", "url", "workspace", "command", "executable"):
                        assert peer.tool(MEDIA, {field: str(repo)})["error"]["code"] == -32602
                    assert peer.tool(GIT[0])["error"]["code"] == -32602
                elif media:
                    assert peer.tool(MEDIA)["error"]["code"] == -32602


def verify_json(binary, media_enabled):
    manifest = ROOT / "examples/adapters/echo/adapter.json"
    for args in (("doctor", "--json"), ("capabilities", "--json"),
                 ("describe", "system.echo", "--json"), ("run", "system.info", "--json"),
                 ("run", "system.echo", "--text", "literal", "--json"),
                 ("adapters", "validate", "--manifest", manifest, "--json"),
                 ("adapters", "describe", "--manifest", manifest, "--json"),
                 ("security", "status", "--json"), ("security", "check", "--manifest", manifest, "--json")):
        native(binary, *args)
    for capability in ["example.echo", "git.index.summary", "git.index.count", "ffmpeg.media.inspect", "blender.scene.info"] + (["media.container.info"] if media_enabled else []):
        payload = encode({"protocol_version": 1, "capability": capability, "arguments": {"path": "/dummy"}})
        assert native(binary, "request", "--json", code=2, input_bytes=payload)[0]["error"]["code"] == "unknown_capability"
    denied = run([binary, "mcp", "serve", "--blender-session", "fixture"], env=NATIVE_ENV, code=2)
    assert not denied.stdout and b"fixture" not in denied.stderr


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, default=ROOT / "target/release/rangkern")
    parser.add_argument("--git-only", action="store_true", help="verify the Phase 5C surface only")
    args = parser.parse_args()
    binary = args.binary.resolve(strict=True)
    with tempfile.TemporaryDirectory(prefix="rangkern-verification-") as temp:
        root = Path(temp).resolve()
        verify_json(binary, not args.git_only)
        repo, reports = verify_git(binary, root)
        print("Native Git JSON matched Git at 100, 1,000 and 10,000 entries")
        media = None if args.git_only else verify_media(binary, root)
        if media:
            print("Six native MP4 reports matched ffprobe selected fields, fragmented MP4 rejected")
        verify_protocol(binary, repo, reports, media)
        print("Classic and modern MCP catalogs, structured results and denials passed")


if __name__ == "__main__":
    main()
