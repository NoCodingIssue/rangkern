#!/usr/bin/env python3
"""Measure equivalent output workflows without models or private application data."""

import argparse
from contextlib import ExitStack
from hashlib import sha256
import json
import os
from pathlib import Path
import platform
import re
import subprocess
import tempfile
from time import perf_counter_ns

from phase7 import (core_peak, describe, fixtures, invoke_cli, launch, measured,
                    mcp_batch, rss, summary)
from verify_native import (FIXTURE_ENV, GIT_COUNT, NATIVE_ENV, Protocol, ROOT, encode, git_fixture,
                           media_fields, probe, tool_path)
from verify_output import ECHO, MEDIA, SUMMARY, TEXT_V1, decoded, normalized


def compare(actions, args, peak=None):
    elapsed, sizes = measured(actions, args.warmups, args.samples)
    return {key: summary(raw, sizes[key], None if peak is None else peak[key])
            for key, raw in elapsed.items()}


def audited_cli(binaries, commands, args):
    names = {"version", "doctor", "echo", "host_json", "host_bad_json", "git_info",
             "git_bad_checksum", "git_index-count_10000", "git_index-summary_10000", "media_small",
             "sdk", "sdk_describe", "generate_analyze", "native_recipe_plan", "prepare_small",
             "review_small", "functional_wide_emit", "functional_wide_verify"}
    return {name: compare({key: lambda b=b: invoke_cli(b, name, cmd, data, status)
                          for key, b in binaries.items()}, args)
            for name, cmd, data, status in commands if name in names}


def json_bytes(value):
    return len(json.dumps(value, ensure_ascii=False, separators=(",", ":")).encode())


def mcp_workflow(binaries, scope, tool, arguments, modern, args, failed=False):
    with ExitStack() as stack:
        variants = {"baseline": (binaries["baseline"], scope), "standard": (binaries["candidate"], scope),
                    "text_v1": (binaries["candidate"], (*scope, *TEXT_V1))}
        peers = {key: stack.enter_context(Protocol(binary, command, modern=modern))
                 for key, (binary, command) in variants.items()}
        metrics = {}
        for key, peer in peers.items():
            idle_before = rss(peer)
            peer.initialize()
            listing = peer.call("tools/list")["result"]["tools"]
            schema_bytes = sum(len(encode(t[field])) - 1 for t in listing
                               for field in ("inputSchema", "outputSchema") if field in t)
            metrics[key] = {"handshake_and_listing_bytes": peer.sent_bytes + peer.received_bytes,
                            "tool_listing_reply_bytes": peer.last_size, "schema_bytes": schema_bytes,
                            "idle_rss_kib": idle_before, "ready_rss_kib": rss(peer)}

        def one(peer):
            start = perf_counter_ns()
            reply = peer.tool(tool, arguments)
            latency = perf_counter_ns() - start
            result = reply["result"]
            assert result["isError"] is failed
            text = result["content"][0]["text"]
            text_bytes = len(text.encode())
            quoted_bytes = json_bytes(text)
            structured = json_bytes(result["structuredContent"]) if "structuredContent" in result else 0
            return decoded(normalized(reply)), peer.last_size, latency, {
                "application_json_bytes": text_bytes, "simulated_text_only_bytes": text_bytes,
                "quoted_text_json_bytes": quoted_bytes, "structured_result_bytes": structured,
                "response_envelope_bytes": peer.last_size - quoted_bytes - structured}

        request_starts = {key: (peer.sent_bytes, peer.received_bytes) for key, peer in peers.items()}
        checks = {key: [] for key in peers}
        detail = {key: [] for key in peers}
        expected = None
        for index in range(args.persist):
            for key in peers if index % 2 == 0 else reversed(peers):
                value, wire, latency, sizes = one(peers[key])
                if expected is None:
                    expected = value
                assert value == expected
                if index >= args.warmups:
                    checks[key].append((wire, latency))
                    detail[key].append(sizes)
                if index + 1 in {100, 1000, 3000}:
                    metrics[key].setdefault("checkpoints_rss_kib", {})[index + 1] = rss(peers[key])
        for key, peer in peers.items():
            sent, received = request_starts[key]
            totals = metrics[key]
            totals.update(summary([ns for _, ns in checks[key]], [wire for wire, _ in checks[key]]))
            totals.update({"tool_calls": args.persist, "model_calls": 0, "task_correct": True,
                           "tool_request_bytes": peer.sent_bytes - sent, "tool_response_bytes": peer.received_bytes - received,
                           "complete_workflow_wire_bytes": peer.sent_bytes + peer.received_bytes,
                           "final_rss_kib": rss(peer), "component_bytes_range": {f: [min(s[f] for s in detail[key]),
                                                                        max(s[f] for s in detail[key])]
                                                                     for f in detail[key][0]}})
            binary, command = variants[key]
            if not failed:
                totals["batch_3000_peak_rss_kib"] = launch(
                    binary, ("mcp", "serve", *command), mcp_batch(modern, tool, arguments), rss=True)
    return metrics


