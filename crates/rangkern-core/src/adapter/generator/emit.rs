use std::{collections::BTreeSet, fmt::Write};

use serde::Serialize;
use serde_json::{Map, Value, json};

use super::{
    CONFORMANCE_CHECKS, Issue, Language, Plan,
    recipe::Recipe,
    sdk::{Descriptor, Field, Object, Shape, doc_path},
};

const REVISION: u16 = 3;
const FUNCTIONAL_REVISION: u16 = 4;
const MAX_BYTES: usize = 320 * 1024;
const PATHS: [&str; 14] = [
    "adapter.sdk.json",
    "capability-plan.json",
    "cli-spec.json",
    "mcp-tools.json",
    "connector/mod.rs",
    "connector/connector.py",
    "connector/operation.json",
    "recipe.json",
    "implementation-status.json",
    "tests/conformance.json",
    "SKILL.md",
    "README.md",
    "REVIEW.md",
    "bundle.json",
];

pub(super) fn paths(language: Language) -> Vec<&'static str> {
    paths_with_recipe(language, false, false)
}

pub(super) fn paths_with_recipe(
    language: Language,
    functional: bool,
    application: bool,
) -> Vec<&'static str> {
    PATHS
        .into_iter()
        .filter(|path| match *path {
            "connector/mod.rs" => !matches!(language, Language::Python),
            "connector/connector.py" => !matches!(language, Language::Rust),
            "connector/operation.json" => application,
            "recipe.json" | "implementation-status.json" => functional,
            _ => true,
        })
        .collect()
}

#[derive(Serialize)]
pub struct Bundle {
    schema_version: u16,
    generator_revision: u16,
    production_authorized: bool,
    total_bytes: usize,
    files: Vec<Artifact>,
}

#[derive(Serialize)]
struct Artifact {
    path: &'static str,
    content: String,
}

impl Bundle {
    fn new() -> Self {
        Self {
            schema_version: 1,
            generator_revision: REVISION,
            production_authorized: false,
            total_bytes: 0,
            files: Vec::new(),
        }
    }

    fn add(&mut self, path: &'static str, content: String) -> Result<(), Issue> {
        if !PATHS.contains(&path)
            || !doc_path(path)
            || self.files.iter().any(|file| file.path == path)
        {
            return Err(Issue::InvalidArtifact);
        }
        self.total_bytes = self
            .total_bytes
            .checked_add(content.len())
            .filter(|total| *total <= MAX_BYTES)
            .ok_or(Issue::OutputLimit)?;
        self.files.push(Artifact { path, content });
        Ok(())
    }

    fn add_json(&mut self, path: &'static str, value: &impl Serialize) -> Result<(), Issue> {
        let mut content = serde_json::to_string(value).map_err(|_| Issue::InvalidArtifact)?;
        content.push('\n');
        self.add(path, content)
    }

    fn file(&self, path: &str) -> Result<&str, Issue> {
        self.files
            .iter()
            .find(|f| f.path == path)
            .map(|f| f.content.as_str())
            .ok_or(Issue::InvalidArtifact)
    }

    fn inventory(&self) -> Value {
        let artifacts: Vec<_> = self
            .files
            .iter()
            .filter(|f| f.path != "bundle.json")
            .map(|f| json!({"path":f.path,"bytes":f.content.len()}))
            .collect();
        json!({
            "schema_version": 1,
            "generator_revision": self.generator_revision,
            "production_authorized": false,
            "inventory_file": "bundle.json",
            "artifacts": artifacts,
            "reproducibility": "Regenerate from the same authored input and generator revision."
        })
    }

    fn validate_json(&self, path: &str, expected: &Value) -> Result<(), Issue> {
        let parsed: Value =
            serde_json::from_str(self.file(path)?).map_err(|_| Issue::InvalidArtifact)?;
        if &parsed != expected {
            return Err(Issue::InvalidArtifact);
        }
        Ok(())
    }

