use std::{
    fs::{self, DirBuilder},
    hint::black_box,
    os::unix::fs::{DirBuilderExt, PermissionsExt, symlink},
    path::{Path, PathBuf},
    process,
    sync::atomic::{AtomicUsize, Ordering},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use serde_json::{Value, json};

use super::*;

pub(crate) const MANIFEST: &[u8] =
    include_bytes!("../../../../../../examples/adapters/echo/adapter.json");

pub(crate) struct TempRoot(pub PathBuf);

impl TempRoot {
    pub(crate) fn create() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let sequence = NEXT.fetch_add(1, Ordering::Relaxed);
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let directory = std::env::temp_dir()
            .canonicalize()
            .unwrap()
            .join(format!("af-policy-{}-{nonce}-{sequence}", process::id()));
        DirBuilder::new().mode(0o700).create(&directory).unwrap();
        Self(directory)
    }
}

impl Drop for TempRoot {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

pub(crate) fn policy_data(manifest: &[u8], artifact: &Path) -> Value {
    let digest = Sha256::digest(fs::read(artifact).unwrap());
    json!({
        "schema_version": 1, "adapter_id":"example", "adapter_version":"1.0.0",
        "manifest_sha256": format!("{:x}", Sha256::digest(manifest)),
        "artifact": "approved", "executable_sha256": format!("{digest:x}"),
        "grants": [{
            "capability":"example.echo", "permissions":[],
            "limits":{"timeout_ms":2000,"stdin_bytes":8192,"stdout_bytes":1024,"stderr_bytes":512},
            "require_os_sandbox":false
        }]
    })
}

pub(crate) fn parse(value: &Value) -> Policy {
    Policy::parse(&serde_json::to_vec(value).unwrap()).unwrap()
}

pub(crate) fn request(capability: &str) -> RequestPolicy<'_> {
    RequestPolicy {
        protocol_version: 1,
        capability,
        permissions: &[],
        limits: None,
    }
}

fn synthetic_artifact(file: &Path) {
    let cpu = if std::env::consts::ARCH == "x86_64" {
        0x0100_0007u32
    } else {
        0x0100_000cu32
    };
    let mut bytes = [0; 48];
    bytes[..4].copy_from_slice(&0xfeed_facfu32.to_le_bytes());
    bytes[4..8].copy_from_slice(&cpu.to_le_bytes());
    bytes[12..16].copy_from_slice(&2u32.to_le_bytes());
    fs::write(file, bytes).unwrap();
    fs::set_permissions(file, fs::Permissions::from_mode(0o700)).unwrap();
}

fn check(
    root: &TempRoot,
    manifest: &[u8],
    policy: &Policy,
    request: RequestPolicy<'_>,
) -> Decision {
    authorize(manifest, Ok(Some(policy)), &root.0, &request).0
}

#[test]
fn denies_missing_invalid_and_unregistered_policies() {
    let root = TempRoot::create();
    let request = request("example.echo");
    let missing = authorize(MANIFEST, Ok(None), &root.0, &request).0;
    assert_eq!(missing.code, DecisionCode::MissingPolicy);
    assert!(missing.valid && missing.compatible && !missing.trusted && !missing.executable);
    let malformed = Policy::parse(b"{");
    assert_eq!(malformed.as_ref().err(), Some(&DecisionCode::InvalidPolicy));
    assert_eq!(
        authorize(
            MANIFEST,
            malformed.as_ref().map(Some).map_err(|code| *code),
            &root.0,
            &request
        )
        .0
        .code,
        DecisionCode::InvalidPolicy
    );
    let path = root.0.join("approved");
    synthetic_artifact(&path);
    let mut data = policy_data(MANIFEST, &path);
    data["adapter_version"] = json!("2.0.0");
    assert_eq!(
        check(&root, MANIFEST, &parse(&data), request).code,
        DecisionCode::IdentityMismatch
    );
}

