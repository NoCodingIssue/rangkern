use std::{
    collections::{BTreeMap, BTreeSet},
    fmt,
    fs::{self, OpenOptions},
    io::Read,
    path::Path,
};

use serde::{Deserialize, Serialize};

use super::within_depth;
use crate::{
    PROTOCOL_VERSION,
    strict_json::{Object, object, objects, present_object},
};

pub const MAX_MANIFEST_BYTES: usize = 64 * 1024;
pub(super) const MAX_REQUEST_BYTES: usize = 256 * 1024;
const MAX_MANIFEST_DEPTH: usize = 8;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ManifestError {
    FileUnreadable,
    TooLarge,
    TooDeep,
    InvalidJson,
    InvalidShape,
    UnsupportedSchemaVersion,
    UnsupportedTransport,
    InvalidIdentifier,
    ReservedNamespace,
    InvalidMetadata,
    DuplicateItem,
    DuplicateCapability,
    NamespaceCollision,
    InvalidArgument,
    InvalidLimits,
}

impl fmt::Display for ManifestError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::FileUnreadable => "The manifest must be a readable regular file.",
            Self::TooLarge => "The manifest exceeds 64 KiB.",
            Self::TooDeep => "The manifest exceeds the nesting limit.",
            Self::InvalidJson => "The manifest is not valid UTF-8 JSON.",
            Self::InvalidShape => "The manifest does not match its schema or has duplicate fields.",
            Self::UnsupportedSchemaVersion => "The manifest schema version is unsupported.",
            Self::UnsupportedTransport => "The manifest transport is unsupported.",
            Self::InvalidIdentifier => "An adapter or capability identifier is malformed.",
            Self::ReservedNamespace => "The capability namespace is reserved by the host.",
            Self::InvalidMetadata => "Manifest metadata is outside the supported range.",
            Self::DuplicateItem => "A manifest list contains a duplicate entry.",
            Self::DuplicateCapability => "A capability identifier is duplicated.",
            Self::NamespaceCollision => "An adapter namespace is already in the catalog.",
            Self::InvalidArgument => "A capability argument definition is invalid.",
            Self::InvalidLimits => "Declared execution limits are outside the supported range.",
        })
    }
}

impl std::error::Error for ManifestError {}

#[derive(Debug, Serialize)]
#[serde(transparent)]
pub struct Manifest(pub(super) ManifestData);

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ManifestData {
    schema_version: u32,
    pub(super) adapter_id: String,
    pub(super) adapter_version: String,
    description: String,
    operating_systems: Vec<OperatingSystem>,
    architectures: Vec<Architecture>,
    protocol_versions: Vec<u32>,
    transport: String,
    #[serde(deserialize_with = "objects")]
    pub(super) capabilities: Vec<AdapterCapability>,
    pub(super) required_permissions: Vec<Permission>,
    #[serde(deserialize_with = "object")]
    pub(super) execution: Execution,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "present_object"
    )]
    pub(super) resource_limits: Option<ResourceLimits>,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum OperatingSystem {
    Macos,
    Linux,
    Windows,
    Freebsd,
}

