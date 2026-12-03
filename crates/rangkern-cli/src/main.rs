#![forbid(unsafe_code)]

mod bridge;
mod mcp;
mod registry_cli;

use rangkern_core::adapter::{Manifest, ManifestError, generator, sdk, security};
use rangkern_core::git::{
    INDEX_COUNT_COMMAND, IndexCountReport, IndexCountRequest, IndexQuery, IndexReport, Problem,
    WorkspaceScope, index_count, index_info,
};
use rangkern_core::media::{self, MediaScope};
use rangkern_core::{
    Arguments, DoctorFormat, ErrorCode, ErrorInfo, ExecutionRequest, ExecutionResponse, Limits,
    PROTOCOL_VERSION, capabilities, describe, dispatch, write_doctor,
};
use serde::Serialize;
use serde_json::json;
use std::{
    env,
    ffi::OsString,
    io::{self, Write},
    path::{Path, PathBuf},
    process::ExitCode,
};

const HELP: &str = "\
Rangkern — The Core of Interoperability

Usage:
  rangkern --help
  rangkern --version
  rangkern doctor [--json]
  rangkern capabilities [--json]
  rangkern describe <capability> --json
  rangkern run <capability> [--text <text>] --json
  rangkern adapters validate --manifest <path> [--json]
  rangkern adapters describe --manifest <path> --json
  rangkern sdk validate --descriptor <path> --json
  rangkern sdk describe --descriptor <path> --json
  rangkern generate analyze --input <path> [--descriptor <path>] --json
  rangkern generate plan --input <path> [--descriptor <path> | --recipe <path>] --json
  rangkern generate emit --plan <path> [--descriptor <path> | --recipe <path>] --json
  rangkern generate verify --input <bundle> --plan <path> [--recipe <path>] --json
  rangkern generate prepare --input <evidence> --json
  rangkern generate review --input <result> --evidence <evidence> --json
  rangkern registry list [--catalog <path>] --json
  rangkern registry search --query <term> [--catalog <path>] --json
  rangkern registry describe --id <id> [--version <version>] [--catalog <path>] --json
  rangkern registry validate --input <catalog> --json
  rangkern registry verify --input <bundle> --plan <plan> [--recipe <recipe>] --json
  rangkern registry verify-artifact --id <id> --version <version> --artifact <key> --input <path> [--catalog <path>] --json
  rangkern security status --json
  rangkern security check --manifest <path> --json
  rangkern request --json
  rangkern mcp serve [--workspace <absolute-directory> | --media-file <absolute-file>]
  rangkern git info --workspace <directory> --json
  rangkern git index-summary --workspace <directory> --json
  rangkern git index-count --workspace <directory> --json
  rangkern git conflicts --workspace <directory> --json
  rangkern media info --file <absolute-file> --json

Commands:
  doctor         Report the executable's target OS and architecture
  capabilities   List the registered read-only capabilities
  describe       Show a capability's arguments and version
  run            Execute a registered capability
  adapters       Inspect a local adapter manifest
  sdk            Validate or describe a local SDK descriptor offline
  generate       Analyze local evidence or emit a review-only JSON bundle
  registry       Discover and verify offline adapter metadata
  security       Inspect security decisions and isolation availability
  request        Dispatch one bounded JSON request from stdin
  mcp            Serve the allowlisted built-ins over MCP stdio
  git            Read Git metadata inside an explicitly selected workspace
  media          Inspect MP4 headers through an explicitly selected file
";

enum Command {
    Help,
    Version,
    Doctor(DoctorFormat),
    Capabilities {
        json: bool,
    },
    Describe(String),
    Run(ExecutionRequest),
    DescribeError,
    RunError,
    Adapters {
        path: PathBuf,
        describe: bool,
        json: bool,
    },
    AdapterUsage,
    Sdk {
        path: PathBuf,
        describe: bool,
    },
    SdkUsage,
    Generate {
        action: GenerateAction,
        input: PathBuf,
        descriptor: Option<PathBuf>,
        recipe: Option<PathBuf>,
    },
    BundleVerify {
        input: PathBuf,
        plan: PathBuf,
        recipe: Option<PathBuf>,
    },
    GenerateUsage,
    Registry(Result<registry_cli::Command, rangkern_core::adapter::registry::Issue>),
    AnalysisPrepare(PathBuf),
    AnalysisReview {
        input: PathBuf,
        evidence: PathBuf,
    },
    SecurityStatus,
    SecurityCheck(PathBuf),
    SecurityUsage,
    RequestJson,
    McpServe(ScopeSelection, mcp::ResultProfile),
    Output(rangkern_core::presentation::Action, PathBuf),
    OutputUsage,
    GitInfo(PathBuf),
    GitIndex(IndexQuery, Option<PathBuf>),
    GitCount(Option<PathBuf>),
    GitUsage,
    MediaInfo(Option<PathBuf>),
}