    fn validate_serialized(&self, path: &str, expected: &impl Serialize) -> Result<(), Issue> {
        let value = serde_json::to_value(expected).map_err(|_| Issue::InvalidArtifact)?;
        self.validate_json(path, &value)
    }
}

pub(super) fn emit(plan: &Plan) -> Result<Bundle, Issue> {
    emit_with_recipe(plan, None)
}

pub(super) fn emit_with_recipe(plan: &Plan, recipe: Option<&Recipe>) -> Result<Bundle, Issue> {
    let descriptor = plan.descriptor.as_ref().ok_or(Issue::MissingDescriptor)?;
    if plan.analysis.capabilities.len() != descriptor.capabilities().len() {
        return Err(Issue::UnresolvedCapability);
    }
    let definitions = Definitions::new(descriptor)?;
    let conformance = conformance(plan, descriptor, recipe);
    let mut bundle = Bundle::new();
    if recipe.is_some() {
        bundle.generator_revision = FUNCTIONAL_REVISION;
    }
    bundle.add_json("adapter.sdk.json", descriptor)?;
    bundle.add_json("capability-plan.json", plan)?;
    bundle.add_json("cli-spec.json", &definitions.cli)?;
    bundle.add_json("mcp-tools.json", &definitions.mcp)?;
    if matches!(plan.language, Language::Rust | Language::Both) {
        bundle.add(
            "connector/mod.rs",
            match recipe {
                Some(recipe) => recipe.source(descriptor)?,
                None => rust_source(descriptor),
            },
        )?;
    }
    if matches!(plan.language, Language::Python | Language::Both) {
        bundle.add("connector/connector.py", python_source(descriptor))?;
    }
    if let Some(recipe) = recipe {
        if recipe.is_application() {
            bundle.add_json("connector/operation.json", &recipe.application_binding()?)?;
        }
        bundle.add_json("recipe.json", recipe)?;
        bundle.add_json(
            "implementation-status.json",
            &recipe.implementation_status(),
        )?;
    }
    bundle.add_json("tests/conformance.json", &conformance)?;
    bundle.add("SKILL.md", skill(descriptor))?;
    bundle.add(
        "README.md",
        match recipe {
            Some(recipe) if recipe.is_native() => NATIVE_README,
            Some(recipe) if recipe.is_application() => APPLICATION_README,
            Some(_) => FUNCTIONAL_README,
            None => README,
        }
        .into(),
    )?;
    let mut review = review(plan, descriptor)?;
    if recipe.is_some_and(Recipe::is_application) {
        review.push_str("\nThe generated typed operation record can be used by a reviewed fixture. Application-side approval, peer identity and production registration require separate verification.\n");
    } else if recipe.is_some() {
        review.push_str("\nImplementation availability covers the generated Rust module. Its backend is supplied separately. Test evidence, trust, authorization and production enablement require separate decisions.\n");
    }
    bundle.add("REVIEW.md", review)?;
    let inventory = bundle.inventory();
    bundle.add_json("bundle.json", &inventory)?;

    // Validate the serialized artifacts before returning any of them.
    if !bundle
        .files
        .iter()
        .map(|f| f.path)
        .eq(plan.artifact_paths.iter().copied())
    {
        return Err(Issue::InvalidArtifact);
    }
    Descriptor::parse(bundle.file("adapter.sdk.json")?.as_bytes())
        .map_err(|_| Issue::InvalidArtifact)?;
    bundle.validate_serialized("adapter.sdk.json", descriptor)?;
    bundle.validate_serialized("capability-plan.json", plan)?;
    bundle.validate_json("cli-spec.json", &definitions.cli)?;
    bundle.validate_json("mcp-tools.json", &definitions.mcp)?;
    if let Some(recipe) = recipe {
        if recipe.is_application() {
            bundle
                .validate_serialized("connector/operation.json", &recipe.application_binding()?)?;
        }
        bundle.validate_serialized("recipe.json", recipe)?;
        bundle.validate_json(
            "implementation-status.json",
            &recipe.implementation_status(),
        )?;
    }
    bundle.validate_json("tests/conformance.json", &conformance)?;
    bundle.validate_json("bundle.json", &inventory)?;
    Ok(bundle)
}

