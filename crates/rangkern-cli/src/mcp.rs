mod wire;

use std::{
    io::{self, BufRead, Write},
    time::{Duration, Instant},
};

use rangkern_core::adapter::registry::{NativeCapability, NativeEntry};
use rangkern_core::git::{
    INDEX_COUNT_CAPABILITY, INDEX_COUNT_DESCRIPTION, INDEX_COUNT_TOOL, IndexCountRequest,
    IndexQuery, REPOSITORY_INFO_CAPABILITY, WorkspaceScope,
};
use rangkern_core::media::{CONTAINER_INFO_CAPABILITY, MediaScope};
use rangkern_core::{Arguments, ExecutionStatus, describe, dispatch, json_within_depth};
use serde::{Deserialize, Serialize, de::value::MapDeserializer};
use serde_json::{Map, Value, json};

use crate::{
    bridge::{TOOLS, allowed},
    request,
};
use rangkern_core::StrictJson;
use wire::{Frame, ResponseBuffer, read_frame, rpc_error};

const CLASSIC: &str = "2025-11-25";
const MODERN: &str = "2026-07-28";
const VERSIONS: [&str; 2] = [MODERN, CLASSIC];
const VERSION_META: &str = "io.modelcontextprotocol/protocolVersion";
const CAPABILITIES_META: &str = "io.modelcontextprotocol/clientCapabilities";
const CLIENT_INFO_META: &str = "io.modelcontextprotocol/clientInfo";
const MAX_DEPTH: usize = 32;
const MAX_ID_BYTES: usize = 128;
const CALLS_PER_SECOND: u16 = 4096;
const MEDIA_TOOL: &str = "rangkern_media_container_info";
const MEDIA_DESCRIPTION: &str = "Inspect MP4 headers in the launcher-selected media file.";
const GIT_TOOLS: [(&str, &str, GitTool); 4] = [
    (
        "rangkern_git_repository_info",
        "Read Git HEAD and branch metadata in the launcher-selected workspace.",
        GitTool::RepositoryInfo,
    ),
    (
        "rangkern_git_index_summary",
        "Count Git index entries by mode and stage in the launcher-selected workspace.",
        GitTool::Index(IndexQuery::Summary),
    ),
    (
        "rangkern_git_index_conflicts",
        "Count unmerged Git index paths and conflict stages in the launcher-selected workspace.",
        GitTool::Index(IndexQuery::Conflicts),
    ),
    (
        INDEX_COUNT_TOOL,
        INDEX_COUNT_DESCRIPTION,
        GitTool::IndexCount,
    ),
];

#[derive(Clone, Copy)]
enum GitTool {
    RepositoryInfo,
    Index(IndexQuery),
    IndexCount,
}

#[derive(Clone, Copy, PartialEq)]
enum Lifecycle {
    Fresh,
    Negotiated,
    Ready,
}

#[derive(Clone, Copy, PartialEq)]
enum Era {
    Classic,
    Modern,
}

struct Server {
    lifecycle: Lifecycle,
    rate: CallRate,
    scope: Scope,
    profile: ResultProfile,
}

#[derive(Clone, Copy)]
pub enum ResultProfile {
    Standard,
    TextV1,
}

pub enum Scope {
    Unscoped,
    Git(WorkspaceScope),
    Media(MediaScope),
}

struct CallRate {
    window: Instant,
    calls: u16,
}

impl CallRate {
    fn check(&mut self) -> Result<(), Fault> {
        if self.admit(Instant::now()) {
            Ok(())
        } else {
            Err(Fault::new(-32000, "Tool invocation rate limit exceeded"))
        }
    }

    fn admit(&mut self, now: Instant) -> bool {
        if now.duration_since(self.window) >= Duration::from_secs(1) {
            self.window = now;
            self.calls = 0;
        }
        if self.calls == CALLS_PER_SECOND {
            return false;
        }
        self.calls += 1;
        true
    }
}

