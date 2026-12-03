"""Optional Monterey allocation and sample diagnostics for the Phase 7 fixtures."""

import argparse
import json
from pathlib import Path
import re
import subprocess
import tempfile
import time

from phase7 import (ECHO, GIT_COUNT, MEDIA, NATIVE_ENV, Protocol, ROOT, comparable_cli, encode, fixtures,
                    labels, normalize_response)
from verify_native import META


def allocations(binary, argv, data, env, code=0):
    result = subprocess.run([binary, *argv], input=data, capture_output=True, env=env, timeout=20)
    assert result.returncode == code
    match = re.fullmatch(rb"RANGKERN_ALLOC (\d+) (\d+) (\d+) (\d+) (\d+)\n", result.stderr)
    assert match, "allocator trace missing or mixed with diagnostics"
    return dict(zip(("malloc","calloc","realloc","free","requested_bytes"),
                    (int(word) for word in match.groups()))), result.stdout


def series(tool, arguments, count=300):
    return b"".join(encode({"jsonrpc":"2.0","id":i,"method":"tools/call",
                            "params":{"name":tool,"arguments":arguments,"_meta":META}})
                    for i in range(1,count+1))


def cpu_sample(binary, repo, target):
    with Protocol(binary, ("--workspace",repo), modern=True) as peer:
        peer.initialize()
        job = subprocess.Popen(["/usr/bin/sample",str(peer.child.pid),"2","2","-file",target],
                               stdout=subprocess.DEVNULL, stderr=subprocess.PIPE)
        deadline = time.monotonic()+10
        n = 0
        try:
            while job.poll() is None and time.monotonic() < deadline:
                assert peer.tool(GIT_COUNT)["result"]["structuredContent"] == {"entry_count":10000}
                n += 1
            _,errors = job.communicate(timeout=2)
        finally:
            if job.poll() is None:
                job.kill()
                job.wait()
        return {"exit_code":job.returncode,"served_calls":n,
                "diagnostic":errors.decode(errors="replace")[-800:]}


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary",action="append",required=True,metavar="LABEL=PATH")
    parser.add_argument("--output",type=Path,required=True)
    parser.add_argument("--sample",type=Path,help="new file for a baseline CPU profile")
    args=parser.parse_args()
    binaries={key:Path(path).resolve(strict=True) for key,path in labels(args.binary).items()}
    assert 1<=len(binaries)<=3
    if args.sample:
        assert not args.sample.exists()
    out={}
    with tempfile.TemporaryDirectory(prefix="rangkern-profile-") as temp:
        root=Path(temp).resolve()
        commands,repo,media=fixtures(next(iter(binaries.values())),root,True)
        dylib=root/"allocations.dylib"
        subprocess.run(["/usr/bin/clang","-std=c11","-O2","-Wall","-Werror","-dynamiclib",
                        ROOT/"benchmarks/allocations.c","-o",dylib],check=True,timeout=20)
        env={**NATIVE_ENV,"DYLD_INSERT_LIBRARIES":str(dylib)}
        chosen={"version","help","doctor","echo","host_json","git_info","git_index-count_10000",
                "media_small","sdk_bytecap","generate_analyze","native_recipe_plan","functional_wide_emit",
                "functional_wide_verify","prepare_small","review_small"}
        scenarios=[item for item in commands if item[0] in chosen]
        scenarios += [
            ("mcp_idle",("mcp","serve"),b"",0),
            ("mcp_echo_300",("mcp","serve"),series(ECHO,{"text":"profile fixture"}),0),
            ("mcp_git_300",("mcp","serve","--workspace",repo),series(GIT_COUNT,{}),0),
            ("mcp_media_300",("mcp","serve","--media-file",media),series(MEDIA,{}),0),
        ]
        for name,command,data,code in scenarios:
            expected=None
            rows={}
            for label,binary in binaries.items():
                counts,stdout=allocations(binary,command,data,env,code)
                if name.endswith("_300"):
                    assert stdout.count(b"\n")==300
                    assert all(json.loads(line).get("error") is None for line in stdout.splitlines())
                if name == "mcp_echo_300":
                    normalized = []
                    for line in stdout.splitlines():
                        reply = json.loads(line)
                        result = reply["result"]
                        assert json.loads(result["content"][0]["text"]) == result["structuredContent"]
                        normalized_body = normalize_response(result["structuredContent"])
                        result["content"][0]["text"] = encode(normalized_body).decode().rstrip("\n")
                        normalized.append(encode(reply))
                    stdout = b"".join(normalized)
                stdout = comparable_cli(name,stdout)
                if expected is None:
                    expected=stdout
                assert expected==stdout, name
                rows[label]=counts
            out[name]=rows
        if args.sample:
            out["cpu_sample"]=cpu_sample(next(iter(binaries.values())),repo,args.sample)
    with args.output.open("x") as file:
        json.dump(out,file,indent=2)
        file.write("\n")
    print(f"{len(out)} diagnostic series")


if __name__=="__main__":
    main()
