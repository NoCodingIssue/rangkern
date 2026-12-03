# Developing an integration draft

Start with evidence you reviewed for a specific application version. Capture an excerpt as local data, choose the SDK profile, and write a capability candidate linked to that evidence. Use a validated SDK descriptor to declare typed records, behavior, permission categories, isolation controls and budgets. Leave unknown operations as candidates until someone can justify their behavior and schema. [Generator specification](GENERATOR_SPEC.md)

## Complete example

The synthetic Stocktool fixture contains a documented `count-items` command and an SDK descriptor with the corresponding `stocktool.count-items` operation. The optional `zone` input uses a closed enum and the result is an integer count. Filesystem read permission and filesystem isolation are declared deployment requirements. [Authored fixture](../examples/generator/stocktool.json)

```sh
cargo build --release --workspace
rangkern=./target/release/rangkern
fixture=examples/generator/stocktool.json

"$rangkern" generate analyze --input "$fixture" --json
"$rangkern" generate plan --input "$fixture" --json
"$rangkern" generate emit --plan "$fixture" --json
```

Analysis links the operation to `help` and `sdk-descriptor`. The plan records a declared read-only operation with an unimplemented handler and lists ten artifact paths. The emit response carries each file as a JSON string. `mcp-tools.json` contains the draft `rangkern_stocktool_count_items`; `connector/mod.rs` returns `not_implemented` for it. The bundle also contains the SDK and IR, CLI definition, conformance requirements, draft skill, README, review report and inventory.

To inspect a saved response, use a fresh, private scratch directory selected by the launcher. This shell redirection captures one JSON report and leaves the member files as data.

```sh
scratch=$(mktemp -d)
"$rangkern" generate emit --plan "$fixture" --json > "$scratch/bundle.json"
python3 -m json.tool "$scratch/bundle.json"
```

For an authenticated IPC example with both scaffold languages, use `examples/generator/document.json`. To bind the earlier v1 plan explicitly, run:

```sh
"$rangkern" generate emit --plan sdk/examples/document.plan.json \
  --descriptor sdk/examples/document.json --json
```

## Agent-assisted review

Codex, Claude Code, Hermes or another agent can read documentation you explicitly provide, identify the API, version and operation evidence, and propose v2 records. Ask it to state which claims come from documentation and which permissions or behavior remain unresolved. Review the cited excerpts, then run analysis and generation locally. Compare the generated CLI and MCP schemas with the SDK records, inspect the source and review report, and ask a separate reviewer to check identity, authorization and resource requirements. Correct the authored plan and regenerate. These are manual client-independent steps. Rangkern does not invoke a model or register generated tools. [Conformance](CONFORMANCE.md) · [Threat model](THREAT_MODEL.md)

Use `generate prepare` to provide an evidence packet and `generate review` to validate analysis result v1. Pass the review's authored v2 plan to `emit` when it reports `draft_plan_ready`. [Real-world walkthrough](AI_AGENT_WORKFLOW.md)

## Evidence to a functional bundle

Use the reviewed Git evidence and result from Phase 6C. The recipe is selected separately from the plan and supplies a versioned contract for a test-only binding.

```sh
scratch=$(mktemp -d)
bin=./target/release/rangkern
recipe=recipes/git-count-v1.json
"$bin" generate prepare --input examples/analysis/git.evidence.json --json > "$scratch/packet.json"
"$bin" generate review --input examples/analysis/git.result.json \
  --evidence examples/analysis/git.evidence.json --json > "$scratch/review.json"
python3 -B -c 'import json,sys; r=json.load(open(sys.argv[1])); assert r["status"]=="draft_plan_ready"; print(json.dumps(r["plan"]))' \
  "$scratch/review.json" > "$scratch/plan.json"
"$bin" generate plan --input "$scratch/plan.json" --recipe "$recipe" --json
"$bin" generate emit --plan "$scratch/plan.json" --recipe "$recipe" --json > "$scratch/bundle.json"
"$bin" generate verify --input "$scratch/bundle.json" --plan "$scratch/plan.json" --recipe "$recipe" --json
python3 -B tests/verify_functional.py
```

The last command uses its own pinned inputs and disposable scopes. It verifies and compiles two exact generated modules and executes only the approved fixture operations. It takes no bundle, command or endpoint from the caller. The SQLite source plan defaults to a Python scaffold. The fixture explicitly selects Rust when converting that reviewed plan for the CLI recipe. Generated function availability, conformance and deployment authorization are separate states. [Recipe specification](RECIPE_SPEC.md) · [Functional connector contract](FUNCTIONAL_CONNECTOR_SPEC.md)

## Evidence to production native pilot

Regenerate and verify the exact reviewed artifact in a private output directory. The native recipe and its evidence use the authored SDK namespace `gitnative`. The reviewed registration maps it to production `git.index.count`.

```sh
cargo build --release --workspace
bin=./target/release/rangkern
scratch=$(mktemp -d)
evidence=examples/analysis/native-index.evidence.json
analysis=examples/analysis/native-index.result.json
recipe=recipes/native-index-count-v1.json
"$bin" generate prepare --input "$evidence" --json > "$scratch/native.packet.json"
"$bin" generate review --input "$analysis" --evidence "$evidence" --json > "$scratch/native.review.json"
python3 -B -c 'import json,sys; r=json.load(open(sys.argv[1])); assert r["status"]=="draft_plan_ready"; print(json.dumps(r["plan"]))' \
  "$scratch/native.review.json" > "$scratch/native.plan.json"
"$bin" generate plan --input "$scratch/native.plan.json" --recipe "$recipe" --json
"$bin" generate emit --plan "$scratch/native.plan.json" --recipe "$recipe" --json > "$scratch/native.bundle.json"
"$bin" generate verify --input "$scratch/native.bundle.json" --plan "$scratch/native.plan.json" --recipe "$recipe" --json
python3 -B -c 'import json,sys; b=json.load(open(sys.argv[1])); sys.stdout.write(next(f["content"] for f in b["files"] if f["path"]=="connector/mod.rs"))' \
  "$scratch/native.bundle.json" > "$scratch/native.connector.rs"
cmp "$scratch/native.connector.rs" crates/rangkern-core/src/registered/git_index_count.rs
python3 -B tests/verify_native_pilot.py --build-guard --codex
```

The checked-in module, its digest inventory, and the explicit registry entries are the reviewed registration. Adding an operation requires source review of the emitted module, its callback and the exposure changes, and ordinary compilation through the workspace. The harness tests the compiled path with temporary repositories only. It compares staged records independently and exercises the production CLI, both MCP revisions and isolated Codex routing.

A launcher can use `rangkern git index-count --workspace . --json` in a supported checkout or `rangkern mcp serve --workspace /absolute/repository` for a persistent session. Call `rangkern_git_index_count` with an explicit empty object. The SQLite fixture remains a complete test-only example, including recipe generation and real application conformance, while external execution remains blocked. [Lifecycle checklist](INTEGRATION_LIFECYCLE.md) · [Blocked profiles](PRODUCTION_ACTIVATION.md)
