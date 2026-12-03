//! Evidence exchange with an optional, independently operated reasoning provider.
mod packet;
mod review;

use std::path::Path;

use serde::Deserialize;
use sha2::{Digest, Sha256};

use super::{Issue, MAX_INPUT, Manifest, ManifestError};

pub use packet::Packet;
pub use review::Review;

pub fn prepare(input: &Path) -> Result<Packet, Issue> {
    Packet::parse(&read(input)?)
}

pub fn review(input: &Path, evidence: &Path) -> Result<Review, Issue> {
    prepare(evidence)?.review(&read(input)?)
}

fn read(path: &Path) -> Result<Vec<u8>, Issue> {
    Manifest::read_bounded(path, MAX_INPUT).map_err(|issue| match issue {
        ManifestError::TooLarge => Issue::InputLimit,
        _ => Issue::InputUnreadable,
    })
}

fn decode<'de, T: Deserialize<'de>>(bytes: &'de [u8], invalid: Issue) -> Result<T, Issue> {
    if bytes.len() > MAX_INPUT {
        return Err(Issue::InputLimit);
    }
    if !crate::json_within_depth(bytes, 14) {
        return Err(Issue::TooDeep);
    }
    serde_json::from_slice(bytes).map_err(|_| invalid)
}

fn digest(domain: &[u8], bytes: &[u8]) -> String {
    let mut hash = Sha256::new();
    hash.update(domain);
    hash.update(bytes);
    format!("{:x}", hash.finalize())
}
