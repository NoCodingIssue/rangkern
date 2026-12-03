# Contributing

Rangkern is in feature freeze for the v0.1.0 Developer Preview. Focus on verified defects, reproducibility, and documentation. Keep the Rust core local-first and dependency-light. Preserve JSON stdout contracts and keep user data, credentials, paths, and raw arguments out of diagnostics. Use small project-owned fixtures.

From the source root, run the workspace checks and the independent preview verifier. Add `--offline` to locked Cargo commands when dependencies are cached.

```sh
cargo fmt --all -- --check
cargo check --workspace --locked
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
cargo build --release --workspace --locked
python3 -IB tests/verify_preview.py --binary target/release/rangkern
```

Keep generated native source in sync with its reviewed recipe, canonical output, and build pin. Keep historical generator revisions, compatibility IDs, and benchmark records intact. [Native generation and review](docs/NATIVE_BINDING_SPEC.md) · [Independent conformance](docs/CONFORMANCE.md) · [Security reporting](SECURITY.md)