def archive_workflow(binaries, steps, root, args):
    source, packet = root / "source.json", root / "archive.json"
    counts = {}

    def complete(kind):
        binary = binaries["baseline" if kind == "standard" else "candidate"]
        outputs = [launch(binary, cmd, data, status)[0] for cmd, data, status in steps]
        file_bytes = b"[\n" + b",\n".join(outputs) + b"]\n"
        raw = file_bytes
        transmitted = len(raw)
        extra = 0
        if kind == "refs_v1":
            source.write_bytes(raw)
            archive, err = launch(binary, ("output", "pack", "--input", source, "--json"))
            assert not err
            packet.write_bytes(archive)
            raw, err = launch(binary, ("output", "expand", "--input", packet, "--json"))
            assert not err and raw == file_bytes
            transmitted = len(archive)
            extra = len(archive) + len(raw)
        counts[kind] = {"native_command_stdout_bytes": sum(map(len, outputs)),
                        "raw_transfer_bytes": len(file_bytes), "chosen_transfer_bytes": transmitted,
                        "decoded_transcript_bytes": len(file_bytes), "producer_tool_calls": len(steps),
                        "total_tool_calls": len(steps) + (2 if kind == "refs_v1" else 0),
                        "total_process_stdout_bytes": sum(map(len, outputs)) + extra,
                        "model_calls": 0, "task_correct": True}
        return raw, transmitted

    result = compare({key: lambda k=key: complete(k) for key in ("standard", "refs_v1")}, args)
    for key in result:
        binary = binaries["baseline" if key == "standard" else "candidate"]
        tasks = list(steps)
        if key == "refs_v1":
            tasks += [(('output', 'pack', '--input', source, '--json'), b'', 0),
                      (('output', 'expand', '--input', packet, '--json'), b'', 0)]
        counts[key]["max_single_process_rss_kib"] = max(launch(binary, command, data, status, rss=True)
                                                      for command, data, status in tasks)
        result[key].update(counts[key])
    return result


def reference_fixture(binary, root, args):
    """Transfer seven prematerialized occurrences of one real SDK schema."""
    schema = json.loads((ROOT / "schemas/sdk-descriptor-v1.schema.json").read_bytes())
    excerpt = schema["properties"]
    document = encode({"sources": [{"fixture": n, "schema": excerpt} for n in range(7)],
                       "authorization_granted": False, "unresolved": [], "truncated": False})
    source, packet = root / "shared-schemas.json", root / "shared-schemas.refs.json"
    source.write_bytes(document)

    def standard():
        out = source.read_bytes()
        return out, len(out)

    def compact():
        packed, _ = launch(binary, ("output", "pack", "--input", source, "--json"))
        packet.write_bytes(packed)
        restored, _ = launch(binary, ("output", "expand", "--input", packet, "--json"))
        return restored, len(packed)

    comparisons = compare({"standard": standard, "refs_v1": compact}, args)
    comparisons["refs_v1"]["max_single_process_rss_kib"] = max(launch(
        binary, ("output", action, "--input", fixture, "--json"), rss=True)
        for action, fixture in (("pack", source), ("expand", packet)))
    comparisons["refs_v1"]["command_count"] = 2
    comparisons["standard"]["command_count"] = 0
    return {"exact_bytes_verified": True, "decoded_transcript_bytes": len(document),
            "model_calls": 0, "variants": comparisons}


