use rangkern_core::adapter::sdk::{Descriptor, Issue, Report};
use serde_json::{Value, json};

const DOCUMENT: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../sdk/examples/document.json"
));
const BLENDER: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../sdk/examples/blender.json"
));

fn edit(path: &str, value: Value) -> Result<Descriptor, Issue> {
    let mut descriptor: Value = serde_json::from_slice(DOCUMENT).unwrap();
    *descriptor.pointer_mut(path).unwrap() = value;
    Descriptor::parse(&serde_json::to_vec(&descriptor).unwrap())
}

fn facts(r: Result<Descriptor, Issue>, describe: bool) -> Value {
    serde_json::to_value(Report::inspect(r, describe)).unwrap()
}

#[test]
fn reviewed_examples_are_discoverable_offline_without_granting_authority() {
    for (data, count) in [(DOCUMENT, 2), (BLENDER, 1)] {
        let projection = facts(Descriptor::parse(data), true);
        assert_eq!(projection["valid"], true);
        assert_eq!(projection["protocol_compatible"], true);
        assert_eq!(projection["capability_count"], count);
        assert_eq!(projection["profile_status"], "experimental");
        assert_eq!(
            projection["descriptor"],
            serde_json::from_slice::<Value>(data).unwrap()
        );
        for field in ["conformance_tested", "trusted", "authorized", "executable"] {
            assert_eq!(projection[field], false);
        }
    }
}

#[test]
fn matrix_recognizes_seven_integration_profiles_without_executable_authority() {
    for (profile, kind, revisions, status, compatible) in [
        ("native_in_process", "host", "1", "implemented", true),
        (
            "external_cli",
            "adapter_transport",
            "1",
            "declarative_only",
            true,
        ),
        (
            "authenticated_local_ipc",
            "application_session",
            "1",
            "experimental",
            true,
        ),
        (
            "application_api",
            "application_api",
            "1",
            "declarative_only",
            false,
        ),
        (
            "native_library",
            "native_abi",
            "1",
            "declarative_only",
            false,
        ),
        (
            "existing_mcp",
            "mcp",
            "2026-07-28",
            "declarative_only",
            true,
        ),
        ("gui_automation", "gui_provider", "1", "planned", false),
    ] {
        let mut descriptor: Value = serde_json::from_slice(DOCUMENT).unwrap();
        descriptor["profile"] = json!(profile);
        descriptor["protocol"] = json!({"kind":kind,"versions":[revisions]});
        if status != "experimental" {
            descriptor["session"] = json!({"mode":"none"});
        }
        let report = facts(
            Descriptor::parse(&serde_json::to_vec(&descriptor).unwrap()),
            false,
        );
        assert_eq!(report["valid"], true);
        assert_eq!(report["profile_status"], status);
        assert_eq!(report["protocol_compatible"], compatible);
        assert_eq!(report["executable"], false);
    }
}

#[test]
fn incompatible_revision_and_required_isolation_remain_distinct_from_validity() {
    let report = facts(edit("/protocol/versions", json!(["2"])), false);
    assert_eq!(report["valid"], true);
    assert_eq!(report["protocol_compatible"], false);
    assert!(report.get("descriptor").is_none());
    let report = facts(
        edit(
            "/capabilities/0/isolation",
            json!(["os_sandbox", "network"]),
        ),
        false,
    );
    assert_eq!(report["valid"], true);
    assert_eq!(report["isolation_satisfied"], false);
    assert_eq!(report["authorized"], false);
}

#[test]
fn reserved_names_versions_and_wrong_protocol_combinations_are_rejected() {
    for namespace in ["system", "git", "media", "rangkern", "agentforge"] {
        assert_eq!(
            edit("/adapter_id", json!(namespace)).unwrap_err(),
            Issue::ReservedNamespace
        );
    }
    assert_eq!(
        edit("/capabilities/0/id", json!("other.info")).unwrap_err(),
        Issue::InvalidIdentifier
    );
    assert_eq!(
        edit("/application_versions/min", json!("2.0.0")).unwrap_err(),
        Issue::InvalidVersionRange
    );
    assert_eq!(
        edit("/sdk_version", json!(2)).unwrap_err(),
        Issue::UnsupportedSchemaVersion
    );
    assert_eq!(
        edit("/protocol/kind", json!("mcp")).unwrap_err(),
        Issue::InvalidProtocol
    );
    assert_eq!(
        edit("/protocol/versions", json!(["01"])).unwrap_err(),
        Issue::InvalidProtocol
    );
    assert_eq!(
        edit("/profile", json!("future_magic")).unwrap_err(),
        Issue::InvalidShape
    );
}

