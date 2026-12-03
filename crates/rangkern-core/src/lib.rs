#![deny(unsafe_code)]

use serde::Serialize;
use std::{
    env::consts::{ARCH, OS},
    io::{self, Write},
};

#[derive(Clone, Copy)]
pub enum DoctorFormat {
    Text,
    Json,
}

pub fn write_doctor(out: &mut impl Write, format: DoctorFormat) -> io::Result<()> {
    match format {
        DoctorFormat::Text => writeln!(
            out,
            "Rangkern doctor\nStatus: ok\nOS: {OS}\nArchitecture: {ARCH}"
        ),
        DoctorFormat::Json => {
            #[derive(Serialize)]
            struct Report {
                schema_version: u32,
                status: &'static str,
                os: &'static str,
                arch: &'static str,
            }

            let report = Report {
                schema_version: 1,
                status: "ok",
                os: OS,
                arch: ARCH,
            };
            serde_json::to_writer(&mut *out, &report).map_err(io::Error::other)?;
            out.write_all(b"\n")
        }
    }
}

mod capability;
#[cfg(unix)]
#[allow(
    dead_code,
    reason = "the internal executor has only trusted test callers through Phase 1.1"
)]
mod executor;
mod output;
mod protocol;
mod strict_json;

pub use strict_json::StrictJson;
pub mod presentation;

pub use capability::{Argument, Capability, capabilities, describe};
pub use protocol::{
    Arguments, ErrorCode, ErrorInfo, ExecutionRequest, ExecutionResponse, ExecutionStatus, Limits,
    MAX_REQUEST_BYTES, MAX_TEXT_BYTES, PROTOCOL_VERSION, dispatch, dispatch_json,
    dispatch_json_for,
};

pub mod adapter;

// A lexical depth check bounds nesting before Serde allocates or recurses.
// Syntax, matching delimiters and UTF-8 are still validated by Serde.
pub fn json_within_depth(input: &[u8], max: usize) -> bool {
    let mut depth: usize = 0;
    let mut string = false;
    let mut escaped = false;
    for &byte in input {
        if string {
            if escaped {
                escaped = false;
            } else if byte == b'\\' {
                escaped = true;
            } else if byte == b'"' {
                string = false;
            }
        } else {
            match byte {
                b'"' => string = true,
                b'{' | b'[' => {
                    depth += 1;
                    if depth > max {
                        return false;
                    }
                }
                b'}' | b']' => depth = depth.saturating_sub(1),
                _ => {}
            }
        }
    }
    true
}

pub mod git;
pub mod media;

#[cfg(unix)]
#[allow(
    unsafe_code,
    reason = "descriptor-relative stat/open are not exposed by std"
)]
mod scoped;