pub fn serve(
    mut input: impl BufRead,
    out: &mut impl Write,
    scope: Scope,
    profile: ResultProfile,
) -> io::Result<()> {
    let mut server = Server {
        lifecycle: Lifecycle::Fresh,
        rate: CallRate {
            window: Instant::now(),
            calls: 0,
        },
        scope,
        profile,
    };
    let mut frame = Vec::new();
    let mut output = ResponseBuffer::default();
    loop {
        let termination = match read_frame(&mut input, &mut frame)? {
            Frame::Eof => return Ok(()),
            Frame::Message => {
                if let Some(response) = server.handle(&frame) {
                    output.write_to(out, &response)?;
                }
                continue;
            }
            Frame::Incomplete => "Incomplete message",
            Frame::TooLarge => "Message exceeds the server limit",
        };
        output.write_to(out, &rpc_error(&Value::Null, -32700, termination, None))?;
        return Err(io::ErrorKind::InvalidData.into());
    }
}

impl Server {
    fn handle(&mut self, input: &[u8]) -> Option<Value> {
        if !json_within_depth(input, MAX_DEPTH) {
            return Some(rpc_error(
                &Value::Null,
                -32600,
                "JSON nesting exceeds the server limit",
                None,
            ));
        }
        let value = match serde_json::from_slice::<StrictJson>(input) {
            Ok(StrictJson(value)) => value,
            Err(error) if error.is_data() => return Some(invalid_request()),
            Err(_) => return Some(rpc_error(&Value::Null, -32700, "Invalid JSON", None)),
        };
        let Some(message) = value
            .as_object()
            .filter(|message| message.get("jsonrpc").and_then(Value::as_str) == Some("2.0"))
        else {
            return Some(invalid_request());
        };

        let Some(method) = message.get("method") else {
            // This server sends no requests. Ignore well-formed responses.
            return (!valid_response(message)).then(invalid_request);
        };
        let Some(method) = method.as_str() else {
            return Some(invalid_request());
        };
        if message
            .keys()
            .any(|key| !matches!(key.as_str(), "jsonrpc" | "id" | "method" | "params"))
        {
            return Some(invalid_request());
        }
        let Some(id) = message.get("id") else {
            if let Some(params) = message.get("params")
                && !params.is_object()
            {
                return Some(invalid_request());
            }
            if method == "notifications/initialized"
                && self.lifecycle == Lifecycle::Negotiated
                && meta_only(message.get("params").and_then(Value::as_object))
                && !modern_metadata_present(message.get("params").and_then(Value::as_object))
            {
                self.lifecycle = Lifecycle::Ready;
            }
            return None;
        };
        if !valid_id(id) {
            return Some(invalid_request());
        }
        let params = match message.get("params") {
            Some(value) if value.is_object() && valid_meta(value.as_object()) => value.as_object(),
            Some(_) => return Some(rpc_error(id, -32602, "Invalid params", None)),
            None => None,
        };
        let result = self.request(method, params);
        Some(match result {
            Ok(result) => json!({"jsonrpc":"2.0","id":id,"result":result}),
            Err(error) => rpc_error(id, error.code, error.message, error.data),
        })
    }