#[test]
fn rejects_unknown_permissions_wildcard_duplicate_and_traversal() {
    let root = TempRoot::create();
    let path = root.0.join("approved");
    synthetic_artifact(&path);
    let valid = policy_data(MANIFEST, &path);
    for permission in ["network.*", "shell", "*"] {
        let mut policy = valid.clone();
        policy["grants"][0]["permissions"] = json!([permission]);
        assert_eq!(
            Policy::parse(&serde_json::to_vec(&policy).unwrap()).err(),
            Some(DecisionCode::InvalidPolicy)
        );
    }
    let mut wildcard = valid.clone();
    wildcard["grants"][0]["capability"] = json!("example.*");
    assert_eq!(
        Policy::parse(&serde_json::to_vec(&wildcard).unwrap()).err(),
        Some(DecisionCode::InvalidPolicy)
    );
    for path in [
        "../approved",
        "./approved",
        "/approved",
        "sub//approved",
        "sub/../approved",
    ] {
        let mut policy = valid.clone();
        policy["artifact"] = json!(path);
        assert_eq!(
            Policy::parse(&serde_json::to_vec(&policy).unwrap()).err(),
            Some(DecisionCode::InvalidPolicy)
        );
    }
    let duplicate = serde_json::to_string(&valid).unwrap().replace(
        "\"schema_version\":1",
        "\"schema_version\":1,\"schema_version\":1",
    );
    assert_eq!(
        Policy::parse(duplicate.as_bytes()).err(),
        Some(DecisionCode::InvalidPolicy)
    );
}

#[test]
fn binds_exact_manifest_bytes_and_executable_digest() {
    let root = TempRoot::create();
    let path = root.0.join("approved");
    synthetic_artifact(&path);
    let data = policy_data(MANIFEST, &path);
    let policy = parse(&data);
    let mut manifest = MANIFEST.to_vec();
    manifest.push(b' ');
    assert_eq!(
        check(&root, &manifest, &policy, request("example.echo")).code,
        DecisionCode::ManifestHashMismatch
    );
    let mut bytes = fs::read(&path).unwrap();
    *bytes.last_mut().unwrap() = 42;
    fs::write(&path, bytes).unwrap();
    assert_eq!(
        check(&root, MANIFEST, &policy, request("example.echo")).code,
        DecisionCode::ArtifactHashMismatch
    );
}

#[test]
fn rejects_final_and_parent_symlinks_directories_and_scripts() {
    let root = TempRoot::create();
    let actual = root.0.join("native");
    synthetic_artifact(&actual);
    let data = policy_data(MANIFEST, &actual);
    let selected = root.0.join("approved");
    symlink(&actual, &selected).unwrap();
    assert_eq!(
        check(&root, MANIFEST, &parse(&data), request("example.echo")).code,
        DecisionCode::UnsafeArtifact
    );
    fs::remove_file(&selected).unwrap();
    fs::create_dir(&selected).unwrap();
    assert_eq!(
        check(&root, MANIFEST, &parse(&data), request("example.echo")).code,
        DecisionCode::UnsafeArtifact
    );
    let parent = root.0.join("prefix");
    symlink(&selected, &parent).unwrap();
    let mut nested = data.clone();
    nested["artifact"] = json!("prefix/native");
    assert_eq!(
        check(&root, MANIFEST, &parse(&nested), request("example.echo")).code,
        DecisionCode::UnsafeArtifact
    );
    fs::remove_dir(&selected).unwrap();
    fs::write(&selected, [b'#'; 48]).unwrap();
    fs::set_permissions(&selected, fs::Permissions::from_mode(0o700)).unwrap();
    assert_eq!(
        check(&root, MANIFEST, &parse(&data), request("example.echo")).code,
        DecisionCode::UnsupportedArtifact
    );
}

#[test]
fn detects_replacement_even_with_identical_content_between_checks() {
    let root = TempRoot::create();
    let path = root.0.join("approved");
    synthetic_artifact(&path);
    let policy = parse(&policy_data(MANIFEST, &path));
    let (_, approval) = authorize(
        MANIFEST,
        Ok(Some(&policy)),
        &root.0,
        &request("example.echo"),
    );
    let (_, approval) = approval.unwrap();
    let replacement = root.0.join("replacement");
    synthetic_artifact(&replacement);
    fs::rename(replacement, path).unwrap();
    assert_eq!(
        approval.artifact.recheck(),
        Err(DecisionCode::ArtifactChanged)
    );
}

