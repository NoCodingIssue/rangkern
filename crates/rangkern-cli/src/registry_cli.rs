use std::{
    ffi::OsString,
    io::{self, Write},
    path::PathBuf,
};

use rangkern_core::adapter::registry::{self, Catalog, Issue};
use serde_json::{Value, json};

pub(crate) enum Command {
    List {
        query: Option<String>,
        catalog: Option<PathBuf>,
    },
    Describe {
        id: String,
        version: Option<String>,
        catalog: Option<PathBuf>,
    },
    Validate(PathBuf),
    Verify {
        input: PathBuf,
        plan: PathBuf,
        recipe: Option<PathBuf>,
    },
    VerifyArtifact {
        id: String,
        version: String,
        key: String,
        input: PathBuf,
        catalog: Option<PathBuf>,
    },
}

pub(crate) fn parse(args: impl Iterator<Item = OsString>) -> Result<Command, Issue> {
    let args: Vec<_> = args.take(13).collect();
    let [args @ .., json] = args.as_slice() else {
        return Err(Issue::InvalidArguments);
    };
    if json != "--json" {
        return Err(Issue::InvalidArguments);
    }
    let (args, catalog) = match args {
        [args @ .., flag, path] if flag == "--catalog" => (args, Some(path.into())),
        _ => (args, None),
    };
    Ok(match args {
        [op] if op == "list" => Command::List {
            query: None,
            catalog,
        },
        [op, flag, query] if op == "search" && flag == "--query" => Command::List {
            query: Some(token(query)?),
            catalog,
        },
        [op, flag, id, rest @ ..] if op == "describe" && flag == "--id" => {
            let version = match rest {
                [] => None,
                [flag, version] if flag == "--version" => Some(token(version)?),
                _ => return Err(Issue::InvalidArguments),
            };
            Command::Describe {
                id: token(id)?,
                version,
                catalog,
            }
        }
        [op, flag, input] if op == "validate" && flag == "--input" && catalog.is_none() => {
            Command::Validate(input.into())
        }
        [op, flag, input, plan_flag, plan, rest @ ..]
            if op == "verify"
                && flag == "--input"
                && plan_flag == "--plan"
                && catalog.is_none() =>
        {
            let recipe = match rest {
                [] => None,
                [flag, path] if flag == "--recipe" => Some(path.into()),
                _ => return Err(Issue::InvalidArguments),
            };
            Command::Verify {
                input: input.into(),
                plan: plan.into(),
                recipe,
            }
        }
        [
            op,
            id_flag,
            id,
            version_flag,
            version,
            key_flag,
            key,
            input_flag,
            input,
        ] if op == "verify-artifact"
            && id_flag == "--id"
            && version_flag == "--version"
            && key_flag == "--artifact"
            && input_flag == "--input" =>
        {
            Command::VerifyArtifact {
                id: token(id)?,
                version: token(version)?,
                key: token(key)?,
                input: input.into(),
                catalog,
            }
        }
        _ => return Err(Issue::InvalidArguments),
    })
}

fn token(value: &OsString) -> Result<String, Issue> {
    value
        .to_str()
        .map(str::to_owned)
        .ok_or(Issue::InvalidArguments)
}

fn selected(path: Option<PathBuf>) -> Result<Catalog, Issue> {
    match path {
        Some(path) => Catalog::load(&path),
        None => Catalog::bundled(),
    }
}

fn report(command: Command) -> Result<Value, Issue> {
    match command {
        Command::List { query, catalog } => {
            let native = catalog.is_none().then(crate::mcp::native_registry_entries);
            selected(catalog)?.list(
                query.as_deref(),
                native.as_ref().map_or(&[], |entries| entries.as_slice()),
            )
        }
        Command::Describe {
            id,
            version,
            catalog,
        } => {
            let native = catalog.is_none().then(crate::mcp::native_registry_entries);
            selected(catalog)?.describe(
                &id,
                version.as_deref(),
                native.as_ref().map_or(&[], |entries| entries.as_slice()),
            )
        }
        Command::Validate(input) => Ok(Catalog::load(&input)?.validation()),
        Command::Verify {
            input,
            plan,
            recipe,
        } => registry::verify_bundle(&input, &plan, recipe.as_deref()),
        Command::VerifyArtifact {
            id,
            version,
            key,
            input,
            catalog,
        } => selected(catalog)?.verify_artifact(&id, &version, &key, &input),
    }
}

pub(crate) fn run(command: Result<Command, Issue>, out: &mut impl Write) -> io::Result<u8> {
    match command.and_then(report) {
        Ok(value) => {
            crate::write_json(out, &value)?;
            Ok(0)
        }
        Err(issue) => {
            crate::write_json(
                out,
                &json!({"registry_version":1,"error":issue,"production_authorized":false}),
            )?;
            Ok(issue.exit_code())
        }
    }
}
