//! Read-only Git metadata for an explicitly selected launcher workspace.
pub const REPOSITORY_INFO_CAPABILITY: &str = "git.repository.info";

use std::path::Path;

use serde::Serialize;

mod index;
pub use index::{IndexQuery, IndexReport, index_info};
#[cfg_attr(
    not(any(unix, test)),
    allow(
        dead_code,
        reason = "the generated API is portable and native index execution requires Unix"
    )
)]
mod generated_count {
    include!(concat!(env!("OUT_DIR"), "/registered_git_index_count.rs"));
}
pub use generated_count::{
    BINDING as INDEX_COUNT_BINDING, CAPABILITY as INDEX_COUNT_CAPABILITY,
    CLI_COMMAND as INDEX_COUNT_COMMAND, Count as IndexCount,
    DESCRIPTION as INDEX_COUNT_DESCRIPTION, DRAFT_CAPABILITY as INDEX_COUNT_DRAFT_CAPABILITY,
    MCP_TOOL as INDEX_COUNT_TOOL, Request as IndexCountRequest,
};
pub use index::{IndexCountReport, index_count};

#[cfg(unix)]
mod format;
#[cfg(unix)]
use crate::scoped::{self, AccessError};

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum State {
    Branch,
    Detached,
    Unborn,
    Missing,
    Invalid,
    Unsupported,
    Denied,
}

#[cfg(unix)]
#[derive(Serialize)]
#[serde(rename_all = "snake_case")]
enum Storage {
    Head,
    Loose,
    Packed,
}

#[cfg(not(unix))]
type Storage = ();

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Problem {
    InvalidArguments,
    WorkspaceDenied,
    ScopeUnavailable,
    NotRepository,
    UnsupportedLayout,
    UnsupportedFormat,
    UnsupportedReference,
    SymbolicReferenceChain,
    UnsafeEntry,
    MetadataTooLarge,
    MetadataChanged,
    MetadataUnreadable,
    InvalidHead,
    InvalidReference,
    InvalidObjectId,
    InvalidPackedRefs,
    MissingIndex,
    InvalidIndexHeader,
    InvalidIndexEntry,
    InvalidIndexExtension,
    IndexChecksumMismatch,
    IndexLimitExceeded,
    UnsupportedIndexVersion,
    UnsupportedIndexExtension,
    SplitIndex,
    SparseIndex,
}

#[cfg(unix)]
impl From<AccessError> for Problem {
    fn from(error: AccessError) -> Self {
        match error {
            AccessError::PathDenied => Self::WorkspaceDenied,
            AccessError::UnsafeEntry => Self::UnsafeEntry,
            AccessError::TooLarge => Self::MetadataTooLarge,
            AccessError::Changed => Self::MetadataChanged,
            AccessError::Unreadable => Self::MetadataUnreadable,
        }
    }
}

#[derive(Serialize)]
pub struct RepositoryInfo {
    schema_version: u32,
    capability: &'static str,
    valid: Option<bool>,
    state: State,
    branch: Option<String>,
    head_reference: Option<String>,
    detached: bool,
    unborn: bool,
    object_id: Option<String>,
    reference_storage: Option<Storage>,
    error: Option<Problem>,
}

impl RepositoryInfo {
    fn empty(state: State, valid: Option<bool>) -> Self {
        Self {
            schema_version: 1,
            capability: REPOSITORY_INFO_CAPABILITY,
            valid,
            state,
            branch: None,
            head_reference: None,
            detached: false,
            unborn: false,
            object_id: None,
            reference_storage: None,
            error: None,
        }
    }

    pub fn rejected(error: Problem) -> Self {
        use Problem::*;
        let (state, valid) = match error {
            NotRepository => (State::Missing, Some(false)),
            ScopeUnavailable
            | UnsupportedLayout
            | UnsupportedFormat
            | UnsupportedReference
            | SymbolicReferenceChain => (State::Unsupported, None),
            WorkspaceDenied | UnsafeEntry | MetadataUnreadable | MetadataChanged
            | MetadataTooLarge => (State::Denied, None),
            _ => (State::Invalid, Some(false)),
        };
        Self {
            error: Some(error),
            ..Self::empty(state, valid)
        }
    }

    pub fn exit_code(&self) -> u8 {
        if self.error.is_none() { 0 } else { 2 }
    }
}

pub fn repository_info(workspace: &Path) -> RepositoryInfo {
    #[cfg(unix)]
    {
        scoped::Dir::workspace(workspace)
            .map_err(Problem::from)
            .and_then(|root| inspect(&root))
            .unwrap_or_else(RepositoryInfo::rejected)
    }
    #[cfg(not(unix))]
    {
        let _ = workspace;
        RepositoryInfo::rejected(Problem::ScopeUnavailable)
    }
}

/// A launcher-authorized repository workspace held open for the session.
pub struct WorkspaceScope {
    #[cfg(unix)]
    root: scoped::Dir,
    #[cfg(not(unix))]
    _unavailable: (),
}

impl WorkspaceScope {
    /// Open an absolute workspace and validate its current repository metadata.
    pub fn open(workspace: &Path) -> Result<Self, Problem> {
        if !workspace.is_absolute() {
            return Err(Problem::WorkspaceDenied);
        }
        #[cfg(unix)]
        {
            let root = scoped::Dir::workspace(workspace)?;
            inspect(&root)?;
            Ok(Self { root })
        }
        #[cfg(not(unix))]
        {
            Err(Problem::ScopeUnavailable)
        }
    }

