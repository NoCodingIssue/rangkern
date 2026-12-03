use std::io::{self, Read};

use rangkern_core::{Capability, ExecutionResponse, MAX_REQUEST_BYTES, dispatch_json_for};

pub const TOOLS: [(&str, &str); 2] = [
    ("rangkern_system_echo", "system.echo"),
    ("rangkern_system_info", "system.info"),
];

pub fn allowed(capability: &Capability) -> bool {
    capability.read_only && TOOLS.iter().any(|(_, id)| *id == capability.id)
}

pub fn request_json(input: impl Read) -> io::Result<ExecutionResponse> {
    let mut bytes = Vec::new();
    input
        .take((MAX_REQUEST_BYTES + 1) as u64)
        .read_to_end(&mut bytes)?;
    Ok(dispatch_json_for(&bytes, allowed))
}
