# Local Developer Preview release checklist

1. Verify the reviewed source, active namespace, compatibility constants, Cargo lockfile, and approved logo.
2. Review source boundaries, dependency notices, and repository history for release blockers. Record external consent and production activation gates independently.
3. Run the locked workspace QA sequence and the independent fixtures. Evaluate supported platforms by what actually ran and record CI dispatch status.
4. Verify the reviewed source snapshot with a separate build directory and the locked dependency inventory offline.
5. Review the entire source distribution for private data, third-party excerpts, and unintended generated files. Verify its documentation and source-only release notes.
6. Confirm the public author identity and GitHub owner before creating history or publishing. The source-only prerelease has no custom uploads.

[Release scope](RELEASE_SCOPE.md) · [Phase 9 results](PHASE_9.md) · [Provenance](RELEASE_PROVENANCE.md)