    fn request(
        &mut self,
        method: &str,
        params: Option<&Map<String, Value>>,
    ) -> Result<Value, Fault> {
        let era = if method == "server/discover" || modern_metadata_present(params) {
            validate_modern(params)?;
            Era::Modern
        } else {
            Era::Classic
        };

        let result = match (era, method) {
            (Era::Modern, "server/discover") if meta_only(params) => Ok(json!({
                "supportedVersions": VERSIONS,
                "capabilities": tool_capabilities()
            })),
            (Era::Modern, "server/discover") => Err(Fault::params()),
            (Era::Classic, "initialize") => self.initialize(params),
            (Era::Classic, "ping") if meta_only(params) => Ok(json!({})),
            (Era::Classic, "ping") => Err(Fault::params()),
            (Era::Classic, "tools/list" | "tools/call") if self.lifecycle != Lifecycle::Ready => {
                Err(Fault::new(
                    -32002,
                    "Server has not completed initialization",
                ))
            }
            (_, "tools/list") if meta_only(params) => {
                Ok(json!({"tools":tool_definitions(&self.scope)}))
            }
            (_, "tools/list") => Err(Fault::params()),
            (_, "tools/call") => self.call_tool(params),
            _ => Err(Fault::new(-32601, "Method not found")),
        }?;
        if era == Era::Modern {
            let mut result = result;
            result["resultType"] = json!("complete");
            result["_meta"] = json!({"io.modelcontextprotocol/serverInfo":server_info()});
            Ok(result)
        } else {
            Ok(result)
        }
    }

    fn initialize(&mut self, params: Option<&Map<String, Value>>) -> Result<Value, Fault> {
        if self.lifecycle != Lifecycle::Fresh {
            return Err(Fault::new(
                -32600,
                "Server is already initialized or negotiating",
            ));
        }
        let params = params.ok_or_else(Fault::params)?;
        if !params
            .get("protocolVersion")
            .and_then(Value::as_str)
            .is_some_and(version_token)
            || !params.get("capabilities").is_some_and(Value::is_object)
            || !params.get("clientInfo").is_some_and(valid_implementation)
        {
            return Err(Fault::params());
        }
        self.lifecycle = Lifecycle::Negotiated;
        // The classic handshake proposes our supported classic version. The
        // client must disconnect if it does not support the proposal.
        Ok(
            json!({"protocolVersion":CLASSIC, "capabilities":tool_capabilities(), "serverInfo":server_info()}),
        )
    }

    fn call_tool(&mut self, params: Option<&Map<String, Value>>) -> Result<Value, Fault> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Call<'a> {
            name: &'a str,
            #[serde(default)]
            arguments: Arguments,
            #[serde(rename = "_meta")]
            _meta: Option<serde::de::IgnoredAny>,
        }
        let params = params.ok_or_else(Fault::params)?;
        let fields = params.iter().map(|(key, value)| (key.as_str(), value));
        let call = Call::deserialize(MapDeserializer::<_, serde_json::Error>::new(fields))
            .map_err(|_| Fault::params())?;
        if let Some((_, _, tool)) = GIT_TOOLS.iter().find(|(name, _, _)| *name == call.name) {
            let Scope::Git(workspace) = &self.scope else {
                return Err(Fault::unknown_tool());
            };
            let request =
                IndexCountRequest::validate(params.get("arguments")).ok_or_else(Fault::params)?;
            self.rate.check()?;
            return match *tool {
                GitTool::RepositoryInfo => {
                    let response = workspace.repository_info();
                    tool_result(self.profile, &response, response.exit_code() != 0)
                }
                GitTool::Index(query) => {
                    let response = workspace.index_info(query);
                    tool_result(self.profile, &response, response.exit_code() != 0)
                }
                GitTool::IndexCount => {
                    let response = workspace.index_count(request);
                    tool_result(self.profile, &response, response.exit_code() != 0)
                }
            };
        }
        if call.name == MEDIA_TOOL {
            let Scope::Media(media) = &self.scope else {
                return Err(Fault::unknown_tool());
            };
            empty_arguments(params)?;
            self.rate.check()?;
            let report = media.info();
            return tool_result(self.profile, &report, report.exit_code() != 0);
        }
        let capability = TOOLS
            .iter()
            .find(|(name, _)| *name == call.name)
            .and_then(|(_, id)| describe(id).ok())
            .filter(|capability| allowed(capability))
            .ok_or_else(Fault::unknown_tool)?;
        self.rate.check()?;
        let response = dispatch(request(capability.id, call.arguments));
        tool_result(
            self.profile,
            &response,
            response.status != ExecutionStatus::Succeeded,
        )
    }
}

