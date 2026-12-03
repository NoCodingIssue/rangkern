use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use super::{
    Issue, MAX_CAPABILITIES,
    sdk::{self, Object},
};
use crate::adapter::manifest::identifier;

const MAX_EXCERPT: usize = 8 * 1024;
const MAX_EVIDENCE: usize = 64 * 1024;

#[derive(Clone, Copy, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
enum Kind {
    CliHelp,
    ApiDocumentation,
    SourceExcerpt,
    StructuredDefinitions,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Evidence {
    id: String,
    #[serde(deserialize_with = "sdk::token")]
    kind: Kind,
    excerpt: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Proposal {
    capability: String,
    evidence: Vec<String>,
}

#[derive(Serialize)]
pub(super) struct Reference {
    pub(super) id: String,
    kind: Kind,
    excerpt_bytes: usize,
    interpretation: &'static str,
}

pub(super) type Links = BTreeMap<String, BTreeSet<String>>;

pub(super) fn collect(
    evidence: Vec<Object<Evidence>>,
    proposals: Vec<Object<Proposal>>,
    namespace: Option<&str>,
) -> Result<(Vec<Reference>, Links), Issue> {
    if evidence.len() > 12 || proposals.len() > MAX_CAPABILITIES {
        return Err(Issue::InputLimit);
    }
    let mut references = Vec::new();
    let mut links = Links::new();
    let mut ids = BTreeSet::new();
    let mut total = 0;
    for Object(Evidence { id, kind, excerpt }) in evidence {
        total += excerpt.len();
        if excerpt.is_empty() || excerpt.len() > MAX_EXCERPT || total > MAX_EVIDENCE {
            return Err(Issue::InputLimit);
        }
        if !identifier(&id)
            || matches!(id.as_str(), "sdk-descriptor" | "legacy-plan")
            || !ids.insert(id.clone())
        {
            return Err(Issue::InvalidEvidence);
        }
        let interpretation = match (kind, namespace) {
            (Kind::CliHelp, Some(namespace)) => {
                for name in command_names(&excerpt) {
                    let candidate = format!("{namespace}.{name}");
                    if super::capability_id(&candidate) != Some(namespace) {
                        return Err(Issue::InvalidCapability);
                    }
                    links.entry(candidate).or_default().insert(id.clone());
                    if links.len() > MAX_CAPABILITIES {
                        return Err(Issue::InputLimit);
                    }
                }
                "command_names_only"
            }
            (Kind::CliHelp, None) => "namespace_required",
            _ => "human_interpretation_required",
        };
        references.push(Reference {
            id,
            kind,
            excerpt_bytes: excerpt.len(),
            interpretation,
        });
    }
    let mut seen = BTreeSet::new();
    for Object(Proposal {
        capability,
        evidence,
    }) in proposals
    {
        let prefix = super::capability_id(&capability).ok_or(Issue::InvalidCapability)?;
        if namespace != Some(prefix) || !seen.insert(capability.clone()) {
            return Err(Issue::InvalidCapability);
        }
        let sources: BTreeSet<_> = evidence.iter().collect();
        if !(1..=8).contains(&sources.len())
            || sources.len() != evidence.len()
            || !sources.iter().all(|id| ids.contains(*id))
        {
            return Err(Issue::InvalidEvidence);
        }
        links.entry(capability).or_default().extend(evidence);
    }
    Ok((references, links))
}

// One exact "Commands:" section, followed by contiguous rows of the form
// "  name  description". Interpret the name only. Prose is never templated.
fn command_names(excerpt: &str) -> impl Iterator<Item = &str> {
    excerpt
        .lines()
        .skip_while(|line| *line != "Commands:")
        .skip(1)
        .map_while(|line| {
            let (name, description) = line.strip_prefix("  ")?.split_once("  ")?;
            (identifier(name) && !description.trim().is_empty()).then_some(name)
        })
}
