use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::{
    Issue, decode,
    packet::{Behavior, Kind, Packet, unique},
};
use crate::adapter::{
    generator::{MAX_CAPABILITIES, Plan, capability_id, emit::tool_names, labels},
    sdk::{self, Descriptor, Object},
};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ResultInput {
    analysis_version: u16,
    packet_id: String,
    descriptor: Option<Object<Descriptor>>,
    operations: Vec<Object<Operation>>,
}

#[derive(Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
enum Status {
    Proposed,
    Unsupported,
    Unresolved,
}

#[derive(Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
enum Claim {
    DocumentedFact,
    EvidenceBackedProposal,
    UnverifiedInference,
    Unknown,
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
enum ReviewStatus {
    Required,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Operation {
    capability: String,
    #[serde(deserialize_with = "sdk::token")]
    status: Status,
    #[serde(deserialize_with = "sdk::token")]
    claim: Claim,
    #[serde(deserialize_with = "sdk::token")]
    behavior: Behavior,
    citations: Vec<Object<Citation>>,
    implementation_requirements: Vec<String>,
    unsupported_features: Vec<String>,
    uncertainties: Vec<String>,
    conformance_tests: Vec<String>,
    #[serde(deserialize_with = "sdk::token")]
    review_status: ReviewStatus,
}

#[derive(PartialEq, Eq, Ord, PartialOrd, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Citation {
    evidence_id: String,
    first_line: u32,
    last_line: u32,
}

#[derive(Serialize)]
pub struct Review {
    schema_version: u16,
    packet_id: String,
    status: &'static str,
    evidence_references_valid: bool,
    factual_claims_verified: bool,
    human_review_required: bool,
    production_authorized: bool,
    unresolved: Vec<&'static str>,
    evidence_questions: Vec<String>,
    operations: Vec<Object<Operation>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    plan: Option<Value>,
}

impl Packet {
    pub fn review(&self, bytes: &[u8]) -> Result<Review, Issue> {
        let Object(input): Object<ResultInput> = decode(bytes, Issue::InvalidResult)?;
        if input.analysis_version != 1 || !(1..=MAX_CAPABILITIES).contains(&input.operations.len())
        {
            return Err(Issue::InvalidResult);
        }
        if self.packet_id != input.packet_id {
            return Err(Issue::PacketMismatch);
        }
        let descriptor = input.descriptor.map(|item| item.0);
        self.validate_descriptor(descriptor.as_ref())?;
        let mut ids = BTreeSet::new();
        let mut unresolved = vec!["verify_claims_and_deployment_requirements"];
        if self.body.application.version.is_none() {
            unresolved.push("application_version_unverified");
        }
        if let Some(descriptor) = &descriptor {
            if !descriptor.protocol_compatible() {
                unresolved.push("protocol_compatibility_unverified");
            }
            if !descriptor.isolation_satisfied() {
                unresolved.push("isolation_controls_unverified");
            }
        }
        let mut proposed = 0;
        let mut blocked = self.body.candidates.is_empty();
        if blocked {
            unresolved.push("select_candidate_constraints");
        }
        for Object(operation) in &input.operations {
            if !ids.insert(operation.capability.as_str()) {
                return Err(Issue::InvalidCapability);
            }
            let contract = descriptor
                .as_ref()
                .and_then(|d| d.capabilities().find(|cap| cap.id == operation.capability));
            self.validate_operation(operation, contract)?;
            if operation.status == Status::Proposed {
                proposed += 1;
            }
            if operation.status == Status::Unresolved
                || operation.claim == Claim::UnverifiedInference
            {
                blocked = true;
            }
        }
        if proposed != descriptor.as_ref().map_or(0, |d| d.capabilities().len())
            || !self
                .body
                .candidates
                .iter()
                .all(|Object(c)| ids.contains(c.capability.as_str()))
        {
            return Err(Issue::InvalidResult);
        }
        let plan = if !blocked {
            descriptor
                .map(|descriptor| self.make_plan(descriptor, &input.operations))
                .transpose()?
        } else {
            None
        };
        if plan.is_none() {
            unresolved.push("no_validated_draft_plan");
        }

        let review = Review {
            schema_version: 1,
            packet_id: self.packet_id.clone(),
            status: if plan.is_some() {
                "draft_plan_ready"
            } else {
                "needs_review"
            },
            evidence_references_valid: true,
            factual_claims_verified: false,
            human_review_required: true,
            production_authorized: false,
            unresolved,
            evidence_questions: self.body.unresolved_questions.clone(),
            operations: input.operations,
            plan,
        };
        if serde_json::to_vec(&review)
            .map_err(|_| Issue::InvalidArtifact)?
            .len()
            >= 192 * 1024
        {
            return Err(Issue::OutputLimit);
        }
        Ok(review)
    }

    fn validate_descriptor(&self, descriptor: Option<&Descriptor>) -> Result<(), Issue> {
        let Some(descriptor) = descriptor else {
            return Ok(());
        };
        descriptor
            .validate()
            .map_err(|_| Issue::InvalidDescriptor)?;
        if serde_json::to_vec(descriptor)
            .map_err(|_| Issue::InvalidDescriptor)?
            .len()
            > crate::adapter::MAX_MANIFEST_BYTES
        {
            return Err(Issue::InvalidDescriptor);
        }
        let app = &self.body.application;
        if descriptor.adapter_id() != app.namespace
            || !descriptor.matches_application(&app.id, app.profile, app.version.as_deref())
        {
            return Err(Issue::RequirementConflict);
        }
        // A deliberately small ASCII prose grammar. These descriptions are
        // still untrusted and never enter generated source or review plans.
        if descriptor.descriptions().any(|text| {
            !text.bytes().all(|byte| {
                byte.is_ascii_alphanumeric()
                    || matches!(byte, b' ' | b'.' | b',' | b'(' | b')' | b'-' | b'_')
            })
        }) {
            return Err(Issue::InvalidResult);
        }
        Ok(())
    }