fn empty_arguments(params: &Map<String, Value>) -> Result<(), Fault> {
    if params
        .get("arguments")
        .and_then(Value::as_object)
        .is_some_and(Map::is_empty)
    {
        Ok(())
    } else {
        Err(Fault::params())
    }
}

fn tool_result(
    profile: ResultProfile,
    response: &impl Serialize,
    is_error: bool,
) -> Result<Value, Fault> {
    let internal_error = || Fault::new(-32603, "Internal error");
    let text = serde_json::to_string(response).map_err(|_| internal_error())?;
    let mut result = json!({
        "isError":is_error,
        "content":[{"type":"text","text":text}]
    });
    if is_error || matches!(profile, ResultProfile::Standard) {
        result["structuredContent"] =
            serde_json::to_value(response).map_err(|_| internal_error())?;
    }
    Ok(result)
}

fn valid_response(message: &Map<String, Value>) -> bool {
    if message
        .keys()
        .any(|key| !matches!(key.as_str(), "jsonrpc" | "id" | "result" | "error"))
    {
        return false;
    }
    let Some(id) = message.get("id") else {
        return false;
    };
    match (message.get("result"), message.get("error")) {
        (Some(result), None) => valid_id(id) && result.is_object(),
        (None, Some(error)) => {
            (id.is_null() || valid_id(id))
                && error.get("code").and_then(Value::as_i64).is_some()
                && error.get("message").and_then(Value::as_str).is_some()
        }
        _ => false,
    }
}

fn invalid_request() -> Value {
    rpc_error(&Value::Null, -32600, "Invalid Request", None)
}

fn valid_id(id: &Value) -> bool {
    id.as_str().is_some_and(|id| id.len() <= MAX_ID_BYTES) || id.is_i64() || id.is_u64()
}

fn valid_meta(params: Option<&Map<String, Value>>) -> bool {
    params
        .and_then(|params| params.get("_meta"))
        .is_none_or(Value::is_object)
}

fn meta_only(params: Option<&Map<String, Value>>) -> bool {
    valid_meta(params) && params.is_none_or(|params| params.keys().all(|key| key == "_meta"))
}

fn modern_metadata_present(params: Option<&Map<String, Value>>) -> bool {
    params
        .and_then(|params| params.get("_meta"))
        .is_some_and(|meta| {
            [VERSION_META, CAPABILITIES_META, CLIENT_INFO_META]
                .iter()
                .any(|key| meta.get(*key).is_some())
        })
}

fn validate_modern(params: Option<&Map<String, Value>>) -> Result<(), Fault> {
    let meta = params
        .and_then(|params| params.get("_meta"))
        .and_then(Value::as_object)
        .ok_or_else(Fault::params)?;
    let version = meta
        .get(VERSION_META)
        .and_then(Value::as_str)
        .filter(|version| version_token(version))
        .ok_or_else(Fault::params)?;
    if version != MODERN {
        return Err(Fault {
            code: -32022,
            message: "Unsupported protocol version",
            data: Some(json!({"supported":VERSIONS,"requested":version})),
        });
    }
    if !meta.get(CAPABILITIES_META).is_some_and(Value::is_object)
        || meta
            .get(CLIENT_INFO_META)
            .is_some_and(|info| !valid_implementation(info))
    {
        return Err(Fault::params());
    }
    Ok(())
}

fn version_token(version: &str) -> bool {
    version.len() == 10
        && version.bytes().enumerate().all(|(idx, byte)| {
            if matches!(idx, 4 | 7) {
                byte == b'-'
            } else {
                byte.is_ascii_digit()
            }
        })
}

fn valid_implementation(value: &Value) -> bool {
    ["name", "version"].iter().all(|key| {
        value
            .get(*key)
            .and_then(Value::as_str)
            .is_some_and(|text| !text.is_empty())
    })
}

fn tool_capabilities() -> Value {
    json!({"tools":{}})
}

