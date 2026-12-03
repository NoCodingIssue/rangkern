use rangkern_core::{
    adapter::generator::{FunctionalPlan, Issue, Packet, Plan},
    git::{
        INDEX_COUNT_BINDING, INDEX_COUNT_CAPABILITY, INDEX_COUNT_DRAFT_CAPABILITY, INDEX_COUNT_TOOL,
    },
};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

const EVIDENCE: &[u8] = include_bytes!("../../../examples/analysis/native-index.evidence.json");
const RESULT: &[u8] = include_bytes!("../../../examples/analysis/native-index.result.json");
const RECIPE: &[u8] = include_bytes!("../../../recipes/native-index-count-v1.json");
const SOURCE: &str = include_str!("../src/registered/git_index_count.rs");
const INVENTORY: &str = include_str!("../registered-native.sha256");

fn plan() -> Value {
    serde_json::to_value(Packet::parse(EVIDENCE).unwrap().review(RESULT).unwrap()).unwrap()["plan"]
        .clone()
}

fn bind(plan: &Value, recipe: &[u8]) -> Result<FunctionalPlan, Issue> {
    let authored = Plan::parse(&serde_json::to_vec(plan).unwrap())?;
    FunctionalPlan::bind(authored, recipe)
}

#[test]
fn native_recipe_regeneration_matches_the_reviewed_compiled_source() {
    let bound = bind(&plan(), RECIPE).unwrap();
    let raw = serde_json::to_vec(&bound.emit().unwrap()).unwrap();
    assert_eq!(raw, serde_json::to_vec(&bound.emit().unwrap()).unwrap());
    let bundle: Value = serde_json::from_slice(&raw).unwrap();
    assert_eq!(bundle["files"].as_array().unwrap().len(), 12);
    let file = |path| -> &str {
        bundle["files"]
            .as_array()
            .unwrap()
            .iter()
            .find(|file| file["path"] == path)
            .unwrap()["content"]
            .as_str()
            .unwrap()
    };
    assert_eq!(file("connector/mod.rs"), SOURCE);
    let digest = Sha256::digest(SOURCE.as_bytes());
    assert_eq!(
        INVENTORY,
        format!("{digest:x}  src/registered/git_index_count.rs\n")
    );
    let recipe: Value = serde_json::from_str(file("recipe.json")).unwrap();
    let status: Value = serde_json::from_str(file("implementation-status.json")).unwrap();
    assert_eq!(recipe["binding"], INDEX_COUNT_BINDING);
    assert_eq!(recipe["capability"], INDEX_COUNT_DRAFT_CAPABILITY);
    assert_eq!(
        recipe["native"]["public_capability"],
        INDEX_COUNT_CAPABILITY
    );
    assert_eq!(recipe["native"]["mcp_tool"], INDEX_COUNT_TOOL);
    assert_eq!(status["registration_candidate"], recipe["native"]);
    assert_eq!(bundle["production_authorized"], false);
    for field in [
        "trusted",
        "compiled",
        "conformance_verified",
        "authorized",
        "production_enabled",
    ] {
        assert_eq!(status[field], false);
    }
}

#[test]
fn native_recipe_rejects_substitution_incompatible_schemas_and_forged_states() {
    let original = plan();
    assert_eq!(
        bind(
            &original,
            include_bytes!("../../../recipes/git-count-v1.json")
        )
        .err(),
        Some(Issue::RecipeMismatch)
    );
    for (pointer, replacement) in [
        ("/descriptor/capabilities/0/output/0/shape/max", json!(4096)),
        (
            "/descriptor/capabilities/0/input",
            json!([{
                "name":"path","required":false,"shape":{"type":"boolean"}
            }]),
        ),
        (
            "/descriptor/capabilities/0/permissions",
            json!(["filesystem_read", "network"]),
        ),
    ] {
        let mut changed = original.clone();
        *changed.pointer_mut(pointer).unwrap() = replacement;
        assert_eq!(bind(&changed, RECIPE).err(), Some(Issue::RecipeMismatch));
    }
    for (field, value, error) in [
        (
            "binding",
            json!("unknown-native-implementation"),
            Issue::UnreviewedRecipe,
        ),
        (
            "status",
            json!("conformance_verified"),
            Issue::UnreviewedRecipe,
        ),
        ("authorized", json!(true), Issue::InvalidRecipe),
    ] {
        let mut recipe: Value = serde_json::from_slice(RECIPE).unwrap();
        recipe[field] = value;
        assert_eq!(
            bind(&original, &serde_json::to_vec(&recipe).unwrap()).err(),
            Some(error)
        );
    }
    let mut changed = original;
    changed["production_enabled"] = json!(true);
    assert_eq!(bind(&changed, RECIPE).err(), Some(Issue::InvalidInput));
}
