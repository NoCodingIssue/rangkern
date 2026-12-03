#!/usr/bin/env python3
"""Bounded, interleaved release comparisons on disposable Rangkern fixtures."""

import argparse
from copy import deepcopy
import hashlib
import json
from math import ceil
import os
from pathlib import Path
import platform
import re
from statistics import median
import subprocess
import sys
import tempfile
from time import perf_counter_ns

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "tests"))
from verify_native import (CLASSIC, GIT_COUNT, MEDIA, META, NATIVE_ENV, Protocol, ROOT, create_media,
                           encode, git_fixture, sparse_copy)

ECHO = "rangkern_system_echo"
SUMMARY = "rangkern_git_index_summary"
INFO = "rangkern_git_repository_info"
HOST = encode({"protocol_version":1, "capability":"system.echo", "arguments":{"text":"profile fixture"}})


def launch(binary, args, data=b"", expected=0, rss=False):
    argv = [binary, *args]
    if rss:
        argv = ["/usr/bin/time", "-l", *argv]
    result = subprocess.run(argv, input=data, capture_output=True, env=NATIVE_ENV, timeout=25)
    assert result.returncode == expected, (args[0], result.returncode, expected)
    if not rss:
        return result.stdout, result.stderr
    match = re.search(rb"(?m)^\s*(\d+)\s+maximum resident set size", result.stderr)
    assert match, "Monterey time -l did not report RSS"
    return int(match.group(1)) // 1024


def measured(actions, warmups, samples):
    elapsed = {label: [] for label in actions}
    sizes = {label: [] for label in actions}
    for i in range(warmups + samples):
        expected = None
        labels = list(actions)
        if i % 2:
            labels.reverse()
        elif i % 4 == 2 and len(labels) > 2:
            labels = labels[1:] + labels[:1]
        for label in labels:
            start = perf_counter_ns()
            value, size, *timing = actions[label]()
            ns = timing[0] if timing else perf_counter_ns() - start
            if expected is None:
                expected = value
            assert expected == value, f"non-identical outputs for {label}"
            if i >= warmups:
                elapsed[label].append(ns)
                sizes[label].append(size)
    return elapsed, sizes


def summary(samples, sizes, peak=None):
    ranked = sorted(samples)
    result = {"median_ns": round(median(samples)), "p95_ns": ranked[ceil(len(ranked)*.95)-1],
              "samples_ns": samples, "stdout_bytes_range": [min(sizes),max(sizes)], "unexpected_errors": 0}
    if len(ranked) >= 200:
        result["p99_ns"] = ranked[ceil(len(ranked)*.99)-1]
    if peak is not None:
        result["peak_rss_kib"] = peak
    return result


def normalize_response(response):
    duration = response["duration_us"]
    assert type(duration) is int and duration >= 0
    response["duration_us"] = 0
    return response


def comparable_cli(name, stdout):
    if name in {"echo","host_json"}:
        return encode(normalize_response(json.loads(stdout)))
    return stdout


def invoke_cli(binary, name, command, data, status):
    stdout, stderr = launch(binary,command,data,status)
    return (comparable_cli(name,stdout),stderr), len(stdout)


def json_file(path, document, maximum=0):
    data = encode(document)
    if maximum:
        assert len(data) <= maximum
        data = data.ljust(maximum, b" ")
    path.write_bytes(data)
    return path


def reviewed_plan(binary, kind, root):
    evidence = ROOT / f"examples/analysis/{kind}.evidence.json"
    result = ROOT / f"examples/analysis/{kind}.result.json"
    review = json.loads(launch(binary, ("generate","review","--input",result,"--evidence",evidence,"--json"))[0])
    assert review["status"] == "draft_plan_ready"
    return review["plan"]


