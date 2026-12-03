"""Independent adversarial registry checks against the public executable."""

import argparse
from copy import deepcopy
from hashlib import sha256
import json
from pathlib import Path
import os
import tempfile

from verify_native import NATIVE_ENV, ROOT, SYSTEM, Protocol, create_media, encode, git_fixture, run


CATALOG = ROOT / "registry/bundled-v1.json"


def registry(binary, *args, code=0):
    response = run([binary, "registry", *args, "--json"], env=NATIVE_ENV, code=code)
    assert not response.stderr
    value = json.loads(response.stdout)
    assert value["registry_version"] == 1 and value["production_authorized"] is False
    return value


def builtin(binary, directory):
    listed = registry(binary, "list")
    actual = {row["adapter_id"]: row for row in listed["entries"]}
    assert listed["source"] == "bundled"
    assert list(actual) == ["blender", "document", "git", "git-cli", "media", "sqlite-cli"]
    assert {row["adapter_id"] for row in actual.values() if row["static_registration"]} == {"git", "media"}
    assert registry(binary, "search", "--query", "MEDIA")["entries"] == [actual["media"]]
    assert registry(binary, "search", "--query", "unknown")["entries"] == []
    assert registry(binary, "search", "--query", "x" * 65, code=2)["error"] == "invalid_query"
    assert registry(binary, "search", "--query", " ", code=2)["error"] == "invalid_query"
    assert actual["blender"]["implementation_status"] == "experimental_fixture"
    assert actual["document"]["implementation_status"] == "synthetic_fixture"
    for subject in ("git-cli", "sqlite-cli"):
        assert actual[subject]["implementation_status"] == "test_only_fixture"

    rows = json.loads(CATALOG.read_bytes())["entries"]
    expected_descriptors = {
        "blender": json.loads((ROOT / "sdk/examples/blender.json").read_bytes()),
        "document": json.loads((ROOT / "sdk/examples/document.json").read_bytes()),
        "git-cli": json.loads((ROOT / "examples/analysis/git.result.json").read_bytes())["descriptor"],
        "sqlite-cli": json.loads((ROOT / "examples/analysis/sqlite.result.json").read_bytes())["descriptor"],
    }
    count = 0
    for entry in rows:
        descriptor = entry["descriptor"]
        name, version = descriptor["adapter_id"], descriptor["adapter_version"]
        assert descriptor == expected_descriptors[name]
        assert registry(binary, "describe", "--id", name)["entry"]["descriptor"] == descriptor
        for art in entry["artifacts"]:
            path = ROOT / art["path"]
            payload = path.read_bytes()
            assert len(payload) == art["bytes"] and sha256(payload).hexdigest() == art["sha256"]
            result = registry(binary, "verify-artifact", "--id", name, "--version", version,
                              "--artifact", art["path"], "--input", path)
            assert result["digest_verified"] and not result["canonical_verified"] and not result["publisher_verified"]
            count += 1
    print(f"Bundled SDK metadata matched its source; {count} reviewed artifact digests matched")

    git = directory / "repo"
    git_fixture(git, 12)
    media = create_media(directory / "sample.mp4")
    for modern in (False, True):
        for name, scope in (("git", ("--workspace", git)), ("media", ("--media-file", media))):
            details = registry(binary, "describe", "--id", name)["entry"]["native_registration"]
            assert details["mcp_versions"] == ["2026-07-28", "2025-11-25"]
            with Protocol(binary, scope, modern=modern) as peer:
                peer.initialize()
                assert set(peer.tools()) - set(SYSTEM) == {cap["mcp_tool"] for cap in details["capabilities"]}
                assert peer.tool("rangkern_registry_list")["error"]["code"] == -32602
                assert peer.tool("rangkern_blender_scene_info")["error"]["code"] == -32602


