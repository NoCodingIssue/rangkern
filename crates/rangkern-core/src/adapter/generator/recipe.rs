//! Bind data-only recipes to the project-reviewed offline recipe catalog.
use std::{fmt::Write, io, path::Path};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::{
    Bundle, Issue, Language, Manifest, ManifestError, Plan, emit,
    sdk::{self, Object, Profile, Shape},
};
use crate::adapter::{ResourceLimits, manifest::Permission, sdk::Isolation};

pub(crate) const MAX_RECIPE_INPUT: usize = 8 * 1024;
pub(crate) const MAX_BUNDLE_INPUT: usize = 2 * 1024 * 1024;
const CATALOG: &[&str] = &[
    include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../recipes/git-count-v1.json"
    )),
    include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../recipes/sqlite-count-v1.json"
    )),
    include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../recipes/native-index-count-v1.json"
    )),
    include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../recipes/blender-frame-v1.json"
    )),
];
const RUNNER: &str = include_str!("templates/functional.rs.txt");
const NATIVE: &str = include_str!("templates/native.rs.txt");

#[derive(Deserialize, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Recipe {
    recipe_version: u16,
    id: String,
    revision: u16,
    #[serde(deserialize_with = "sdk::token")]
    profile: Profile,
    application_id: String,
    application_version: String,
    pub(super) capability: String,
    capability_version: u32,
    status: String,
    behavior: String,
    binding: String,
    #[serde(deserialize_with = "sdk::token")]
    scope: Scope,
    arguments: String,
    #[serde(deserialize_with = "sdk::tokens")]
    permissions: Vec<Permission>,
    #[serde(deserialize_with = "sdk::tokens")]
    isolation: Vec<Isolation>,
    decoder: Object<Decoder>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    result: Option<Object<Count>>,
    limits: Object<ResourceLimits>,
    evidence: Vec<String>,
    errors: Vec<String>,
    pub(super) checks: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    native: Option<Object<NativeBinding>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    application: Option<Object<ApplicationBinding>>,
}

#[derive(Deserialize, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
struct ApplicationBinding {
    ttl_ms: u32,
    max_requests: u16,
    input: Vec<Object<sdk::Field>>,
    output: Vec<Object<sdk::Field>>,
}

#[derive(Deserialize, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
struct NativeBinding {
    public_capability: String,
    cli_command: String,
    mcp_tool: String,
    description: String,
}

#[derive(Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
enum Scope {
    Directory,
    File,
    Session,
}

#[derive(Deserialize, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
enum Decoder {
    NulRecords {},
    SingleTaggedLine { prefix: String, suffix: String },
    NativeCount {},
    ApplicationRecord {},
}

#[derive(Deserialize, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
struct Count {
    field: String,
    min: u32,
    max: u32,
}

#[derive(Serialize)]
pub struct FunctionalPlan {
    plan: Plan,
    recipe: Recipe,
    implementation_status: Value,
}

impl FunctionalPlan {
    pub fn load(plan: Plan, path: &Path) -> Result<Self, Issue> {
        let bytes =
            Manifest::read_bounded(path, MAX_RECIPE_INPUT).map_err(|issue| match issue {
                ManifestError::TooLarge => Issue::InputLimit,
                _ => Issue::InputUnreadable,
            })?;
        Self::bind(plan, &bytes)
    }

    pub fn bind(mut plan: Plan, recipe: &[u8]) -> Result<Self, Issue> {
        let recipe = Recipe::parse(recipe)?;
        let descriptor = plan.descriptor.as_ref().ok_or(Issue::MissingDescriptor)?;
        let protocol = if recipe.is_native() {
            sdk::ProtocolKind::Host
        } else if recipe.is_application() {
            sdk::ProtocolKind::ApplicationSession
        } else {
            sdk::ProtocolKind::AdapterTransport
        };
        if (recipe.is_application() && !matches!(plan.language, Language::Python))
            || (!recipe.is_application() && matches!(plan.language, Language::Python))
            || ((recipe.is_native() || recipe.is_application())
                && descriptor.capabilities().len() != 1)
            || !descriptor.matches_pinned_application(
                &recipe.application_id,
                recipe.profile,
                &recipe.application_version,
            )
            || !descriptor.matches_transport(recipe.profile, protocol, "1")
            || descriptor.resources() != recipe.limits.0
        {
            return Err(Issue::RecipeMismatch);
        }
        if plan.analysis.capabilities.len() != descriptor.capabilities().len() {
            return Err(Issue::UnresolvedCapability);
        }
        let approved = descriptor
            .capabilities()
            .find(|cap| cap.id == recipe.capability)
            .ok_or(Issue::RecipeMismatch)?;
        recipe.check_contract(approved)?;
        if let Some(Object(application)) = &recipe.application
            && !descriptor.matches_session_limits(application.ttl_ms, application.max_requests)
        {
            return Err(Issue::RecipeMismatch);
        }
        let candidate = plan
            .analysis
            .capabilities
            .iter_mut()
            .find(|cap| cap.id == recipe.capability)
            .ok_or(Issue::RecipeMismatch)?;
        if !recipe
            .evidence
            .iter()
            .all(|label| candidate.evidence.contains(label))
        {
            return Err(Issue::EvidenceReference);
        }
        candidate.implementation = "implementation_available";
        let metadata = recipe.implementation_status();
        plan.artifact_paths = emit::paths_with_recipe(plan.language, true, recipe.is_application());
        Ok(Self {
            plan,
            recipe,
            implementation_status: metadata,
        })
    }