enum GenerateAction {
    Analyze,
    Plan,
    Emit,
}

enum ScopeSelection {
    Unscoped,
    Workspace(PathBuf),
    Media(PathBuf),
}

impl ScopeSelection {
    fn open(self) -> Result<mcp::Scope, &'static str> {
        match self {
            Self::Unscoped => Ok(mcp::Scope::Unscoped),
            Self::Workspace(path) => WorkspaceScope::open(&path)
                .map(mcp::Scope::Git)
                .map_err(|_| "MCP workspace scope rejected"),
            Self::Media(path) => MediaScope::open(&path)
                .map(mcp::Scope::Media)
                .map_err(|_| "MCP media scope rejected"),
        }
    }
}

fn parse(mut args: impl Iterator<Item = OsString>) -> Option<Command> {
    let first = args.next()?;
    if first == "generate" {
        return parse_generator(args);
    }
    if first == "mcp" {
        return parse_mcp(args);
    }
    if first == "registry" {
        return Some(Command::Registry(registry_cli::parse(args)));
    }
    // The other invocations take at most four arguments after the command.
    let rest: Vec<_> = args.by_ref().take(5).collect();
    let json_requested = rest.iter().any(|arg| arg == "--json") || args.any(|arg| arg == "--json");
    let flag = |index: usize| rest.get(index).and_then(|arg| arg.to_str());

    match (
        first.to_str()?,
        rest.len(),
        flag(0),
        flag(1),
        flag(2),
        flag(3),
    ) {
        ("--help", 0, _, _, _, _) => Some(Command::Help),
        ("--version", 0, _, _, _, _) => Some(Command::Version),
        ("doctor", 0, _, _, _, _) => Some(Command::Doctor(DoctorFormat::Text)),
        ("doctor", 1, Some("--json"), _, _, _) => Some(Command::Doctor(DoctorFormat::Json)),
        ("capabilities", 0, _, _, _, _) => Some(Command::Capabilities { json: false }),
        ("capabilities", 1, Some("--json"), _, _, _) => Some(Command::Capabilities { json: true }),
        ("describe", 2, Some(id), Some("--json"), _, _) => Some(Command::Describe(id.into())),
        ("describe" | "capabilities", _, _, _, _, _) if json_requested => {
            Some(Command::DescribeError)
        }
        ("run", 2, Some(id), Some("--json"), _, _) => {
            Some(Command::Run(request(id, Arguments::default())))
        }
        ("run", 4, Some(id), Some("--text"), Some(text), Some("--json")) => {
            Some(Command::Run(request(id, Arguments::text(text.into()))))
        }
        ("run", _, _, _, _, _) if json_requested => Some(Command::RunError),
        ("adapters", 3, Some("validate"), Some("--manifest"), _, _) => Some(Command::Adapters {
            path: PathBuf::from(&rest[2]),
            describe: false,
            json: false,
        }),
        (
            "adapters",
            4,
            Some(action @ ("validate" | "describe")),
            Some("--manifest"),
            _,
            Some("--json"),
        ) => Some(Command::Adapters {
            path: PathBuf::from(&rest[2]),
            describe: action == "describe",
            json: true,
        }),
        ("adapters", _, _, _, _, _) if json_requested => Some(Command::AdapterUsage),
        (
            "sdk",
            4,
            Some(action @ ("validate" | "describe")),
            Some("--descriptor"),
            _,
            Some("--json"),
        ) => Some(Command::Sdk {
            path: PathBuf::from(&rest[2]),
            describe: action == "describe",
        }),
        ("sdk", _, _, _, _, _) if json_requested => Some(Command::SdkUsage),
        ("security", 2, Some("status"), Some("--json"), _, _) => Some(Command::SecurityStatus),
        ("security", 4, Some("check"), Some("--manifest"), _, Some("--json")) => {
            Some(Command::SecurityCheck(PathBuf::from(&rest[2])))
        }
        ("security", _, _, _, _, _) if json_requested => Some(Command::SecurityUsage),
        ("request", 1, Some("--json"), _, _, _) => Some(Command::RequestJson),
        ("request", _, _, _, _, _) if json_requested => Some(Command::RunError),
        ("output", 4, Some(action @ ("pack" | "expand")), Some("--input"), _, Some("--json")) => {
            let action = if action == "pack" {
                rangkern_core::presentation::Action::Pack
            } else {
                rangkern_core::presentation::Action::Expand
            };
            Some(Command::Output(action, PathBuf::from(&rest[2])))
        }
        ("output", _, _, _, _, _) if json_requested => Some(Command::OutputUsage),
        ("git", 4, Some("info"), Some("--workspace"), _, Some("--json")) => {
            Some(Command::GitInfo(PathBuf::from(&rest[2])))
        }
        (
            "git",
            _,
            Some(action @ ("index-summary" | "conflicts" | INDEX_COUNT_COMMAND)),
            _,
            _,
            _,
        ) if json_requested => {
            let path =
                (rest.len() == 4 && flag(1) == Some("--workspace") && flag(3) == Some("--json"))
                    .then(|| PathBuf::from(&rest[2]));
            if action == INDEX_COUNT_COMMAND {
                return Some(Command::GitCount(path));
            }
            let query = if action == "index-summary" {
                IndexQuery::Summary
            } else {
                IndexQuery::Conflicts
            };
            Some(Command::GitIndex(query, path))
        }
        ("git", _, _, _, _, _) if json_requested => Some(Command::GitUsage),
        ("media", 4, Some("info"), Some("--file"), _, Some("--json")) => {
            Some(Command::MediaInfo(Some(PathBuf::from(&rest[2]))))
        }
        ("media", _, _, _, _, _) if json_requested => Some(Command::MediaInfo(None)),
        _ => None,
    }
}

