"""Opt-in reference peer over a private fixture socket. No document files are read."""

import os
from pathlib import Path
import socket
import sys
import time

sys.dont_write_bytecode = True
sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "python"))
from application_transport import Approval, InvalidArguments, Peer, read_bootstrap


LINES = ("alpha beta", "", "gamma delta")


def info(arguments):
    if arguments:
        raise InvalidArguments()
    return {"characters": len("\n".join(LINES)), "lines": len(LINES)}


def statistics(arguments):
    if set(arguments) != {"include_blank_lines"} or type(arguments["include_blank_lines"]) is not bool:
        raise InvalidArguments()
    count = len(LINES) if arguments["include_blank_lines"] else sum(bool(line) for line in LINES)
    return {"words": sum(len(line.split()) for line in LINES), "lines": count}


def main():
    channel = socket.socket(fileno=int(os.environ["AF_TEST_SOCKET_FD"]))
    try:
        key, grant = read_bootstrap(sys.stdin.buffer)
        approval = None
        if os.environ.get("AF_TEST_SCOPED") == "1":
            approval = Approval("document.info", {"version": 1, "resource": "fixture-text",
                                "access": "read_only", "integer_range": None},
                                ttl_ms=12_000, io_ms=3000, max_requests=2)
        peer = Peer(channel, key, grant, "document-fixture", "agentforge.document",
                    {"document.info": info, "document.statistics": statistics}, approval=approval)
        del key, grant
        while peer.pump():
            time.sleep(0.001)
    finally:
        channel.close()


if __name__ == "__main__":
    main()
