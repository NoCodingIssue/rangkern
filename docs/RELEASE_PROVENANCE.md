# Source distribution provenance

The v0.1.0 Developer Preview ships reviewed source, the Cargo lockfile, project fixtures, and documentation. It excludes Git object history, caches, and historical executables. Local runtime verification covers Intel macOS Monterey 12.7.6 with Rust and Cargo 1.100.1 and edition 2024. The tagged source also passed the five native GitHub Actions jobs. [Installation](INSTALLATION.md) · [Compatibility](COMPATIBILITY.md)

## Evidence and generated source

- Git fixture records come from disposable tests using Apple Git 2.37.1 (Apple Git-137.1). A staged index with three entries, a filename containing a line feed, and an untracked file verifies cached selection and NUL framing. A separate SHA-1 v2 fixture includes three merge stages for one path. Git and Rangkern both report seven index records across five paths. The tests check the original index bytes after inspection. The historical manpage belonged to upstream Git under GPLv2. This snapshot credits Git and uses independently recorded observations. [Apple import metadata](https://github.com/apple-oss-distributions/Git/blob/Git-137.1/Git.plist) · [Git v2.37.1 licensing](https://github.com/git/git/blob/v2.37.1/COPYING)
- SQLite fixture records come from tests against SQLite 3.37.0. The tests check one attached read-only database, unchanged database bytes and sidecars, and default and read-only behavior when the selected file is absent. The source snapshot uses independently recorded results in place of installed manpage text. SQLite remains an external test tool credited in the fixture and documentation. [SQLite licensing](https://sqlite.org/copyright.html)
- The saved fixture references use logical `observations/` labels. Run `python3 -B tests/verify_analysis.py --local-oracles` with the verified tool versions to compare the recorded facts against the disposable operations. This uses the production Rust CLI for evidence preparation and review and for the native count comparison.
- Three saved results bind the new evidence packet identities. Bundle plans and outputs are generated during verification. Generator revisions 3 and 4, recipe IDs, evidence labels, and production permissions remain stable. The registered native module regenerates byte-for-byte and retains its pin. Four artifact pins changed across the Git and SQLite catalog entries. The other seven artifact pins stayed byte-identical. [Generator workflow](GENERATOR_DEVELOPMENT.md) · [Registry integrity](REGISTRY_SECURITY.md)

## Licensing and attribution

Original code, documentation, project-authored observations and generated project source are covered by Apache-2.0. Independently supplied generator inputs can carry their own terms. The Open Monolith SVGs are the approved project-authored variants. Comparisons to Git, RTK, FFmpeg and CLI-Anything are credited in the historical benchmark reports. Blender and other application names describe compatibility or test fixtures. [License](../LICENSE) · [Notice](../NOTICE) · [Brand guidelines](../assets/branding/BRAND_GUIDELINES.md) · [Benchmark attribution](COMPARATIVE_BENCHMARKS.md)

`Cargo.lock` fixes 24 registry packages, including build and test dependencies. The source distribution contains dependency declarations. Crate sources and the Rust standard library are obtained separately by source builders and retain their original licensing. Any future binary distribution needs its dependency notices and the Rust toolchain's standard-library copyright inventory. [Rust licensing](https://github.com/rust-lang/rust/blob/master/COPYRIGHT)

The locked dependency licenses below were checked against the existing release inventory. The lockfile and license declarations remain unchanged. A formal SBOM was unavailable. The preparatory OSV check returned zero known advisories for these exact locked crate versions on 1 December 2026. [RustSec database](https://github.com/RustSec/advisory-db)

| Crate | Locked version | Declared license |
| --- | --- | --- |
| `block-buffer` | `0.10.4` | MIT OR Apache-2.0 |
| `cfg-if` | `1.0.5` | MIT OR Apache-2.0 |
| `cpufeatures` | `0.2.17` | MIT OR Apache-2.0 |
| `crypto-common` | `0.1.7` | MIT OR Apache-2.0 |
| `digest` | `0.10.7` | MIT OR Apache-2.0 |
| `generic-array` | `0.14.7` | MIT |
| `hmac` | `0.12.1` | MIT OR Apache-2.0 |
| `itoa` | `1.0.19` | MIT OR Apache-2.0 |
| `libc` | `0.2.191` | MIT OR Apache-2.0 |
| `memchr` | `2.8.3` | Unlicense OR MIT |
| `proc-macro2` | `1.0.107` | MIT OR Apache-2.0 |
| `quote` | `1.0.47` | MIT OR Apache-2.0 |
| `serde` | `1.0.229` | MIT OR Apache-2.0 |
| `serde_core` | `1.0.229` | MIT OR Apache-2.0 |
| `serde_derive` | `1.0.229` | MIT OR Apache-2.0 |
| `serde_json` | `1.0.154` | MIT OR Apache-2.0 |
| `sha1` | `0.10.7` | MIT OR Apache-2.0 |
| `sha2` | `0.10.9` | MIT OR Apache-2.0 |
| `subtle` | `2.6.1` | BSD-3-Clause |
| `syn` | `3.0.10` | MIT OR Apache-2.0 |
| `typenum` | `1.20.1` | MIT OR Apache-2.0 |
| `unicode-ident` | `1.0.27` | (MIT OR Apache-2.0) AND Unicode-3.0 |
| `version_check` | `0.9.5` | MIT/Apache-2.0 |
| `zmij` | `1.0.23` | MIT |

## Public fixture identities

| Fixture | Packet ID | Canonical functional bundle SHA-256 |
| --- | --- | --- |
| git | `7a095fa11e9b78edd8282329a4cea6446a46cb9b160b21e0a00fedbc34a99f6c` | `dd878ba77d315de50be8ae6eadb159a76f8bf9b7b7740ab8008833440314f8d7` |
| native-index | `c478d390faae543a889e08abf42f99bcf8f42edebd26e3a9b0c8618e9dad3c9d` | `904963adf88f0e26d2f3d7c2c4740a3ea57c502e03f10df6bb9ea26cf4cf254f` |
| sqlite | `ff10dcdd3c9d5c40d1826f2b4adbaa248d4f33d6ad0a493215db1998d7a60bfb` | `32cce81a2ef2ded0163b960262fe9d5cf65c749e35ec3beec880ca5502a0e762` |

The SQLite bundle uses the reviewed Rust recipe. The saved result still supports its authored scaffold language. Bundle digests cover canonical JSON including the final LF.
