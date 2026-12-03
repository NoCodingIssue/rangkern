use std::{ffi::OsStr, hint::black_box, path::PathBuf};

use crate::adapter::security::local::tests::{
    MANIFEST, TempRoot, measure, parse, policy_data, request,
};

use super::*;
use crate::adapter::transport::{Value, tests::fixture};

fn echo() -> Fields {
    Fields(
        [("text".into(), Value::String("Hello Rangkern".into()))]
            .into_iter()
            .collect(),
    )
}

fn setup() -> (TempRoot, PathBuf, Policy) {
    let directory = TempRoot::create();
    let artifact = fixture();
    let root = artifact.parent().unwrap().canonicalize().unwrap();
    let mut data = policy_data(MANIFEST, artifact);
    data["artifact"] = artifact.file_name().unwrap().to_str().unwrap().into();
    let policy = parse(&data);
    (directory, root, policy)
}

fn invocation<'a>(
    root: &'a Path,
    directory: &'a Path,
    policy: Option<&'a Policy>,
    fields: &'a Fields,
    args: &'a [&'a OsStr],
) -> Invocation<'a> {
    Invocation {
        manifest_bytes: MANIFEST,
        policy: Ok(policy),
        root,
        directory,
        request: request("example.echo"),
        request_id: "req-1",
        arguments: fields,
        fixture_args: args,
    }
}

#[test]
fn secured_fixture_spawns_only_after_authorization_and_audits_without_payloads() {
    let (directory, root, policy) = setup();
    let fields = echo();
    let args = [OsStr::new("mark-start")];
    let marker = directory.0.join("phase3-fixture-started");
    let (decision, outcome) = run(invocation(&root, &directory.0, None, &fields, &args));
    assert_eq!(decision.code, DecisionCode::MissingPolicy);
    assert!(outcome.is_none() && !marker.exists());

    let mut denied = invocation(&root, &directory.0, Some(&policy), &fields, &args);
    denied.request.capability = "example.info";
    let (decision, outcome) = run(denied);
    assert_eq!(decision.code, DecisionCode::UnauthorizedCapability);
    assert!(outcome.is_none() && !marker.exists());

    let mut bad_protocol = invocation(&root, &directory.0, Some(&policy), &fields, &args);
    bad_protocol.request.protocol_version = 99;
    let (decision, outcome) = run(bad_protocol);
    assert_eq!(decision.code, DecisionCode::Incompatible);
    assert!(outcome.is_none() && !marker.exists());

    let (decision, outcome) = run(invocation(
        &root,
        &directory.0,
        Some(&policy),
        &fields,
        &args,
    ));
    assert_eq!(
        decision.code,
        DecisionCode::Completed,
        "{:?}",
        outcome.as_ref().and_then(|result| result.as_ref().err())
    );
    assert!(decision.trusted && decision.authorized && decision.executable);
    let reply = outcome.unwrap().unwrap();
    assert_eq!(
        reply.response.result.unwrap().0["text"],
        Value::String("Hello Rangkern".into())
    );
    assert!(marker.exists());
    let audit = serde_json::to_string(&decision).unwrap();
    assert!(audit.contains("example.echo") && !audit.contains("Hello Rangkern"));
    assert!(!audit.contains(directory.0.to_str().unwrap()) && !audit.contains("req-1"));
}

#[test]
fn distinguishes_malformed_reply_and_application_error_in_audit() {
    let (directory, root, policy) = setup();
    let fields = echo();
    let (decision, outcome) = run(invocation(
        &root,
        &directory.0,
        Some(&policy),
        &fields,
        &[OsStr::new("malformed")],
    ));
    assert_eq!(decision.code, DecisionCode::ExecutionFailed);
    assert!(matches!(
        outcome,
        Some(Err(TransportError::InvalidResponse))
    ));
    let (decision, outcome) = run(invocation(
        &root,
        &directory.0,
        Some(&policy),
        &fields,
        &[OsStr::new("adapter-error")],
    ));
    assert_eq!(decision.code, DecisionCode::AdapterError);
    assert_eq!(outcome.unwrap().unwrap().response.status, Status::Error);
}

#[test]
#[ignore = "opt-in release secured reference round-trip benchmark"]
fn benchmark_secured_adapter() {
    let (directory, root, policy) = setup();
    let fields = echo();
    let path = root.join(fixture().file_name().unwrap());
    let args = [OsStr::new("")];
    let manifest = crate::adapter::Manifest::parse(MANIFEST).unwrap();
    // Match the policy limits in the baseline so both paths use the same wire payload.
    let (_, approval) = authorize(MANIFEST, Ok(Some(&policy)), &root, &request("example.echo"));
    let (_, approval) = approval.unwrap();
    let mut comparable = serde_json::to_value(manifest).unwrap();
    comparable["resource_limits"] = serde_json::to_value(approval.limits).unwrap();
    let manifest =
        crate::adapter::Manifest::parse(&serde_json::to_vec(&comparable).unwrap()).unwrap();
    let bare = measure(50, || {
        black_box(
            exchange(
                Some(TrustedFixture {
                    executable: &path,
                    directory: &directory.0,
                    args: &args,
                    _seal: FixtureSeal::Reviewed,
                    approval: None,
                }),
                &manifest,
                1,
                "req-1",
                "example.echo",
                &fields,
            )
            .unwrap(),
        );
    });
    let secured = measure(50, || {
        let (decision, outcome) = run(invocation(
            &root,
            &directory.0,
            Some(&policy),
            &fields,
            &args,
        ));
        assert_eq!(
            decision.code,
            DecisionCode::Completed,
            "{:?}",
            outcome.as_ref().and_then(|result| result.as_ref().err())
        );
        black_box(outcome.unwrap().unwrap());
    });
    println!("baseline wire median/p95: {:?} / {:?}", bare.0, bare.1);
    println!(
        "secured round trip median/p95: {:?} / {:?}",
        secured.0, secured.1
    );
    println!(
        "security median delta: {:.3} ms",
        (secured.0.as_secs_f64() - bare.0.as_secs_f64()) * 1000.0
    );
}

#[test]
fn applies_trusted_stdout_limit_to_actual_subprocess_response() {
    let (directory, root, policy) = setup();
    let fields = Fields(
        [("text".into(), Value::String("x".repeat(2000)))]
            .into_iter()
            .collect(),
    );
    let (decision, outcome) = run(invocation(&root, &directory.0, Some(&policy), &fields, &[]));
    assert_eq!(decision.code, DecisionCode::ExecutionFailed);
    assert_eq!(decision.effective_limits.unwrap().stdout_bytes, 1024);
    assert!(matches!(
        outcome,
        Some(Err(TransportError::OversizedResponse))
    ));
}