fn parse_mcp(mut args: impl Iterator<Item = OsString>) -> Option<Command> {
    if args.next()? != "serve" {
        return None;
    }
    let mut scope = ScopeSelection::Unscoped;
    let mut option = args.next();
    if let Some(flag) = option.as_deref().and_then(|flag| flag.to_str()) {
        match flag {
            "--workspace" => scope = ScopeSelection::Workspace(args.next()?.into()),
            "--media-file" => scope = ScopeSelection::Media(args.next()?.into()),
            "--result-profile" => return parse_mcp_profile(args, scope),
            _ => return None,
        }
        option = args.next();
    }
    match option {
        None => Some(Command::McpServe(scope, mcp::ResultProfile::Standard)),
        Some(flag) if flag == "--result-profile" => parse_mcp_profile(args, scope),
        Some(_) => None,
    }
}

fn parse_mcp_profile(
    mut args: impl Iterator<Item = OsString>,
    scope: ScopeSelection,
) -> Option<Command> {
    if args.next()? == "text-v1" && args.next().is_none() {
        Some(Command::McpServe(scope, mcp::ResultProfile::TextV1))
    } else {
        None
    }
}

fn parse_generator(mut args: impl Iterator<Item = OsString>) -> Option<Command> {
    let usage = || Some(Command::GenerateUsage);
    let action = match args.next().as_deref().and_then(|arg| arg.to_str()) {
        Some("analyze") => GenerateAction::Analyze,
        Some("plan") => GenerateAction::Plan,
        Some("emit") => GenerateAction::Emit,
        Some("verify") => return parse_bundle_verify(args),
        Some("prepare") => return parse_assisted(args, false),
        Some("review") => return parse_assisted(args, true),
        _ => return usage(),
    };
    let input_flag = if matches!(action, GenerateAction::Emit) {
        "--plan"
    } else {
        "--input"
    };
    if !args.next().is_some_and(|arg| arg == input_flag) {
        return usage();
    }
    let Some(input) = args.next() else {
        return usage();
    };
    let mut suffix = args.next();
    let (mut descriptor, mut recipe) = (None, None);
    let selection = match suffix.as_deref().and_then(|flag| flag.to_str()) {
        Some("--descriptor") => Some(&mut descriptor),
        Some("--recipe") if !matches!(action, GenerateAction::Analyze) => Some(&mut recipe),
        _ => None,
    };
    if let Some(selection) = selection {
        let Some(path) = args.next() else {
            return usage();
        };
        *selection = Some(PathBuf::from(path));
        suffix = args.next();
    }
    if !suffix.is_some_and(|arg| arg == "--json") || args.next().is_some() {
        return usage();
    }
    Some(Command::Generate {
        action,
        input: input.into(),
        descriptor,
        recipe,
    })
}