    pub fn emit(&self) -> Result<Bundle, Issue> {
        emit::emit_with_recipe(&self.plan, Some(&self.recipe))
    }
}

impl Recipe {
    fn parse(bytes: &[u8]) -> Result<Self, Issue> {
        if bytes.len() > MAX_RECIPE_INPUT {
            return Err(Issue::InputLimit);
        }
        if !crate::json_within_depth(bytes, 10) {
            return Err(Issue::TooDeep);
        }
        let Object(recipe): Object<Self> =
            serde_json::from_slice(bytes).map_err(|_| Issue::InvalidRecipe)?;
        for reviewed in CATALOG {
            let Object(allowed): Object<Self> =
                serde_json::from_str(reviewed).map_err(|_| Issue::InvalidArtifact)?;
            if allowed == recipe {
                return Ok(allowed);
            }
        }
        Err(Issue::UnreviewedRecipe)
    }

    fn check_contract(&self, capability: &sdk::Capability) -> Result<(), Issue> {
        let behavior = match self.behavior.as_str() {
            "read_only" => "declared_read_only",
            "mutating" => "declared_mutating",
            _ => return Err(Issue::InvalidRecipe),
        };
        if capability.version != self.capability_version
            || capability.declared_behavior() != behavior
            || capability.permissions != self.permissions
            || capability.isolation != self.isolation
        {
            return Err(Issue::RecipeMismatch);
        }
        if let Some(Object(record)) = &self.application {
            if capability.input != record.input || capability.output != record.output {
                return Err(Issue::RecipeMismatch);
            }
        } else {
            let ([Object(count)], Some(Object(expected))) =
                (capability.output.as_slice(), &self.result)
            else {
                return Err(Issue::RecipeMismatch);
            };
            if !capability.input.is_empty()
                || count.name != expected.field
                || !count.required
                || !matches!(count.shape.0, Shape::Integer { min, max }
                    if min == i64::from(expected.min) && max == i64::from(expected.max))
            {
                return Err(Issue::RecipeMismatch);
            }
        }
        Ok(())
    }

    pub(super) fn is_application(&self) -> bool {
        self.application.is_some()
    }

    pub(super) fn application_binding(&self) -> Result<Value, Issue> {
        let Some(Object(contract)) = &self.application else {
            return Err(Issue::InvalidArtifact);
        };
        if !matches!(self.decoder.0, Decoder::ApplicationRecord {})
            || !matches!(self.scope, Scope::Session)
        {
            return Err(Issue::InvalidArtifact);
        }
        Ok(
            json!({"binding_version":1,"binding":self.binding,"capability":self.capability,
                  "behavior":self.behavior,"input":contract.input,"output":contract.output}),
        )
    }

    pub(super) fn implementation_status(&self) -> Value {
        let mut status = json!({
            "schema_version":1,"capability":self.capability,"recipe":self.id,
            "status":"implementation_available","other_operations":"scaffold_only",
            "syntax_checked":false,"compiled":false,"functionally_tested":false,
            "conformance_verified":false,"trusted":false,"authorized":false,"production_enabled":false
        });
        if let Some(Object(native)) = &self.native {
            status["registration_candidate"] = json!(native);
        }
        status
    }

    pub(super) fn is_native(&self) -> bool {
        self.native.is_some()
    }