impl OperatingSystem {
    pub(super) fn name(self) -> &'static str {
        match self {
            Self::Macos => "macos",
            Self::Linux => "linux",
            Self::Windows => "windows",
            Self::Freebsd => "freebsd",
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Architecture {
    X86,
    X86_64,
    Arm,
    Aarch64,
    Riscv64,
}

impl Architecture {
    pub(super) fn name(self) -> &'static str {
        match self {
            Self::X86 => "x86",
            Self::X86_64 => "x86_64",
            Self::Arm => "arm",
            Self::Aarch64 => "aarch64",
            Self::Riscv64 => "riscv64",
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Permission {
    FilesystemRead,
    FilesystemWrite,
    Network,
    Subprocess,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Execution {
    mode: Mode,
    pub(super) isolation: Isolation,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
enum Mode {
    OneRequestPerProcess,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Isolation {
    None,
    OsSandbox,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ResourceLimits {
    pub timeout_ms: u32,
    pub stdin_bytes: usize,
    pub stdout_bytes: usize,
    pub stderr_bytes: usize,
}

impl Default for ResourceLimits {
    fn default() -> Self {
        Self {
            timeout_ms: 1000,
            stdin_bytes: 64 * 1024,
            stdout_bytes: 16 * 1024,
            stderr_bytes: 16 * 1024,
        }
    }
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct AdapterCapability {
    pub(super) id: String,
    version: u32,
    description: String,
    pub(super) read_only: bool,
    #[serde(deserialize_with = "objects")]
    pub(super) arguments: Vec<Argument>,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Argument {
    pub(super) name: String,
    #[serde(rename = "type")]
    pub(super) kind: ArgumentType,
    pub(super) required: bool,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "present"
    )]
    pub(super) max_bytes: Option<usize>,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum ArgumentType {
    String,
    Integer,
    Boolean,
}

#[derive(Debug, Serialize)]
pub struct Compatibility {
    pub platform: bool,
    pub protocol_version: Option<u32>,
    pub compatible: bool,
}

impl Manifest {
    pub fn load(path: &Path) -> Result<Self, ManifestError> {
        Self::parse(&Self::read(path)?)
    }

    pub(super) fn read(path: &Path) -> Result<Vec<u8>, ManifestError> {
        Self::read_bounded(path, MAX_MANIFEST_BYTES)
    }

    pub(crate) fn read_bounded(path: &Path, limit: usize) -> Result<Vec<u8>, ManifestError> {
        // The initial check avoids opening special files in ordinary use.
        if !fs::metadata(path)
            .map_err(|_| ManifestError::FileUnreadable)?
            .is_file()
        {
            return Err(ManifestError::FileUnreadable);
        }
        let mut options = OpenOptions::new();
        options.read(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            // A path swapped to a FIFO between metadata and open cannot block at open.
            options.custom_flags(libc::O_NONBLOCK);
        }
        let file = options
            .open(path)
            .map_err(|_| ManifestError::FileUnreadable)?;
        let metadata = file.metadata().map_err(|_| ManifestError::FileUnreadable)?;
        if !metadata.is_file() {
            return Err(ManifestError::FileUnreadable);
        }
        if metadata.len() > limit as u64 {
            return Err(ManifestError::TooLarge);
        }
        let mut bytes = Vec::new();
        file.take((limit + 1) as u64)
            .read_to_end(&mut bytes)
            .map_err(|_| ManifestError::FileUnreadable)?;
        if bytes.len() > limit {
            return Err(ManifestError::TooLarge);
        }
        Ok(bytes)
    }

    pub fn parse(bytes: &[u8]) -> Result<Self, ManifestError> {
        if bytes.len() > MAX_MANIFEST_BYTES {
            return Err(ManifestError::TooLarge);
        }
        if !within_depth(bytes, MAX_MANIFEST_DEPTH) {
            return Err(ManifestError::TooDeep);
        }
        let Object(data): Object<ManifestData> =
            serde_json::from_slice(bytes).map_err(|error| {
                if error.is_data() && std::str::from_utf8(bytes).is_ok() {
                    ManifestError::InvalidShape
                } else {
                    ManifestError::InvalidJson
                }
            })?;
        data.validate()?;
        Ok(Self(data))
    }

    pub fn adapter_id(&self) -> &str {
        &self.0.adapter_id
    }

    pub fn capability(&self, id: &str) -> Option<&AdapterCapability> {
        self.0
            .capabilities
            .iter()
            .find(|capability| capability.id == id)
    }

    pub fn compatibility(&self) -> Compatibility {
        let platform = self
            .0
            .operating_systems
            .iter()
            .any(|os| os.name() == std::env::consts::OS)
            && self
                .0
                .architectures
                .iter()
                .any(|arch| arch.name() == std::env::consts::ARCH);
        let protocol_version = self
            .0
            .protocol_versions
            .contains(&PROTOCOL_VERSION)
            .then_some(PROTOCOL_VERSION);
        Compatibility {
            platform,
            protocol_version,
            compatible: platform && protocol_version.is_some(),
        }
    }
}

impl ManifestData {
    fn validate(&self) -> Result<(), ManifestError> {
        use ManifestError::*;
        if self.schema_version != 1 {
            return Err(UnsupportedSchemaVersion);
        }
        if self.transport != "stdio_json" {
            return Err(UnsupportedTransport);
        }
        if !identifier(&self.adapter_id) {
            return Err(InvalidIdentifier);
        }
        if builtin_namespace(&self.adapter_id) {
            return Err(ReservedNamespace);
        }
        if !version(&self.adapter_version) || !description(&self.description) {
            return Err(InvalidMetadata);
        }
        validate_list(&self.operating_systems, 4)?;
        validate_list(&self.architectures, 5)?;
        validate_list(&self.protocol_versions, 8)?;
        if !self.required_permissions.is_empty() {
            validate_list(&self.required_permissions, 4)?;
        }
        if self.protocol_versions.contains(&0) || !(1..=32).contains(&self.capabilities.len()) {
            return Err(InvalidMetadata);
        }
        if self.resource_limits.is_some_and(|limits| !limits.valid()) {
            return Err(InvalidLimits);
        }

        let mut ids = BTreeSet::new();
        for capability in &self.capabilities {
            capability.validate(&self.adapter_id)?;
            if !ids.insert(&capability.id) {
                return Err(DuplicateCapability);
            }
        }
        Ok(())
    }
}

impl AdapterCapability {
    pub fn id(&self) -> &str {
        &self.id
    }

    fn validate(&self, namespace: &str) -> Result<(), ManifestError> {
        use ManifestError::*;
        let Some((prefix, suffix)) = self.id.split_once('.') else {
            return Err(InvalidIdentifier);
        };
        if builtin_namespace(prefix) {
            return Err(ReservedNamespace);
        }
        if prefix != namespace || self.id.len() > 64 || !suffix.split('.').all(identifier) {
            return Err(InvalidIdentifier);
        }
        if self.version == 0 || !description(&self.description) {
            return Err(InvalidMetadata);
        }
        if self.arguments.len() > 16 {
            return Err(InvalidArgument);
        }
        let mut arguments = BTreeSet::new();
        for argument in &self.arguments {
            let valid_limit = match argument.kind {
                ArgumentType::String => argument
                    .max_bytes
                    .is_some_and(|max| (1..=65_536).contains(&max)),
                _ => argument.max_bytes.is_none(),
            };
            if !identifier(&argument.name) || !valid_limit || !arguments.insert(&argument.name) {
                return Err(InvalidArgument);
            }
        }
        Ok(())
    }
}

pub(super) fn identifier(value: &str) -> bool {
    let mut bytes = value.bytes();
    value.len() <= 32
        && bytes.next().is_some_and(|byte| byte.is_ascii_lowercase())
        && bytes.all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
}

pub(super) fn version(value: &str) -> bool {
    let parts: Vec<_> = value.splitn(4, '.').collect();
    parts.len() == 3
        && parts.iter().all(|part| {
            !part.is_empty()
                && part.len() <= 6
                && (part.len() == 1 || !part.starts_with('0'))
                && part.bytes().all(|b| b.is_ascii_digit())
        })
}

impl ResourceLimits {
    pub(super) fn valid(self) -> bool {
        (1..=30_000).contains(&self.timeout_ms)
            && (1..=MAX_REQUEST_BYTES).contains(&self.stdin_bytes)
            && (1..=256 * 1024).contains(&self.stdout_bytes)
            && self.stderr_bytes <= 256 * 1024
    }
}

pub(super) fn builtin_namespace(namespace: &str) -> bool {
    namespace == "system"
        || crate::capabilities().iter().any(|capability| {
            capability
                .id
                .split_once('.')
                .is_some_and(|(prefix, _)| prefix == namespace)
        })
}

fn description(value: &str) -> bool {
    (1..=256).contains(&value.chars().count())
}

fn validate_list<T: Ord>(items: &[T], max: usize) -> Result<(), ManifestError> {
    if items.is_empty() || items.len() > max {
        return Err(ManifestError::InvalidMetadata);
    }
    if items.iter().collect::<BTreeSet<_>>().len() != items.len() {
        return Err(ManifestError::DuplicateItem);
    }
    Ok(())
}

#[derive(Default)]
pub struct Catalog(BTreeMap<String, Manifest>);

impl Catalog {
    pub fn insert(&mut self, manifest: Manifest) -> Result<(), ManifestError> {
        let id = manifest.adapter_id().to_owned();
        match self.0.entry(id) {
            std::collections::btree_map::Entry::Vacant(entry) => {
                entry.insert(manifest);
                Ok(())
            }
            std::collections::btree_map::Entry::Occupied(_) => {
                Err(ManifestError::NamespaceCollision)
            }
        }
    }

    pub fn capability(&self, id: &str) -> Option<&AdapterCapability> {
        let (namespace, _) = id.split_once('.')?;
        self.0.get(namespace)?.capability(id)
    }
}
pub(super) fn present<'de, D, T>(deserializer: D) -> Result<Option<T>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: Deserialize<'de>,
{
    T::deserialize(deserializer).map(Some)
}