    fn validate_operation(
        &self,
        operation: &Operation,
        contract: Option<&sdk::Capability>,
    ) -> Result<(), Issue> {
        if capability_id(&operation.capability) != Some(self.body.application.namespace.as_str()) {
            return Err(Issue::InvalidCapability);
        }
        let proposed = operation.status == Status::Proposed;
        if proposed != contract.is_some()
            || proposed
                && (operation.behavior == Behavior::Unknown
                    || operation.claim == Claim::Unknown
                    || operation.implementation_requirements.is_empty()
                    || operation.conformance_tests.is_empty())
            || operation.status == Status::Unsupported && operation.unsupported_features.is_empty()
            || operation.status == Status::Unresolved && operation.uncertainties.is_empty()
            || [
                &operation.implementation_requirements,
                &operation.unsupported_features,
                &operation.uncertainties,
                &operation.conformance_tests,
            ]
            .into_iter()
            .any(|items| !labels(items))
        {
            return Err(Issue::InvalidResult);
        }
        let cited = self.validate_citations(&operation.citations)?;
        if let Some(contract) = contract {
            let agrees = matches!(
                (operation.behavior, contract.declared_behavior()),
                (Behavior::ReadOnly, "declared_read_only")
                    | (Behavior::Mutating, "declared_mutating")
            );
            if !agrees {
                return Err(Issue::BehaviorConflict);
            }
        }
        if self.body.candidates.is_empty() {
            return Ok(());
        }
        let approved = self
            .body
            .candidates
            .iter()
            .map(|c| &c.0)
            .find(|c| c.capability == operation.capability)
            .ok_or(Issue::UnapprovedCapability)?;
        if !approved
            .evidence
            .iter()
            .all(|id| cited.contains(id.as_str()))
        {
            return Err(Issue::EvidenceReference);
        }
        if operation.behavior != Behavior::Unknown && approved.behavior != operation.behavior {
            return Err(Issue::BehaviorConflict);
        }
        if let Some(contract) = contract {
            let expected_permissions: BTreeSet<_> = approved.permissions.iter().collect();
            let expected_isolation: BTreeSet<_> = approved.isolation.iter().collect();
            if contract.permissions.iter().collect::<BTreeSet<_>>() != expected_permissions
                || contract.isolation.iter().collect::<BTreeSet<_>>() != expected_isolation
            {
                return Err(Issue::RequirementConflict);
            }
        }
        Ok(())
    }

    fn validate_citations<'a>(
        &self,
        citations: &'a [Object<Citation>],
    ) -> Result<BTreeSet<&'a str>, Issue> {
        let unique_citations: Vec<_> = citations.iter().map(|item| &item.0).collect();
        if citations.is_empty() || !unique(&unique_citations, 8) {
            return Err(Issue::EvidenceReference);
        }
        let mut cited = BTreeSet::new();
        for Object(citation) in citations {
            let evidence = self
                .body
                .evidence
                .iter()
                .find(|item| item.id == citation.evidence_id)
                .ok_or(Issue::EvidenceReference)?;
            if citation.first_line == 0
                || citation.last_line < citation.first_line
                || citation.last_line > evidence.lines
            {
                return Err(Issue::EvidenceReference);
            }
            let content = &self.body.contents[&evidence.sha256];
            if !content
                .lines()
                .skip(citation.first_line as usize - 1)
                .take((citation.last_line - citation.first_line + 1) as usize)
                .any(|line| !line.trim().is_empty())
            {
                return Err(Issue::EvidenceReference);
            }
            cited.insert(citation.evidence_id.as_str());
        }
        Ok(cited)
    }

    fn make_plan(
        &self,
        descriptor: Descriptor,
        operations: &[Object<Operation>],
    ) -> Result<Value, Issue> {
        tool_names(&descriptor)?;
        // A phase 6A/6B authored plan carries references, not the underlying source.
        let evidence: Vec<_> = self.body.evidence.iter().map(|item| json!({
            "id":item.id,
            "kind":"structured_definitions",
            "excerpt":format!("Packet {} source {} digest {}.", self.packet_id, item.source, item.sha256)
        })).collect();
        let version_evidence: Vec<_> = self
            .body
            .evidence
            .iter()
            .filter(|item| {
                matches!(item.kind, Kind::ApplicationVersion)
                    && item.version.is_some()
                    && item.version == self.body.application.version
            })
            .map(|item| &item.id)
            .collect();
        let operations: Vec<_> = operations
            .iter()
            .map(|item| &item.0)
            .filter(|item| item.status == Status::Proposed)
            .map(|item| {
                let refs: BTreeSet<_> = item
                    .citations
                    .iter()
                    .map(|citation| &citation.0.evidence_id)
                    .collect();
                json!({"capability":item.capability, "evidence":refs})
            })
            .collect();
        let plan = json!({
            "ir_version":2,
            "language":self.body.language,
            "descriptor":descriptor.into_generation_draft(),
            "evidence":evidence,
            "operations":operations,
            "version_evidence":version_evidence
        });
        let bytes = serde_json::to_vec(&plan).map_err(|_| Issue::InvalidArtifact)?;
        Plan::parse(&bytes)?;
        Ok(plan)
    }
}