def metadata(path, args):
    return {**describe("tool", path, {}, {}),
            "version": subprocess.check_output([path, *args], text=True).splitlines()[0]}


def direct_comparisons(binary, root, media, args):
    env = {**FIXTURE_ENV, "HOME": str(root), "TMPDIR": str(root), "XDG_CONFIG_HOME": str(root / "config"),
           "XDG_DATA_HOME": str(root / "data"), "RTK_TELEMETRY": "0"}
    git, ffprobe, rtk, sqlite = (Path(tool_path(name)).resolve() for name in ("git", "ffprobe", "rtk", "sqlite3"))
    result = {"tools": {name: metadata(path, flags) for name, path, flags in (
        ("git", git, ("--version",)), ("ffprobe", ffprobe, ("-version",)),
        ("rtk", rtk, ("--version",)), ("sqlite3", sqlite, ("--version",)))}}
    repo = root / "direct"
    git_fixture(repo, 10_000)
    direct_git = [git, "ls-files", "--stage", "-z"]
    rtk_git = [rtk, "git", *direct_git[1:]]
    native_count = [binary, "git", "index-count", "--workspace", repo, "--json"]
    native_summary = [binary, "git", "index-summary", "--workspace", repo, "--json"]

    def run(command, env=env, peak=False):
        invocation = ["/usr/bin/time", "-l", *command] if peak else command
        proc = subprocess.run(invocation, capture_output=True, cwd=repo, env=env, timeout=25)
        assert proc.returncode == 0, proc.stderr[:300]
        if peak:
            value = re.search(rb"(?m)^\s*(\d+)\s+maximum resident set size", proc.stderr)
            return int(value.group(1)) // 1024
        assert not proc.stderr
        return proc.stdout

    raw_git = run(direct_git)
    assert raw_git == run(rtk_git) and raw_git.count(b"\0") == 10_000
    count_operations = {"direct_git": (direct_git, lambda out: out.count(b"\0"), env),
                        "rtk_git": (rtk_git, lambda out: out.count(b"\0"), env),
                        "summary": (native_summary, lambda out: json.loads(out)["counts"]["entries"], NATIVE_ENV),
                        "count": (native_count, lambda out: json.loads(out)["entry_count"], NATIVE_ENV)}

    def timed(command, decode, env):
        out = run(command, env)
        return decode(out), len(out)

    result["git_count_10000"] = compare({key: lambda op=op: timed(*op) for key, op in count_operations.items()}, args,
        {key: run(command, custom_env, peak=True) for key, (command, _, custom_env) in count_operations.items()})
    result["rtk_exact_passthrough"] = True
    result["git_record_count"] = 10_000
    native_media = ("media", "info", "--file", media, "--json")
    raw_ffprobe = [ffprobe, "-v", "error", "-protocol_whitelist", "file", "-show_entries",
                   "format=duration,size,nb_streams:format_tags=major_brand:stream=codec_type", "-of", "json", media]
    result["media_selected_fields"] = compare({"ffprobe": lambda: probe(media),
        "rangkern": lambda: timed([binary, *native_media], lambda out: media_fields(json.loads(out)), NATIVE_ENV)},
        args, {"ffprobe": run(raw_ffprobe, peak=True), "rangkern": launch(binary, native_media, rss=True)})
    result["model_calls"] = 0
    result["task_correct"] = True
    return result


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--baseline", type=Path, required=True)
    parser.add_argument("--candidate", type=Path, required=True)
    parser.add_argument("--build-log", type=Path)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--samples", type=int, default=25)
    parser.add_argument("--warmups", type=int, default=5)
    parser.add_argument("--persist", type=int, default=3000)
    args = parser.parse_args()
    if not 10 <= args.samples <= 100 or not 0 <= args.warmups <= 20 or not 100 <= args.persist <= 3000:
        parser.error("sample counts outside benchmark limits")
    binaries = {label: path.resolve(strict=True) for label, path in
                (("baseline", args.baseline), ("candidate", args.candidate))}
    result = {"host": platform.platform(), "cpu_count": os.cpu_count(),
              "hardware": subprocess.check_output(["sysctl", "hw.model", "hw.physicalcpu", "hw.logicalcpu",
                                                   "hw.memsize"], text=True).splitlines(),
              "compiler": subprocess.check_output(["rustc", "-vV"], text=True).splitlines(),
              "host_load_before": os.getloadavg(), "samples": args.samples, "warmups": args.warmups,
              "binaries": {key: describe(key, value, dict.fromkeys(binaries, "opt-level 3, Fat LTO, 16 CGU"),
                                         {"candidate": args.build_log} if args.build_log else {})
                           for key, value in binaries.items()},
              "core_cli_peak_rss_kib": {key: core_peak(value, 2) for key, value in binaries.items()},
              "tokenizer_results": None, "live_model_provider_usage": None}
    with tempfile.TemporaryDirectory(prefix="rangkern-output-perf-") as temporary:
        root = Path(temporary).resolve()
        commands, repo, media = fixtures(binaries["baseline"], root, compact=True)
        commands.append(("sdk_describe", ("sdk", "describe", "--descriptor", ROOT / "sdk/examples/document.json", "--json"), b"", 0))
        result["equal_default_cli"] = audited_cli(binaries, commands, args)
        by_name = {name: (command, data, status) for name, command, data, status in commands}
        wide_emit = by_name["functional_wide_emit"][0]
        by_name["wide_recipe_plan"] = (("generate", "plan", "--input", *wide_emit[3:]), b"", 0)
        workflows = {"sdk": ("sdk", "sdk_describe"), "evidence": ("prepare_small", "review_small"),
                     "functional_generation": ("wide_recipe_plan", "functional_wide_emit"),
                     "bundle_verification": ("functional_wide_verify",)}
        result["archives"] = {key: archive_workflow(binaries, [by_name[name] for name in names], root, args)
                              for key, names in workflows.items()}
        example = json.loads((ROOT / "examples/analysis/native-index.evidence.json").read_bytes())
        original = example["evidence"][0]
        for i in range(18):
            example["evidence"].append({**original, "id": f"duplicate-{i}", "source": f"fixture-{i}.txt"})
        evidence = encode(example)
        (root / "source.json").write_bytes(evidence)
        packed = launch(binaries["candidate"], ("output", "pack", "--input", root / "source.json", "--json"))[0]
        (root / "archive.json").write_bytes(packed)
        assert launch(binaries["candidate"], ("output", "expand", "--input", root / "archive.json", "--json"))[0] == evidence
        result["repeated_raw_evidence"] = {"raw_bytes": len(evidence), "archive_bytes": len(packed),
                                           "entries": len(example["evidence"]), "exact_round_trip": True}
        result["repeated_schema_fixture"] = reference_fixture(binaries["candidate"], root, args)
        result["direct"] = direct_comparisons(binaries["candidate"], root, media, args)
        result["mcp"] = {}
        for era, modern in (("classic", False), ("modern", True)):
            for name, scope, tool, arguments, failure in (
                ("echo", (), ECHO, {"text": "offline transcript example é"}, False),
                ("git_count", ("--workspace", repo), GIT_COUNT, {}, False),
                ("git_summary", ("--workspace", repo), SUMMARY, {}, False),
                ("media", ("--media-file", media), MEDIA, {}, False),
                ("git_error", ("--workspace", root / "bad-repo"), SUMMARY, {}, True),
            ):
                result["mcp"][f"{era}_{name}"] = mcp_workflow(binaries, scope, tool, arguments, modern, args, failure)
    result["host_load_after"] = os.getloadavg()
    result["target_kib"] = int(subprocess.check_output(["du", "-sk", ROOT / "target"]).split()[0])
    result["release_target_kib"] = int(subprocess.check_output(["du", "-sk", ROOT / "target/release"]).split()[0])
    with args.output.open("x") as destination:
        json.dump(result, destination, separators=(",", ":"))
        destination.write("\n")
    print(f"{args.output.stat().st_size} bytes of interleaved measurements; zero model calls")


if __name__ == "__main__":
    main()
