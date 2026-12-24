pub const LIVE_HANDLE: &str = "Exact live handle from start. Keep it only in this conversation and its handoff. If lost, ask the owner to recover it with ls.";
pub const HISTORY_DAYS_HELP: &str =
    "Save completed sessions in local history for 7 days. Zero disables new saves.";
pub const OPEN_ONLY_HELP: &str = "List only open sessions.";
pub const LIMIT_HELP: &str = "Maximum number of sessions on this page, capped at 50.";
pub const OFFSET_HELP: &str = "Skip this many sessions from the start of the current list.";
pub const BAD_HISTORY_DAYS: &str = "choose 0 or 7 days";
pub const SESSION_FIELD: &str = "session";
pub const RUN_LABEL: &str = "run-{0}-{1}";
pub const RUN_LABEL_NUMBERS: (u16, u16) = (100, 900);
pub const RUN_LABEL_WORDS: [&str; 32] = [
    "alder", "amber", "aspen", "basil", "birch", "brook", "cedar", "clove", "coral", "cove",
    "dune", "elm", "fern", "flint", "grove", "hazel", "heath", "iris", "juniper", "kelp", "larch",
    "maple", "marsh", "moss", "oak", "olive", "pine", "reed", "sage", "spruce", "thyme", "willow",
];
