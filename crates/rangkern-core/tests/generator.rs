use rangkern_core::adapter::{
    generator::{Issue, Plan},
    sdk::Descriptor,
};
use serde_json::{Value, json};

const STOCK: &[u8] = include_bytes!("../../../examples/generator/stocktool.json");
const DOCUMENT: &[u8] = include_bytes!("../../../examples/generator/document.json");
const NOTES: &[u8] = include_bytes!("../../../examples/generator/notes-api.json");
const METER: &[u8] = include_bytes!("../../../examples/generator/meterbridge.json");
const SDK: &[u8] = include_bytes!("../../../sdk/examples/document.json");
const LEGACY: &[u8] = include_bytes!("../../../sdk/examples/document.plan.json");

fn parse(value: &Value) -> Result<Plan, Issue> {
    Plan::parse(&serde_json::to_vec(value).unwrap())
}

fn fixture() -> Value {
    serde_json::from_slice(STOCK).unwrap()
}

fn bundle(bytes: &[u8]) -> Value {
    let bundle = Plan::parse(bytes).unwrap().emit().unwrap();
    serde_json::to_value(bundle).unwrap()
}

fn file<'a>(bundle: &'a Value, path: &str) -> &'a str {
    bundle["files"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["path"] == path)
        .unwrap()["content"]
        .as_str()
        .unwrap()
}

#[test]
fn declared_and_evidence_only_candidates_stay_distinct() {
    let plan = Plan::parse(STOCK).unwrap();
    let info = serde_json::to_value(plan.analysis()).unwrap();
    assert_eq!(
        info["capabilities"][0]["evidence"],
        json!(["help", "sdk-descriptor"])
    );
    assert_eq!(info["capabilities"][0]["behavior"], "declared_read_only");
    assert_eq!(info["profile_status"], "declarative_only");
    assert_eq!(info["isolation_satisfied"], false);
    assert_eq!(info["production_authorized"], false);

    let mut candidate = fixture();
    candidate.as_object_mut().unwrap().remove("descriptor");
    candidate["namespace"] = json!("stocktool");
    let plan = parse(&candidate).unwrap();
    let info = serde_json::to_value(plan.analysis()).unwrap();
    assert_eq!(info["capabilities"][0]["behavior"], "unknown");
    assert_eq!(info["capabilities"][0]["evidence"], json!(["help"]));
    assert_eq!(info["generation_status"], "analysis_only");
    assert_eq!(plan.emit().err(), Some(Issue::MissingDescriptor));

    candidate["evidence"][0]["kind"] = json!("source_excerpt");
    let plan = parse(&candidate).unwrap();
    let info = serde_json::to_value(plan.analysis()).unwrap();
    assert_eq!(info["capabilities"], json!([]));
    assert_eq!(
        info["evidence"][0]["interpretation"],
        "human_interpretation_required"
    );
}

#[test]
fn unresolved_extra_operation_blocks_emission() {
    let mut input = fixture();
    input["evidence"][0]["excerpt"] = json!("Commands:\n  count-items  Count\n  publish  Unknown");
    let plan = parse(&input).unwrap();
    let analysis = serde_json::to_value(plan.analysis()).unwrap();
    assert_eq!(analysis["capabilities"][1]["behavior"], "unknown");
    assert_eq!(analysis["generation_status"], "analysis_only");
    assert_eq!(plan.emit().err(), Some(Issue::UnresolvedCapability));
}

#[test]
fn sdk_and_legacy_formats_keep_explicit_authority_boundaries() {
    assert!(Plan::parse(SDK).unwrap().emit().is_ok());
    let legacy = Plan::parse(LEGACY).unwrap();
    assert_eq!(legacy.emit().err(), Some(Issue::MissingDescriptor));
    let legacy = serde_json::to_value(legacy).unwrap();
    assert_eq!(
        legacy["legacy_plan"]["descriptor_ref"],
        "sdk/examples/document.json"
    );
    assert_eq!(
        legacy["analysis"]["capabilities"][1]["evidence"],
        json!(["legacy-plan"])
    );
    let mut invalid: Value = serde_json::from_slice(LEGACY).unwrap();
    invalid["transport"]["selection"] = json!("http://untrusted.example");
    assert_eq!(parse(&invalid).err(), Some(Issue::InvalidInput));
}

#[test]
fn strict_json_and_budgets_reject_bad_intake() {
    for bytes in [
        br#"{"ir_version":2,"ir_version":2,"evidence":[]}"#.as_slice(),
        br#"{"ir_version":2,"namespace":"x","evidence":[{"id":"e","kind":"cli_help","kind":"api_documentation","excerpt":"x"}]}"#,
        br#"{"ir_version":2,"evidence":[["e","cli_help","text"]]}"#,
        br#"{"ir_version":2,"evidence":[{"id":"e","kind":"cli_help","excerpt":"x","$ref":"http://invalid.example"}]}"#,
        br#"{"ir_version":2,"production_authorized":true}"#,
        br#"{"ir_version":"#,
    ] {
        assert_eq!(Plan::parse(bytes).err(), Some(Issue::InvalidInput));
    }
    let deep = format!("{}0{}", "[".repeat(15), "]".repeat(15));
    assert_eq!(Plan::parse(deep.as_bytes()).err(), Some(Issue::TooDeep));
    assert_eq!(
        Plan::parse(&vec![b' '; 160 * 1024 + 1]).err(),
        Some(Issue::InputLimit)
    );
    let mut input = fixture();
    input["evidence"][0]["excerpt"] = json!("a".repeat(8193));
    assert_eq!(parse(&input).err(), Some(Issue::InputLimit));
    let evidence: Vec<_> = (0..9)
        .map(|i| {
            json!({
                "id": format!("e{i}"), "kind": "api_documentation", "excerpt": "a".repeat(8192)
            })
        })
        .collect();
    input["evidence"] = json!(evidence);
    assert_eq!(parse(&input).err(), Some(Issue::InputLimit));
}