#[test]
fn malformed_and_ambiguous_json_has_closed_record_shapes() {
    let text = std::str::from_utf8(DOCUMENT).unwrap();
    for data in [
        text.replacen(
            "\"sdk_version\": 1",
            "\"sdk_version\":1,\"sdk_version\":1",
            1,
        ),
        text.replacen(
            "\"type\": \"integer\"",
            "\"type\":\"integer\",\"type\":\"integer\"",
            1,
        ),
        text.replacen(
            "\"sdk_version\": 1",
            "\"sdk_version\":1,\"executable\":\"/fixture\"",
            1,
        ),
    ] {
        assert_eq!(
            Descriptor::parse(data.as_bytes()).unwrap_err(),
            Issue::InvalidShape
        );
    }
    assert_eq!(
        Descriptor::parse(b"{\"unclosed").unwrap_err(),
        Issue::InvalidJson
    );
    assert_eq!(
        edit("/protocol", json!(["application_session", ["1"]])).unwrap_err(),
        Issue::InvalidShape
    );
    assert_eq!(
        edit("/profile", json!({"authenticated_local_ipc":null})).unwrap_err(),
        Issue::InvalidShape
    );
    assert_eq!(
        edit("/session", json!({"mode":"none","executable":"forbidden"})).unwrap_err(),
        Issue::InvalidShape
    );
    assert_eq!(
        edit(
            "/capabilities/1/input/0/shape",
            json!({"type":"boolean","$ref":"forbidden"})
        )
        .unwrap_err(),
        Issue::InvalidShape
    );
    assert_eq!(
        edit("/capabilities/0/permissions", json!([{"network":null}])).unwrap_err(),
        Issue::InvalidShape
    );
    assert_eq!(
        edit(
            "/capabilities/0/output/0",
            json!(["characters", true, {"type":"boolean"}])
        )
        .unwrap_err(),
        Issue::InvalidShape
    );
    assert_eq!(
        edit("/documentation", json!(["https://invalid.example/schema"])).unwrap_err(),
        Issue::InvalidMetadata
    );
}

#[test]
fn duplicates_invalid_fields_permissions_and_limits_fail_closed() {
    let fixture: Value = serde_json::from_slice(DOCUMENT).unwrap();
    let first = &fixture["capabilities"][0];
    assert_eq!(
        edit("/capabilities", json!([first, first])).unwrap_err(),
        Issue::DuplicateCapability
    );
    let field = &first["output"][0];
    assert_eq!(
        edit("/capabilities/0/output", json!([field, field])).unwrap_err(),
        Issue::DuplicateItem
    );
    assert_eq!(
        edit(
            "/capabilities/0/output/0/shape",
            json!({"type":"integer","min":10,"max":0})
        )
        .unwrap_err(),
        Issue::InvalidField
    );
    assert_eq!(
        edit("/capabilities/0/permissions", json!(["filesystem_write"])).unwrap_err(),
        Issue::InvalidPermission
    );
    assert_eq!(
        edit("/session", json!({"mode":"none"})).unwrap_err(),
        Issue::InvalidSession
    );
    assert_eq!(
        edit("/session/ttl_ms", json!(50)).unwrap_err(),
        Issue::InvalidLimits
    );
    assert_eq!(
        edit("/resources/stdout_bytes", json!(4096)).unwrap_err(),
        Issue::InvalidLimits
    );
    assert_eq!(
        edit("/resources/stdout_bytes", json!(2)).unwrap_err(),
        Issue::InvalidLimits
    );
}

#[test]
fn resource_and_nesting_caps_apply_before_descriptor_decoding() {
    let mut full = DOCUMENT.to_vec();
    full.resize(64 * 1024, b' ');
    assert!(Descriptor::parse(&full).is_ok());
    full.push(b' ');
    assert_eq!(Descriptor::parse(&full).unwrap_err(), Issue::TooLarge);
    assert_eq!(
        Descriptor::parse(b"[[[[[[[[[[[0]]]]]]]]]]]").unwrap_err(),
        Issue::TooDeep
    );
}

#[test]
fn typed_records_reject_unknown_operations_and_unexpected_values() {
    let descriptor = Descriptor::parse(DOCUMENT).unwrap();
    assert_eq!(
        descriptor.validate_input("ungranted.info", b"{}"),
        Err(Issue::UnknownCapability)
    );
    assert!(descriptor.validate_input("document.info", b"{}").is_ok());
    assert!(
        descriptor
            .validate_input("document.statistics", br#"{"include_blank_lines":true}"#)
            .is_ok()
    );
    assert!(
        descriptor
            .validate_output("document.statistics", br#"{"words":4,"lines":2}"#)
            .is_ok()
    );
    for data in [
        b"{}".as_slice(),
        b"[]",
        br#"{"include_blank_lines":0}"#,
        br#"{"include_blank_lines":true,"include_blank_lines":false}"#,
        br#"{"include_blank_lines":true,"path":"dummy"}"#,
    ] {
        assert_eq!(
            descriptor.validate_input("document.statistics", data),
            Err(Issue::InvalidRecord)
        );
    }
    assert_eq!(
        descriptor.validate_output("document.statistics", br#"{"words":4.0,"lines":2}"#),
        Err(Issue::InvalidRecord)
    );
    assert_eq!(
        descriptor.validate_output("document.statistics", br#"{"words":-1,"lines":2}"#),
        Err(Issue::InvalidRecord)
    );
    assert_eq!(
        descriptor.validate_input("document.info", &[b' '; 513]),
        Err(Issue::TooLarge)
    );
}

#[test]
fn enum_and_utf8_string_fields_are_bounded_without_reference_resolution() {
    let result = edit(
        "/capabilities/0/output",
        json!([
            {"name":"mode","required":true,"shape":{"type":"enum","values":["local","other"]}},
            {"name":"text","required":false,"shape":{"type":"string","max_bytes":3}}
        ]),
    )
    .unwrap();
    assert!(
        result
            .validate_output(
                "document.info",
                "{\"mode\":\"local\",\"text\":\"é\"}".as_bytes()
            )
            .is_ok()
    );
    assert_eq!(
        result.validate_output(
            "document.info",
            "{\"mode\":\"local\",\"text\":\"éé\"}".as_bytes()
        ),
        Err(Issue::InvalidRecord)
    );
    assert_eq!(
        result.validate_output("document.info", br#"{"mode":"http://invalid.example"}"#),
        Err(Issue::InvalidRecord)
    );
}
