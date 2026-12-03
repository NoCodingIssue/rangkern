use rangkern_core::{
    ErrorCode, ErrorInfo, ExecutionStatus, MAX_TEXT_BYTES, capabilities, describe, dispatch_json,
};
use serde_json::{Value, json};

fn execute(request: Value) -> rangkern_core::ExecutionResponse {
    dispatch_json(request.to_string().as_bytes())
}

fn assert_rejected(response: rangkern_core::ExecutionResponse, code: ErrorCode) {
    assert_eq!(response.status, ExecutionStatus::Rejected);
    assert_eq!(response.error.map(|error| error.code), Some(code));
    assert!(response.stdout.is_empty() && response.stderr.is_empty());
    assert_eq!(response.exit_code, None);
}

#[test]
fn registry_order_and_contract_are_stable() {
    let ids: Vec<_> = capabilities()
        .iter()
        .map(|capability| capability.id)
        .collect();
    assert_eq!(ids, ["system.echo", "system.info"]);
    let echo = describe("system.echo").unwrap();
    assert_eq!(echo.version, 1);
    assert!(echo.read_only);
    assert_eq!(echo.arguments[0].name, "text");
    assert_eq!(echo.arguments[0].max_bytes, MAX_TEXT_BYTES);
    assert_eq!(
        describe("unknown").unwrap_err(),
        ErrorCode::UnknownCapability
    );
    assert_eq!(
        describe("/bin/sh").unwrap_err(),
        ErrorCode::InvalidCapability
    );
}

#[test]
fn echo_round_trips_metacharacters_and_control_bytes() {
    let text = "$HOME; | & > \n\t\0\"\\日本語";
    let response = execute(json!({
        "protocol_version": 1, "request_id": "task-42", "capability": "system.echo",
        "arguments": {"text": text}
    }));
    assert_eq!(response.status, ExecutionStatus::Succeeded);
    assert_eq!(response.request_id.as_deref(), Some("task-42"));
    assert_eq!(response.capability, Some("system.echo"));
    assert_eq!(response.stdout, text);
    assert!(!response.stdout_truncated);
    assert!(!response.stdout_invalid_utf8);
    let serialized = serde_json::to_value(response).unwrap();
    assert_eq!(serialized["stdout"], text);
    assert!(serialized["exit_code"].is_null());
    assert!(serialized["error"].is_null());
}

#[test]
fn empty_and_limited_capture_have_distinct_results() {
    for (cap, expected, truncated, invalid_utf8) in [
        (0, "", true, false),
        (1, "�", true, true),
        (3, "日", true, false),
        (4, "日x", false, false),
    ] {
        let response = execute(json!({
            "protocol_version": 1, "capability": "system.echo", "arguments": {"text": "日x"},
            "limits": {"stdout_bytes": cap, "stderr_bytes": 0}
        }));
        assert_eq!(response.status, ExecutionStatus::Succeeded);
        assert_eq!(response.stdout, expected);
        assert_eq!(response.stdout_truncated, truncated);
        assert_eq!(response.stdout_invalid_utf8, invalid_utf8);
        assert!(!response.stderr_truncated);
    }
}

#[test]
fn rejects_bad_versions_capabilities_and_request_ids() {
    for (version, capability, request_id, expected) in [
        (
            99,
            "system.info",
            "job",
            ErrorCode::UnsupportedProtocolVersion,
        ),
        (1, "system.unknown", "job", ErrorCode::UnknownCapability),
        (1, "/bin/sh", "job", ErrorCode::InvalidCapability),
        (
            1,
            "system.info",
            "private value",
            ErrorCode::InvalidRequestId,
        ),
    ] {
        let response = execute(json!({
            "protocol_version": version, "capability": capability, "request_id": request_id
        }));
        assert_eq!(response.capability, None);
        assert_eq!(
            response.request_id.as_deref(),
            (request_id == "job").then_some("job")
        );
        assert_rejected(response, expected);
    }
}

#[test]
fn rejects_argument_types_sizes_and_unexpected_fields() {
    for arguments in [
        json!({}),
        json!({"text": 12}),
        json!({"text": null}),
        json!({"text":"hi","extra":1}),
    ] {
        let response = execute(json!({
            "protocol_version": 1, "capability": "system.echo", "arguments": arguments
        }));
        assert_eq!(response.capability, Some("system.echo"));
        assert_rejected(response, ErrorCode::InvalidArguments);
    }

    let oversized = "x".repeat(MAX_TEXT_BYTES + 1);
    let response = execute(json!({
        "protocol_version": 1, "capability": "system.echo", "arguments": {"text": oversized}
    }));
    assert_rejected(response, ErrorCode::ArgumentsTooLarge);
    assert_rejected(
        execute(json!({
            "protocol_version": 1, "capability": "system.info", "arguments": {"text": ""}
        })),
        ErrorCode::InvalidArguments,
    );
}

#[test]
fn rejects_bad_limits_and_wire_format() {
    for limits in [
        json!({"timeout_ms":0}),
        json!({"timeout_ms":30_001}),
        json!({"stdout_bytes":262_145}),
        json!({"stderr_bytes":262_145}),
    ] {
        assert_rejected(
            execute(json!({"protocol_version":1,"capability":"system.info","limits":limits})),
            ErrorCode::InvalidLimits,
        );
    }
    for bytes in [
        &b"{"[..],
        br#"{"protocol_version":1,"capability":"system.echo","arguments":{"text":"a","text":"b"}}"#,
        br#"{"protocol_version":1,"capability":"system.info","arguments":[]}"#,
        br#"{"protocol_version":1,"capability":"system.info","limits":[]}"#,
        br#"[1,null,"system.info",{},{}]"#,
        br#"{"protocol_version":1,"capability":"system.info","unexpected":1}"#,
    ] {
        assert_rejected(dispatch_json(bytes), ErrorCode::InvalidRequest);
    }
    assert_rejected(
        dispatch_json(&vec![b' '; 128 * 1024 + 1]),
        ErrorCode::RequestTooLarge,
    );
}

#[test]
fn error_info_serializes_a_stable_category() {
    let error = serde_json::to_value(ErrorInfo::from(ErrorCode::ChildExit)).unwrap();
    assert_eq!(error["code"], "child_exit");
    assert!(error["message"].is_string());
}

#[test]
fn wire_size_boundary_and_invalid_utf8() {
    let mut request = br#"{"protocol_version":1,"capability":"system.info"}"#.to_vec();
    request.resize(128 * 1024, b' ');
    assert_eq!(dispatch_json(&request).status, ExecutionStatus::Succeeded);
    request.push(b' ');
    assert_rejected(dispatch_json(&request), ErrorCode::RequestTooLarge);
    assert_rejected(
        dispatch_json(b"{\"protocol_version\":1,\"capability\":\"\xff\"}"),
        ErrorCode::InvalidRequest,
    );
    assert_rejected(
        dispatch_json(br#"{"protocol_version":1,"capability":"system.info"} {}"#),
        ErrorCode::InvalidRequest,
    );
}