fn parse_bundle_verify(args: impl Iterator<Item = OsString>) -> Option<Command> {
    let rest: Vec<_> = args.take(8).collect();
    let [input_flag, input, plan_flag, plan, tail @ ..] = rest.as_slice() else {
        return Some(Command::GenerateUsage);
    };
    if input_flag != "--input" || plan_flag != "--plan" {
        return Some(Command::GenerateUsage);
    }
    let recipe = match tail {
        [json] if json == "--json" => None,
        [flag, path, json] if flag == "--recipe" && json == "--json" => Some(path.into()),
        _ => return Some(Command::GenerateUsage),
    };
    Some(Command::BundleVerify {
        input: input.into(),
        plan: plan.into(),
        recipe,
    })
}

fn parse_assisted(args: impl Iterator<Item = OsString>, review: bool) -> Option<Command> {
    let rest: Vec<_> = args.take(6).collect();
    Some(match rest.as_slice() {
        [flag, input, json] if !review && flag == "--input" && json == "--json" => {
            Command::AnalysisPrepare(input.into())
        }
        [flag, input, evidence_flag, evidence, json]
            if review && flag == "--input" && evidence_flag == "--evidence" && json == "--json" =>
        {
            Command::AnalysisReview {
                input: input.into(),
                evidence: evidence.into(),
            }
        }
        _ => Command::GenerateUsage,
    })
}

fn request(capability: &str, arguments: Arguments) -> ExecutionRequest {
    ExecutionRequest {
        protocol_version: PROTOCOL_VERSION,
        request_id: None,
        capability: capability.into(),
        arguments,
        limits: Limits::default(),
    }
}

fn write_json(out: &mut impl Write, value: &impl Serialize) -> io::Result<()> {
    serde_json::to_writer(&mut *out, value).map_err(io::Error::other)?;
    out.write_all(b"\n")
}

fn write_catalog_error(out: &mut impl Write, error: ErrorCode) -> io::Result<u8> {
    write_json(
        out,
        &json!({ "protocol_version": PROTOCOL_VERSION, "error": ErrorInfo::from(error) }),
    )?;
    Ok(2)
}

fn write_execution(out: &mut impl Write, response: ExecutionResponse) -> io::Result<u8> {
    write_json(out, &response)?;
    Ok(response.status.exit_code())
}