def fixtures(binary, root, compact):
    native_plan = json_file(root/"native.plan.json", reviewed_plan(binary, "native-index", root))
    recipe = ROOT/"recipes/native-index-count-v1.json"
    wide = reviewed_plan(binary, "git", root)
    prototype = wide["descriptor"]["capabilities"][0]
    for i in range(31):
        extra = deepcopy(prototype)
        extra["id"] = f"git-cli.index.draft{i:02d}"
        extra["output"] = [{"name":f"n{j:02d}", "required":True,
                            "shape":{"type":"integer","min":0,"max":4096}} for j in range(14)]
        wide["descriptor"]["capabilities"].append(extra)
    # The historical Phase 6D workload had one binding and 31 scaffold modes.
    wide_path = json_file(root/"wide.plan.json", wide)
    wide_recipe = ROOT/"recipes/git-count-v1.json"
    bundle = root/"wide.bundle.json"
    bundle.write_bytes(launch(binary, ("generate","emit","--plan",wide_path,"--recipe",wide_recipe,"--json"))[0])
    sdk = ROOT/"sdk/examples/document.json"
    sdk_cap = json_file(root/"max.sdk.json", wide["descriptor"], 64*1024)
    evidence_origin = ROOT/"examples/analysis/native-index.evidence.json"
    analysis_origin = ROOT/"examples/analysis/native-index.result.json"
    evidence_sizes = [("small", evidence_origin, analysis_origin)]
    if not compact:
        for name, size in (("medium", 16*1024), ("max",64*1024)):
            source = json.loads(evidence_origin.read_bytes())
            remaining = size - sum(len(item["content"].encode()) for item in source["evidence"])
            i = 0
            while remaining:
                size_here = min(8192, remaining)
                source["evidence"].append({"id":f"supplement-{i}", "kind":"source_excerpt",
                                          "source":f"synthetic/part-{i}.txt", "source_line":1,
                                          "content":str(i)+("x"*(size_here-1)), "omissions":[]})
                remaining -= size_here
                i += 1
            evidence = json_file(root/f"{name}.evidence.json",source,160*1024 if name=="max" else 0)
            packet = json.loads(launch(binary,("generate","prepare","--input",evidence,"--json"))[0])
            result = json.loads(analysis_origin.read_bytes())
            result["packet_id"] = packet["packet_id"]
            evidence_sizes.append((name,evidence,json_file(root/f"{name}.result.json",result)))
    sizes = (100,1000,10000) if not compact else (10000,)
    repos = {n:root/f"repo-{n}" for n in sizes}
    for n, repo in repos.items():
        oracle = git_fixture(repo,n)
        assert oracle("ls-files","--stage","-z").count(b"\0")==n
    media = create_media(root/"small.mp4")
    bad_repo = root/"bad-repo"
    git_fixture(bad_repo,7)
    bad_index = bad_repo/".git/index"
    raw = bad_index.read_bytes()
    bad_index.write_bytes(raw[:-1]+bytes([raw[-1]^1]))
    if not compact:
        capped_repo = root/"eight-mib-repo"
        git_fixture(capped_repo,7)
        a = b"\0"*(4*1024*1024)
        b = b"\0"*(8*1024*1024-12-16-20-len(a))
        framed = b"DIRC\0\0\0\x02\0\0\0\0"+b"AAAA"+len(a).to_bytes(4,"big")+a+b"BBBB"+len(b).to_bytes(4,"big")+b
        (capped_repo/".git/index").write_bytes(framed+hashlib.sha1(framed).digest())
        repos["bytecap"] = capped_repo
        capped = sparse_copy(media,root/"64gib.mp4",64*1024**3-media.stat().st_size-16)
        assert capped.stat().st_size == 64*1024**3
    commands = [
        ("version", ("--version",), b"", 0),
        ("help", ("--help",), b"", 0),
        ("doctor", ("doctor","--json"), b"", 0),
        ("echo", ("run","system.echo","--text","profile fixture","--json"), b"", 0),
        ("host_json", ("request","--json"), HOST, 0),
        ("host_bad_json", ("request","--json"), b'{"protocol_version":1,"arguments":{},"arguments":{}}', 2),
        ("git_info", ("git","info","--workspace",repos[10000],"--json"), b"", 0),
        ("git_bad_checksum", ("git","index-count","--workspace",bad_repo,"--json"), b"", 2),
        ("media_small", ("media","info","--file",media,"--json"), b"", 0),
        ("sdk", ("sdk","validate","--descriptor",sdk,"--json"), b"", 0),
        ("sdk_bytecap", ("sdk","validate","--descriptor",sdk_cap,"--json"), b"", 0),
        ("generate_analyze", ("generate","analyze","--input",wide_path,"--json"), b"", 0),
        ("native_recipe_plan", ("generate","plan","--input",native_plan,"--recipe",recipe,"--json"), b"", 0),
        ("functional_wide_emit", ("generate","emit","--plan",wide_path,"--recipe",wide_recipe,"--json"), b"", 0),
        ("functional_wide_verify", ("generate","verify","--input",bundle,"--plan",wide_path,"--recipe",wide_recipe,"--json"), b"", 0),
    ]
    for n,repo in repos.items():
        for command in (("index-count",) if compact else ("index-count","index-summary","conflicts")):
            commands.append((f"git_{command}_{n}",("git",command,"--workspace",repo,"--json"),b"",0))
    for name,evidence,result in evidence_sizes:
        commands.append((f"prepare_{name}",("generate","prepare","--input",evidence,"--json"),b"",0))
        commands.append((f"review_{name}",("generate","review","--input",result,"--evidence",evidence,"--json"),b"",0))
    if not compact:
        commands.append(("media_bytecap",("media","info","--file",capped,"--json"),b"",0))
        corrupt = json_file(root/"bad.evidence.json",{"evidence_version":1,"unreviewed":True})
        commands.append(("bad_evidence",("generate","prepare","--input",corrupt,"--json"),b"",2))
    return commands,repos[10000],media


