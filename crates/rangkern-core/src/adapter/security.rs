use std::path::Path;

use serde::Serialize;

use super::{Manifest, ManifestError, ResourceLimits};

#[cfg(target_os = "macos")]
#[allow(
    dead_code,
    reason = "the local trust-to-execution path is available only to reviewed fixtures"
)]
pub(super) mod local;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum DecisionCode {
    InvalidManifest,
    Incompatible,
    MissingPolicy,
    InvalidPolicy,
    IdentityMismatch,
    ManifestHashMismatch,
    UnsafeArtifact,
    UnsupportedArtifact,
    ArtifactHashMismatch,
    ArtifactChanged,
    UnauthorizedCapability,
    UndeclaredPermission,
    MissingPermission,
    LimitsExceeded,
    IsolationUnavailable,
    ApprovedFixture,
    ExecutionFailed,
    AdapterError,
    Completed,
}

#[derive(Clone, Copy, Serialize)]
pub struct IsolationCapabilities {
    pub filesystem: bool,
    pub network: bool,
    pub process_creation: bool,
    pub cpu: bool,
    pub memory: bool,
    pub environment_clearing: bool,
    pub process_group_cleanup: bool,
    pub os_sandbox: bool,
}

impl IsolationCapabilities {
    pub const fn available() -> Self {
        Self {
            filesystem: false,
            network: false,
            process_creation: false,
            cpu: false,
            memory: false,
            environment_clearing: cfg!(all(target_os = "macos", target_arch = "x86_64")),
            process_group_cleanup: cfg!(all(target_os = "macos", target_arch = "x86_64")),
            os_sandbox: false,
        }
    }
}

#[derive(Serialize)]
pub struct ExecutionClasses {
    pub native_in_process: bool,
    pub reviewed_first_party: bool,
    pub third_party_executable: bool,
}

#[derive(Serialize)]
pub struct SecurityStatus {
    pub default_policy: &'static str,
    pub external_adapter_execution: bool,
    pub public_policy_loading: bool,
    pub isolation: IsolationCapabilities,
    pub execution_classes: ExecutionClasses,
}

pub fn status() -> SecurityStatus {
    SecurityStatus {
        default_policy: "deny",
        external_adapter_execution: false,
        public_policy_loading: false,
        isolation: IsolationCapabilities::available(),
        execution_classes: ExecutionClasses {
            native_in_process: true,
            reviewed_first_party: false,
            third_party_executable: false,
        },
    }
}

#[derive(Debug, Serialize)]
pub struct Decision {
    pub valid: bool,
    pub compatible: bool,
    pub trusted: bool,
    pub authorized: bool,
    pub executable: bool,
    pub capability: Option<String>,
    pub effective_limits: Option<ResourceLimits>,
    pub code: DecisionCode,
}

impl Decision {
    fn for_manifest(manifest: &Manifest) -> Self {
        let compatible = manifest.compatibility().compatible;
        Self {
            valid: true,
            compatible,
            trusted: false,
            authorized: false,
            executable: false,
            capability: None,
            effective_limits: None,
            code: if compatible {
                DecisionCode::MissingPolicy
            } else {
                DecisionCode::Incompatible
            },
        }
    }
}

#[derive(Serialize)]
pub struct Inspection {
    pub decision: Decision,
    pub isolation: IsolationCapabilities,
    pub manifest_error: Option<ManifestError>,
}

pub fn inspect(path: &Path) -> Inspection {
    let result = Manifest::load(path);
    let manifest_error = result.as_ref().err().copied();
    let decision = match result {
        Ok(manifest) => Decision::for_manifest(&manifest),
        Err(_) => invalid_manifest(),
    };
    Inspection {
        decision,
        isolation: IsolationCapabilities::available(),
        manifest_error,
    }
}

fn invalid_manifest() -> Decision {
    Decision {
        valid: false,
        compatible: false,
        trusted: false,
        authorized: false,
        executable: false,
        capability: None,
        effective_limits: None,
        code: DecisionCode::InvalidManifest,
    }
}