fn run(command: Command, out: &mut impl Write) -> io::Result<u8> {
    match command {
        Command::Help => out.write_all(HELP.as_bytes())?,
        Command::Version => writeln!(out, "rangkern {}", env!("CARGO_PKG_VERSION"))?,
        Command::Doctor(format) => write_doctor(out, format)?,
        Command::Capabilities { json: false } => {
            for capability in capabilities() {
                writeln!(out, "{}\t{}", capability.id, capability.description)?;
            }
        }
        Command::Capabilities { json: true } => {
            let catalog =
                json!({ "protocol_version": PROTOCOL_VERSION, "capabilities": capabilities() });
            write_json(out, &catalog)?;
        }
        Command::Describe(id) => match describe(&id) {
            Ok(capability) => {
                write_json(
                    out,
                    &json!({ "protocol_version": PROTOCOL_VERSION, "capability": capability }),
                )?;
            }
            Err(error) => return write_catalog_error(out, error),
        },
        Command::DescribeError => return write_catalog_error(out, ErrorCode::InvalidArguments),
        Command::Run(request) => return write_execution(out, dispatch(request)),
        Command::Adapters {
            path,
            describe,
            json,
        } => return inspect_adapter(out, &path, describe, json),
        Command::AdapterUsage => {
            return adapter_error(
                out,
                "invalid_arguments",
                "Invalid adapter inspection arguments.",
                true,
            );
        }
        Command::Sdk { path, describe } => {
            let report = sdk::Report::inspect(sdk::Descriptor::load(&path), describe);
            write_json(out, &report)?;
            return Ok(report.exit_code());
        }
        Command::SdkUsage => {
            let report = sdk::Report::inspect(Err(sdk::Issue::InvalidArguments), false);
            write_json(out, &report)?;
            return Ok(report.exit_code());
        }
        Command::Generate {
            action,
            input,
            descriptor,
            recipe,
        } => {
            let plan = match generator::Plan::load(&input, descriptor.as_deref()) {
                Ok(plan) => plan,
                Err(error) => return generator_error(out, error),
            };
            if let Some(recipe) = recipe {
                let functional = match generator::FunctionalPlan::load(plan, &recipe) {
                    Ok(functional) => functional,
                    Err(error) => return generator_error(out, error),
                };
                return if matches!(action, GenerateAction::Emit) {
                    analysis_output(out, functional.emit())
                } else {
                    analysis_output(out, Ok(functional))
                };
            }
            match action {
                GenerateAction::Analyze => write_json(out, plan.analysis())?,
                GenerateAction::Plan => write_json(out, &plan)?,
                GenerateAction::Emit => match plan.emit() {
                    Ok(bundle) => write_json(out, &bundle)?,
                    Err(error) => return generator_error(out, error),
                },
            }
        }
        Command::Registry(command) => return registry_cli::run(command, out),
        Command::GenerateUsage => return generator_error(out, generator::Issue::InvalidArguments),
        Command::BundleVerify {
            input,
            plan,
            recipe,
        } => {
            return analysis_output(
                out,
                generator::Plan::load(&plan, None)
                    .and_then(|plan| generator::verify_bundle(&input, plan, recipe.as_deref())),
            );
        }
        Command::AnalysisPrepare(input) => return analysis_output(out, generator::prepare(&input)),
        Command::AnalysisReview { input, evidence } => {
            return analysis_output(out, generator::review(&input, &evidence));
        }
        Command::SecurityStatus => write_json(out, &security::status())?,
        Command::SecurityCheck(path) => {
            let inspection = security::inspect(&path);
            write_json(out, &inspection)?;
            return Ok(match inspection.manifest_error {
                None => 0,
                Some(ManifestError::FileUnreadable) => 1,
                Some(_) => 2,
            });
        }
        Command::SecurityUsage => {
            write_json(out, &json!({"error":{"code":"invalid_arguments"}}))?;
            return Ok(2);
        }
        Command::RequestJson => {
            return write_execution(out, bridge::request_json(io::stdin().lock())?);
        }
        Command::McpServe(selection, profile) => {
            let scope = match selection.open() {
                Ok(scope) => scope,
                Err(reason) => {
                    let _ = writeln!(io::stderr().lock(), "rangkern: {reason}");
                    return Ok(2);
                }
            };
            mcp::serve(io::stdin().lock(), out, scope, profile)?;
        }
        Command::Output(action, path) => {
            let issue = match rangkern_core::presentation::transform(action, &path) {
                Ok(bytes) => {
                    out.write_all(&bytes)?;
                    return Ok(0);
                }
                Err(issue) => issue,
            };
            return write_output_error(out, issue);
        }
        Command::OutputUsage => {
            return write_output_error(out, rangkern_core::presentation::Issue::InvalidArguments);
        }
        Command::GitInfo(path) => {
            let result = rangkern_core::git::repository_info(&path);
            write_json(out, &result)?;
            return Ok(result.exit_code());
        }
        Command::GitIndex(query, path) => {
            let result = match path {
                Some(path) => index_info(&path, query),
                None => IndexReport::rejected(query, Problem::InvalidArguments),
            };
            write_json(out, &result)?;
            return Ok(result.exit_code());
        }
        Command::GitCount(path) => {
            let result = match path {
                Some(path) => index_count(&path, IndexCountRequest::empty()),
                None => IndexCountReport::rejected(Problem::InvalidArguments),
            };
            write_json(out, &result)?;
            return Ok(result.exit_code());
        }
        Command::GitUsage => {
            let result = rangkern_core::git::RepositoryInfo::rejected(
                rangkern_core::git::Problem::InvalidArguments,
            );
            write_json(out, &result)?;
            return Ok(result.exit_code());
        }
        Command::MediaInfo(path) => {
            let report = path
                .as_deref()
                .ok_or(media::Problem::InvalidArguments)
                .and_then(MediaScope::open)
                .map(|scope| scope.info())
                .unwrap_or_else(media::Report::rejected);
            write_json(out, &report)?;
            return Ok(report.exit_code());
        }
        Command::RunError => {
            return write_execution(
                out,
                ExecutionResponse::rejected(ErrorCode::InvalidArguments),
            );
        }
    }
    Ok(0)
}

