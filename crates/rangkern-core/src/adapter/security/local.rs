mod artifact;

use std::{collections::BTreeSet, path::Path};

use serde::Deserialize;
use sha2::{Digest, Sha256};

use super::{Decision, DecisionCode, IsolationCapabilities};
use crate::adapter::{Manifest, ResourceLimits, manifest, within_depth};

pub(crate) use artifact::VerifiedArtifact;

const MAX_POLICY_BYTES: usize = 16 * 1024;

#[derive(Clone, Copy, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd)]
pub(crate) enum Permission {
    #[serde(rename = "filesystem.read")]
    FilesystemRead,
    #[serde(rename = "filesystem.write")]
    FilesystemWrite,
    #[serde(rename = "process.execute")]
    ProcessExecute,
    #[serde(rename = "network.access")]
    NetworkAccess,
    #[serde(rename = "environment.read")]
    EnvironmentRead,
    #[serde(rename = "application.control")]
    ApplicationControl,
}

impl From<manifest::Permission> for Permission {
    fn from(value: manifest::Permission) -> Self {
        match value {
            manifest::Permission::FilesystemRead => Self::FilesystemRead,
            manifest::Permission::FilesystemWrite => Self::FilesystemWrite,
            manifest::Permission::Subprocess => Self::ProcessExecute,
            manifest::Permission::Network => Self::NetworkAccess,
        }
    }
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Grant {
    capability: String,
    permissions: Vec<Permission>,
    limits: ResourceLimits,
    require_os_sandbox: bool,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct PolicyDocument {
    schema_version: u32,
    adapter_id: String,
    adapter_version: String,
    manifest_sha256: String,
    artifact: String,
    executable_sha256: String,
    grants: Vec<Grant>,
}

pub(crate) struct Policy {
    document: PolicyDocument,
    manifest_hash: [u8; 32],
    executable_hash: [u8; 32],
}

impl Policy {
    pub(crate) fn parse(bytes: &[u8]) -> Result<Self, DecisionCode> {
        use DecisionCode::InvalidPolicy;
        if bytes.len() > MAX_POLICY_BYTES || !within_depth(bytes, 8) {
            return Err(InvalidPolicy);
        }
        let document: PolicyDocument = serde_json::from_slice(bytes).map_err(|_| InvalidPolicy)?;
        let manifest_hash = decode_hash(&document.manifest_sha256).ok_or(InvalidPolicy)?;
        let executable_hash = decode_hash(&document.executable_sha256).ok_or(InvalidPolicy)?;
        if document.schema_version != 1
            || !manifest::identifier(&document.adapter_id)
            || !manifest::version(&document.adapter_version)
            || !artifact::safe_relative_path(&document.artifact)
            || document.grants.len() > 32
        {
            return Err(InvalidPolicy);
        }

        let mut capabilities = BTreeSet::new();
        for grant in &document.grants {
            let valid_scope = grant
                .capability
                .split_once('.')
                .is_some_and(|(prefix, rest)| {
                    prefix == document.adapter_id && rest.split('.').all(manifest::identifier)
                });
            if !valid_scope
                || grant.capability.len() > 64
                || !grant.limits.valid()
                || !capabilities.insert(&grant.capability)
                || grant
                    .permissions
                    .iter()
                    .copied()
                    .collect::<BTreeSet<_>>()
                    .len()
                    != grant.permissions.len()
            {
                return Err(InvalidPolicy);
            }
        }
        Ok(Self {
            document,
            manifest_hash,
            executable_hash,
        })
    }
}

fn decode_hash(input: &str) -> Option<[u8; 32]> {
    if input.len() != 64
        || !input
            .bytes()
            .all(|byte| byte.is_ascii_digit() || matches!(byte, b'a'..=b'f'))
    {
        return None;
    }
    let mut output = [0; 32];
    for (index, byte) in output.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&input[index * 2..index * 2 + 2], 16).ok()?;
    }
    Some(output)
}

pub(crate) struct RequestPolicy<'a> {
    pub protocol_version: u32,
    pub capability: &'a str,
    pub permissions: &'a [Permission],
    pub limits: Option<ResourceLimits>,
}

pub(crate) struct Approval {
    pub artifact: VerifiedArtifact,
    pub limits: ResourceLimits,
}

