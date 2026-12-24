pub const HISTORY_FILE: &str = "history.sqlite";
pub const HISTORY_ID_PREFIX: &str = "h";
pub const HISTORY_BUSY_MS: u64 = 250;
pub const HISTORY_PREVIEW_CHARS: usize = 100;
pub const HISTORY_COMPRESSION_LEVEL: u8 = 3;
pub const HISTORY_INFLATE_LIMIT: usize = 16 * 1024 * 1024;
pub const HISTORY_DAMAGED: &str = "Cannot decompress the saved session.";
pub const HISTORY_LOCATION_ERROR: &str = "History needs an absolute directory. Set LOCALAPPDATA on Windows, HOME on macOS, or XDG_STATE_HOME or HOME on Linux.";
pub const HISTORY_INVALID: &str = "Expected a completed session and a separate history ID.";
pub const HISTORY_CONFLICT: &str = "This history ID already belongs to another completion.";
pub const HISTORY_MISSING: &str = "No retained completion with that history ID.";
pub const HISTORY_CURSOR_ERROR: &str = "Pass the cursor from the preceding history page.";
pub const HISTORY_SINCE: &str = "Earliest close time, inclusive (UTC Unix seconds)";
pub const HISTORY_BEFORE: &str = "Upper bound on close time, exclusive (UTC Unix seconds)";
pub const HISTORY_SEARCH: &str = "Case-sensitive literal text in the completed session";
pub const HISTORY_LIST: &str = "Retained completions, newest first. Times are UTC Unix seconds.";
pub const HISTORY_NEXT: &str = "Next page with the same filters and --cursor {0}";
pub const HISTORY_REMOVED: &str = "Deleted {0}";
pub const HISTORY_SUMMARY: &str = "Retained completions matching the filters = {0}";
pub const HISTORY_STORAGE: &str =
    "Compressed records = {0}. Snapshot bytes = {1} original, {2} stored ({3}% saved).";
pub const HISTORY_METADATA: &str =
    "{0}  {1}  {2}  closed={3}  expires={4}  client={5}  project={6}  milestone={7}";
pub const HISTORY_PROVENANCE: &str = "Concluded session from local owner history. Labels, claims and references were supplied by the caller. This record cannot resume work or establish evidence for a new decision.";
