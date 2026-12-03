use std::{ffi::OsStr, path::Path};

use super::{Fields, FixtureSeal, Reply, Status, TransportError, TrustedFixture, exchange};
use crate::adapter::security::{
    Decision, DecisionCode,
    local::{Policy, RequestPolicy, authorize},
};

pub(super) struct Invocation<'a> {
    pub manifest_bytes: &'a [u8],
    pub policy: Result<Option<&'a Policy>, DecisionCode>,
    pub root: &'a Path,
    pub directory: &'a Path,
    pub request: RequestPolicy<'a>,
    pub request_id: &'a str,
    pub arguments: &'a Fields,
    pub fixture_args: &'a [&'a OsStr],
}

pub(super) fn run(invocation: Invocation<'_>) -> (Decision, Option<Result<Reply, TransportError>>) {
    let (mut decision, approval) = authorize(
        invocation.manifest_bytes,
        invocation.policy,
        invocation.root,
        &invocation.request,
    );
    let Some((manifest, approval)) = approval else {
        return (decision, None);
    };
    let result = exchange(
        Some(TrustedFixture {
            executable: approval.artifact.path(),
            directory: invocation.directory,
            args: invocation.fixture_args,
            _seal: FixtureSeal::Reviewed,
            approval: Some(&approval),
        }),
        &manifest,
        invocation.request.protocol_version,
        invocation.request_id,
        invocation.request.capability,
        invocation.arguments,
    );
    decision.code = match &result {
        Ok(reply) if reply.response.status == Status::Ok => DecisionCode::Completed,
        Ok(_) => DecisionCode::AdapterError,
        Err(TransportError::Security(code)) => {
            decision.executable = false;
            decision.trusted = false;
            *code
        }
        Err(_) => DecisionCode::ExecutionFailed,
    };
    (decision, Some(result))
}

mod tests;
