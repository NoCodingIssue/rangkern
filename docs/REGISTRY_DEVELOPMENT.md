# Developing with the offline registry

Start with bundled metadata, or produce an explicit local catalog using the SDK descriptor already checked by `sdk validate`. Keep `claims` reviewable. Store only relative logical artifact labels, exact byte counts and lowercase SHA-256 digests. The registry never follows catalog labels. Review individual artifacts by selecting each local input explicitly. [Descriptor and catalog formats](REGISTRY_SPEC.md)

```sh
rangkern registry list --json
rangkern registry search --query media --json
rangkern registry describe --id git-cli --version 1.0.0 --json
rangkern registry validate --input registry/bundled-v1.json --json
rangkern registry verify-artifact --id git-cli --version 1.0.0 --artifact recipes/git-count-v1.json --input recipes/git-count-v1.json --json
```

For a locally regenerated functional bundle, retain the inline plan and selected reviewed recipe with the saved output. In this example, `plan.json` is the inline plan from `generate review` for the Git CLI example. The launcher chooses where to redirect output. Canonical verification uses the same deterministic generator and makes no writes.

```sh
rangkern generate emit --plan plan.json --recipe recipes/git-count-v1.json --json > bundle.json
rangkern registry verify --input bundle.json --plan plan.json --recipe recipes/git-count-v1.json --json
```

If authoring a change to the bundled catalog, retain the explicit SDK metadata and refresh every affected inventory size and digest. The reviewed catalog currently uses the original SDK examples and descriptors from the saved Git and SQLite analyses. The independent release test compares those structures, recomputes all listed file digests, and compares native rows against actual scoped MCP discovery. A fixture conformance claim follows the reviewed sample and version. Loading a copy through `--catalog` does not confer that reviewed status. [Bundled catalog](../registry/bundled-v1.json) · [Conformance verification](CONFORMANCE.md#offline-registry)