def local(binary, root):
    catalog = root / "catalog.json"
    payload = b"reviewable source\n"
    artifact = root / "notes.txt"
    artifact.write_bytes(payload)
    first = deepcopy(json.loads(CATALOG.read_bytes())["entries"][0])
    first["artifacts"] = [{"path": "unopened/draft.txt", "bytes": len(payload), "sha256": sha256(payload).hexdigest()}]
    first["claims"] = {"implementation": "implemented", "conformance": "claimed"}
    second = deepcopy(first)
    first["descriptor"]["adapter_version"] = "1.2.0"
    second["descriptor"]["adapter_version"] = "1.10.0"
    name = first["descriptor"]["adapter_id"]
    document = {"registry_version": 1, "entries": [second, first]}
    catalog.write_bytes(encode(document))
    assert registry(binary, "validate", "--input", catalog)["entries"] == 2
    selected = registry(binary, "list", "--catalog", catalog)
    assert selected["source"] == "local_metadata"
    assert [row["version"] for row in selected["entries"]] == ["1.2.0", "1.10.0"]
    assert all(row["conformance_status"] == "not_established" and not row["static_registration"]
               for row in selected["entries"])
    assert registry(binary, "describe", "--id", name, "--catalog", catalog, code=2)["error"] == "ambiguous_version"
    assert registry(binary, "describe", "--id", name, "--version", "1.2.0", "--catalog", catalog)["entry"]["claims"]["conformance"] == "claimed"
    assert registry(binary, "describe", "--id", name, "--version", "1.3.0", "--catalog", catalog, code=2)["error"] == "not_found"
    unlisted = root / "unlisted.json"
    unlisted.write_bytes(encode({**document, "entries": [{**first, "artifacts": []}]}))
    assert registry(binary, "describe", "--id", name, "--catalog", unlisted)["entry"]["artifact_status"] == "not_listed"
    document["entries"].reverse()
    catalog.write_bytes(encode(document))
    assert selected == registry(binary, "list", "--catalog", catalog)
    args = ("verify-artifact", "--id", name, "--version", "1.2.0", "--artifact", "unopened/draft.txt")
    assert registry(binary, *args, "--input", artifact, "--catalog", catalog)["digest_verified"]
    assert registry(binary, *args, "--input", root / "missing.txt", "--catalog", catalog, code=1)["error"] == "missing_input"
    assert registry(binary, *args[:-1], "fake.txt", "--input", artifact, "--catalog", catalog, code=2)["error"] == "missing_artifact"
    artifact.write_bytes(b"substituted source\n")
    assert registry(binary, *args, "--input", artifact, "--catalog", catalog, code=2)["error"] == "digest_mismatch"
    artifact.write_bytes(b"PK\0archive")
    assert registry(binary, *args, "--input", artifact, "--catalog", catalog, code=2)["error"] == "unsupported_artifact"
    link = root / "catalog-link.json"
    link.symlink_to(catalog)
    assert registry(binary, "validate", "--input", link, code=2)["error"] == "unsafe_input"
    parent = root / "parent-link"
    parent.symlink_to(root, target_is_directory=True)
    assert registry(binary, "validate", "--input", parent / catalog.name, code=2)["error"] == "unsafe_input"
    link.unlink()
    os.link(artifact, link)
    assert registry(binary, *args, "--input", artifact, "--catalog", catalog, code=2)["error"] == "unsafe_input"
    assert registry(binary, "validate", "--input", root / ".." / catalog.name, code=2)["error"] == "unsafe_input"
    assert registry(binary, "validate", "--input", "https://example.invalid/catalog.json", code=2)["error"] == "unsafe_input"

    def validate(value, error):
        catalog.write_bytes(encode(value) if isinstance(value, dict) else value)
        assert registry(binary, "validate", "--input", catalog, code=2)["error"] == error

    validate(b'{"registry_version":1,"registry_version":1,"entries":[]}', "invalid_catalog")
    validate(b'{broken', "invalid_catalog")
    validate(b'[1,[]]', "invalid_catalog")
    validate(b"[" * 17 + b"]" * 17, "too_deep")
    validate(b" " * (512 * 1024 + 1), "limit_exceeded")
    validate({**document, "registry_version": 2}, "unsupported_registry_version")
    validate({**document, "entries": [first] * 65}, "limit_exceeded")
    validate({**document, "entries": [first, first]}, "duplicate_entry")
    changed = deepcopy(second)
    changed["descriptor"]["application_id"] = "other"
    validate({**document, "entries": [first, changed]}, "version_conflict")
    for field in ("conformance_verified", "trusted", "production_authorized", "static_registration"):
        validate({**document, "entries": [{**first, field: True}]}, "invalid_catalog")
    for key in ("../secrets.txt", "/tmp/file.txt", "https://example.invalid/file.json", "draft.zip", "src//a.rs"):
        validate({**document, "entries": [{**first, "artifacts": [{**first["artifacts"][0], "path": key}]}]}, "invalid_inventory")
    changed = deepcopy(first)
    changed["artifacts"][0]["sha256"] = "bad"
    validate({**document, "entries": [changed]}, "invalid_inventory")
    del changed["artifacts"][0]["sha256"]
    validate({**document, "entries": [changed]}, "invalid_catalog")
    for field, value, error in (("adapter_id", "git", "reserved_namespace"),
                                ("sdk_version", 2, "unsupported_schema_version"),
                                ("documentation", ["https://example.invalid/manual"], "invalid_metadata")):
        changed = deepcopy(first)
        changed["descriptor"][field] = value
        validate({**document, "entries": [changed]}, {"invalid_descriptor": error})
    changed = deepcopy(first)
    changed["descriptor"]["platforms"] = [{"os": "windows", "arch": "aarch64"}]
    changed["descriptor"]["protocol"]["versions"] = ["99"]
    catalog.write_bytes(encode({**document, "entries": [changed]}))
    row = registry(binary, "list", "--catalog", catalog)["entries"][0]
    assert not row["host_platform_matches"] and not row["protocol_compatible"]
    print("Untrusted identity, version, schema, path, content and authority boundaries passed")


