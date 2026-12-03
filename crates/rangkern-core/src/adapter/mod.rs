pub mod generator;
mod manifest;
pub mod registry;
pub mod sdk;
pub mod security;
#[cfg(unix)]
#[allow(
    dead_code,
    reason = "adapter transport has only trusted fixture callers in Phase 2"
)]
mod transport;

pub use manifest::{
    AdapterCapability, Catalog, Compatibility, MAX_MANIFEST_BYTES, Manifest, ManifestError,
    ResourceLimits,
};

use crate::json_within_depth as within_depth;