    pub fn repository_info(&self) -> RepositoryInfo {
        #[cfg(unix)]
        {
            inspect(&self.root).unwrap_or_else(RepositoryInfo::rejected)
        }
        #[cfg(not(unix))]
        {
            RepositoryInfo::rejected(Problem::ScopeUnavailable)
        }
    }

    pub fn index_info(&self, query: IndexQuery) -> IndexReport {
        #[cfg(unix)]
        {
            index::inspect(&self.root, query)
        }
        #[cfg(not(unix))]
        {
            IndexReport::rejected(query, Problem::ScopeUnavailable)
        }
    }

    pub fn index_count(&self, request: IndexCountRequest) -> IndexCountReport {
        #[cfg(unix)]
        {
            index::count(&self.root, request)
        }
        #[cfg(not(unix))]
        {
            let _ = request;
            IndexCountReport::rejected(Problem::ScopeUnavailable)
        }
    }
}

#[cfg(unix)]
fn repository_directory(root: &scoped::Dir) -> Result<scoped::Dir, Problem> {
    const MAX_CONFIG: usize = 64 * 1024;
    use Problem::*;
    use scoped::Kind;

    match root.kind(".git")? {
        Some(Kind::Directory) => {}
        Some(Kind::File) => return Err(UnsupportedLayout),
        Some(Kind::Other) => return Err(UnsafeEntry),
        None => {
            // Recognize the shape of a bare repository without opening its metadata.
            if root.kind("HEAD")? == Some(Kind::File)
                && root.kind("objects")? == Some(Kind::Directory)
                && root.kind("refs")? == Some(Kind::Directory)
            {
                return Err(UnsupportedLayout);
            }
            return Err(NotRepository);
        }
    }
    let git = root.directory(".git")?.ok_or(MetadataChanged)?;
    if git.kind("commondir")?.is_some() || git.kind("gitdir")?.is_some() {
        return Err(UnsupportedLayout);
    }
    let config = git.read("config", MAX_CONFIG)?.ok_or(UnsupportedFormat)?;
    format::check_config(&config)?;
    if git.kind("objects")? != Some(Kind::Directory) {
        return Err(NotRepository);
    }
    Ok(git)
}

#[cfg(unix)]
fn inspect(root: &scoped::Dir) -> Result<RepositoryInfo, Problem> {
    const MAX_HEAD: usize = 2048;
    const MAX_PACKED: usize = 1024 * 1024;
    use Problem::*;

    let git = repository_directory(root)?;
    let refs = git.directory("refs")?.ok_or(NotRepository)?;
    let raw_head = git.read("HEAD", MAX_HEAD)?.ok_or(InvalidHead)?;
    let head = format::single_line(&raw_head).ok_or(InvalidHead)?;
    let Some(reference) = head.strip_prefix("ref: ") else {
        if head.starts_with("ref:") {
            return Err(InvalidHead);
        }
        return Ok(RepositoryInfo {
            detached: true,
            object_id: Some(format::object_id(head)?),
            reference_storage: Some(Storage::Head),
            ..RepositoryInfo::empty(State::Detached, Some(true))
        });
    };
    if !format::valid_reference(reference) {
        return Err(InvalidReference);
    }
    let branch = reference
        .strip_prefix("refs/heads/")
        .ok_or(UnsupportedReference)?;
    let loose = refs.read_descendant(reference.strip_prefix("refs/").unwrap(), MAX_HEAD)?;
    let (object_id, storage) = if let Some(bytes) = loose {
        let text = format::single_line(&bytes).ok_or(InvalidObjectId)?;
        if text.starts_with("ref:") {
            return Err(SymbolicReferenceChain);
        }
        (Some(format::object_id(text)?), Some(Storage::Loose))
    } else {
        let packed = match git.read("packed-refs", MAX_PACKED)? {
            Some(bytes) => format::packed_head(&bytes, reference)?,
            None => None,
        };
        let storage = packed.as_ref().map(|_| Storage::Packed);
        (packed, storage)
    };
    let unborn = object_id.is_none();
    let state = if unborn { State::Unborn } else { State::Branch };
    Ok(RepositoryInfo {
        branch: Some(branch.into()),
        head_reference: Some(reference.into()),
        unborn,
        object_id,
        reference_storage: storage,
        ..RepositoryInfo::empty(state, Some(true))
    })
}

#[cfg(test)]
mod generated_count_tests {
    use super::generated_count::{MAX_COUNT, Request, execute};
    use serde_json::json;

    #[test]
    fn generated_request_and_result_validation_reject_outside_the_contract() {
        assert!(Request::validate(None).is_none());
        for value in [json!(null), json!([]), json!({"path":"dummy"})] {
            assert!(Request::validate(Some(&value)).is_none());
        }
        let request = Request::validate(Some(&json!({}))).unwrap();
        assert_eq!(
            execute(request, || Ok::<_, &str>(6), "limit")
                .unwrap()
                .entry_count,
            6
        );
        assert_eq!(
            execute(request, || Ok(MAX_COUNT + 1), "limit"),
            Err("limit")
        );
        assert_eq!(execute(request, || Err("missing"), "limit"), Err("missing"));
    }
}
