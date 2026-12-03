//! Index reports share one bounded reader and a byte-only v2 parser.
use std::path::Path;

use serde::Serialize;

use super::{IndexCount, IndexCountRequest, Problem};

#[cfg(unix)]
mod v2;

#[derive(Serialize)]
#[serde(untagged)]
pub enum IndexCountReport {
    Count(IndexCount),
    Rejected { error: Problem },
}

impl IndexCountReport {
    pub fn rejected(error: Problem) -> Self {
        Self::Rejected { error }
    }

    pub fn exit_code(&self) -> u8 {
        match self {
            Self::Count(_) => 0,
            Self::Rejected { .. } => 2,
        }
    }
}

pub fn index_count(workspace: &Path, request: IndexCountRequest) -> IndexCountReport {
    #[cfg(unix)]
    {
        match super::scoped::Dir::workspace(workspace) {
            Ok(root) => count(&root, request),
            Err(error) => IndexCountReport::rejected(error.into()),
        }
    }
    #[cfg(not(unix))]
    {
        let _ = (workspace, request);
        IndexCountReport::rejected(Problem::ScopeUnavailable)
    }
}

#[cfg(unix)]
pub(super) fn count(root: &super::scoped::Dir, request: IndexCountRequest) -> IndexCountReport {
    use super::generated_count;
    const { assert!(generated_count::MAX_COUNT == v2::MAX_ENTRIES) }
    generated_count::execute(
        request,
        || read_index(root).map(|index| index.summary.entries),
        Problem::IndexLimitExceeded,
    )
    .map(IndexCountReport::Count)
    .unwrap_or_else(IndexCountReport::rejected)
}

#[derive(Clone, Copy)]
pub enum IndexQuery {
    Summary,
    Conflicts,
}

impl IndexQuery {
    pub fn capability(self) -> &'static str {
        match self {
            Self::Summary => "git.index.summary",
            Self::Conflicts => "git.index.conflicts",
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "snake_case")]
enum State {
    #[cfg(unix)]
    Ok,
    Missing,
    Invalid,
    Unsupported,
    Denied,
}

#[derive(Serialize)]
pub struct IndexReport {
    schema_version: u32,
    capability: &'static str,
    state: State,
    index_version: Option<u32>,
    checksum_verified: bool,
    counts: Option<Counts>,
    error: Option<Problem>,
}

#[derive(Serialize)]
#[serde(untagged)]
#[cfg(unix)]
enum Counts {
    Summary(v2::Summary),
    Conflicts(v2::Conflicts),
}

#[cfg(not(unix))]
type Counts = ();

impl IndexReport {
    pub fn rejected(query: IndexQuery, error: Problem) -> Self {
        use Problem::*;
        let state = match error {
            MissingIndex | NotRepository => State::Missing,
            ScopeUnavailable
            | UnsupportedLayout
            | UnsupportedFormat
            | UnsupportedIndexVersion
            | UnsupportedIndexExtension
            | SplitIndex
            | SparseIndex => State::Unsupported,
            WorkspaceDenied | UnsafeEntry | MetadataTooLarge | MetadataChanged
            | MetadataUnreadable | IndexLimitExceeded => State::Denied,
            _ => State::Invalid,
        };
        Self {
            schema_version: 1,
            capability: query.capability(),
            state,
            index_version: None,
            checksum_verified: false,
            counts: None,
            error: Some(error),
        }
    }

    pub fn exit_code(&self) -> u8 {
        if self.error.is_none() { 0 } else { 2 }
    }
}

pub fn index_info(workspace: &Path, query: IndexQuery) -> IndexReport {
    #[cfg(unix)]
    {
        match super::scoped::Dir::workspace(workspace) {
            Ok(root) => inspect(&root, query),
            Err(error) => IndexReport::rejected(query, error.into()),
        }
    }
    #[cfg(not(unix))]
    {
        let _ = workspace;
        IndexReport::rejected(query, Problem::ScopeUnavailable)
    }
}

#[cfg(unix)]
fn read_index(root: &super::scoped::Dir) -> Result<v2::Tallies, Problem> {
    use super::{repository_directory, scoped::Kind};

    let git = repository_directory(root)?;
    if git.kind("HEAD")? != Some(Kind::File) || git.kind("refs")? != Some(Kind::Directory) {
        return Err(Problem::NotRepository);
    }
    let bytes = git
        .read("index", v2::MAX_INDEX)?
        .ok_or(Problem::MissingIndex)?;
    v2::parse(&bytes)
}

#[cfg(unix)]
pub(super) fn inspect(root: &super::scoped::Dir, query: IndexQuery) -> IndexReport {
    match read_index(root) {
        Ok(tallies) => IndexReport {
            schema_version: 1,
            capability: query.capability(),
            state: State::Ok,
            index_version: Some(2),
            checksum_verified: true,
            counts: Some(match query {
                IndexQuery::Summary => Counts::Summary(tallies.summary),
                IndexQuery::Conflicts => Counts::Conflicts(tallies.conflicts),
            }),
            error: None,
        },
        Err(error) => IndexReport::rejected(query, error),
    }
}