fn generator_error(out: &mut impl Write, error: generator::Issue) -> io::Result<u8> {
    write_json(
        out,
        &json!({"schema_version":1,"error":error,"production_authorized":false}),
    )?;
    Ok(error.exit_code())
}

fn analysis_output(
    out: &mut impl Write,
    report: Result<impl Serialize, generator::Issue>,
) -> io::Result<u8> {
    match report {
        Ok(report) => {
            write_json(out, &report)?;
            Ok(0)
        }
        Err(error) => generator_error(out, error),
    }
}

fn inspect_adapter(
    out: &mut impl Write,
    path: &Path,
    describe: bool,
    json: bool,
) -> io::Result<u8> {
    match Manifest::load(path) {
        Ok(manifest) => {
            let compatibility = manifest.compatibility();
            if json {
                let mut data = json!({
                    "valid": true, "adapter_id": manifest.adapter_id(),
                    "compatible": compatibility.compatible, "compatibility": compatibility,
                    "trusted": false, "authorized": false, "executable": false,
                });
                if describe {
                    data["manifest"] = serde_json::to_value(&manifest).map_err(io::Error::other)?;
                }
                write_json(out, &data)?;
            } else {
                writeln!(
                    out,
                    "Valid adapter manifest: {}\nCompatible: {}\nTrusted: false\nAuthorized: false\nExecutable: false",
                    manifest.adapter_id(),
                    compatibility.compatible
                )?;
            }
            Ok(0)
        }
        Err(error) => {
            let status = adapter_error(out, error, &error.to_string(), json)?;
            Ok(if error == ManifestError::FileUnreadable {
                1
            } else {
                status
            })
        }
    }
}

fn adapter_error(
    out: &mut impl Write,
    code: impl Serialize,
    message: &str,
    json: bool,
) -> io::Result<u8> {
    if json {
        write_json(
            out,
            &json!({
                "valid": false, "compatible": false, "trusted": false, "authorized": false,
                "executable": false, "error": { "code": code, "message": message }
            }),
        )?;
    } else {
        writeln!(io::stderr().lock(), "rangkern: {message}")?;
    }
    Ok(2)
}

fn write_output_error(
    out: &mut impl Write,
    issue: rangkern_core::presentation::Issue,
) -> io::Result<u8> {
    write_json(out, &json!({"error":{"code":issue}}))?;
    Ok(2)
}

fn main() -> ExitCode {
    let Some(command) = parse(env::args_os().skip(1)) else {
        let _ = writeln!(
            io::stderr().lock(),
            "rangkern: invalid arguments. Run 'rangkern --help' for usage."
        );
        return ExitCode::from(2);
    };

    let mcp = matches!(command, Command::McpServe(..));
    let mut stdout = io::stdout().lock();
    match run(command, &mut stdout).and_then(|code| stdout.flush().map(|()| code)) {
        Ok(code) => ExitCode::from(code),
        Err(error) => {
            if mcp {
                let _ = writeln!(
                    io::stderr().lock(),
                    "rangkern: MCP stdio channel closed or failed"
                );
            } else {
                let _ = writeln!(io::stderr().lock(), "rangkern: output failed: {error}");
            }
            ExitCode::FAILURE
        }
    }
}
