use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::{
    capability::describe,
    output::{Capture, Captured},
    strict_json::{Object, object},
};

pub const PROTOCOL_VERSION: u32 = 1;
pub const MAX_TEXT_BYTES: usize = 16 * 1024;
pub const MAX_REQUEST_BYTES: usize = 128 * 1024;

#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct Limits {
    pub timeout_ms: u32,
    pub stdout_bytes: usize,
    pub stderr_bytes: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            timeout_ms: 1_000,
            stdout_bytes: MAX_TEXT_BYTES,
            stderr_bytes: MAX_TEXT_BYTES,
        }
    }
}

impl Limits {
    pub(crate) fn timeout(self) -> Result<Duration, ErrorCode> {
        if !(1..=30_000).contains(&self.timeout_ms)
            || self.stdout_bytes > 256 * 1024
            || self.stderr_bytes > 256 * 1024
        {
            return Err(ErrorCode::InvalidLimits);
        }
        Ok(Duration::from_millis(self.timeout_ms.into()))
    }
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ExecutionRequest {
    pub protocol_version: u32,
    pub request_id: Option<String>,
    pub capability: String,
    #[serde(default)]
    pub arguments: Arguments,
    #[serde(default, deserialize_with = "object")]
    pub limits: Limits,
}

/// A flat argument object. Handlers validate the supported fields and value types.
#[derive(Debug, Default, Serialize)]
#[serde(transparent)]
pub struct Arguments(Map<String, Value>);

impl Arguments {
    pub fn text(text: String) -> Self {
        Self(Map::from_iter([("text".into(), Value::String(text))]))
    }
}

impl<'de> Deserialize<'de> for Arguments {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct ArgumentVisitor;

        impl<'de> serde::de::Visitor<'de> for ArgumentVisitor {
            type Value = Arguments;

            fn expecting(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                formatter.write_str("an argument object with unique fields")
            }

            fn visit_map<M: serde::de::MapAccess<'de>>(
                self,
                mut map: M,
            ) -> Result<Self::Value, M::Error> {
                let mut arguments = Map::new();
                while let Some((key, value)) = map.next_entry()? {
                    if arguments.insert(key, value).is_some() {
                        return Err(serde::de::Error::custom("duplicate argument field"));
                    }
                }
                Ok(Arguments(arguments))
            }
        }

