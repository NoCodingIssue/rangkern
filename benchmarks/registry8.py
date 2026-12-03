#!/usr/bin/env python3
"""Paired release startup and bounded registry benchmark on explicit temp inputs."""

import argparse
from copy import deepcopy
from hashlib import sha256
import json
import os
from pathlib import Path
import platform
import subprocess
import tempfile

from phase7 import ROOT, core_peak, describe, launch, measured, summary
from verify_native import encode


def synthetic(count, maximum):
    source = json.loads((ROOT / "registry/bundled-v1.json").read_bytes())["entries"][1]
    seed = deepcopy(source["descriptor"]["capabilities"][0])
    artifacts = [{"path": f"fixture/a{i:02}.txt", "bytes": 7, "sha256": sha256(b"fixture").hexdigest()}
                 for i in range(16 if maximum else 2)]
    budget = 512 * 1024
    for capabilities in (range(32, 1, -1) if maximum else [2]):
        rows = []
        for index in range(count):
            row = deepcopy(source)
            name = f"adapter-{index:02}"
            row["descriptor"]["adapter_id"] = name
            row["descriptor"]["capabilities"] = [
                {**seed, "id": f"{name}.record{i:02}", "description": "Read synthetic metadata. " * 7}
                for i in range(capabilities)]
            row["artifacts"] = artifacts
            rows.append(row)
        encoded = encode({"registry_version": 1, "entries": rows})
        if len(encoded) <= budget:
            natural = len(encoded)
            return encoded.ljust(budget, b" ") if maximum else encoded, natural, capabilities
    raise ValueError("synthetic catalog could not fit")


def sample(actions, warmups=5, count=30):
    timings, sizes = measured(actions, warmups, count)
    return {label: summary(timings[label], sizes[label]) for label in actions}


def invoke(binary, args):
    out, err = launch(binary, args)
    assert not err
    return out, len(out)


def operation(binary, args):
    row = sample({"candidate": lambda: invoke(binary, args)})["candidate"]
    row["peak_rss_kib"] = max(launch(binary, args, rss=True) for _ in range(3))
    return row


def main():
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("--baseline", type=Path, required=True)
    cli.add_argument("--candidate", type=Path, default=ROOT / "target/release/rangkern")
    cli.add_argument("--build-log", type=Path)
    cli.add_argument("--output", type=Path, required=True)
    args = cli.parse_args()
    binaries = {name: path.resolve(strict=True) for name, path in
                (("baseline", args.baseline), ("candidate", args.candidate))}
    current = binaries["candidate"]
    build_logs = {"candidate": args.build_log} if args.build_log else {}
    report = {"host": platform.platform(), "rustc": subprocess.check_output(["rustc", "-vV"], text=True),
              "host_load_before": os.getloadavg(), "warmups": 5, "samples": 30,
              "binaries": {label: describe(label, path, dict.fromkeys(binaries, "opt-level 3, Fat LTO, 16 CGU"), build_logs)
                           for label, path in binaries.items()}}
    report["startup"] = sample({name: lambda path=path: invoke(path, ("--version",))
                                for name, path in binaries.items()})
    report["cli_peak_rss_kib"] = {name: core_peak(path, 2) for name, path in binaries.items()}
    report["bundled_list"] = operation(current, ("registry", "list", "--json"))
    report["catalogs"] = {}
    with tempfile.TemporaryDirectory(prefix="rangkern-registry-bench-") as temporary:
        root = Path(temporary).resolve()
        for count in (2, 16, 64):
            path = root / f"catalog-{count}.json"
            bytes_, actual, caps = synthetic(count, count == 64)
            path.write_bytes(bytes_)
            report["catalogs"][count] = {
                "input_bytes": len(bytes_), "unpadded_bytes": actual, "capabilities_per_entry": caps,
                "validate": operation(current, ("registry", "validate", "--input", path, "--json")),
                "list": operation(current, ("registry", "list", "--catalog", path, "--json")),
                "search": operation(current, ("registry", "search", "--query", "adapter-00", "--catalog", path, "--json")),
            }
        plan = root / "plan.json"
        recipe = ROOT / "recipes/git-count-v1.json"
        evidence = ROOT / "examples/analysis/git.evidence.json"
        result = ROOT / "examples/analysis/git.result.json"
        command = ("generate", "review", "--input", result, "--evidence", evidence, "--json")
        plan.write_bytes(encode(json.loads(invoke(current, command)[0])["plan"]))
        bundle = root / "canonical.json"
        bundle.write_bytes(invoke(current, ("generate", "emit", "--plan", plan, "--recipe", recipe, "--json"))[0])
        common = ("verify", "--input", bundle, "--plan", plan, "--recipe", recipe, "--json")

        def verify(binary, prefix):
            out, length = invoke(binary, (prefix, *common))
            body = json.loads(out)
            assert not body["production_authorized"]
            return body.get("canonical_verified", body.get("canonical_match")), length

        report["canonical_verification"] = sample({
            "baseline_generate": lambda: verify(binaries["baseline"], "generate"),
            "candidate_registry": lambda: verify(current, "registry"),
        })
        report["canonical_bundle_bytes"] = bundle.stat().st_size
    report["host_load_after"] = os.getloadavg()
    with args.output.open("x") as output:
        json.dump(report, output, separators=(",", ":"))
        output.write("\n")
    print("Wrote paired startup and offline registry measurements")


if __name__ == "__main__":
    main()