struct Definitions {
    cli: Value,
    mcp: Value,
}

impl Definitions {
    fn new(descriptor: &Descriptor) -> Result<Self, Issue> {
        let mut commands = Vec::new();
        let mut tools = Vec::new();
        for (capability, tool) in descriptor.capabilities().zip(tool_names(descriptor)?) {
            let id = &capability.id;
            let input = schema(&capability.input);
            let output = schema(&capability.output);
            let tokens: Vec<_> = id.split('.').collect();
            commands.push(json!({
                "capability":id,"tokens":tokens,"input_schema":input,"result_schema":output
            }));
            tools.push(json!({
                "capability":id,"name":tool,"description":format!("Review the {id} operation."),
                "inputSchema":input,"outputSchema":output
            }));
        }
        Ok(Self {
            cli: json!({"schema_version":1,"registered":false,"commands":commands}),
            mcp: json!({"schema_version":1,"registered":false,"tools":tools}),
        })
    }
}

pub(super) fn tool_names(descriptor: &Descriptor) -> Result<Vec<String>, Issue> {
    let names: Vec<_> = descriptor
        .capabilities()
        .map(|cap| format!("rangkern_{}", cap.id.replace(['.', '-'], "_")))
        .collect();
    if names.iter().collect::<BTreeSet<_>>().len() != names.len() {
        return Err(Issue::ToolNameCollision);
    }
    Ok(names)
}

fn schema(fields: &[Object<Field>]) -> Value {
    let mut properties = Map::new();
    let mut required = Vec::new();
    for Object(field) in fields {
        let property = match &field.shape.0 {
            Shape::Boolean {} => json!({"type":"boolean"}),
            Shape::Integer { min, max } => json!({"type":"integer","minimum":min,"maximum":max}),
            Shape::String { max_bytes } => {
                json!({"type":"string","maxLength":max_bytes,"x-rangkern-max-utf8-bytes":max_bytes})
            }
            Shape::Enum { values } => json!({"type":"string","enum":values}),
        };
        properties.insert(field.name.clone(), property);
        if field.required {
            required.push(&field.name);
        }
    }
    json!({
        "type":"object", "properties":properties, "required":required, "additionalProperties":false
    })
}

fn conformance(plan: &Plan, descriptor: &Descriptor, recipe: Option<&Recipe>) -> Value {
    let fixtures: Vec<_> = descriptor
        .capabilities()
        .map(|c| {
            if let Some(recipe) = recipe.filter(|recipe| recipe.capability == c.id) {
                let checks: Vec<_> = CONFORMANCE_CHECKS.iter().copied()
                    .chain(recipe.checks.iter().map(String::as_str)).collect();
                return json!({"capability":c.id,"implementation_available":true,"required_checks":checks});
            }
            json!({
                "capability":c.id,
                "scaffold_error":"not_implemented",
                "required_checks":CONFORMANCE_CHECKS
            })
        })
        .collect();
    json!({
        "schema_version":1, "production_authorized":false,
        "cases":fixtures, "legacy_requirements":plan.legacy_plan.as_ref().map(|p| &p.conformance.0)
    })
}

fn rust_source(descriptor: &Descriptor) -> String {
    let mut source = String::from(
        "// Review-only connector draft. No I/O or initialization.\n\
         pub fn dispatch(capability: &str) -> Result<(), &'static str> {\n    match capability {\n",
    );
    for capability in descriptor.capabilities() {
        // SDK capability IDs contain only lower-case ASCII, digits, dots and hyphens.
        writeln!(
            source,
            "        {:?} => Err(\"not_implemented\"),",
            capability.id
        )
        .unwrap();
    }
    source.push_str("        _ => Err(\"unknown_capability\"),\n    }\n}\n");
    source
}

