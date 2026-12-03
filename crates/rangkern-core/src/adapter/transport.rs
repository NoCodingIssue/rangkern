use std::{
    collections::BTreeMap,
    ffi::OsStr,
    io::{self, Write},
    path::Path,
    time::Instant,
};

use serde::{Deserialize, Serialize};

use super::{
    Manifest,
    manifest::{ArgumentType, Isolation, ResourceLimits},
    within_depth,
};
use crate::{ErrorCode, Limits, PROTOCOL_VERSION, executor::execute_with_input, output::Captured};

const WIRE_DEPTH: usize = 8;

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(untagged)]
enum Value {
    String(String),
    Integer(i64),
    Boolean(bool),
}

#[derive(Debug, Default, Serialize)]
#[serde(transparent)]
struct Fields(BTreeMap<String, Value>);

impl<'de> Deserialize<'de> for Fields {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct FieldVisitor;
        impl<'de> serde::de::Visitor<'de> for FieldVisitor {
            type Value = Fields;

            fn expecting(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                formatter.write_str("an object of uniquely named scalar fields")
            }

            fn visit_map<M: serde::de::MapAccess<'de>>(
                self,
                mut map: M,
            ) -> Result<Fields, M::Error> {
                let mut fields = BTreeMap::new();
                while let Some((name, value)) = map.next_entry()? {
                    if fields.len() >= 32 || fields.insert(name, value).is_some() {
                        return Err(serde::de::Error::custom("duplicate or excessive fields"));
                    }
                }
                Ok(Fields(fields))
            }
        }
        deserializer.deserialize_map(FieldVisitor)
    }
}

#[derive(Serialize)]
struct Request<'a> {
    protocol_version: u32,
    request_id: &'a str,
    capability: &'a str,
    arguments: &'a Fields,
    limits: WireLimits,
}

#[derive(Serialize)]
struct WireLimits {
    timeout_ms: u32,
    stdout_bytes: usize,
    stderr_bytes: usize,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Response {
    protocol_version: u32,
    request_id: String,
    capability: String,
    status: Status,
    #[serde(default, deserialize_with = "super::manifest::present")]
    result: Option<Fields>,
    #[serde(default, deserialize_with = "super::manifest::present")]
    error: Option<AdapterError>,
}

#[derive(Debug, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "snake_case")]
enum Status {
    Ok,
    Error,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct AdapterError {
    code: String,
    message: String,
}

struct Reply {
    response: Response,
    stderr: Captured,
}

#[derive(Debug, Eq, PartialEq)]
enum TransportError {
    Untrusted,
    PermissionsUnavailable,
    IncompatiblePlatform,
    UnsupportedProtocol,
    UnknownCapability,
    InvalidRequest,
    RequestTooLarge,
    Process(ErrorCode),
    OversizedResponse,
    InvalidUtf8,
    InvalidResponse,
    MismatchedRequestId,
    MismatchedCapability,
    #[cfg(all(test, target_os = "macos"))]
    Security(super::security::DecisionCode),
}

// No constructor can supply a seal outside the test build. Manifests contain
// metadata only and cannot select or authorize an executable.
struct TrustedFixture<'a> {
    executable: &'a Path,
    directory: &'a Path,
    args: &'a [&'a OsStr],
    _seal: FixtureSeal,
    #[cfg(all(test, target_os = "macos"))]
    approval: Option<&'a super::security::local::Approval>,
}

enum FixtureSeal {
    #[cfg(test)]
    Reviewed,
}