def canonical(binary, root):
    def generate(*args):
        return run([binary, "generate", *args, "--json"], env=NATIVE_ENV).stdout

    evidence = ROOT / "examples/analysis/git.evidence.json"
    result = ROOT / "examples/analysis/git.result.json"
    plan = root / "git-plan.json"
    plan.write_bytes(encode(json.loads(generate("review", "--input", result, "--evidence", evidence))["plan"]))
    recipe = ROOT / "recipes/git-count-v1.json"
    bundle = root / "git-bundle.json"
    original = generate("emit", "--plan", plan, "--recipe", recipe)
    bundle.write_bytes(original)
    assert registry(binary, "verify", "--input", bundle, code=2)["error"] == "invalid_arguments"
    args = ("verify", "--input", bundle, "--plan", plan, "--recipe", recipe)
    verified = registry(binary, *args)
    assert verified["canonical_verified"] and verified["adapter_id"] == "git-cli" and verified["version"] == "1.0.0"
    assert verified["bundle_sha256"] == sha256(original).hexdigest()
    assert registry(binary, *args[:-2], code=2)["error"] == {"invalid_bundle": "invalid_artifact"}
    bundle.write_bytes(original.replace(b'"production_authorized":false', b'"production_authorized":true', 1))
    assert registry(binary, *args, code=2)["error"] == {"invalid_bundle": "invalid_artifact"}
    bundle.write_bytes(original)
    alias = root / "alias.json"
    alias.symlink_to(plan)
    assert registry(binary, "verify", "--input", bundle, "--plan", alias, "--recipe", recipe, code=2)["error"] == "unsafe_input"
    host = run([binary, "request", "--json"], input_bytes=encode(
        {"protocol_version": 1, "capability": "registry.list", "arguments": {}}), env=NATIVE_ENV, code=2)
    assert json.loads(host.stdout)["error"]["code"] == "unknown_capability"
    for operation in ("install", "activate", "execute", "register"):
        assert registry(binary, operation, code=2)["error"] == "invalid_arguments"
    print("Canonical verification reused the generator. Production activation attempts were rejected.")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, default=ROOT / "target/release/rangkern")
    binary = parser.parse_args().binary.resolve(strict=True)
    with tempfile.TemporaryDirectory(prefix="rangkern-registry-") as temporary:
        root = Path(temporary).resolve()
        builtin(binary, root)
        local(binary, root)
        canonical(binary, root)


if __name__ == "__main__":
    main()