def peers(binaries, scope, modern):
    from contextlib import ExitStack
    stack = ExitStack()
    try:
        opened = {label:stack.enter_context(Protocol(binary,scope,modern=modern))
                  for label,binary in binaries.items()}
        for peer in opened.values():
            peer.initialize()
        return stack,opened
    except BaseException:
        stack.close()
        raise


def rss(peer):
    return int(subprocess.check_output(["/bin/ps","-o","rss=","-p",str(peer.child.pid)]).strip())


def mcp_call(peer, tool, args):
    start = perf_counter_ns()
    reply = peer.tool(tool,args)
    elapsed = perf_counter_ns() - start
    assert "error" not in reply and not reply["result"]["isError"], reply
    if tool == ECHO:
        result = reply["result"]
        assert json.loads(result["content"][0]["text"]) == result["structuredContent"]
        normalized = normalize_response(result["structuredContent"])
        result["content"][0]["text"] = encode(normalized).decode().rstrip("\n")
    return encode(reply), peer.last_size, elapsed


def mcp_batch(modern, tool, arguments):
    prefix = b""
    if not modern:
        prefix = encode({"jsonrpc":"2.0", "id":0, "method":"initialize", "params":{
            "protocolVersion":CLASSIC, "capabilities":{}, "clientInfo":{"name":"benchmark","version":"1"}
        }}) + encode({"jsonrpc":"2.0", "method":"notifications/initialized"})
    params = {"name":tool, "arguments":arguments}
    if modern:
        params["_meta"] = META
    return prefix + b"".join(encode({"jsonrpc":"2.0", "id":i, "method":"tools/call", "params":params})
                             for i in range(1,3001))


def mcp_bench(binaries, repo, media, args, results):
    groups = [
        ((), (("echo", ECHO, {"text":"profile fixture"}),)),
        (("--workspace",repo), (("info",INFO,{}),("count_10000",GIT_COUNT,{}),("summary_10000",SUMMARY,{}))),
        (("--media-file",media), (("media",MEDIA,{}),)),
    ]
    for modern in (False,True):
        era = "modern" if modern else "classic"
        for scope,cases in groups:
            for label,tool,arguments in cases:
                stack,opened = peers(binaries,scope,modern)
                with stack:
                    samples,sizes = measured({name:lambda peer=p: mcp_call(peer,tool,arguments)
                                             for name,p in opened.items()},args.warmups,args.samples)
                    results[f"{era}_{label}"] = {name:summary(values,sizes[name]) for name,values in samples.items()}
            if not args.stress:
                continue
            label,tool,arguments = cases[0] if len(cases)==1 else cases[1]
            stack,opened = peers(binaries,scope,modern)
            with stack:
                points={name:[rss(p)] for name,p in opened.items()}
                for i in range(1,3001):
                    for name,p in opened.items():
                        mcp_call(p,tool,arguments)
                        if i in (100,1000,3000):
                            points[name].append(rss(p))
                results[f"{era}_{label}_rss_checkpoints"] = points
            # Separate identical fixture workload under Monterey's peak-RSS observer.
            data = mcp_batch(modern,tool,arguments)
            results[f"{era}_{label}_peak_rss_kib"] = {
                name:launch(binary,("mcp","serve",*scope),data,rss=True) for name,binary in binaries.items()
            }


def describe(label, binary, profile, logs):
    payload={"sha256":hashlib.sha256(binary.read_bytes()).hexdigest(),
             "bytes":binary.stat().st_size,"profile":profile.get(label,"unspecified")}
    if sys.platform == "darwin":
        payload["linked_libraries"] = subprocess.check_output(["otool","-L",binary], text=True).splitlines()[1:]
    if label in logs:
        text=Path(logs[label]).read_text()
        timing=re.search(r"(?m)^\s*(\d+(?:\.\d+)?)\s+real",text)
        peak=re.search(r"(?m)^\s*(\d+)\s+maximum resident set size",text)
        if timing:
            payload["build_seconds"]=float(timing.group(1))
        if peak:
            payload["build_tree_peak_rss_kib"]=int(peak.group(1))//1024
    return payload


