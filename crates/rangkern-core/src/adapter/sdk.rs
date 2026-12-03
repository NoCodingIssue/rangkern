//! Offline, authority-free descriptions of application integrations.
use std::{
    collections::{BTreeMap, BTreeSet},
    fmt,
    path::Path,
};

use serde::{
    Deserialize, Deserializer, Serialize,
    de::{MapAccess, Visitor, value::StringDeserializer},
};
use serde_json::Value;

use super::{
    Manifest, ManifestError, ResourceLimits,
    manifest::{Architecture, OperatingSystem, Permission, builtin_namespace, identifier, version},
};

const LIMIT: usize = super::MAX_MANIFEST_BYTES;
const DEPTH: usize = 10;
const IPC_RECORD_BYTES: usize = 3936;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Issue {
    InvalidArguments,
    FileUnreadable,
    TooLarge,
    TooDeep,
    InvalidJson,
    InvalidShape,
    UnsupportedSchemaVersion,
    InvalidIdentifier,
    ReservedNamespace,
    InvalidVersionRange,
    InvalidProtocol,
    InvalidSession,
    InvalidLimits,
    InvalidMetadata,
    DuplicateItem,
    DuplicateCapability,
    InvalidPermission,
    InvalidField,
    UnknownCapability,
    InvalidRecord,
}

pub(super) use crate::strict_json::Object;

pub(super) fn token<'de, D: Deserializer<'de>, T: Deserialize<'de>>(
    decoder: D,
) -> Result<T, D::Error> {
    T::deserialize(StringDeserializer::<D::Error>::new(String::deserialize(
        decoder,
    )?))
}