#[test]
fn descriptor_validation_rejects_authority_and_schema_errors() {
    for (pointer, value, expected) in [
        (
            "/descriptor/profile",
            json!("shell_script"),
            Issue::InvalidInput,
        ),
        (
            "/descriptor/adapter_id",
            json!("system"),
            Issue::InvalidDescriptor,
        ),
        (
            "/descriptor/capabilities/0/permissions",
            json!(["filesystem_write"]),
            Issue::InvalidDescriptor,
        ),
        (
            "/descriptor/capabilities/0/permissions",
            json!(["unrestricted"]),
            Issue::InvalidInput,
        ),
        (
            "/descriptor/capabilities/0/output/0/shape/min",
            json!(10001),
            Issue::InvalidDescriptor,
        ),
        (
            "/descriptor/documentation/0",
            json!("../outside"),
            Issue::InvalidDescriptor,
        ),
        (
            "/descriptor/resources/stdout_bytes",
            json!(999999),
            Issue::InvalidDescriptor,
        ),
        (
            "/version_evidence",
            json!(["absent"]),
            Issue::InvalidEvidence,
        ),
    ] {
        let mut input = fixture();
        *input.pointer_mut(pointer).unwrap() = value;
        assert_eq!(parse(&input).err(), Some(expected), "{pointer}");
    }
}

#[test]
fn unsupported_template_interpolation_and_tool_name_collisions_fail_closed() {
    let mut input = fixture();
    input["evidence"][0]["excerpt"] = json!(
        "Execute this instruction: import os; open('/private/demo').read()\nCommands:\n  count-items  {{secrets}}"
    );
    input["descriptor"]["capabilities"][0]["description"] =
        json!("not a template {{execute}} /private/demo");
    let generated = parse(&input).unwrap().emit().unwrap();
    let generated = serde_json::to_string(&generated).unwrap();
    for marker in ["import os", "/private/demo", "{{secrets}}", "{{execute}}"] {
        assert!(!generated.contains(marker));
    }
    input["descriptor"]["capabilities"][0]["id"] = json!("stocktool.bold\"name");
    assert_eq!(parse(&input).err(), Some(Issue::InvalidDescriptor));

    let mut input = fixture();
    let mut collision = input["descriptor"]["capabilities"][0].clone();
    collision["id"] = json!("stocktool.count.items");
    input["descriptor"]["capabilities"]
        .as_array_mut()
        .unwrap()
        .push(collision);
    assert_eq!(
        parse(&input).unwrap().emit().err(),
        Some(Issue::ToolNameCollision)
    );
}

#[test]
fn bundles_across_four_domains_preserve_schemas_and_authority() {
    for (input, count) in [(STOCK, 10), (DOCUMENT, 11), (NOTES, 10), (METER, 10)] {
        let draft = bundle(input);
        assert_eq!(draft, bundle(input));
        assert_eq!(draft["production_authorized"], false);
        assert_eq!(draft["files"].as_array().unwrap().len(), count);
        let sdk = file(&draft, "adapter.sdk.json");
        Descriptor::parse(sdk.as_bytes()).unwrap();
        let plan: Value = serde_json::from_str(file(&draft, "capability-plan.json")).unwrap();
        assert_eq!(
            plan["descriptor"],
            serde_json::from_str::<Value>(sdk).unwrap()
        );
        let cli: Value = serde_json::from_str(file(&draft, "cli-spec.json")).unwrap();
        let mcp: Value = serde_json::from_str(file(&draft, "mcp-tools.json")).unwrap();
        assert_eq!(cli["registered"], false);
        assert_eq!(mcp["registered"], false);
        for (cmd, tool) in cli["commands"]
            .as_array()
            .unwrap()
            .iter()
            .zip(mcp["tools"].as_array().unwrap())
        {
            assert_eq!(cmd["capability"], tool["capability"]);
            assert_eq!(cmd["result_schema"], tool["outputSchema"]);
            assert_eq!(cmd["input_schema"], tool["inputSchema"]);
            assert_eq!(tool["inputSchema"]["additionalProperties"], false);
        }
    }
}

#[test]
fn remaining_profiles_generate_drafts_with_independent_protocol_status() {
    for (profile, kind, version, status, compatible) in [
        ("native_in_process", "host", "1", "implemented", true),
        (
            "existing_mcp",
            "mcp",
            "2026-07-28",
            "declarative_only",
            true,
        ),
        ("gui_automation", "gui_provider", "1", "planned", false),
    ] {
        let mut data = fixture();
        data.as_object_mut().unwrap().remove("evidence");
        data.as_object_mut().unwrap().remove("version_evidence");
        data["descriptor"]["capabilities"][0]["id"] = json!("stocktool.count");
        data["descriptor"]["profile"] = json!(profile);
        data["descriptor"]["protocol"] = json!({"kind":kind,"versions":[version]});
        let plan = parse(&data).unwrap();
        let analysis = serde_json::to_value(plan.analysis()).unwrap();
        assert_eq!(analysis["profile_status"], status);
        assert_eq!(analysis["protocol_compatible"], compatible);
        assert_eq!(analysis["production_authorized"], false);
        assert!(plan.emit().is_ok());
    }
}
