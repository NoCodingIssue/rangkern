use serde::Serialize;
use serde_json::{Map, Value};

use crate::{ErrorCode, MAX_TEXT_BYTES, output::Capture};

#[derive(Debug, Serialize)]
pub struct Argument {
    pub name: &'static str,
    #[serde(rename = "type")]
    pub value_type: &'static str,
    pub required: bool,
    pub max_bytes: usize,
}

#[derive(Debug, Serialize)]
pub struct Capability {
    pub id: &'static str,
    pub version: u32,
    pub description: &'static str,
    pub read_only: bool,
    pub arguments: &'static [Argument],
    #[serde(skip)]
    handler: fn(&Map<String, Value>, &mut Capture) -> Result<(), ErrorCode>,
}

static CAPABILITIES: [Capability; 2] = [
    Capability {
        id: "system.echo",
        version: 1,
        description: "Return literal UTF-8 text.",
        read_only: true,
        arguments: &[Argument {
            name: "text",
            value_type: "string",
            required: true,
            max_bytes: MAX_TEXT_BYTES,
        }],
        handler: echo,
    },
    Capability {
        id: "system.info",
        version: 1,
        description: "Report the executable's target OS and architecture.",
        read_only: true,
        arguments: &[],
        handler: info,
    },
];

pub fn capabilities() -> &'static [Capability] {
    &CAPABILITIES
}

pub fn describe(id: &str) -> Result<&'static Capability, ErrorCode> {
    if id.is_empty()
        || id.len() > 64
        || !id
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'.')
    {
        return Err(ErrorCode::InvalidCapability);
    }
    CAPABILITIES
        .iter()
        .find(|capability| capability.id == id)
        .ok_or(ErrorCode::UnknownCapability)
}

impl Capability {
    pub(crate) fn run(
        &self,
        arguments: &Map<String, Value>,
        output: &mut Capture,
    ) -> Result<(), ErrorCode> {
        (self.handler)(arguments, output)
    }
}

fn echo(arguments: &Map<String, Value>, output: &mut Capture) -> Result<(), ErrorCode> {
    if arguments.len() != 1 {
        return Err(ErrorCode::InvalidArguments);
    }
    let text = arguments
        .get("text")
        .and_then(Value::as_str)
        .ok_or(ErrorCode::InvalidArguments)?;
    if text.len() > MAX_TEXT_BYTES {
        return Err(ErrorCode::ArgumentsTooLarge);
    }
    output.push(text.as_bytes());
    Ok(())
}

fn info(arguments: &Map<String, Value>, output: &mut Capture) -> Result<(), ErrorCode> {
    if !arguments.is_empty() {
        return Err(ErrorCode::InvalidArguments);
    }
    use std::env::consts::{ARCH, OS};
    for part in ["os=", OS, "\narch=", ARCH, "\n"] {
        output.push(part.as_bytes());
    }
    Ok(())
}
