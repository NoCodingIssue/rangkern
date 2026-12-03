#!/usr/bin/env python3
"""Interleave retained and candidate production CLI and MCP workloads."""

import argparse
import json
import os
from pathlib import Path
import platform
import subprocess
from time import perf_counter_ns

from phase7 import core_peak, describe, launch, measured, rss, summary
from verify_native import Protocol
from verify_output import decoded, normalized


def compare(actions, samples):
    elapsed, sizes = measured(actions, 5, samples)
    return {label: summary(raw, sizes[label]) for label, raw in elapsed.items()}


def main():
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("--baseline", type=Path, required=True)
    cli.add_argument("--candidate", type=Path, required=True)
    cli.add_argument("--output", type=Path, required=True)
    cli.add_argument("--build-log", type=Path)
    args = cli.parse_args()
    binaries = {name: path.resolve(strict=True) for name, path in
                (("baseline", args.baseline), ("candidate", args.candidate))}
    result = {"host": platform.platform(), "rustc": subprocess.check_output(["rustc", "-vV"], text=True),
              "host_load_before": os.getloadavg(), "warmups": 5, "cli_samples": 30,
              "mcp_samples": 200, "model_calls": 0}
    result["binaries"] = {name: describe(name, binary, dict.fromkeys(binaries, "opt-level 3, Fat LTO, 16 CGU"),
                                         {"candidate": args.build_log} if args.build_log else {})
                          for name, binary in binaries.items()}

    def version(binary):
        stdout, stderr = launch(binary, ("--version",))
        assert not stderr
        return stdout, len(stdout)

    result["startup"] = compare({name: lambda binary=binary: version(binary)
                                 for name, binary in binaries.items()}, result["cli_samples"])
    result["cli_peak_rss_kib"] = {name: core_peak(binary, 2) for name, binary in binaries.items()}
    options = ("--result-profile", "text-v1")
    with Protocol(binaries["baseline"], options) as baseline, Protocol(binaries["candidate"], options) as candidate:
        peers = {"baseline": baseline, "candidate": candidate}
        for peer in peers.values():
            peer.initialize()
        initial = {name: rss(peer) for name, peer in peers.items()}

        def echo(peer):
            start = perf_counter_ns()
            reply = peer.tool("rangkern_system_echo", {"text": "phase 7g fixture"})
            elapsed = perf_counter_ns() - start
            return decoded(normalized(reply)), peer.last_size, elapsed

        result["modern_text_echo"] = compare({name: lambda peer=peer: echo(peer) for name, peer in peers.items()},
                                              result["mcp_samples"])
        result["mcp_live_rss_kib"] = {name: [initial[name], rss(peer)] for name, peer in peers.items()}
    result["host_load_after"] = os.getloadavg()
    with args.output.open("x") as out:
        json.dump(result, out, separators=(",", ":"))
        out.write("\n")
    print("Paired production startup and MCP echo measurements written")


if __name__ == "__main__":
    main()
