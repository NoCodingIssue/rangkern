use std::collections::{BTreeMap, BTreeSet, btree_map::Entry};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::{Issue, decode, digest};
use crate::adapter::{
    generator::{Language, MAX_CAPABILITIES, capability_id, labels},
    manifest::{Permission, identifier, version},
    sdk::{self, Descriptor, Isolation, Object, Profile},
};

const EXCERPT_BYTES: usize = 8 * 1024;
const TOTAL_EVIDENCE: usize = 64 * 1024;
const PACKET_BYTES: usize = 192 * 1024;
const PACKET_DOMAIN: &[u8] = b"AgentForge analysis packet v1\0";
const RESPONSE_SCHEMA: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../schemas/analysis-result-v1.schema.json"
));

#[derive(Clone, Copy, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Kind {
    CliHelp,
    ApiDocumentation,
    SourceExcerpt,
    StructuredApi,
    McpTools,
    SdkDescriptor,
    ApplicationVersion,
}

#[derive(Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Behavior {
    ReadOnly,
    Mutating,
    Unknown,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Application {
    pub(super) id: String,
    pub(super) namespace: String,
    pub(super) version: Option<String>,
    #[serde(deserialize_with = "sdk::token")]
    pub(super) profile: Profile,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Evidence {
    id: String,
    #[serde(deserialize_with = "sdk::token")]
    kind: Kind,
    source: String,
    version: Option<String>,
    source_line: u32,
    content: String,
    omissions: Vec<String>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Candidate {
    pub(super) capability: String,
    #[serde(deserialize_with = "sdk::token")]
    pub(super) behavior: Behavior,
    #[serde(deserialize_with = "sdk::tokens")]
    pub(super) permissions: Vec<Permission>,
    #[serde(deserialize_with = "sdk::tokens")]
    pub(super) isolation: Vec<Isolation>,
    pub(super) evidence: Vec<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Input {
    evidence_version: u16,
    application: Object<Application>,
    #[serde(default, deserialize_with = "sdk::token")]
    language: Language,
    evidence: Vec<Object<Evidence>>,
    candidates: Vec<Object<Candidate>>,
    unresolved_questions: Vec<String>,
}

#[derive(Serialize)]
pub(super) struct Reference {
    pub(super) id: String,
    pub(super) kind: Kind,
    pub(super) source: String,
    pub(super) version: Option<String>,
    source_line: u32,
    pub(super) lines: u32,
    pub(super) sha256: String,
    bytes: usize,
    omissions: Vec<String>,
}

#[derive(Serialize)]
pub struct Packet {
    pub(super) packet_id: String,
    #[serde(flatten)]
    pub(super) body: Body,
}

#[derive(Serialize)]
pub(super) struct Body {
    packet_version: u16,
    pub(super) application: Application,
    pub(super) language: Language,
    pub(super) evidence: Vec<Reference>,
    pub(super) contents: BTreeMap<String, String>,
    pub(super) candidates: Vec<Object<Candidate>>,
    pub(super) unresolved_questions: Vec<String>,
    required_reviews: [&'static str; 4],
    profiles: [Profile; 7],
    response_schema: Value,
    truncated: bool,
    supplied_content_bytes: usize,
    unique_content_bytes: usize,
    duplicate_content_bytes: usize,
    production_authorized: bool,
}

impl Packet {
    pub fn parse(bytes: &[u8]) -> Result<Self, Issue> {
        let Object(input): Object<Input> = decode(bytes, Issue::InvalidPacket)?;
        let application = input.application.0;
        if input.evidence_version != 1
            || !identifier(&application.id)
            || !identifier(&application.namespace)
            || sdk::reserved(&application.namespace)
            || application.version.as_deref().is_some_and(|v| !version(v))
            || !labels(&input.unresolved_questions)
            || input.evidence.is_empty()
            || input.evidence.len() > 12
            || input.candidates.len() > MAX_CAPABILITIES
        {
            return Err(Issue::InvalidPacket);
        }
        let mut evidence = Vec::new();
        let mut contents = BTreeMap::new();
        let mut evidence_ids = BTreeSet::new();
        let mut supplied_content_bytes = 0;
        for Object(item) in input.evidence {
            supplied_content_bytes += item.content.len();
            if item.content.len() > EXCERPT_BYTES || supplied_content_bytes > TOTAL_EVIDENCE {
                return Err(Issue::InputLimit);
            }
            let (reference, content) = item.normalize()?;
            if !evidence_ids.insert(reference.id.clone()) {
                return Err(Issue::InvalidEvidence);
            }
            match contents.entry(reference.sha256.clone()) {
                Entry::Vacant(entry) => {
                    entry.insert(content);
                }
                Entry::Occupied(entry) if entry.get() == &content => {}
                Entry::Occupied(_) => return Err(Issue::InvalidEvidence),
            }
            evidence.push(reference);
        }
        if evidence
            .iter()
            .filter(|reference| matches!(reference.kind, Kind::ApplicationVersion))
            .count()
            > 8
        {
            return Err(Issue::InputLimit);
        }
        let mut capability_ids = BTreeSet::new();
        for Object(candidate) in &input.candidates {
            if capability_id(&candidate.capability) != Some(application.namespace.as_str())
                || !capability_ids.insert(&candidate.capability)
                || !unique(&candidate.permissions, 4)
                || !unique(&candidate.isolation, 6)
                || candidate.behavior == Behavior::ReadOnly
                    && candidate.permissions.contains(&Permission::FilesystemWrite)
            {
                return Err(Issue::InvalidCapability);
            }
            if candidate.evidence.is_empty()
                || !unique(&candidate.evidence, 8)
                || !candidate
                    .evidence
                    .iter()
                    .all(|id| evidence_ids.contains(id))
            {
                return Err(Issue::EvidenceReference);
            }
        }
        let unique_content_bytes = contents.values().map(String::len).sum();
        // The duplicate count excludes any bytes removed by CRLF normalization.
        let normalized_bytes: usize = evidence.iter().map(|item| item.bytes).sum();
        let response_schema =
            serde_json::from_str(RESPONSE_SCHEMA).map_err(|_| Issue::InvalidArtifact)?;
        let body = Body {
            packet_version: 1,
            application,
            language: input.language,
            evidence,
            contents,
            candidates: input.candidates,
            unresolved_questions: input.unresolved_questions,
            required_reviews: [
                "source_interpretation",
                "permissions_and_isolation",
                "runtime_identity_and_scope",
                "independent_conformance",
            ],
            profiles: [
                Profile::NativeInProcess,
                Profile::ExternalCli,
                Profile::AuthenticatedLocalIpc,
                Profile::ApplicationApi,
                Profile::NativeLibrary,
                Profile::ExistingMcp,
                Profile::GuiAutomation,
            ],
            response_schema,
            truncated: false,
            supplied_content_bytes,
            unique_content_bytes,
            duplicate_content_bytes: normalized_bytes - unique_content_bytes,
            production_authorized: false,
        };
        let canonical = serde_json::to_vec(&body).map_err(|_| Issue::InvalidArtifact)?;
        // The envelope adds a fixed-length hexadecimal identifier and LF.
        if canonical.len() + 85 > PACKET_BYTES {
            return Err(Issue::OutputLimit);
        }
        let packet_id = digest(PACKET_DOMAIN, &canonical);
        Ok(Self { packet_id, body })
    }
}

impl Evidence {
    fn normalize(self) -> Result<(Reference, String), Issue> {
        let content = self.content.replace("\r\n", "\n");
        if !identifier(&self.id)
            || matches!(self.id.as_str(), "sdk-descriptor" | "legacy-plan")
            || !sdk::doc_path(&self.source)
            || self.version.as_deref().is_some_and(|v| !version(v))
            || self.source_line == 0
            || self.source_line > 1_000_000
            || !labels(&self.omissions)
            || content.trim().is_empty()
            || content
                .chars()
                .any(|c| c.is_control() && !matches!(c, '\t' | '\n'))
        {
            return Err(Issue::InvalidEvidence);
        }
        if matches!(self.kind, Kind::SdkDescriptor) {
            Descriptor::parse(content.as_bytes()).map_err(|_| Issue::InvalidDescriptor)?;
        }
        Ok((
            Reference {
                id: self.id,
                kind: self.kind,
                source: self.source,
                version: self.version,
                source_line: self.source_line,
                lines: content.lines().count() as u32,
                sha256: digest(b"", content.as_bytes()),
                bytes: content.len(),
                omissions: self.omissions,
            },
            content,
        ))
    }
}

pub(super) fn unique<T: Ord>(items: &[T], max: usize) -> bool {
    items.len() <= max && items.iter().collect::<BTreeSet<_>>().len() == items.len()
}