fn server_info() -> Value {
    json!({"name":"rangkern", "version":env!("CARGO_PKG_VERSION")})
}

fn tool_definitions(scope: &Scope) -> Vec<Value> {
    let mut tools: Vec<_> = TOOLS.iter().filter_map(|(name, id)| {
        let capability = describe(id).ok().filter(|capability| allowed(capability))?;
        let properties: Map<String, Value> = capability.arguments.iter().map(|argument| (
            argument.name.into(),
            json!({
                "type":argument.value_type,
                "maxLength":argument.max_bytes,
                "description":format!("Maximum {} UTF-8 bytes.", argument.max_bytes)
            })
        )).collect();
        let required: Vec<_> = capability.arguments.iter().filter(|argument| argument.required)
            .map(|argument| argument.name).collect();
        Some(json!({
            "name":name,
            "description":capability.description,
            "inputSchema":{"type":"object","properties":properties,"required":required,"additionalProperties":false},
            "annotations":{"readOnlyHint":true,"destructiveHint":false,"idempotentHint":true,"openWorldHint":false}
        }))
    }).collect();
    match scope {
        Scope::Unscoped => {}
        Scope::Git(_) => tools.extend(
            GIT_TOOLS
                .iter()
                .map(|(name, description, _)| scoped_tool(name, description)),
        ),
        Scope::Media(_) => tools.push(scoped_tool(MEDIA_TOOL, MEDIA_DESCRIPTION)),
    }
    tools
}

pub(crate) fn native_registry_entries() -> [NativeEntry; 2] {
    [
        NativeEntry {
            adapter_id: "git",
            version: env!("CARGO_PKG_VERSION"),
            application_id: "git",
            capabilities: GIT_TOOLS
                .iter()
                .map(|(name, description, tool)| NativeCapability {
                    id: match tool {
                        GitTool::RepositoryInfo => REPOSITORY_INFO_CAPABILITY,
                        GitTool::Index(query) => query.capability(),
                        GitTool::IndexCount => INDEX_COUNT_CAPABILITY,
                    },
                    mcp_tool: name,
                    description,
                })
                .collect(),
            scope: "workspace",
            mcp_versions: &VERSIONS,
            scope_available: cfg!(unix),
            documentation: "docs/PHASE_5C.md",
        },
        NativeEntry {
            adapter_id: "media",
            version: env!("CARGO_PKG_VERSION"),
            application_id: "mp4",
            capabilities: vec![NativeCapability {
                id: CONTAINER_INFO_CAPABILITY,
                mcp_tool: MEDIA_TOOL,
                description: MEDIA_DESCRIPTION,
            }],
            scope: "media_file",
            mcp_versions: &VERSIONS,
            scope_available: cfg!(unix),
            documentation: "docs/MEDIA_SPEC.md",
        },
    ]
}

fn scoped_tool(name: &str, description: &str) -> Value {
    json!({
        "name":name,
        "description":description,
        "inputSchema":{"type":"object","properties":{},"additionalProperties":false},
        "annotations":{"readOnlyHint":true,"destructiveHint":false,"idempotentHint":true,"openWorldHint":false}
    })
}

struct Fault {
    code: i32,
    message: &'static str,
    data: Option<Value>,
}

impl Fault {
    fn new(code: i32, message: &'static str) -> Self {
        Self {
            code,
            message,
            data: None,
        }
    }

    fn params() -> Self {
        Self::new(-32602, "Invalid params")
    }

    fn unknown_tool() -> Self {
        Self::new(-32602, "Unknown tool")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tool_rate_is_bounded_and_recovers_after_a_second() {
        let now = Instant::now();
        let mut rate = CallRate {
            window: now,
            calls: 0,
        };
        for _ in 0..CALLS_PER_SECOND {
            assert!(rate.admit(now));
        }
        assert!(!rate.admit(now + Duration::from_millis(999)));
        assert!(rate.admit(now + Duration::from_secs(1)));
    }
}