pub(super) fn tokens<'de, D: Deserializer<'de>, T: Deserialize<'de>>(
    decoder: D,
) -> Result<Vec<T>, D::Error> {
    #[derive(Deserialize)]
    #[serde(transparent, bound(deserialize = "T: Deserialize<'de>"))]
    struct Token<T>(#[serde(deserialize_with = "token")] T);
    Vec::<Token<T>>::deserialize(decoder).map(|values| values.into_iter().map(|v| v.0).collect())
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Descriptor {
    sdk_version: u32,
    adapter_id: String,
    adapter_version: String,
    application_id: String,
    application_versions: Object<VersionRange>,
    #[serde(deserialize_with = "token")]
    profile: Profile,
    protocol: Object<Protocol>,
    platforms: Vec<Object<Platform>>,
    resources: Object<ResourceLimits>,
    session: Object<Session>,
    capabilities: Vec<Object<Capability>>,
    documentation: Vec<String>,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct VersionRange {
    min: String,
    max: String,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Profile {
    NativeInProcess,
    ExternalCli,
    AuthenticatedLocalIpc,
    ApplicationApi,
    NativeLibrary,
    ExistingMcp,
    GuiAutomation,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ProfileStatus {
    Implemented,
    Experimental,
    DeclarativeOnly,
    Planned,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum ProtocolKind {
    Host,
    AdapterTransport,
    ApplicationSession,
    ApplicationApi,
    NativeAbi,
    Mcp,
    GuiProvider,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Protocol {
    #[serde(deserialize_with = "token")]
    kind: ProtocolKind,
    versions: Vec<String>,
}

#[derive(Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(deny_unknown_fields)]
struct Platform {
    #[serde(deserialize_with = "token")]
    os: OperatingSystem,
    #[serde(deserialize_with = "token")]
    arch: Architecture,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(tag = "mode", rename_all = "snake_case", deny_unknown_fields)]
enum Session {
    None {},
    Authenticated { ttl_ms: u32, max_requests: u16 },
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Capability {
    pub(super) id: String,
    pub(super) version: u32,
    description: String,
    #[serde(deserialize_with = "token")]
    behavior: Behavior,
    pub(super) input: Vec<Object<Field>>,
    pub(super) output: Vec<Object<Field>>,
    #[serde(deserialize_with = "tokens")]
    pub(super) permissions: Vec<Permission>,
    #[serde(deserialize_with = "tokens")]
    pub(super) isolation: Vec<Isolation>,
    errors: Vec<Object<StructuredError>>,
}

#[derive(Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
enum Behavior {
    ReadOnly,
    Mutating,
}

impl Capability {
    pub(super) fn declared_behavior(&self) -> &'static str {
        match self.behavior {
            Behavior::ReadOnly => "declared_read_only",
            Behavior::Mutating => "declared_mutating",
        }
    }
}

impl Descriptor {
    pub(super) fn resources(&self) -> ResourceLimits {
        self.resources.0
    }

    pub(super) fn matches_session_limits(&self, ttl_ms: u32, max_requests: u16) -> bool {
        matches!(self.session.0, Session::Authenticated { ttl_ms: ttl, max_requests: quota }
            if ttl_ms == ttl && max_requests == quota)
    }

    pub(super) fn matches_pinned_application(
        &self,
        id: &str,
        profile: Profile,
        version: &str,
    ) -> bool {
        let range = &self.application_versions.0;
        self.application_id == id
            && self.profile == profile
            && range.min == version
            && range.max == version
    }

    pub(super) fn matches_application(
        &self,
        id: &str,
        profile: Profile,
        version: Option<&str>,
    ) -> bool {
        let range = &self.application_versions.0;
        self.application_id == id
            && self.profile == profile
            && version.is_none_or(|v| {
                semver(v).is_some_and(|v| {
                    semver(&range.min).is_some_and(|min| v >= min)
                        && semver(&range.max).is_some_and(|max| v <= max)
                })
            })
    }

    pub(super) fn descriptions(&self) -> impl Iterator<Item = &str> {
        self.capabilities.iter().flat_map(|Object(capability)| {
            std::iter::once(capability.description.as_str()).chain(
                capability
                    .errors
                    .iter()
                    .map(|Object(error)| error.description.as_str()),
            )
        })
    }
}

#[derive(Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Isolation {
    Filesystem,
    Network,
    ProcessCreation,
    Cpu,
    Memory,
    OsSandbox,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct StructuredError {
    code: String,
    description: String,
}

#[derive(Debug, Deserialize, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Field {
    pub(super) name: String,
    pub(super) required: bool,
    pub(super) shape: Object<Shape>,
}

#[derive(Debug, Deserialize, PartialEq, Serialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub(super) enum Shape {
    Boolean {},
    Integer { min: i64, max: i64 },
    String { max_bytes: usize },
    Enum { values: Vec<String> },
}

impl Profile {
    fn contract(self) -> (ProtocolKind, ProfileStatus, &'static [&'static str]) {
        use ProfileStatus::*;
        match self {
            Self::NativeInProcess => (ProtocolKind::Host, Implemented, &["1"]),
            Self::ExternalCli => (ProtocolKind::AdapterTransport, DeclarativeOnly, &["1"]),
            Self::AuthenticatedLocalIpc => (ProtocolKind::ApplicationSession, Experimental, &["1"]),
            Self::ApplicationApi => (ProtocolKind::ApplicationApi, DeclarativeOnly, &[]),
            Self::NativeLibrary => (ProtocolKind::NativeAbi, DeclarativeOnly, &[]),
            Self::ExistingMcp => (
                ProtocolKind::Mcp,
                DeclarativeOnly,
                &["2025-11-25", "2026-07-28"],
            ),
            Self::GuiAutomation => (ProtocolKind::GuiProvider, Planned, &[]),
        }
    }
}

impl Descriptor {
    pub fn load(path: &Path) -> Result<Self, Issue> {
        let bytes = Manifest::read(path).map_err(|error| match error {
            ManifestError::TooLarge => Issue::TooLarge,
            _ => Issue::FileUnreadable,
        })?;
        Self::parse(&bytes)
    }

    pub fn parse(bytes: &[u8]) -> Result<Self, Issue> {
        if bytes.len() > LIMIT {
            return Err(Issue::TooLarge);
        }
        if !crate::json_within_depth(bytes, DEPTH) {
            return Err(Issue::TooDeep);
        }
        let Object(descriptor): Object<Self> = serde_json::from_slice(bytes).map_err(|error| {
            if error.is_data() && std::str::from_utf8(bytes).is_ok() {
                Issue::InvalidShape
            } else {
                Issue::InvalidJson
            }
        })?;
        descriptor.validate()?;
        Ok(descriptor)
    }

    pub(super) fn validate(&self) -> Result<(), Issue> {
        use Issue::*;
        if self.sdk_version != 1 {
            return Err(UnsupportedSchemaVersion);
        }
        if !identifier(&self.adapter_id) || !identifier(&self.application_id) {
            return Err(InvalidIdentifier);
        }
        if reserved(&self.adapter_id) {
            return Err(ReservedNamespace);
        }
        let range = &self.application_versions.0;
        let start = semver(&range.min).ok_or(InvalidVersionRange)?;
        let end = semver(&range.max).ok_or(InvalidVersionRange)?;
        if !version(&self.adapter_version) || start > end {
            return Err(InvalidVersionRange);
        }
        let protocol = &self.protocol.0;
        if protocol.kind != self.profile.contract().0
            || protocol
                .versions
                .iter()
                .any(|v| !valid_revision(protocol.kind, v))
        {
            return Err(InvalidProtocol);
        }
        unique(protocol.versions.iter(), 1, 8)?;
        unique(self.platforms.iter().map(|p| &p.0), 1, 12)?;
        unique(self.documentation.iter(), 1, 8)?;
        if self.documentation.iter().any(|p| !doc_path(p))
            || !(1..=32).contains(&self.capabilities.len())
        {
            return Err(InvalidMetadata);
        }
        let limits = self.resources.0;
        if !limits.valid() {
            return Err(InvalidLimits);
        }
        match (self.profile, &self.session.0) {
            (
                Profile::AuthenticatedLocalIpc,
                Session::Authenticated {
                    ttl_ms,
                    max_requests,
                },
            ) => {
                if !(1..=60_000).contains(ttl_ms)
                    || !(1..=3000).contains(max_requests)
                    || limits.timeout_ms > *ttl_ms
                    || limits.timeout_ms > 10_000
                    || limits.stdin_bytes > IPC_RECORD_BYTES
                    || limits.stdout_bytes > IPC_RECORD_BYTES
                    || limits.stderr_bytes != 0
                {
                    return Err(InvalidLimits);
                }
            }
            (Profile::AuthenticatedLocalIpc, _) | (_, Session::Authenticated { .. }) => {
                return Err(InvalidSession);
            }
            (_, Session::None {}) => {}
        }
        let mut ids = BTreeSet::new();
        for Object(capability) in &self.capabilities {
            capability.validate(&self.adapter_id, limits)?;
            if self.profile == Profile::NativeInProcess && capability.id.contains('-') {
                return Err(InvalidIdentifier);
            }
            if !ids.insert(&capability.id) {
                return Err(DuplicateCapability);
            }
        }
        Ok(())
    }

    pub(super) fn capabilities(&self) -> impl ExactSizeIterator<Item = &Capability> {
        self.capabilities.iter().map(|item| &item.0)
    }

    pub(super) fn adapter_id(&self) -> &str {
        &self.adapter_id
    }

    pub(super) fn registry_identity(&self) -> (&str, &str, Profile) {
        (&self.adapter_version, &self.application_id, self.profile)
    }

    pub(super) fn platform_matches_host(&self) -> bool {
        self.platforms.iter().any(|Object(platform)| {
            platform.os.name() == std::env::consts::OS
                && platform.arch.name() == std::env::consts::ARCH
        })
    }

    pub(super) fn matches_transport(
        &self,
        profile: Profile,
        kind: ProtocolKind,
        revision: &str,
    ) -> bool {
        let protocol = &self.protocol.0;
        profile == self.profile
            && kind == protocol.kind
            && protocol.versions.iter().any(|value| value == revision)
    }

    pub(super) fn profile_status(&self) -> ProfileStatus {
        self.profile.contract().1
    }

    pub(super) fn protocol_compatible(&self) -> bool {
        self.profile
            .contract()
            .2
            .iter()
            .any(|v| self.protocol.0.versions.iter().any(|actual| actual == v))
    }

    pub(super) fn isolation_satisfied(&self) -> bool {
        self.capabilities.iter().all(|c| c.0.isolation.is_empty())
    }

    pub(super) fn into_generation_draft(mut self) -> Self {
        self.documentation = vec!["README.md".into()];
        for Object(capability) in &mut self.capabilities {
            capability.description = format!("Review the {} operation.", capability.id);
            for Object(error) in &mut capability.errors {
                error.description = format!("Review the {} error.", error.code);
            }
        }
        self
    }

    pub fn validate_input(&self, capability: &str, bytes: &[u8]) -> Result<(), Issue> {
        self.validate_record(capability, bytes, false)
    }

    pub fn validate_output(&self, capability: &str, bytes: &[u8]) -> Result<(), Issue> {
        self.validate_record(capability, bytes, true)
    }

    fn validate_record(&self, id: &str, bytes: &[u8], output: bool) -> Result<(), Issue> {
        let capability = self
            .capabilities
            .iter()
            .find(|c| c.0.id == id)
            .ok_or(Issue::UnknownCapability)?;
        let (schema, budget) = if output {
            (&capability.0.output, self.resources.0.stdout_bytes)
        } else {
            (&capability.0.input, self.resources.0.stdin_bytes)
        };
        if bytes.len() > budget {
            return Err(Issue::TooLarge);
        }
        if !crate::json_within_depth(bytes, DEPTH) {
            return Err(Issue::TooDeep);
        }
        let record: Record = serde_json::from_slice(bytes).map_err(|_| Issue::InvalidRecord)?;
        let mut matched = 0;
        for Object(field) in schema {
            match record.0.get(&field.name) {
                Some(value) if field.shape.0.accepts(value) => matched += 1,
                Some(_) => return Err(Issue::InvalidRecord),
                None if field.required => return Err(Issue::InvalidRecord),
                None => {}
            }
        }
        if matched != record.0.len() {
            return Err(Issue::InvalidRecord);
        }
        Ok(())
    }
}

impl Capability {
    fn validate(&self, namespace: &str, limits: ResourceLimits) -> Result<(), Issue> {
        use Issue::*;
        let (prefix, suffix) = self.id.split_once('.').ok_or(InvalidIdentifier)?;
        if reserved(prefix) {
            return Err(ReservedNamespace);
        }
        if prefix != namespace || self.id.len() > 64 || !suffix.split('.').all(identifier) {
            return Err(InvalidIdentifier);
        }
        if self.version == 0 || !description(&self.description) {
            return Err(InvalidMetadata);
        }
        unique(self.permissions.iter(), 0, 4)?;
        unique(self.isolation.iter(), 0, 6)?;
        if self.behavior == Behavior::ReadOnly
            && self.permissions.contains(&Permission::FilesystemWrite)
        {
            return Err(InvalidPermission);
        }
        unique(self.errors.iter().map(|e| &e.0.code), 0, 16)?;
        if self
            .errors
            .iter()
            .any(|e| !field_name(&e.0.code) || !description(&e.0.description))
        {
            return Err(InvalidMetadata);
        }
        fields(&self.input, limits.stdin_bytes)?;
        fields(&self.output, limits.stdout_bytes)?;
        Ok(())
    }
}

impl Shape {
    fn max_json(&self) -> Result<usize, Issue> {
        match self {
            Self::Boolean {} => Ok(5),
            Self::Integer { min, max } if min <= max => Ok(20),
            Self::String { max_bytes } if (1..=4096).contains(max_bytes) => Ok(2 + 6 * max_bytes),
            Self::Enum { values } if values.iter().all(|s| field_name(s)) => {
                unique(values.iter(), 1, 16)?;
                Ok(2 + values.iter().map(String::len).max().unwrap_or(0))
            }
            _ => Err(Issue::InvalidField),
        }
    }

    fn accepts(&self, value: &Value) -> bool {
        match self {
            Self::Boolean {} => value.is_boolean(),
            Self::Integer { min, max } => {
                value.as_i64().is_some_and(|n| (*min..=*max).contains(&n))
            }
            Self::String { max_bytes } => value.as_str().is_some_and(|s| s.len() <= *max_bytes),
            Self::Enum { values } => value
                .as_str()
                .is_some_and(|s| values.iter().any(|v| v == s)),
        }
    }
}

fn fields(schema: &[Object<Field>], budget: usize) -> Result<(), Issue> {
    unique(schema.iter().map(|f| &f.0.name), 0, 32)?;
    let mut size = 2;
    for Object(field) in schema {
        if !field_name(&field.name) {
            return Err(Issue::InvalidField);
        }
        size += field.name.len() + 4 + field.shape.0.max_json()?;
    }
    if size > budget {
        return Err(Issue::InvalidLimits);
    }
    Ok(())
}

fn unique<I: Ord>(
    items: impl ExactSizeIterator<Item = I>,
    min: usize,
    max: usize,
) -> Result<(), Issue> {
    let count = items.len();
    if !(min..=max).contains(&count) {
        return Err(Issue::InvalidMetadata);
    }
    if items.collect::<BTreeSet<_>>().len() != count {
        return Err(Issue::DuplicateItem);
    }
    Ok(())
}

fn description(text: &str) -> bool {
    (1..=256).contains(&text.len()) && !text.chars().any(char::is_control)
}

fn field_name(s: &str) -> bool {
    let mut bytes = s.bytes();
    s.len() <= 32
        && bytes.next().is_some_and(|b| b.is_ascii_lowercase())
        && bytes.all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
}

pub(super) fn doc_path(s: &str) -> bool {
    (1..=128).contains(&s.len())
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.' | b'/'))
        && s.split('/')
            .all(|part| !part.is_empty() && part != "." && part != "..")
}

pub(super) fn reserved(s: &str) -> bool {
    matches!(s, "rangkern" | "agentforge" | "git" | "media") || builtin_namespace(s)
}

pub(super) fn semver(s: &str) -> Option<[u32; 3]> {
    if !version(s) {
        return None;
    }
    let mut parts = s.split('.').map(|n| n.parse().ok());
    Some([parts.next()??, parts.next()??, parts.next()??])
}

fn valid_revision(kind: ProtocolKind, value: &str) -> bool {
    if kind == ProtocolKind::Mcp {
        let bytes = value.as_bytes();
        return bytes.len() == 10
            && bytes.iter().enumerate().all(|(i, b)| {
                if matches!(i, 4 | 7) {
                    *b == b'-'
                } else {
                    b.is_ascii_digit()
                }
            });
    }
    !value.is_empty()
        && value.len() <= 16
        && value != "0"
        && value.split('.').all(|part| {
            !part.is_empty()
                && (part.len() == 1 || !part.starts_with('0'))
                && part.bytes().all(|b| b.is_ascii_digit())
        })
}

struct Record(BTreeMap<String, Value>);

impl<'de> Deserialize<'de> for Record {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct Unique;
        impl<'de> Visitor<'de> for Unique {
            type Value = Record;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("a unique-key record")
            }
            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Record, A::Error> {
                let mut fields = BTreeMap::new();
                while let Some((key, value)) = map.next_entry()? {
                    if fields.len() == 32 || fields.insert(key, value).is_some() {
                        return Err(serde::de::Error::custom("duplicate or excessive fields"));
                    }
                }
                Ok(Record(fields))
            }
        }
        deserializer.deserialize_map(Unique)
    }
}

#[derive(Serialize)]
pub struct Report {
    schema_version: u32,
    valid: bool,
    adapter_id: Option<String>,
    capability_count: usize,
    profile_status: Option<ProfileStatus>,
    protocol_compatible: bool,
    isolation_satisfied: bool,
    conformance_tested: bool,
    trusted: bool,
    authorized: bool,
    executable: bool,
    error: Option<Issue>,
    #[serde(skip_serializing_if = "Option::is_none")]
    descriptor: Option<Descriptor>,
}

impl Report {
    pub fn inspect(result: Result<Descriptor, Issue>, describe: bool) -> Self {
        let (descriptor, error) = match result {
            Ok(data) => (Some(data), None),
            Err(error) => (None, Some(error)),
        };
        let facts = descriptor.as_ref();
        Self {
            schema_version: 1,
            valid: facts.is_some(),
            adapter_id: facts.map(|d| d.adapter_id.clone()),
            capability_count: facts.map_or(0, |d| d.capabilities.len()),
            profile_status: facts.map(Descriptor::profile_status),
            protocol_compatible: facts.is_some_and(Descriptor::protocol_compatible),
            isolation_satisfied: facts.is_some_and(Descriptor::isolation_satisfied),
            conformance_tested: false,
            trusted: false,
            authorized: false,
            executable: false,
            error,
            descriptor: descriptor.filter(|_| describe),
        }
    }

    pub fn exit_code(&self) -> u8 {
        match self.error {
            None => 0,
            Some(Issue::FileUnreadable) => 1,
            Some(_) => 2,
        }
    }
}
