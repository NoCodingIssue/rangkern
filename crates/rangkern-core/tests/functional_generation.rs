use rangkern_core::adapter::generator::{FunctionalPlan, Issue, Packet, Plan};
use serde_json::{Value, json};

const GIT: &[u8] = include_bytes!("../../../recipes/git-count-v1.json");
const SQLITE: &[u8] = include_bytes!("../../../recipes/sqlite-count-v1.json");
const GIT_EVIDENCE: &[u8] = include_bytes!("../../../examples/analysis/git.evidence.json");
const GIT_RESULT: &[u8] = include_bytes!("../../../examples/analysis/git.result.json");
const SQLITE_EVIDENCE: &[u8] = include_bytes!("../../../examples/analysis/sqlite.evidence.json");
const SQLITE_RESULT: &[u8] = include_bytes!("../../../examples/analysis/sqlite.result.json");

fn plan(evidence: &[u8], result: &[u8]) -> Value {
    serde_json::to_value(Packet::parse(evidence).unwrap().review(result).unwrap()).unwrap()["plan"]
        .clone()
}

fn bind(plan: &Value, recipe: &[u8]) -> Result<FunctionalPlan, Issue> {
    let plan = Plan::parse(&serde_json::to_vec(plan).unwrap())?;
    FunctionalPlan::bind(plan, recipe)
}

fn file<'a>(bundle: &'a Value, path: &str) -> &'a str {
    bundle["files"]
        .as_array()
        .unwrap()
        .iter()
        .find(|item| item["path"] == path)
        .unwrap()["content"]
        .as_str()
        .unwrap()
}

#[test]
fn deterministic_functional_bundle_preserves_offline_states() {
    for (data, result, recipe) in [
        (GIT_EVIDENCE, GIT_RESULT, GIT),
        (SQLITE_EVIDENCE, SQLITE_RESULT, SQLITE),
    ] {
        let mut plan = plan(data, result);
        plan["language"] = json!("rust");
        let bound = bind(&plan, recipe).unwrap();
        let first = serde_json::to_vec(&bound.emit().unwrap()).unwrap();
        let second = serde_json::to_vec(&bound.emit().unwrap()).unwrap();
        assert_eq!(first, second);
        let draft: Value = serde_json::from_slice(&first).unwrap();
        assert_eq!(draft["production_authorized"], false);
        assert_eq!(draft["generator_revision"], 4);
        let status: Value =
            serde_json::from_str(file(&draft, "implementation-status.json")).unwrap();
        for key in [
            "syntax_checked",
            "compiled",
            "functionally_tested",
            "conformance_verified",
            "trusted",
            "authorized",
            "production_enabled",
        ] {
            assert_eq!(status[key], false);
        }
        let source = file(&draft, "connector/mod.rs");
        assert!(source.contains("pub fn dispatch("));
        assert!(!source.contains("std::process"));
        assert!(!source.contains("sh -c"));
    }
}

#[test]
fn closed_recipe_rejects_unknown_bindings_and_executable_metadata() {
    let plan = plan(GIT_EVIDENCE, GIT_RESULT);
    let base: Value = serde_json::from_slice(GIT).unwrap();
    for (field, value, issue) in [
        ("binding", json!("unreviewed"), Issue::UnreviewedRecipe),
        ("recipe_version", json!(2), Issue::UnreviewedRecipe),
        (
            "permissions",
            json!(["filesystem_read", "network"]),
            Issue::UnreviewedRecipe,
        ),
        ("isolation", json!(["os_sandbox"]), Issue::UnreviewedRecipe),
        ("scope", json!("file"), Issue::UnreviewedRecipe),
        ("status", json!("compiled"), Issue::UnreviewedRecipe),
        ("command", json!("echo {{x}}"), Issue::InvalidRecipe),
        (
            "environment",
            json!({"PATH":"/dummy"}),
            Issue::InvalidRecipe,
        ),
        ("executable", json!("../escape"), Issue::InvalidRecipe),
        ("production_enabled", json!(true), Issue::InvalidRecipe),
        (
            "decoder",
            json!({"kind":"nul_records","endpoint":"/tmp/other"}),
            Issue::InvalidRecipe,
        ),
    ] {
        let mut item = base.clone();
        item[field] = value;
        assert_eq!(
            bind(&plan, &serde_json::to_vec(&item).unwrap()).err(),
            Some(issue),
            "{field}"
        );
    }
    assert_eq!(bind(&plan, &[b' '; 8193]).err(), Some(Issue::InputLimit));
    assert_eq!(
        bind(&plan, br#"{"recipe_version":1,"recipe_version":1}"#).err(),
        Some(Issue::InvalidRecipe)
    );
}

#[test]
fn recipe_requires_pinned_capability_behavior_and_scope_requirements() {
    let base = plan(GIT_EVIDENCE, GIT_RESULT);
    assert_eq!(bind(&base, SQLITE).err(), Some(Issue::RecipeMismatch));
    for (pointer, value) in [
        ("/descriptor/application_versions/max", json!("2.37.2")),
        ("/descriptor/capabilities/0/version", json!(2)),
        ("/descriptor/capabilities/0/behavior", json!("mutating")),
        (
            "/descriptor/capabilities/0/permissions",
            json!(["filesystem_read", "network"]),
        ),
        (
            "/descriptor/capabilities/0/isolation",
            json!(["filesystem", "os_sandbox"]),
        ),
        ("/descriptor/capabilities/0/output/0/required", json!(false)),
        ("/descriptor/resources/stdout_bytes", json!(513)),
        ("/language", json!("python")),
    ] {
        let mut changed = base.clone();
        *changed.pointer_mut(pointer).unwrap() = value;
        assert_eq!(
            bind(&changed, GIT).err(),
            Some(Issue::RecipeMismatch),
            "{pointer}"
        );
    }
    let mut plan = base;
    plan["operations"][0]["evidence"] = json!(["observed-version"]);
    assert_eq!(bind(&plan, GIT).err(), Some(Issue::EvidenceReference));
}

#[test]
fn unsupported_operations_keep_explicit_scaffolds() {
    let mut plan = plan(GIT_EVIDENCE, GIT_RESULT);
    plan["language"] = json!("both");
    let mut extra = plan["descriptor"]["capabilities"][0].clone();
    extra["id"] = json!("git-cli.index.extra");
    plan["descriptor"]["capabilities"]
        .as_array_mut()
        .unwrap()
        .push(extra);
    let bundle = serde_json::to_value(bind(&plan, GIT).unwrap().emit().unwrap()).unwrap();
    assert_eq!(bundle["files"].as_array().unwrap().len(), 13);
    assert!(
        file(&bundle, "connector/mod.rs")
            .contains("\"git-cli.index.extra\" => Err(Error::NotImplemented)")
    );
    assert!(file(&bundle, "connector/connector.py").contains("not_implemented"));
    let plan = Plan::parse(&serde_json::to_vec(&plan).unwrap()).unwrap();
    let scaffold = serde_json::to_value(plan.emit().unwrap()).unwrap();
    assert_eq!(scaffold["generator_revision"], 3);
    assert!(!file(&scaffold, "connector/mod.rs").contains("Invocation"));
}
