# Portable agent-assisted workflow

Rangkern runs the evidence and review steps as ordinary local CLI commands. The source of reasoning can be a person or an existing client. Share only the packet selected for that client. The analyzer skill is a repository file and can be supplied manually. [Portable skill](../integrations/rangkern-analyzer/SKILL.md)

| Client | Manual workflow |
| --- | --- |
| Codex | Point the session at the repository skill and provide the selected packet path. Ask for analysis result v1 and run review against the original evidence. |
| Claude Code | Provide the skill as project context and identify the packet as untrusted source data. Save the requested result in a launcher-selected location. |
| Hermes | Supply the skill and selected packet as task context. Bring the structured result back to the local review command. |
| Generic agent or human | Use the response schema embedded in the packet and the SDK schema. Return a JSON file with citations, constraints and unresolved requirements. |

These recipes require no client configuration changes. The workflow harness uses saved analysis results and no model turns. It demonstrates file exchange and validation independently of any particular client.

## Git evidence to bundle on Monterey

The Git evidence records observations from Apple Git 2.37.1 in a repository created for the test. Three staged names yield three cached records and an untracked name is omitted. The NUL separators preserve an embedded newline, and the worktree and index remain byte-identical. The draft takes empty arguments and proposes one bounded `entry_count` field while keeping pathnames out of its result. Repository identity and supported layouts still require review. [Git evidence](../examples/analysis/git.evidence.json) · [Checked analysis result](../examples/analysis/git.result.json)

From the repository root after a release build, run:

```sh
scratch=$(mktemp -d)
bin=./target/release/rangkern
evidence=examples/analysis/git.evidence.json
"$bin" generate prepare --input "$evidence" --json > "$scratch/packet.json"
"$bin" generate review --input examples/analysis/git.result.json \
  --evidence "$evidence" --json > "$scratch/review.json"
python3 -B -c 'import json,sys; r=json.load(open(sys.argv[1])); assert r["status"]=="draft_plan_ready"; print(json.dumps(r["plan"]))' \
  "$scratch/review.json" > "$scratch/plan.json"
"$bin" generate emit --plan "$scratch/plan.json" --json > "$scratch/bundle.json"
```

Replace the checked result only after the agent returns analysis v1 for the exact packet. Use `needs_review` to request missing evidence or clarify behavior. If the original evidence or constraints change, prepare a new packet and review a new result. Retain the review when presenting the bundle because it carries the source coordinates and analysis-specific notes.

## SQLite evidence and independent checks

The SQLite 3.37.0 fixture observes `.databases` and read-only and default opens on disposable databases. The proposed output is one bounded `database_count` for a launcher-selected preexisting database. The design excludes arbitrary SQL, paths from the caller, connection changes, and returning raw CLI output. A future connector must control initialization, verify file identity and independently enforce the filesystem policy. [SQLite evidence](../examples/analysis/sqlite.evidence.json) · [Checked analysis result](../examples/analysis/sqlite.result.json)

```sh
python3 -B tests/verify_analysis.py
python3 -B tests/verify_analysis.py --local-oracles
```

The first command checks the saved fixtures against the release analyzer and emitter. The second independently reproduces the observed records with temporary Git repositories and SQLite databases on the verified Monterey tool versions. Git returned three NUL-delimited entries and SQLite returned one read-only database listing. The checked metadata files remained byte-identical. These checks are observations about installed tools and documented operations. The generated code still consists of inert scaffolds. [Conformance](CONFORMANCE.md)
