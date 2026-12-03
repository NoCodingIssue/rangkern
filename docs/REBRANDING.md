# Rangkern identity and namespace migration

Rangkern was developed under the internal name AgentForge through Phase 8. Phase 8.5 updates the project in place and keeps the original commit history, Apache-2.0 license and attribution. The name combines Indonesian *rangka*, meaning framework or structure, and German *Kern*, meaning core.

| Component | Rangkern identity |
| --- | --- |
| Project and tagline | **Rangkern** · **The Core of Interoperability** |
| Design philosophy | Indonesian Foundation, German Engineering |
| Repository and CLI | `rangkern` |
| Cargo packages and import | `rangkern-core`, `rangkern-cli`, `rangkern_core` |
| MCP server and tool names | `rangkern` and `rangkern_…` |
| Mark | Open Monolith, with master, dark, light and monochrome SVGs |
| First release candidate | v0.1.0 Developer Preview |

The Open Monolith mark and The Core of Interoperability tagline supersede the original project identity. [Brand guidelines](../assets/branding/BRAND_GUIDELINES.md)

## Preliminary collision review

On 1 December 2026, GitHub repository and user/login searches returned zero indexed results for the exact project name. The exact GitHub account lookup returned HTTP 404. Targeted public web searches found no software project or developer framework under the exact spelling. These observations cover the public results available at the time. [GitHub repository query](https://api.github.com/search/repositories?q=rangkern+in%3Aname) · [GitHub user and organization query](https://api.github.com/search/users?q=rangkern+in%3Alogin) · [Exact account lookup](https://api.github.com/users/rangkern)

The crates.io API returned HTTP 404 for `rangkern`, `rangkern-core` and `rangkern-cli`. Workspace publication remains disabled. [rangkern](https://crates.io/api/v1/crates/rangkern) · [rangkern-core](https://crates.io/api/v1/crates/rangkern-core) · [rangkern-cli](https://crates.io/api/v1/crates/rangkern-cli)

Indexed exact-name searches against the public WIPO, USPTO, TMview and Indonesian PDKI resources yielded no confirmed match. Coverage of the interactive databases, similar marks, legal availability and visual clearance for Open Monolith remain unverified. [WIPO Global Brand Database](https://branddb.wipo.int/) · [USPTO Trademark Search](https://tmsearch.uspto.gov/) · [TMview](https://www.tmdn.org/tmview/) · [PDKI](https://pdki-indonesia.dgip.go.id/)

## Compatibility and artifact versions

- Update launchers to call `rangkern`, change Rust imports and path dependencies, and rediscover tools in the same MCP scopes. The prerelease CLI and MCP names have one canonical spelling and no legacy aliases. The default, workspace and media catalogs still contain two, six and three tools respectively. Application capability IDs such as `git.index.count` and `media.container.info` retain their original spelling. Host JSON remains v1, and both MCP revisions and result profiles keep their existing contracts.
- SDK, analysis, plan, recipe and registry input schema versions stay unchanged. The SDK reserves both the current project namespace and the previous namespace to prevent shadowing. Review preserves the original `AgentForge analysis packet v1` digest domain and exact embedded v1 result schema, including its original title. Four checked-in evidence and analysis pairs still produce byte-identical packets and reviews.
- Private fixture application-session v1 keeps `AgentForge application v1`, `agentforge.blender` and `agentforge.document` byte-for-byte. These are authenticated wire constants used by the experimental fixtures. They do not select any production handler. Existing scope and consent requirements still apply.
- Current emitted bundles use generator revisions **3** for scaffolds and **4** for functional recipes. The emitted bundle schema is still v1. New project-owned MCP and vendor-extension spellings, generated documentation and the revised artifact inventory are canonical for those revisions. Historical revisions 1 and 2 are verifiable using the corresponding historical generator with the original input and recipe. Regenerate current bundles from reviewed inputs. Renaming files or editing their digests does not establish canonical verification.
- The native index-count source was emitted twice from the saved evidence review, plan and native recipe. The only source differences from the Phase 8 emission are the banner and `MCP_TOOL` name. Both versions were verified with their own generator. The native build guard pins the new SHA-256 `c0373fcb310ca91301637b312f78b03a4ef1e278ec7924fe135c6ef3d1090659`. The historical development archive records the old pin `ed2620482a72af800ad35c2f05a23b5501e9c4b80c36171bbf52a18252b1368a` and source. The generated Blender timeline operation keeps its original bytes. The consent UI fixture changes its displayed name and Blender-local IDs, with its reviewed inventory updated after checking the previous and current bytes. All 11 registry artifact digests and sizes matched across the rename. Later public fixture provenance records the reviewed Git and SQLite updates. [Source distribution provenance](RELEASE_PROVENANCE.md#evidence-and-generated-source)
- The Git and SQLite fixture build pins were updated after reproducing the old pins and confirming the native Rust fixture sources differ only in their generated brand banner. The fixture runners still compile only the reviewed and pinned source. Retained benchmark results preserve their recorded values. Historical migration verification uses the original executable and MCP prefix.

See the [historical release verification](PHASE_9.md#qa-and-demonstrations) for public QA scope.
