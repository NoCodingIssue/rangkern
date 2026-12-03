//! Read-only registry catalog and snapshot verification.

use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use super::{
    MAX_MANIFEST_BYTES, generator,
    manifest::{identifier, version},
    sdk::{self, Descriptor, Object, Profile, doc_path, semver},
};

const MAX_CATALOG: usize = 512 * 1024;
const MAX_ENTRIES: usize = 64;
const MAX_ARTIFACTS: usize = 16;
const MAX_DEPTH: usize = 16;
const BUNDLED: &[u8] = include_bytes!("../../../../registry/bundled-v1.json");

#[derive(Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Issue {
    InvalidArguments,
    InvalidCatalog,
    UnsupportedRegistryVersion,
    TooDeep,
    LimitExceeded,
    InvalidDescriptor(sdk::Issue),
    DuplicateEntry,
    VersionConflict,
    InvalidInventory,
    InvalidQuery,
    NotFound,
    AmbiguousVersion,
    MissingArtifact,
    MissingInput,
    UnreadableInput,
    UnsafeInput,
    ChangedInput,
    UnsupportedPlatform,
    UnsupportedArtifact,
    DigestMismatch,
    InvalidBundle(generator::Issue),
}

impl Issue {
    pub fn exit_code(&self) -> u8 {
        match self {
            Self::MissingInput | Self::UnreadableInput => 1,
            _ => 2,
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Document {
    registry_version: u32,
    entries: Vec<Object<Entry>>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Entry {
    descriptor: Object<Descriptor>,
    claims: Object<Claims>,
    artifacts: Vec<Object<Artifact>>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Claims {
    #[serde(deserialize_with = "sdk::token")]
    implementation: Implementation,
    #[serde(deserialize_with = "sdk::token")]
    conformance: ConformanceClaim,
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
enum Implementation {
    MetadataOnly,
    Implemented,
    Fixture,
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
enum ConformanceClaim {
    NotClaimed,
    Claimed,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Artifact {
    path: String,
    bytes: usize,
    sha256: String,
}

/// Registration facts from a trusted compiled runtime. Files cannot supply these.
#[derive(Serialize)]
pub struct NativeEntry {
    pub adapter_id: &'static str,
    pub version: &'static str,
    pub application_id: &'static str,
    pub capabilities: Vec<NativeCapability>,
    pub scope: &'static str,
    pub mcp_versions: &'static [&'static str],
    pub scope_available: bool,
    pub documentation: &'static str,
}

#[derive(Serialize)]
pub struct NativeCapability {
    pub id: &'static str,
    pub mcp_tool: &'static str,
    pub description: &'static str,
}

pub struct Catalog {
    entries: Vec<Object<Entry>>,
    bundled: bool,
}

impl Catalog {
    fn parse(bytes: &[u8], bundled: bool) -> Result<Self, Issue> {
        if bytes.len() > MAX_CATALOG {
            return Err(Issue::LimitExceeded);
        }
        if !crate::json_within_depth(bytes, MAX_DEPTH) {
            return Err(Issue::TooDeep);
        }
        let Object(mut document): Object<Document> =
            serde_json::from_slice(bytes).map_err(|_| Issue::InvalidCatalog)?;
        if document.registry_version != 1 {
            return Err(Issue::UnsupportedRegistryVersion);
        }
        if !(1..=MAX_ENTRIES).contains(&document.entries.len()) {
            return Err(Issue::LimitExceeded);
        }
        let mut versions = BTreeSet::new();
        let mut identities = BTreeMap::new();
        for Object(entry) in &document.entries {
            let descriptor = &entry.descriptor.0;
            descriptor.validate().map_err(Issue::InvalidDescriptor)?;
            if serde_json::to_vec(descriptor)
                .map_err(|_| Issue::InvalidCatalog)?
                .len()
                > MAX_MANIFEST_BYTES
            {
                return Err(Issue::LimitExceeded);
            }
            let id = descriptor.adapter_id();
            let (revision, application, profile) = descriptor.registry_identity();
            if !versions.insert((id, revision)) {
                return Err(Issue::DuplicateEntry);
            }
            if *identities.entry(id).or_insert((application, profile)) != (application, profile) {
                return Err(Issue::VersionConflict);
            }
            let mut paths = BTreeSet::new();
            if entry.artifacts.len() > MAX_ARTIFACTS
                || entry.artifacts.iter().any(|Object(artifact)| {
                    !artifact_path(&artifact.path)
                        || !paths.insert(&artifact.path)
                        || artifact.bytes > generator::MAX_BUNDLE_INPUT
                        || !digest_token(&artifact.sha256)
                })
            {
                return Err(Issue::InvalidInventory);
            }
        }
        document.entries.sort_by(|Object(a), Object(b)| {
            let a = &a.descriptor.0;
            let b = &b.descriptor.0;
            (a.adapter_id(), semver(a.registry_identity().0))
                .cmp(&(b.adapter_id(), semver(b.registry_identity().0)))
        });
        for Object(entry) in &mut document.entries {
            entry
                .artifacts
                .sort_by(|Object(a), Object(b)| a.path.cmp(&b.path));
        }
        Ok(Self {
            entries: document.entries,
            bundled,
        })
    }

    pub fn bundled() -> Result<Self, Issue> {
        Self::parse(BUNDLED, true)
    }

    pub fn load(path: &Path) -> Result<Self, Issue> {
        Self::parse(&read(path, MAX_CATALOG)?, false)
    }

    pub fn validation(&self) -> Value {
        json!({"registry_version":1,"structurally_valid":true,"entries":self.entries.len(),
               "protocol_compatible_entries": self.entries.iter().filter(|Object(entry)| entry.descriptor.0.protocol_compatible()).count(),
               "host_platform_matches": self.entries.iter().filter(|Object(entry)| entry.descriptor.0.platform_matches_host()).count(),
               "production_authorized":false})
    }

    pub fn list(&self, query: Option<&str>, native: &[NativeEntry]) -> Result<Value, Issue> {
        if query.is_some_and(|term| {
            !(1..=64).contains(&term.len())
                || !term
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
        }) {
            return Err(Issue::InvalidQuery);
        }
        let query = query.map(str::to_ascii_lowercase);
        let matches = |value: &str| query.as_ref().is_none_or(|term| value.contains(term));
        let mut out = Vec::new();
        for Object(entry) in &self.entries {
            let desc = &entry.descriptor.0;
            if matches(desc.adapter_id())
                || matches(desc.registry_identity().1)
                || desc
                    .capabilities()
                    .any(|capability| matches(&capability.id))
            {
                out.push((
                    desc.adapter_id(),
                    semver(desc.registry_identity().0),
                    self.summary(entry),
                ));
            }
        }
        if self.bundled {
            for entry in native {
                if matches(entry.adapter_id)
                    || matches(entry.application_id)
                    || entry
                        .capabilities
                        .iter()
                        .any(|capability| matches(capability.id))
                {
                    out.push((
                        entry.adapter_id,
                        semver(entry.version),
                        native_summary(entry),
                    ));
                }
            }
        }
        out.sort_by_key(|row| (row.0, row.1));
        let entries: Vec<_> = out.into_iter().map(|row| row.2).collect();
        Ok(
            json!({"registry_version":1,"source":self.source(),"entries":entries,"production_authorized":false}),
        )
    }

    pub fn describe(
        &self,
        id: &str,
        revision: Option<&str>,
        native: &[NativeEntry],
    ) -> Result<Value, Issue> {
        selection(id, revision)?;
        if self.bundled
            && let Some(entry) = native
                .iter()
                .find(|entry| entry.adapter_id == id && revision.is_none_or(|v| entry.version == v))
        {
            let mut report = native_summary(entry);
            report["native_registration"] = json!(entry);
            return Ok(
                json!({"registry_version":1,"source":self.source(),"entry":report,"production_authorized":false}),
            );
        }
        let entry = self.entry(id, revision)?;
        let mut report = self.summary(entry);
        report["descriptor"] = json!(entry.descriptor);
        report["artifacts"] = json!(entry.artifacts);
        report["claims"] = json!(entry.claims);
        Ok(
            json!({"registry_version":1,"source":self.source(),"entry":report,"production_authorized":false}),
        )
    }

    pub fn verify_artifact(
        &self,
        id: &str,
        revision: &str,
        key: &str,
        input: &Path,
    ) -> Result<Value, Issue> {
        selection(id, Some(revision))?;
        if !artifact_path(key) {
            return Err(Issue::InvalidInventory);
        }
        let entry = self.entry(id, Some(revision))?;
        let artifact = entry
            .artifacts
            .iter()
            .find(|Object(artifact)| artifact.path == key)
            .ok_or(Issue::MissingArtifact)?;
        let bytes = read(input, generator::MAX_BUNDLE_INPUT)?;
        if !text_artifact(key, &bytes) {
            return Err(Issue::UnsupportedArtifact);
        }
        let digest = sha256(&bytes);
        if bytes.len() != artifact.0.bytes || digest != artifact.0.sha256 {
            return Err(Issue::DigestMismatch);
        }
        Ok(
            json!({"registry_version":1,"source":self.source(),"adapter_id":id,"version":revision,
                  "artifact":key,"bytes":bytes.len(),"sha256":digest,"digest_verified":true,
                  "canonical_verified":false,"publisher_verified":false,"production_authorized":false}),
        )
    }

    fn entry(&self, id: &str, revision: Option<&str>) -> Result<&Entry, Issue> {
        let mut matches = self.entries.iter().filter(|Object(entry)| {
            let descriptor = &entry.descriptor.0;
            descriptor.adapter_id() == id
                && revision.is_none_or(|v| descriptor.registry_identity().0 == v)
        });
        let entry = matches.next().ok_or(Issue::NotFound)?;
        if matches.next().is_some() {
            return Err(Issue::AmbiguousVersion);
        }
        Ok(&entry.0)
    }

    fn summary(&self, entry: &Entry) -> Value {
        let desc = &entry.descriptor.0;
        let id = desc.adapter_id();
        let (version, application, profile) = desc.registry_identity();
        let status = if self.bundled && version == "1.0.0" {
            match id {
                "git-cli" | "sqlite-cli" => "test_only_fixture",
                "blender" => "experimental_fixture",
                "document" => "synthetic_fixture",
                _ => "metadata_only",
            }
        } else {
            "metadata_only"
        };
        json!({"adapter_id":id,"version":version,"application_id":application,"profile":profile,
              "capabilities":desc.capabilities().map(|cap| cap.id.as_str()).collect::<Vec<_>>(),
              "sdk_version":1,"protocol_compatible":desc.protocol_compatible(),
              "host_platform_matches":desc.platform_matches_host(),"implementation_status":status,
              "conformance_status":if status == "metadata_only" {"not_established"} else {"project_fixture_tested"},
              "artifact_status":if entry.artifacts.is_empty() {"not_listed"} else {"declared"},
              "static_registration":false,"production_authorized":false})
    }

    fn source(&self) -> &'static str {
        if self.bundled {
            "bundled"
        } else {
            "local_metadata"
        }
    }
}

fn native_summary(entry: &NativeEntry) -> Value {
    json!({"adapter_id":entry.adapter_id,"version":entry.version,"application_id":entry.application_id,
           "profile":Profile::NativeInProcess,"capabilities":entry.capabilities.iter().map(|cap|cap.id).collect::<Vec<_>>(),
           "implementation_status":"compiled_native","conformance_status":"project_native_tested",
           "static_registration":true,"scope_available":entry.scope_available,"scope":entry.scope,
           "required_permissions":["filesystem_read"],"artifact_status":"not_listed","production_authorized":false})
}

fn selection(id: &str, revision: Option<&str>) -> Result<(), Issue> {
    if !identifier(id) || revision.is_some_and(|revision| !version(revision)) {
        return Err(Issue::InvalidArguments);
    }
    Ok(())
}

fn artifact_path(value: &str) -> bool {
    doc_path(value)
        && [".json", ".rs", ".py", ".md", ".txt"]
            .iter()
            .any(|ext| value.ends_with(ext))
}

fn digest_token(value: &str) -> bool {
    value.len() == 64
        && value
            .bytes()
            .all(|b| b.is_ascii_digit() || matches!(b, b'a'..=b'f'))
}

fn sha256(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

fn text_artifact(key: &str, bytes: &[u8]) -> bool {
    std::str::from_utf8(bytes).is_ok()
        && !bytes
            .iter()
            .any(|&b| b.is_ascii_control() && !matches!(b, b'\n' | b'\r' | b'\t'))
        && (!key.ends_with(".json")
            || (crate::json_within_depth(bytes, 32)
                && serde_json::from_slice::<serde::de::IgnoredAny>(bytes).is_ok()))
}

pub fn verify_bundle(input: &Path, plan: &Path, recipe: Option<&Path>) -> Result<Value, Issue> {
    let supplied = read(input, generator::MAX_BUNDLE_INPUT)?;
    let plan =
        generator::Plan::parse(&read(plan, generator::MAX_INPUT)?).map_err(Issue::InvalidBundle)?;
    let (id, version) = plan
        .descriptor_identity()
        .ok_or(Issue::InvalidBundle(generator::Issue::MissingDescriptor))?;
    let (id, version) = (id.to_owned(), version.to_owned());
    let recipe = recipe
        .map(|path| read(path, generator::MAX_RECIPE_INPUT))
        .transpose()?;
    generator::verify_bundle_snapshot(&supplied, plan, recipe.as_deref())
        .map_err(Issue::InvalidBundle)?;
    Ok(
        json!({"registry_version":1,"adapter_id":id,"version":version,"canonical_verified":true,"bundle_sha256":sha256(&supplied),
              "bytes":supplied.len(),"publisher_verified":false,"production_authorized":false}),
    )
}

#[cfg(unix)]
fn read(path: &Path, max: usize) -> Result<Vec<u8>, Issue> {
    use crate::scoped::{self, AccessError};
    if path
        .as_os_str()
        .as_encoded_bytes()
        .windows(3)
        .any(|bytes| bytes == b"://")
    {
        return Err(Issue::UnsafeInput);
    }
    scoped::read_selected(path, max)
        .map_err(|issue| match issue {
            AccessError::PathDenied | AccessError::UnsafeEntry => Issue::UnsafeInput,
            AccessError::TooLarge => Issue::LimitExceeded,
            AccessError::Changed => Issue::ChangedInput,
            AccessError::Unreadable => Issue::UnreadableInput,
        })?
        .ok_or(Issue::MissingInput)
}

#[cfg(not(unix))]
fn read(_: &Path, _: usize) -> Result<Vec<u8>, Issue> {
    Err(Issue::UnsupportedPlatform)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn local(document: &Value) -> Result<Catalog, Issue> {
        Catalog::parse(&serde_json::to_vec(document).unwrap(), false)
    }

    fn descriptor() -> Value {
        serde_json::from_slice::<Value>(BUNDLED).unwrap()["entries"][0].clone()
    }

    #[test]
    fn local_claims_cannot_supply_review_or_registration() {
        let entry = descriptor();
        assert_eq!(entry["claims"]["conformance"], "claimed");
        let data = json!({"registry_version":1,"entries":[entry]});
        let id = data["entries"][0]["descriptor"]["adapter_id"]
            .as_str()
            .unwrap();
        let report = local(&data).unwrap().describe(id, None, &[]).unwrap();
        assert_eq!(report["entry"]["conformance_status"], "not_established");
        assert_eq!(report["entry"]["static_registration"], false);
        let mut forged = data;
        forged["entries"][0]["claims"]["production_authorized"] = json!(true);
        assert!(matches!(local(&forged), Err(Issue::InvalidCatalog)));
    }

    #[test]
    fn numeric_order_and_exact_selection_are_deterministic() {
        let mut a = descriptor();
        let mut b = a.clone();
        a["descriptor"]["adapter_version"] = json!("1.10.0");
        b["descriptor"]["adapter_version"] = json!("1.2.0");
        let id = a["descriptor"]["adapter_id"].as_str().unwrap().to_owned();
        let mut input = json!({"registry_version":1,"entries":[a,b]});
        let catalog = local(&input).unwrap();
        assert_eq!(
            catalog.list(None, &[]).unwrap()["entries"][0]["version"],
            "1.2.0"
        );
        assert_eq!(
            catalog.describe(&id, None, &[]),
            Err(Issue::AmbiguousVersion)
        );
        assert_eq!(
            catalog.describe(&id, Some("1.10.0"), &[]).unwrap()["entry"]["version"],
            "1.10.0"
        );
        input["entries"][1]["descriptor"]["application_id"] = json!("different");
        assert!(matches!(local(&input), Err(Issue::VersionConflict)));
        input["entries"][1] = input["entries"][0].clone();
        assert!(matches!(local(&input), Err(Issue::DuplicateEntry)));
    }

    #[test]
    fn catalog_rejects_non_objects_and_duplicate_keys() {
        for bytes in [
            b"[1, []]".as_slice(),
            br#"{"registry_version":1,"registry_version":1,"entries":[]}"#,
        ] {
            assert!(matches!(
                Catalog::parse(bytes, false),
                Err(Issue::InvalidCatalog)
            ));
        }
        assert!(matches!(
            Catalog::parse(&vec![b' '; MAX_CATALOG + 1], false),
            Err(Issue::LimitExceeded)
        ));
        let deep = "[".repeat(MAX_DEPTH + 1) + &"]".repeat(MAX_DEPTH + 1);
        assert!(matches!(
            Catalog::parse(deep.as_bytes(), false),
            Err(Issue::TooDeep)
        ));
    }
}