    pub(super) fn source(&self, descriptor: &sdk::Descriptor) -> Result<String, Issue> {
        if let Some(Object(native)) = &self.native {
            return if matches!(self.decoder.0, Decoder::NativeCount {}) {
                self.native_source(native)
            } else {
                Err(Issue::InvalidArtifact)
            };
        }
        let mut source = String::from(RUNNER);
        source.push_str(
            "\nfn select(capability: &str) -> Result<Operation, Error> {\n    match capability {\n",
        );
        let decoder = match &self.decoder.0 {
            Decoder::NulRecords {} => "Decoder::NulRecords".to_owned(),
            Decoder::SingleTaggedLine { prefix, suffix } => {
                format!("Decoder::SingleTaggedLine {{ prefix: {prefix:?}, suffix: {suffix:?} }}")
            }
            Decoder::NativeCount {} | Decoder::ApplicationRecord {} => {
                return Err(Issue::InvalidArtifact);
            }
        };
        let scope = match self.scope {
            Scope::Directory => "Directory",
            Scope::File => "File",
            Scope::Session => return Err(Issue::InvalidArtifact),
        };
        let limits = self.limits.0;
        let result = &self.result.as_ref().ok_or(Issue::InvalidArtifact)?.0;
        // Only values from the compiled-in reviewed catalog enter this body.
        writeln!(source,
            "        {:?} => Ok(Operation {{ call: Invocation {{ binding: {:?}, scope: Scope::{}, timeout_ms: {}, stdout_bytes: {}, stderr_bytes: {} }}, stdin_bytes: {}, decoder: {}, field: {:?}, min: {}, max: {} }}),",
            self.capability, self.binding, scope, limits.timeout_ms, limits.stdout_bytes, limits.stderr_bytes,
            limits.stdin_bytes, decoder, result.field, result.min, result.max
        ).unwrap();
        for cap in descriptor
            .capabilities()
            .filter(|cap| cap.id != self.capability)
        {
            // SDK IDs are restricted to portable ASCII capability tokens.
            writeln!(
                source,
                "        {:?} => Err(Error::NotImplemented),",
                cap.id
            )
            .unwrap();
        }
        source.push_str("        _ => Err(Error::UnknownCapability),\n    }\n}\n");
        Ok(source)
    }

    fn native_source(&self, native: &NativeBinding) -> Result<String, Issue> {
        let result = &self.result.as_ref().ok_or(Issue::InvalidArtifact)?.0;
        let mut source = String::from(
            "// Rangkern reviewed native integration. Regenerate from the registered recipe.\n",
        );
        for (name, value) in [
            ("DRAFT_CAPABILITY", self.capability.as_str()),
            ("BINDING", self.binding.as_str()),
            ("CAPABILITY", native.public_capability.as_str()),
            ("CLI_COMMAND", native.cli_command.as_str()),
            ("MCP_TOOL", native.mcp_tool.as_str()),
            ("DESCRIPTION", native.description.as_str()),
        ] {
            writeln!(source, "pub const {name}: &str = {value:?};").unwrap();
        }
        writeln!(source, "const MIN_COUNT: u32 = {};", result.min).unwrap();
        writeln!(source, "pub const MAX_COUNT: u32 = {};", result.max).unwrap();
        source.push_str(&NATIVE.replace("__RESULT_FIELD__", &result.field));
        Ok(source)
    }
}

/// Verify an exact canonical bundle without parsing or compiling its source.
pub fn verify_bundle(bundle: &Path, plan: Plan, recipe: Option<&Path>) -> Result<Value, Issue> {
    let supplied =
        Manifest::read_bounded(bundle, MAX_BUNDLE_INPUT).map_err(|issue| match issue {
            ManifestError::TooLarge => Issue::InputLimit,
            _ => Issue::InputUnreadable,
        })?;
    let generated = match recipe {
        Some(recipe) => FunctionalPlan::load(plan, recipe)?.emit()?,
        None => plan.emit()?,
    };
    verify_generated(&supplied, &generated)
}

pub(crate) fn verify_bundle_snapshot(
    supplied: &[u8],
    plan: Plan,
    recipe: Option<&[u8]>,
) -> Result<Value, Issue> {
    let generated = match recipe {
        Some(recipe) => FunctionalPlan::bind(plan, recipe)?.emit()?,
        None => plan.emit()?,
    };
    verify_generated(supplied, &generated)
}

fn verify_generated(supplied: &[u8], generated: &Bundle) -> Result<Value, Issue> {
    let mut canonical = ExactBytes(supplied);
    serde_json::to_writer(&mut canonical, generated).map_err(|_| Issue::InvalidArtifact)?;
    if canonical.0 != b"\n" {
        return Err(Issue::InvalidArtifact);
    }
    Ok(json!({"schema_version":1,"canonical_match":true,"production_authorized":false}))
}

struct ExactBytes<'a>(&'a [u8]);

impl io::Write for ExactBytes<'_> {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.0 = self
            .0
            .strip_prefix(bytes)
            .ok_or(io::ErrorKind::InvalidData)?;
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}
