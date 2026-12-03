# Rangkern Developer Preview quickstart

Run from the source root after a [release build](INSTALLATION.md). On macOS and Linux, invoke the registered system operations:

```sh
rk=./target/release/rangkern
"$rk" --version
"$rk" doctor --json
"$rk" run system.echo --text 'Hello Rangkern' --json
"$rk" run system.info --json
```

On Windows PowerShell:

```powershell
$rk = ".\target\release\rangkern.exe"
& $rk --version
& $rk doctor --json
& $rk run system.echo --text "Hello Rangkern" --json
& $rk run system.info --json
```

The Git, MP4, scoped MCP, and local registry artifact examples below require Unix. On Windows, use unscoped `mcp serve` for the two system tools, `registry list --json` for bundled metadata, and the portable SDK and generator commands with PowerShell syntax. [Compatibility](COMPATIBILITY.md)

## Native Git and MP4

Set `repo` to a disposable repository or an explicitly selected ordinary SHA-1 workspace. Set `video` to the absolute physical path of a selected non-fragmented MP4 file. The verifier below creates temporary examples for both readers.

```sh
"$rk" git info --workspace "$repo" --json
"$rk" git index-count --workspace "$repo" --json
"$rk" media info --file "$video" --json
```

Git index count covers v2 records including merge stages. The MP4 report covers duration and track counts from container headers.

## Offline SDK, evidence, and registry

This synthetic example checks a sample SDK descriptor, prepares a bounded evidence packet, reviews a saved result, and turns its plan into a deterministic scaffold. Use Python 3 to transfer the plan into a disposable file.

```sh
demo=$(mktemp -d)
evidence=examples/preview/stocktool.evidence.json
result=examples/preview/stocktool.result.json
"$rk" sdk validate --descriptor sdk/examples/document.json --json
"$rk" generate prepare --input "$evidence" --json > "$demo/packet.json"
"$rk" generate review --input "$result" --evidence "$evidence" --json > "$demo/review.json"
python3 -IB -c 'import json,sys; print(json.dumps(json.load(sys.stdin)["plan"]))' \
  < "$demo/review.json" > "$demo/plan.json"
"$rk" generate emit --plan "$demo/plan.json" --json > "$demo/bundle.json"
"$rk" generate emit --plan "$demo/plan.json" --json > "$demo/repeat.json"
cmp "$demo/bundle.json" "$demo/repeat.json"
"$rk" generate verify --input "$demo/bundle.json" --plan "$demo/plan.json" --json
"$rk" registry list --json
"$rk" registry search --query document --json
"$rk" registry verify-artifact --id document --version 1.0.0 \
  --artifact sdk/examples/document.json --input sdk/examples/document.json --json
```

Expect `canonical_match: true` for the bundle and `digest_verified: true` for the descriptor. Both checks leave production authorization disabled. Registry entries may name additional artifacts available in the source checkout. The document descriptor in this example describes synthetic fixture metadata.

## Scoped MCP over stdio

Point a client at the absolute Rangkern executable path with `["mcp", "serve", "--workspace", "/absolute/path/to/repo"]` as arguments. Use `tools/list` after initialization, then call `rangkern_git_index_count` with `{}` arguments. For media, set `--media-file` instead using the absolute physical file path and call `rangkern_media_container_info` with `{}`. With neither option, only the two system tools are visible. Absolute paths identify launch-time scope and belong in the client configuration.

Run the smoke demo with project-owned fixtures. It checks both MCP revisions and response profiles, runs the offline examples, exercises production denials, and removes its temporary fixtures.

```sh
python3 -IB tests/verify_preview.py --binary "$rk"
```

On Windows PowerShell, the same verifier checks the portable features and fail-closed paths:

```powershell
python -IB tests/verify_preview.py --binary $rk
```
