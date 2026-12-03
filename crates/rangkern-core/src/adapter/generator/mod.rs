//! Offline planning and emission. This module has no runtime registration path.
mod assisted;
mod emit;
mod evidence;
mod recipe;

use std::{collections::BTreeSet, path::Path};

use serde::{Deserialize, Serialize};

use super::{
    MAX_MANIFEST_BYTES, Manifest, ManifestError,
    manifest::identifier,
    sdk::{self, Descriptor, Object, Profile, ProfileStatus, ProtocolKind},
};

pub use assisted::{Packet, Review, prepare, review};
pub use emit::Bundle;
pub use recipe::{FunctionalPlan, verify_bundle};
pub(super) use recipe::{MAX_BUNDLE_INPUT, MAX_RECIPE_INPUT, verify_bundle_snapshot};

pub(super) const MAX_INPUT: usize = 160 * 1024;
const MAX_CAPABILITIES: usize = 32;
const CONFORMANCE_CHECKS: &[&str] = &[
    "typed_records",
    "reject_unknown_fields",
    "reject_ungranted_operation",
    "enforce_resource_limits",
    "verify_declared_permissions",
    "verify_isolation_requirements",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Issue {
    InvalidArguments,
    InputUnreadable,
    InputLimit,
    TooDeep,
    InvalidInput,
    InvalidDescriptor,
    InvalidEvidence,
    InvalidCapability,
    InvalidTransport,
    MissingDescriptor,
    UnresolvedCapability,
    ToolNameCollision,
    OutputLimit,
    InvalidArtifact,
    InvalidPacket,
    InvalidResult,
    PacketMismatch,
    EvidenceReference,
    UnapprovedCapability,
    BehaviorConflict,
    RequirementConflict,
    InvalidRecipe,
    UnreviewedRecipe,
    RecipeMismatch,
}

impl Issue {
    pub fn exit_code(self) -> u8 {
        if self == Self::InputUnreadable { 1 } else { 2 }
    }
}

#[derive(Clone, Copy, Default, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
enum Language {
    #[default]
    Rust,
    Python,
    Both,
}

#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct InputV2 {
    ir_version: u16,
    descriptor: Option<Object<Descriptor>>,
    namespace: Option<String>,
    #[serde(default, deserialize_with = "sdk::token")]
    language: Language,
    #[serde(default)]
    evidence: Vec<Object<evidence::Evidence>>,
    #[serde(default)]
    operations: Vec<Object<evidence::Proposal>>,
    #[serde(default)]
    version_evidence: Vec<String>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct LegacyPlan {
    ir_version: u16,
    descriptor_ref: String,
    transport: Object<Transport>,
    unsupported_features: Vec<String>,
    handlers: Vec<Object<Handler>>,
    conformance: Object<Conformance>,
    #[serde(deserialize_with = "sdk::token")]
    review_state: ReviewState,
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
enum ReviewState {
    Unreviewed,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Transport {
    #[serde(deserialize_with = "sdk::token")]
    profile: Profile,
    #[serde(deserialize_with = "sdk::token")]
    kind: ProtocolKind,
    revision: String,
    selection: String,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Handler {
    capability: String,
    strategy: String,
    requirements: Vec<String>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Conformance {
    vector_set: String,
    required_checks: Vec<String>,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Input {
    V2(Object<InputV2>),
    Legacy(Object<LegacyPlan>),
    Sdk(Object<Descriptor>),
}

#[derive(Serialize)]
pub struct Analysis {
    schema_version: u16,
    descriptor_valid: bool,
    profile_status: Option<ProfileStatus>,
    generation_status: &'static str,
    protocol_compatible: bool,
    isolation_satisfied: bool,
    evidence: Vec<evidence::Reference>,
    version_evidence: Vec<String>,
    capabilities: Vec<Candidate>,
    unresolved: Vec<&'static str>,
    human_review_required: bool,
    production_authorized: bool,
}

#[derive(Serialize)]
struct Candidate {
    id: String,
    evidence: BTreeSet<String>,
    behavior: &'static str,
    status: &'static str,
    implementation: &'static str,
    review_status: &'static str,
    conformance_checks: &'static [&'static str],
    unresolved: &'static [&'static str],
}

#[derive(Serialize)]
pub struct Plan {
    ir_version: u16,
    record: &'static str,
    language: Language,
    descriptor: Option<Descriptor>,
    legacy_plan: Option<LegacyPlan>,
    artifact_paths: Vec<&'static str>,
    analysis: Analysis,
}

impl Plan {
    pub fn load(input: &Path, descriptor: Option<&Path>) -> Result<Self, Issue> {
        let bytes = Manifest::read_bounded(input, MAX_INPUT).map_err(|issue| match issue {
            ManifestError::TooLarge => Issue::InputLimit,
            _ => Issue::InputUnreadable,
        })?;
        Self::parse_input(&bytes, descriptor)
    }

    pub(super) fn descriptor_identity(&self) -> Option<(&str, &str)> {
        let descriptor = self.descriptor.as_ref()?;
        Some((descriptor.adapter_id(), descriptor.registry_identity().0))
    }

    pub fn parse(bytes: &[u8]) -> Result<Self, Issue> {
        Self::parse_input(bytes, None)
    }

    fn parse_input(bytes: &[u8], external: Option<&Path>) -> Result<Self, Issue> {
        if bytes.len() > MAX_INPUT {
            return Err(Issue::InputLimit);
        }
        if !crate::json_within_depth(bytes, 14) {
            return Err(Issue::TooDeep);
        }
        let input: Input = serde_json::from_slice(bytes).map_err(|_| Issue::InvalidInput)?;
        let (draft, legacy_plan) = match input {
            Input::Sdk(descriptor) if external.is_none() => {
                // Preserve standalone SDK bounds, including whitespace.
                if bytes.len() > MAX_MANIFEST_BYTES || !crate::json_within_depth(bytes, 10) {
                    return Err(Issue::InvalidDescriptor);
                }
                (
                    InputV2 {
                        descriptor: Some(descriptor),
                        ..InputV2::default()
                    },
                    None,
                )
            }
            Input::Legacy(Object(legacy)) if legacy.ir_version == 1 => {
                legacy.validate()?;
                // Only the launcher-provided path can bind an SDK file.
                let descriptor = external
                    .map(|path| {
                        Descriptor::load(path)
                            .map(Object)
                            .map_err(|issue| match issue {
                                sdk::Issue::FileUnreadable => Issue::InputUnreadable,
                                sdk::Issue::TooLarge => Issue::InputLimit,
                                _ => Issue::InvalidDescriptor,
                            })
                    })
                    .transpose()?;
                (
                    InputV2 {
                        descriptor,
                        ..InputV2::default()
                    },
                    Some(legacy),
                )
            }
            Input::V2(Object(input)) if input.ir_version == 2 && external.is_none() => {
                (input, None)
            }
            _ => return Err(Issue::InvalidInput),
        };
        let InputV2 {
            descriptor,
            language,
            evidence,
            operations,
            version_evidence,
            namespace,
            ..
        } = draft;
        let descriptor = descriptor.map(|item| item.0);
        if descriptor.is_none() && legacy_plan.is_none() && evidence.is_empty() {
            return Err(Issue::InvalidEvidence);
        }
        if let Some(descriptor) = &descriptor {
            descriptor
                .validate()
                .map_err(|_| Issue::InvalidDescriptor)?;
            if serde_json::to_vec(descriptor)
                .map_err(|_| Issue::InvalidDescriptor)?
                .len()
                > MAX_MANIFEST_BYTES
            {
                return Err(Issue::InvalidDescriptor);
            }
        }
        let declared_namespace = descriptor.as_ref().map(Descriptor::adapter_id);
        if namespace.as_deref().is_some_and(|name| {
            !identifier(name)
                || sdk::reserved(name)
                || declared_namespace.is_some_and(|declared| declared != name)
        }) {
            return Err(Issue::InvalidCapability);
        }
        let selected_namespace = declared_namespace.or(namespace.as_deref());
        let (evidence, mut links) = evidence::collect(evidence, operations, selected_namespace)?;
        let valid_versions: BTreeSet<_> = version_evidence.iter().collect();
        if valid_versions.len() != version_evidence.len()
            || valid_versions.len() > 8
            || !valid_versions
                .iter()
                .all(|id| evidence.iter().any(|item| &item.id == *id))
        {
            return Err(Issue::InvalidEvidence);
        }

        if let Some(legacy) = &legacy_plan {
            legacy.link(descriptor.as_ref(), &mut links)?;
        }
        if let Some(descriptor) = &descriptor {
            for capability in descriptor.capabilities() {
                links
                    .entry(capability.id.clone())
                    .or_default()
                    .insert("sdk-descriptor".into());
            }
        }
        if links.len() > MAX_CAPABILITIES {
            return Err(Issue::InputLimit);
        }
        let capabilities: Vec<_> = links
            .into_iter()
            .map(|(id, evidence)| {
                let declared = descriptor
                    .as_ref()
                    .and_then(|d| d.capabilities().find(|c| c.id == id));
                Candidate {
                    id,
                    evidence,
                    behavior: declared.map_or("unknown", sdk::Capability::declared_behavior),
                    status: if declared.is_some() {
                        "declared"
                    } else {
                        "candidate"
                    },
                    implementation: "unimplemented",
                    review_status: "required",
                    conformance_checks: CONFORMANCE_CHECKS,
                    unresolved: if declared.is_some() {
                        &[
                            "implement_and_review_handler",
                            "verify_declared_permissions",
                            "verify_conformance",
                        ]
                    } else {
                        &[
                            "determine_behavior_and_permissions",
                            "define_typed_records",
                            "review_evidence",
                        ]
                    },
                }
            })
            .collect();
        let protocol_compatible = descriptor
            .as_ref()
            .is_some_and(Descriptor::protocol_compatible);
        let isolation_satisfied = descriptor
            .as_ref()
            .is_some_and(Descriptor::isolation_satisfied);
        let mut unresolved = vec!["deployment_identity_and_authorization"];
        if descriptor.is_none() {
            unresolved.push("sdk_descriptor_required");
        }
        if version_evidence.is_empty() {
            unresolved.push("independent_application_version_evidence_required");
        } else {
            unresolved.push("verify_linked_application_version");
        }
        if !protocol_compatible {
            unresolved.push("protocol_compatibility_unverified");
        }
        if !isolation_satisfied {
            unresolved.push("isolation_controls_unverified");
        }
        let draftable = descriptor.is_some()
            && capabilities
                .iter()
                .all(|candidate| candidate.status == "declared");
        let analysis = Analysis {
            schema_version: 1,
            descriptor_valid: descriptor.is_some(),
            profile_status: descriptor.as_ref().map(Descriptor::profile_status),
            generation_status: if draftable {
                "draft_bundle_supported"
            } else {
                "analysis_only"
            },
            protocol_compatible,
            isolation_satisfied,
            evidence,
            version_evidence,
            capabilities,
            unresolved,
            human_review_required: true,
            production_authorized: false,
        };
        Ok(Self {
            ir_version: 2,
            record: "validated_plan",
            language,
            descriptor: descriptor.map(Descriptor::into_generation_draft),
            legacy_plan,
            artifact_paths: if draftable {
                emit::paths(language)
            } else {
                Vec::new()
            },
            analysis,
        })
    }

    pub fn analysis(&self) -> &Analysis {
        &self.analysis
    }

    pub fn emit(&self) -> Result<Bundle, Issue> {
        emit::emit(self)
    }
}

impl LegacyPlan {
    fn validate(&self) -> Result<(), Issue> {
        let transport = &self.transport.0;
        if !sdk::doc_path(&self.descriptor_ref)
            || !sdk::doc_path(&self.conformance.0.vector_set)
            || !label(&transport.selection)
            || transport.revision.len() > 16
            || transport.revision.is_empty()
            || !transport
                .revision
                .bytes()
                .all(|b| b.is_ascii_digit() || matches!(b, b'.' | b'-'))
            || !labels(&self.unsupported_features)
            || !labels(&self.conformance.0.required_checks)
            || !(1..=MAX_CAPABILITIES).contains(&self.handlers.len())
        {
            return Err(Issue::InvalidInput);
        }
        let mut seen = BTreeSet::new();
        for Object(handler) in &self.handlers {
            if capability_id(&handler.capability).is_none()
                || !seen.insert(&handler.capability)
                || !label(&handler.strategy)
                || !labels(&handler.requirements)
            {
                return Err(Issue::InvalidCapability);
            }
        }
        Ok(())
    }

    fn link(
        &self,
        descriptor: Option<&Descriptor>,
        links: &mut evidence::Links,
    ) -> Result<(), Issue> {
        let transport = &self.transport.0;
        if let Some(descriptor) = descriptor {
            if !descriptor.matches_transport(transport.profile, transport.kind, &transport.revision)
            {
                return Err(Issue::InvalidTransport);
            }
            if !descriptor
                .capabilities()
                .all(|c| self.handlers.iter().any(|h| h.0.capability == c.id))
                || descriptor.capabilities().len() != self.handlers.len()
            {
                return Err(Issue::InvalidCapability);
            }
        }
        for Object(handler) in &self.handlers {
            links
                .entry(handler.capability.clone())
                .or_default()
                .insert("legacy-plan".into());
        }
        Ok(())
    }
}

fn capability_id(id: &str) -> Option<&str> {
    let (head, rest) = id.split_once('.')?;
    (id.len() <= 64 && identifier(head) && !sdk::reserved(head) && rest.split('.').all(identifier))
        .then_some(head)
}

fn label(s: &str) -> bool {
    (1..=64).contains(&s.len())
        && s.bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'_' | b'-'))
}

fn labels(items: &[String]) -> bool {
    items.len() <= 32
        && items.iter().all(|s| label(s))
        && items.iter().collect::<BTreeSet<_>>().len() == items.len()
}