def labels(items):
    return dict(item.split("=",1) for item in items)


def core_peak(binary, repeats):
    manifest = ROOT/"examples/adapters/echo/adapter.json"
    commands = [
        ("--version",), ("doctor",), ("doctor","--json"), ("capabilities",), ("capabilities","--json"),
        ("describe","system.echo","--json"), ("describe","system.info","--json"),
        ("run","system.echo","--text","fixture","--json"), ("run","system.info","--json"),
        ("adapters","validate","--manifest",manifest), ("adapters","validate","--manifest",manifest,"--json"),
        ("adapters","describe","--manifest",manifest,"--json"), ("security","status","--json"),
        ("security","check","--manifest",manifest,"--json"), ("request","--json"),
    ]
    system_info = encode({"protocol_version":1,"capability":"system.info","arguments":{}})
    return max(launch(binary,command,system_info if command[0]=="request" else b"",rss=True)
               for command in commands for _ in range(repeats))


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--baseline", type=Path, required=True)
    parser.add_argument("--candidate", action="append", default=[], metavar="LABEL=PATH")
    parser.add_argument("--profile", action="append",default=[],metavar="LABEL=PROFILE")
    parser.add_argument("--build-log", action="append",default=[],metavar="LABEL=PATH")
    parser.add_argument("--samples",type=int,default=30)
    parser.add_argument("--warmups",type=int,default=5)
    parser.add_argument("--rss-samples",type=int,default=3)
    parser.add_argument("--compact",action="store_true",help="reduced fixture and rejection set")
    parser.add_argument("--mcp-only",action="store_true",help="measure persistent MCP without CLI timing")
    parser.add_argument("--stress",action="store_true",help="take RSS checkpoints at 0, 100, 1000, 3000 calls")
    parser.add_argument("--output",type=Path,required=True)
    args=parser.parse_args()
    binaries={name:Path(path).resolve(strict=True) for name,path in
              {"baseline":args.baseline, **labels(args.candidate)}.items()}
    if not (1<=len(binaries)<=5 and 10<=args.samples<=300 and 0<=args.warmups<=20
            and 0<=args.rss_samples<=5) or "baseline" in labels(args.candidate):
        parser.error("benchmark size or baseline label outside bounds")
    result={"os":platform.platform(),"hardware":platform.machine(),"cpu_count":os.cpu_count(),
            "rustc":subprocess.check_output(["rustc","-vV"],text=True),
            "warmups":args.warmups,"sample_count":args.samples,"rss_samples":args.rss_samples,
            "host_load_before":os.getloadavg(),"binaries":{},"cli":{},"mcp":{}}
    if sys.platform=="darwin":
        result["hardware"]=subprocess.check_output(
            ["sysctl","hw.model","hw.physicalcpu","hw.logicalcpu","hw.memsize"],text=True).splitlines()
    result["binaries"]={name:describe(name,path,labels(args.profile),labels(args.build_log))
                        for name,path in binaries.items()}
    if args.rss_samples:
        result["core_cli_peak_rss_kib"] = {name:core_peak(path,args.rss_samples) for name,path in binaries.items()}
    with tempfile.TemporaryDirectory(prefix="rangkern-perf-") as temp:
        commands,repo,media=fixtures(binaries["baseline"],Path(temp).resolve(),args.compact)
        if args.mcp_only:
            commands = []
        for name,command,data,status in commands:
            samples,sizes=measured({label:lambda binary=b:invoke_cli(binary,name,command,data,status)
                                    for label,b in binaries.items()},args.warmups,args.samples)
            result["cli"][name]={"expected_exit":status,"variants":{
                label:summary(values,sizes[label],max(launch(binaries[label],command,data,status,rss=True)
                    for _ in range(args.rss_samples)) if args.rss_samples else None)
                for label,values in samples.items()}}
        mcp_bench(binaries,repo,media,args,result["mcp"])
    result["host_load_after"]=os.getloadavg()
    with args.output.open("x") as output:
        json.dump(result,output,separators=(",",":"))
        output.write("\n")
    print(f"{len(result['cli'])} CLI workloads, {len(result['mcp'])} MCP series, {args.output.stat().st_size} result bytes")


if __name__=="__main__":
    main()