fn exchange(
    access: Option<TrustedFixture<'_>>,
    manifest: &Manifest,
    protocol_version: u32,
    request_id: &str,
    capability: &str,
    arguments: &Fields,
) -> Result<Reply, TransportError> {
    let start = Instant::now();
    let TrustedFixture {
        executable,
        directory,
        args,
        #[cfg(all(test, target_os = "macos"))]
        approval,
        ..
    } = access.ok_or(TransportError::Untrusted)?;
    let compatibility = manifest.compatibility();
    if compatibility.protocol_version != Some(protocol_version) {
        return Err(TransportError::UnsupportedProtocol);
    }
    if !compatibility.platform {
        return Err(TransportError::IncompatiblePlatform);
    }
    let selected = manifest
        .capability(capability)
        .ok_or(TransportError::UnknownCapability)?;
    if !selected.read_only
        || !manifest.0.required_permissions.is_empty()
        || manifest.0.execution.isolation != Isolation::None
    {
        return Err(TransportError::PermissionsUnavailable);
    }
    if !token(request_id, false)
        || arguments
            .0
            .keys()
            .any(|name| !selected.arguments.iter().any(|spec| spec.name == *name))
        || selected
            .arguments
            .iter()
            .any(|spec| match arguments.0.get(&spec.name) {
                None => spec.required,
                Some(Value::String(text)) => {
                    spec.kind != ArgumentType::String
                        || spec.max_bytes.is_none_or(|max| text.len() > max)
                }
                Some(Value::Integer(_)) => spec.kind != ArgumentType::Integer,
                Some(Value::Boolean(_)) => spec.kind != ArgumentType::Boolean,
            })
    {
        return Err(TransportError::InvalidRequest);
    }
    let limits = manifest.0.resource_limits.unwrap_or_default();
    #[cfg(all(test, target_os = "macos"))]
    let limits = approval.map_or(limits, |approval| approval.limits);
    let wire = encode(protocol_version, request_id, capability, arguments, limits)?;
    let process_limits = Limits {
        timeout_ms: limits.timeout_ms,
        stdout_bytes: limits.stdout_bytes,
        stderr_bytes: limits.stderr_bytes,
    };
    let timeout = process_limits.timeout().map_err(TransportError::Process)?;
    if start.elapsed() >= timeout {
        return Err(TransportError::Process(ErrorCode::Timeout));
    }
    #[cfg(all(test, target_os = "macos"))]
    if let Some(approval) = approval {
        approval
            .artifact
            .recheck()
            .map_err(TransportError::Security)?;
    }
    let outcome = execute_with_input(
        executable,
        directory,
        args,
        Some(&wire),
        process_limits,
        start,
    )
    .map_err(TransportError::Process)?;
    if let Some(error) = outcome.error {
        return Err(TransportError::Process(error));
    }
    if outcome.stdout.truncated {
        return Err(TransportError::OversizedResponse);
    }
    if outcome.stdout.invalid_utf8 {
        return Err(TransportError::InvalidUtf8);
    }
    let response = decode(outcome.stdout.text.as_bytes(), request_id, capability)?;
    if start.elapsed() >= timeout {
        return Err(TransportError::Process(ErrorCode::Timeout));
    }
    Ok(Reply {
        response,
        stderr: outcome.stderr,
    })
}

fn encode(
    protocol_version: u32,
    request_id: &str,
    capability: &str,
    arguments: &Fields,
    limits: ResourceLimits,
) -> Result<Vec<u8>, TransportError> {
    let request = Request {
        protocol_version,
        request_id,
        capability,
        arguments,
        limits: WireLimits {
            timeout_ms: limits.timeout_ms,
            stdout_bytes: limits.stdout_bytes,
            stderr_bytes: limits.stderr_bytes,
        },
    };
    let mut writer = BoundedRequest {
        bytes: Vec::new(),
        limit: limits.stdin_bytes,
    };
    serde_json::to_writer(&mut writer, &request).map_err(|_| TransportError::RequestTooLarge)?;
    writer
        .write_all(b"\n")
        .map_err(|_| TransportError::RequestTooLarge)?;
    Ok(writer.bytes)
}

struct BoundedRequest {
    bytes: Vec<u8>,
    limit: usize,
}

impl Write for BoundedRequest {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        if bytes.len() > self.limit - self.bytes.len() {
            return Err(io::ErrorKind::FileTooLarge.into());
        }
        let needed = self.bytes.len() + bytes.len();
        if needed > self.bytes.capacity() {
            let capacity = needed.max(self.bytes.capacity() * 2).min(self.limit);
            self.bytes.reserve_exact(capacity - self.bytes.len());
        }
        self.bytes.extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

fn decode(bytes: &[u8], request_id: &str, capability: &str) -> Result<Response, TransportError> {
    if !within_depth(bytes, WIRE_DEPTH) {
        return Err(TransportError::InvalidResponse);
    }
    let response: Response =
        serde_json::from_slice(bytes).map_err(|_| TransportError::InvalidResponse)?;
    if response.protocol_version != PROTOCOL_VERSION {
        return Err(TransportError::UnsupportedProtocol);
    }
    if response.request_id != request_id {
        return Err(TransportError::MismatchedRequestId);
    }
    if response.capability != capability {
        return Err(TransportError::MismatchedCapability);
    }
    match (&response.status, &response.result, &response.error) {
        (Status::Ok, Some(result), None) if result.0.keys().all(|key| token(key, true)) => {}
        (Status::Error, None, Some(error))
            if token(&error.code, true) && (1..=512).contains(&error.message.len()) => {}
        _ => return Err(TransportError::InvalidResponse),
    }
    Ok(response)
}

fn token(value: &str, lowercase: bool) -> bool {
    !value.is_empty()
        && value.len() <= 64
        && value.bytes().all(|byte| {
            byte.is_ascii_digit()
                || byte.is_ascii_lowercase()
                || (!lowercase && byte.is_ascii_uppercase())
                || matches!(byte, b'_' | b'-' | b'.')
        })
}

#[cfg(all(test, target_os = "macos"))]
mod secured;

#[cfg(test)]
pub(super) mod tests;