#[test]
fn capability_permissions_limits_and_isolation_fail_closed() {
    let root = TempRoot::create();
    let path = root.0.join("approved");
    synthetic_artifact(&path);
    let base = policy_data(MANIFEST, &path);
    let policy = parse(&base);
    assert_eq!(
        check(&root, MANIFEST, &policy, request("example.info")).code,
        DecisionCode::UnauthorizedCapability
    );
    let mut extra = request("example.echo");
    extra.permissions = &[Permission::NetworkAccess];
    assert_eq!(
        check(&root, MANIFEST, &policy, extra).code,
        DecisionCode::UndeclaredPermission
    );
    let mut excessive = request("example.echo");
    excessive.limits = Some(ResourceLimits {
        timeout_ms: 2000,
        stdin_bytes: 8192,
        stdout_bytes: 1025,
        stderr_bytes: 512,
    });
    assert_eq!(
        check(&root, MANIFEST, &policy, excessive).code,
        DecisionCode::LimitsExceeded
    );

    let mut changed: Value = serde_json::from_slice(MANIFEST).unwrap();
    changed["required_permissions"] = json!(["network"]);
    let bytes = serde_json::to_vec(&changed).unwrap();
    let mut policy = policy_data(&bytes, &path);
    assert_eq!(
        check(&root, &bytes, &parse(&policy), request("example.echo")).code,
        DecisionCode::MissingPermission
    );
    policy["grants"][0]["permissions"] = json!(["network.access"]);
    let denied = check(&root, &bytes, &parse(&policy), request("example.echo"));
    assert_eq!(denied.code, DecisionCode::IsolationUnavailable);
    assert!(denied.trusted && denied.authorized && !denied.executable);
    let mut policy = base.clone();
    policy["grants"][0]["require_os_sandbox"] = json!(true);
    assert_eq!(
        check(&root, MANIFEST, &parse(&policy), request("example.echo")).code,
        DecisionCode::IsolationUnavailable
    );

    let approved = check(&root, MANIFEST, &parse(&base), request("example.echo"));
    assert_eq!(approved.code, DecisionCode::ApprovedFixture);
    let limits = approved.effective_limits.unwrap();
    assert_eq!(limits.timeout_ms, 2000);
    assert_eq!(limits.stdout_bytes, 1024);
}

pub(crate) fn measure(samples: usize, mut call: impl FnMut()) -> (Duration, Duration) {
    for _ in 0..5 {
        call();
    }
    let mut timings: Vec<_> = (0..samples)
        .map(|_| {
            let start = Instant::now();
            call();
            start.elapsed()
        })
        .collect();
    timings.sort_unstable();
    (
        (timings[(samples - 1) / 2] + timings[samples / 2]) / 2,
        timings[(samples * 95).div_ceil(100) - 1],
    )
}

#[test]
#[ignore = "opt-in release policy and executable integrity benchmark"]
fn benchmark_security_components() {
    let fixture = crate::adapter::transport::tests::fixture();
    let root = fixture.parent().unwrap().canonicalize().unwrap();
    let name = fixture.file_name().unwrap().to_str().unwrap();
    let bytes = fs::read(fixture).unwrap();
    let digest: [u8; 32] = Sha256::digest(&bytes).into();
    let policy = parse(&policy_data(MANIFEST, fixture));
    let request = request("example.echo");
    let evaluate = measure(1000, || {
        black_box(
            evaluate_grant(
                black_box(&policy.document.grants[0]),
                &[],
                ResourceLimits::default(),
                black_box(&request),
            )
            .unwrap(),
        );
    });
    let sha = measure(50, || {
        black_box(Sha256::digest(black_box(&bytes)));
    });
    let integrity = measure(50, || {
        black_box(artifact::verify(&root, name, digest).unwrap());
    });
    println!(
        "policy evaluation median/p95: {:?} / {:?}",
        evaluate.0, evaluate.1
    );
    println!("SHA-256 bytes only median/p95: {:?} / {:?}", sha.0, sha.1);
    println!(
        "artifact verification median/p95: {:?} / {:?}",
        integrity.0, integrity.1
    );
}