pub(crate) fn authorize(
    manifest_bytes: &[u8],
    policy: Result<Option<&Policy>, DecisionCode>,
    root: &Path,
    request: &RequestPolicy<'_>,
) -> (Decision, Option<(Manifest, Approval)>) {
    let Ok(manifest) = Manifest::parse(manifest_bytes) else {
        return (super::invalid_manifest(), None);
    };
    let mut decision = Decision::for_manifest(&manifest);
    if !decision.compatible
        || manifest.compatibility().protocol_version != Some(request.protocol_version)
    {
        decision.compatible = false;
        decision.code = DecisionCode::Incompatible;
        return (decision, None);
    }

    match evaluate(
        &mut decision,
        manifest_bytes,
        &manifest,
        policy,
        root,
        request,
    ) {
        Ok(approval) => {
            decision.executable = true;
            decision.code = DecisionCode::ApprovedFixture;
            (decision, Some((manifest, approval)))
        }
        Err(code) => {
            decision.code = code;
            (decision, None)
        }
    }
}

fn evaluate(
    decision: &mut Decision,
    manifest_bytes: &[u8],
    manifest: &Manifest,
    policy: Result<Option<&Policy>, DecisionCode>,
    root: &Path,
    request: &RequestPolicy<'_>,
) -> Result<Approval, DecisionCode> {
    use DecisionCode::*;
    let policy = policy?.ok_or(MissingPolicy)?;
    if policy.document.adapter_id != manifest.adapter_id()
        || policy.document.adapter_version != manifest.0.adapter_version
    {
        return Err(IdentityMismatch);
    }
    if <[u8; 32]>::from(Sha256::digest(manifest_bytes)) != policy.manifest_hash {
        return Err(ManifestHashMismatch);
    }
    let artifact = artifact::verify(root, &policy.document.artifact, policy.executable_hash)?;
    decision.trusted = true;

    let capability = manifest
        .capability(request.capability)
        .ok_or(UnauthorizedCapability)?;
    decision.capability = Some(capability.id().to_owned());
    let grant = policy
        .document
        .grants
        .iter()
        .find(|grant| grant.capability == capability.id())
        .ok_or(UnauthorizedCapability)?;
    if !capability.read_only {
        return Err(UnauthorizedCapability);
    }
    let declared: Vec<_> = manifest
        .0
        .required_permissions
        .iter()
        .copied()
        .map(Permission::from)
        .collect();
    let limits = evaluate_grant(
        grant,
        &declared,
        manifest.0.resource_limits.unwrap_or_default(),
        request,
    )?;
    decision.authorized = true;
    decision.effective_limits = Some(limits);
    let needs_isolation = !declared.is_empty()
        || grant.require_os_sandbox
        || manifest.0.execution.isolation == manifest::Isolation::OsSandbox;
    if needs_isolation && !IsolationCapabilities::available().os_sandbox {
        return Err(IsolationUnavailable);
    }
    Ok(Approval { artifact, limits })
}

fn evaluate_grant(
    grant: &Grant,
    declared: &[Permission],
    manifest_limits: ResourceLimits,
    request: &RequestPolicy<'_>,
) -> Result<ResourceLimits, DecisionCode> {
    if !request
        .permissions
        .iter()
        .all(|permission| declared.contains(permission))
    {
        return Err(DecisionCode::UndeclaredPermission);
    }
    if !declared
        .iter()
        .all(|permission| grant.permissions.contains(permission))
    {
        return Err(DecisionCode::MissingPermission);
    }
    let limits = ResourceLimits {
        timeout_ms: grant.limits.timeout_ms.min(manifest_limits.timeout_ms),
        stdin_bytes: grant.limits.stdin_bytes.min(manifest_limits.stdin_bytes),
        stdout_bytes: grant.limits.stdout_bytes.min(manifest_limits.stdout_bytes),
        stderr_bytes: grant.limits.stderr_bytes.min(manifest_limits.stderr_bytes),
    };
    let Some(requested) = request.limits else {
        return Ok(limits);
    };
    if !requested.valid()
        || requested.timeout_ms > limits.timeout_ms
        || requested.stdin_bytes > limits.stdin_bytes
        || requested.stdout_bytes > limits.stdout_bytes
        || requested.stderr_bytes > limits.stderr_bytes
    {
        return Err(DecisionCode::LimitsExceeded);
    }
    Ok(requested)
}

#[cfg(test)]
pub(crate) mod tests;
