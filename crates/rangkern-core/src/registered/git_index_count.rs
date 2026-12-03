// Rangkern reviewed native integration. Regenerate from the registered recipe.
pub const DRAFT_CAPABILITY: &str = "gitnative.index.count";
pub const BINDING: &str = "native-index-v2-records";
pub const CAPABILITY: &str = "git.index.count";
pub const CLI_COMMAND: &str = "index-count";
pub const MCP_TOOL: &str = "rangkern_git_index_count";
pub const DESCRIPTION: &str = "Count Git index records in the launcher-selected workspace.";
const MIN_COUNT: u32 = 0;
pub const MAX_COUNT: u32 = 100000;

#[derive(Clone, Copy)]
pub struct Request(());

impl Request {
    pub const fn empty() -> Self {
        Self(())
    }

    pub fn validate(value: Option<&serde_json::Value>) -> Option<Self> {
        value?.as_object()?.is_empty().then_some(Self::empty())
    }
}

#[derive(Debug, PartialEq, Eq, serde::Serialize)]
pub struct Count {
    pub entry_count: u32,
}

/// The reviewed caller must supply the binding for its launcher-held scope.
pub fn execute<E>(
    _request: Request,
    read_count: impl FnOnce() -> Result<u32, E>,
    limit_error: E,
) -> Result<Count, E> {
    let count = read_count()?;
    if !(MIN_COUNT..=MAX_COUNT).contains(&count) {
        return Err(limit_error);
    }
    Ok(Count {
        entry_count: count,
    })
}
