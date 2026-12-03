"""Independently verify the public offline SDK interface with temporary descriptor files."""

import argparse
import json
from pathlib import Path
import tempfile

from verify_native import NATIVE_ENV, ROOT, encode, native, run


def inspect(binary, command, path, code=0):
    report, size = native(binary, "sdk", command, "--descriptor", path, "--json", code=code)
    assert all(report[field] is False for field in ("conformance_tested", "trusted", "authorized", "executable"))
    assert str(path) not in json.dumps(report)
    return report, size


def verify(binary, directory):
    for name in ("document", "blender"):
        source = ROOT / f"sdk/examples/{name}.json"
        original = source.read_bytes()
        status, size = inspect(binary, "validate", source)
        assert status["valid"] and status["protocol_compatible"]
        assert status["profile_status"] == "experimental" and "descriptor" not in status
        details, described = inspect(binary, "describe", source)
        assert details["descriptor"] == json.loads(original)
        assert source.read_bytes() == original
        print(f"{name}: validate {size} B, describe {described} B")

    raw = (ROOT / "sdk/examples/document.json").read_bytes()
    shape = json.loads(raw)
    shape["protocol"]["versions"] = ["2"]
    changed = directory / "future.json"
    changed.write_bytes(encode(shape))
    assert not inspect(binary, "validate", changed)[0]["protocol_compatible"]
    for index, (data, error) in enumerate((
        (raw.replace(b'"sdk_version": 1', b'"sdk_version": 1,"sdk_version": 1', 1), "invalid_shape"),
        (raw.replace(b'"sdk_version": 1', b'"sdk_version": 1,"trusted": true', 1), "invalid_shape"),
        (raw.replace(b'"type": "integer"', b'"type": "integer","$ref":"https://invalid.example/schema"', 1), "invalid_shape"),
        (b"[" * 11 + b"0" + b"]" * 11, "too_deep"),
        (b" " * 65537, "too_large"),
        (b'{"sdk_version":', "invalid_json"),
    )):
        bad = directory / f"case-{index}.json"
        bad.write_bytes(data)
        report, _ = inspect(binary, "describe", bad, code=2)
        assert not report["valid"] and report["error"] == error and "descriptor" not in report

    report, _ = inspect(binary, "validate", directory, code=1)
    assert report["error"] == "file_unreadable"
    code, _ = native(binary, "sdk", "run", "--descriptor", changed, "--json", code=2)
    assert code["error"] == "invalid_arguments"
    for capability in ("document.info", "document.statistics", "blender.scene.info"):
        payload = encode({"protocol_version": 1, "capability": capability, "arguments": {}})
        result = run([binary, "request", "--json"], input_bytes=payload, env=NATIVE_ENV, code=2)
        assert json.loads(result.stdout)["error"]["code"] == "unknown_capability"
    assert {path.name for path in directory.iterdir()} == {"future.json", *(f"case-{i}.json" for i in range(6))}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, default=ROOT / "target/release/rangkern")
    args = parser.parse_args()
    with tempfile.TemporaryDirectory(prefix="rangkern-sdk-conformance-") as scratch:
        verify(args.binary.resolve(strict=True), Path(scratch))
    print("SDK release JSON, limits and authority denials passed")


if __name__ == "__main__":
    main()