        deserializer.deserialize_map(ArgumentVisitor)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ExecutionStatus {
    Succeeded,
    Rejected,
    Failed,
    TimedOut,
}

impl ExecutionStatus {
    pub fn exit_code(self) -> u8 {
        match self {
            Self::Succeeded => 0,
            Self::Rejected => 2,
            Self::Failed => 3,
            Self::TimedOut => 4,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ErrorCode {
    InvalidRequest,
    RequestTooLarge,
    UnsupportedProtocolVersion,
    InvalidRequestId,
    InvalidCapability,
    UnknownCapability,
    InvalidArguments,
    ArgumentsTooLarge,
    InvalidLimits,
    SpawnFailed,
    ProcessIoFailed,
    CleanupFailed,
    ChildExit,
    ChildSignaled,
    Timeout,
}

impl ErrorCode {
    const fn message(self) -> &'static str {
        match self {
            Self::InvalidRequest => "The request has an invalid format.",
            Self::RequestTooLarge => "The request exceeds the wire size limit.",
            Self::UnsupportedProtocolVersion => "The protocol version is unsupported.",
            Self::InvalidRequestId => "The request identifier has an invalid format.",
            Self::InvalidCapability => "The capability identifier has an invalid format.",
            Self::UnknownCapability => "The capability is not registered.",
            Self::InvalidArguments => "The arguments do not match the capability contract.",
            Self::ArgumentsTooLarge => "The arguments exceed the capability size limit.",
            Self::InvalidLimits => "The execution limits are outside the supported range.",
            Self::SpawnFailed => "The trusted executable could not be started.",
            Self::ProcessIoFailed => "The subprocess output or status could not be read.",
            Self::CleanupFailed => "Subprocess cleanup could not be completed.",
            Self::ChildExit => "The subprocess exited with a nonzero status.",
            Self::ChildSignaled => "The subprocess was terminated by a signal.",
            Self::Timeout => "Execution exceeded the deadline.",
        }
    }
}

#[derive(Debug, Serialize)]
pub struct ErrorInfo {
    pub code: ErrorCode,
    pub message: &'static str,
}

impl From<ErrorCode> for ErrorInfo {
    fn from(code: ErrorCode) -> Self {
        Self {
            code,
            message: code.message(),
        }
    }
}

#[derive(Debug, Serialize)]
pub struct ExecutionResponse {
    pub protocol_version: u32,
    pub request_id: Option<String>,
    pub capability: Option<&'static str>,
    pub status: ExecutionStatus,
    pub exit_code: Option<i32>,
    pub duration_us: u64,
    pub stdout: String,
    pub stderr: String,
    pub stdout_truncated: bool,
    pub stderr_truncated: bool,
    pub stdout_invalid_utf8: bool,
    pub stderr_invalid_utf8: bool,
    pub error: Option<ErrorInfo>,
}

pub(crate) struct Outcome {
    pub status: ExecutionStatus,
    pub exit_code: Option<i32>,
    pub duration: Duration,
    pub stdout: Captured,
    pub stderr: Captured,
    pub error: Option<ErrorCode>,
}

impl ExecutionResponse {
    pub fn rejected(error: ErrorCode) -> Self {
        Self::from_outcome(
            None,
            None,
            Outcome {
                status: ExecutionStatus::Rejected,
                exit_code: None,
                duration: Duration::ZERO,
                stdout: Captured::default(),
                stderr: Captured::default(),
                error: Some(error),
            },
        )
    }

    pub(crate) fn from_outcome(
        request_id: Option<String>,
        capability: Option<&'static str>,
        outcome: Outcome,
    ) -> Self {
        Self {
            protocol_version: PROTOCOL_VERSION,
            request_id,
            capability,
            status: outcome.status,
            exit_code: outcome.exit_code,
            duration_us: u64::try_from(outcome.duration.as_micros()).unwrap_or(u64::MAX),
            stdout: outcome.stdout.text,
            stderr: outcome.stderr.text,
            stdout_truncated: outcome.stdout.truncated,
            stderr_truncated: outcome.stderr.truncated,
            stdout_invalid_utf8: outcome.stdout.invalid_utf8,
            stderr_invalid_utf8: outcome.stderr.invalid_utf8,
            error: outcome.error.map(ErrorInfo::from),
        }
    }
}

pub fn dispatch_json(input: &[u8]) -> ExecutionResponse {
    dispatch_json_for(input, |_| true)
}

pub fn dispatch_json_for(
    input: &[u8],
    allowed: impl FnOnce(&crate::Capability) -> bool,
) -> ExecutionResponse {
    if input.len() > MAX_REQUEST_BYTES {
        return ExecutionResponse::rejected(ErrorCode::RequestTooLarge);
    }
    match serde_json::from_slice(input) {
        Ok(Object(request)) => dispatch_for(request, allowed),
        Err(_) => ExecutionResponse::rejected(ErrorCode::InvalidRequest),
    }
}

pub fn dispatch(request: ExecutionRequest) -> ExecutionResponse {
    dispatch_for(request, |_| true)
}

fn dispatch_for(
    request: ExecutionRequest,
    allowed: impl FnOnce(&crate::Capability) -> bool,
) -> ExecutionResponse {
    if request.request_id.as_deref().is_some_and(|id| {
        id.is_empty()
            || id.len() > 64
            || !id
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.'))
    }) {
        return ExecutionResponse::rejected(ErrorCode::InvalidRequestId);
    }

    let mut response = if request.protocol_version != PROTOCOL_VERSION {
        ExecutionResponse::rejected(ErrorCode::UnsupportedProtocolVersion)
    } else {
        match describe(&request.capability) {
            Err(error) => ExecutionResponse::rejected(error),
            Ok(capability) if allowed(capability) => {
                execute_builtin(capability, request.arguments, request.limits)
            }
            Ok(_) => ExecutionResponse::rejected(ErrorCode::UnknownCapability),
        }
    };
    response.request_id = request.request_id;
    response
}

fn execute_builtin(
    capability: &crate::capability::Capability,
    arguments: Arguments,
    limits: Limits,
) -> ExecutionResponse {
    let mut response = ExecutionResponse::rejected(ErrorCode::InvalidArguments);
    response.capability = Some(capability.id);

    let timeout = match limits.timeout() {
        Ok(timeout) => timeout,
        Err(error) => {
            response.error = Some(error.into());
            return response;
        }
    };

    let mut stdout = Capture::new(limits.stdout_bytes);
    let start = Instant::now();
    if let Err(error) = capability.run(&arguments.0, &mut stdout) {
        response.error = Some(error.into());
        return response;
    }
    let duration = start.elapsed();
    let (status, error) = if duration >= timeout {
        (ExecutionStatus::TimedOut, Some(ErrorCode::Timeout))
    } else {
        (ExecutionStatus::Succeeded, None)
    };
    ExecutionResponse::from_outcome(
        None,
        Some(capability.id),
        Outcome {
            status,
            exit_code: None,
            duration,
            stdout: stdout.finish(),
            stderr: Captured::default(),
            error,
        },
    )
}