fn python_source(descriptor: &Descriptor) -> String {
    let mut source =
        String::from("# Review-only connector draft. No I/O or initialization.\n_OPERATIONS = (\n");
    for capability in descriptor.capabilities() {
        writeln!(source, "    {:?},", capability.id).unwrap();
    }
    source.push_str(
        ")\n\n\ndef dispatch(capability):\n    if capability in _OPERATIONS:\n        return {\"error\": \"not_implemented\"}\n    return {\"error\": \"unknown_capability\"}\n",
    );
    source
}

fn review(plan: &Plan, descriptor: &Descriptor) -> Result<String, Issue> {
    let mut text = String::from(
        "# Security and permission review\n\nStatus is unreviewed. Production authorization is false.\n\n\
         Review each operation against its source and the target deployment. Permission and isolation \
         declarations in the SDK descriptor are requirements. Validate publisher and peer identity, \
         use a separately authorized launcher policy, and verify controls before activation.\n\n",
    );
    writeln!(
        text,
        "The protocol revision matched the SDK catalog: {}.\n",
        plan.analysis.protocol_compatible
    )
    .unwrap();
    for capability in descriptor.capabilities() {
        let permissions =
            serde_json::to_string(&capability.permissions).map_err(|_| Issue::InvalidArtifact)?;
        let isolation =
            serde_json::to_string(&capability.isolation).map_err(|_| Issue::InvalidArtifact)?;
        writeln!(
            text,
            "- `{}` declares {} behavior, permissions `{permissions}` and isolation `{isolation}`. Review its limits and conformance requirements.",
            capability.id,
            capability.declared_behavior().trim_start_matches("declared_")
        )
        .unwrap();
    }
    Ok(text)
}

fn skill(descriptor: &Descriptor) -> String {
    format!(
        "---\nname: {}-review\ndescription: Review a proposed application integration against its evidence and permission requirements.\n---\n\n{SKILL}",
        descriptor.adapter_id()
    )
}

const SKILL: &str = "# Integration skill draft\n\n\
Use the capability plan and SDK descriptor to review the proposed interface. Check each evidence reference and record unresolved behavior, permissions, compatibility and deployment requirements. Inspect the generated definitions and request independent review of the scaffold and conformance cases before proposing any activation.\n";

const README: &str = "# Integration bundle\n\n\
This draft contains the SDK descriptor, capability plan, CLI and MCP definitions, an inert connector scaffold and conformance requirements. The scaffold rejects every known operation with a not-implemented result. Implement and independently verify real handlers under the application-specific trust and authorization policy. See REVIEW.md for the required security review and bundle.json for the inventory.\n";

const FUNCTIONAL_README: &str = "# Functional connector bundle\n\nThe Rust module validates a fixed operation and normalizes a typed result. Supply an independently authorized backend. See recipe.json for its scope and limits, tests/conformance.json for the required checks, and REVIEW.md for deployment prerequisites. Other operations remain scaffolds.\n";

const NATIVE_README: &str = "# Native integration bundle\n\nThe Rust module validates an empty request and normalizes a bounded count from a reviewed in-process binding. The registration candidate in implementation-status.json is advisory. Only an explicitly reviewed static registration and a launcher-held scope can supply the production binding.\n";

const APPLICATION_README: &str = "# Application fixture binding\n\nThe generated operation record defines typed arguments and results. A reviewed fixture supplies the handler and validates the record against separate application-side approval. The connector scaffold carries no runtime authority.\n";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn budget_and_paths_fail_closed() {
        let mut bundle = Bundle::new();
        assert!(matches!(
            bundle.add("../escape", String::new()),
            Err(Issue::InvalidArtifact)
        ));
        assert!(matches!(
            bundle.add("/absolute", String::new()),
            Err(Issue::InvalidArtifact)
        ));
        bundle.add("README.md", "x".repeat(MAX_BYTES)).unwrap();
        assert!(matches!(
            bundle.add("README.md", String::new()),
            Err(Issue::InvalidArtifact)
        ));
        assert!(matches!(
            bundle.add("REVIEW.md", "x".into()),
            Err(Issue::OutputLimit)
        ));
        assert_eq!(bundle.total_bytes, MAX_BYTES);
        assert_eq!(bundle.files.len(), 1);
    }
}
