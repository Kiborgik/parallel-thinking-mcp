mod challenges;
mod history;
mod live;
mod presentation;
pub use challenges::*;
pub use history::*;
pub use live::*;
pub use presentation::*;

use crate::model::Outcome;
use serde::{Deserialize, Serialize};

use crate::input::OpKind;
use crate::model::{IdKind, Kind, NodeKind, Rating, Ruling, wire};
use crate::variants::all_variants;

pub const SERVER_NAME: &str = "parallel-thinking";
pub const CLI_ABOUT: &str = "Structured parallel reasoning for models: MCP server and CLI";
pub const DEFAULT_ADDR: &str = "127.0.0.1:9878";
pub const LOOPBACK_NAMES: [&str; 3] = ["localhost", "127.0.0.1", "::1"];
pub const MAX_SESSIONS: usize = 128;
pub const MAX_NODES: usize = 256;
pub const ACTIVE_TTL_SECS: u64 = 1800;
pub const CONCLUDED_TTL_SECS: u64 = 1800;
pub const SWEEP_SECS: u64 = 30;
pub const MCP_PATH: &str = "/mcp";
pub const HEALTH_PATH: &str = "/healthz";
pub const SESSIONS_PATH: &str = "/sessions";
pub const SESSION_ROUTE: &str = "/sessions/{id}";
pub const HEALTHY: &str = "ok\n";
pub const FORBIDDEN: &str = "forbidden\n";
pub const LISTENING: &str = "{0} listening at http://{1}{2}";
pub const BAD_SERVE_ARGS: &str =
    "Use a loopback address, positive limits and --history-days 0 or 7.";
pub const BAD_SESSION_ID: &str = "Use the exact live handle from start or the active handoff.";
pub const PAGE_DEFAULT: usize = 10;
pub const PAGE_MAX: usize = 50;
pub const HISTORY_DAYS: u32 = 7;
pub const PAGE_INFO: &str = "open {0} · next offset {1}";
pub const PAGE_LAST: &str = "open {0}";
pub const INVALID_PROMOTION: &str =
    "Promote a verification to decision or debug with at least two named branches in one batch.";
pub const INVALID_VERSUS: &str = "{0} has no top tie between {1} and {2}. Eligible pairs at this step: {3}. Use versus only after scoring.";
pub const EMPTY_LIST: &str = "none";
pub const PAIR: &str = "{0} {1}/{2}";
pub const INVALID_ANSWER: &str =
    "Use an open question ID. Open IDs: {0}. Omit answer_to for unrelated work.";
pub const WRONG_ANSWER: &str = "{0} targets {1}. {2}";
pub const COMPARISON_BRANCH: &str =
    "Set branch to the chosen alternative and over to a different rival.";
pub const COMPARISON_PROOF: &str =
    "Ground this note with refs and basis or valid depends_on evidence.";
pub const INVALID_CLAIM: &str = "For a rival give a prediction, conflicting observation and fact or behavior claim_type. Renew refs and basis when changing the claim.";
pub const COMPARISON_SUMMARY: &str = "points {0}";
pub const VERDICT_SELECTION: &str = "Use chosen only for a decision pick, parts for a merge, framing for a reframe and causes for debug.";
pub const GAP_EXCLUSION: &str = "Supply a current checked rival exclusion.";
pub const GAP_NO_CAUSE: &str = "All proposed causes were ruled out.";
pub const GAP_NO_ANSWER: &str = "No recommendation pending the listed checks or questions.";
pub const METRIC_HEADER: &str = "completion metrics";
pub const DAY_SECONDS: u64 = 86400;
pub const GAP_PROMOTION: &str = "Use promote for live alternatives, then evaluate the branches.";
pub const GAP_CAUSE: &str =
    "Account for {0} with a discriminating run or current exclusion. Name all supported causes.";
pub const GAP_SUPPORT: &str = "Supply current evidence for {0}.";
pub const GAP_CRITICAL: &str = "Resolve critical checks {0}.";
pub const GAP_INVALID: &str = "Reassess claims resting on invalid premises.";
pub const GAP_INCONCLUSIVE: &str =
    "Close inconclusively without a winner and name a missing check or owner question.";
pub const GAP_UNANSWERED: &str = "Address material challenge {0}.";
pub const GAP_DECISION: &str = "Address the strongest remaining alternative.";
pub const ARCHIVE_DISABLED: &str = "history disabled";
pub const ARCHIVE_SAVED: &str = "saved to owner history";
pub const ARCHIVE_FAILED: &str = "history save failed; live result retained for retry";
type OutcomeRule = (Outcome, fn(bool, bool) -> bool);
pub const OUTCOMES: [OutcomeRule; 3] = [
    (Outcome::Inconclusive, |unsettled, _| unsettled),
    (Outcome::Provisional, |_, gaps| gaps),
    (Outcome::Resolved, |_, _| true),
];
pub fn outcome(inconclusive: bool, has_gaps: bool) -> Outcome {
    OUTCOMES
        .iter()
        .find(|(_, matches)| matches(inconclusive, has_gaps))
        .expect("outcome table is exhaustive")
        .0
}
pub const MAX_BRANCHES: usize = 4;
pub const BRANCH_IDS: [&str; MAX_BRANCHES] = ["A", "B", "C", "D"];
pub const TRUNK_PREFIX: &str = "n";
pub const CRITERION_PREFIX: &str = "c";
pub const LENS_PREFIX: &str = "l";
pub const LINK_PREFIX: &str = "k";
pub const SCORE_PREFIX: &str = "s";
pub const WALK_PREFIX: &str = "w";
pub const SECOND_ANSWER_CONFIDENCE: f64 = 0.7;
pub const LOPSIDED_SHARE: f64 = 0.75;
pub const LOPSIDED_MIN_NODES: usize = 4;
pub const NODE_BUDGET: usize = 48;
pub const WRITE_REPLY_BUDGET: usize = 300;
pub const COMPARE_BUDGET_BASE: usize = 1088;
pub const COMPARE_BUDGET_PER_CRITERION: usize = 80;
pub const BRIEF_BUDGET_BASE: usize = 300;
pub const BRIEF_BUDGET_PER_BRANCH: usize = 90;
pub const BRIEF_BUDGET_PER_NAME: usize = 10;
pub const NODE_LINE_BUDGET: usize = 160;
pub const LABEL_WIDTH: usize = 28;
pub const PROBLEM_WIDTH: usize = 60;
pub const SESSION_ID_ALPHABET: &[u8] = b"0123456789abcdef";
pub const SESSION_ID_LEN: usize = 32;
pub fn is_session_id(id: &str) -> bool {
    id.len() == SESSION_ID_LEN && id.bytes().all(|b| SESSION_ID_ALPHABET.contains(&b))
}
pub const ROW_RULING: &str = "ruling";
pub const ROW_FIELD: &str = "row";
pub const CAUSE_FIELD: &str = "cause";
pub const CAUSE_ONLY_RULINGS: [Ruling; 2] = [Ruling::Reject, Ruling::Keep];
pub const BASIS_FIELD: &str = "basis";
pub const REFS_FIELD: &str = "refs";
pub const HINT_BASIS_REFS: &str = "the refs the basis describes (a derived claim may name its nodes in depends_on instead), or drop the basis";
pub const KIND_FIELD: &str = "kind";
pub const HINT_RIVAL_REFS: &str =
    "the ref of the checked fact that rules the rival out; a rival without one gets a branch";

all_variants! {
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum Requirement {
        Criteria,
        Branches,
        BranchesArgued,
        CriteriaScored,
        TiesBroken,
        Lenses,
        LensesWalked,
        Hypotheses,
        HypothesesChecked,
        Rows,
        RowsComplete,
    }
}

pub struct RequirementRule {
    pub requirement: Requirement,
    pub label: &'static str,
    pub minimum: bool,
    pub next: &'static str,
}

pub const REQUIREMENTS: [RequirementRule; 11] = [
    RequirementRule {
        requirement: Requirement::Criteria,
        label: "criteria",
        minimum: true,
        next: "set at least one criterion",
    },
    RequirementRule {
        requirement: Requirement::Branches,
        label: "branches",
        minimum: true,
        next: "declare branch {0}",
    },
    RequirementRule {
        requirement: Requirement::BranchesArgued,
        label: "argued",
        minimum: false,
        next: "argue branch {0}",
    },
    RequirementRule {
        requirement: Requirement::CriteriaScored,
        label: "scored",
        minimum: false,
        next: "score branch {0} on {1}",
    },
    RequirementRule {
        requirement: Requirement::TiesBroken,
        label: "ties",
        minimum: false,
        next: "break the tie on {0}: versus {1} over {2}, or even",
    },
    RequirementRule {
        requirement: Requirement::Lenses,
        label: "lenses",
        minimum: true,
        next: "set at least one lens",
    },
    RequirementRule {
        requirement: Requirement::LensesWalked,
        label: "walked",
        minimum: false,
        next: "walk lens {0}",
    },
    RequirementRule {
        requirement: Requirement::Hypotheses,
        label: "hypotheses",
        minimum: true,
        next: "add a hypothesis",
    },
    RequirementRule {
        requirement: Requirement::HypothesesChecked,
        label: "predictions",
        minimum: false,
        next: "link an assumption with a check to {0}: from the assumption, relation supports",
    },
    RequirementRule {
        requirement: Requirement::Rows,
        label: "rows",
        minimum: true,
        next: "add the first row",
    },
    RequirementRule {
        requirement: Requirement::RowsComplete,
        label: "complete",
        minimum: false,
        next: "complete row {0}: {1}",
    },
];

pub struct KindRule {
    pub kind: Kind,
    pub requires: &'static [Requirement],
    pub trunk_is_line: bool,
    pub seed_hypotheses: bool,
    pub second_answer: bool,
    pub branch_nudges: bool,
    pub branch_lenses: bool,
    pub verdict: bool,
    pub conclude: &'static str,
    pub names_cause: bool,
    pub playbook: &'static str,
}

pub const KINDS: [KindRule; 5] = [
    KindRule {
        kind: Kind::Verify,
        requires: &[],
        trunk_is_line: true,
        seed_hypotheses: false,
        second_answer: true,
        branch_nudges: false,
        branch_lenses: false,
        verdict: false,
        conclude: "record a checked exclusion or promote live options",
        names_cause: false,
        playbook: "Name the strongest rival. In one rival node give text, prediction, conflicting observation, claim_type fact or behavior, refs and basis. Behavior needs a run. If both options survive, promote to decision or debug and name both branches in one add.",
    },
    KindRule {
        kind: Kind::Decision,
        requires: &[
            Requirement::Criteria,
            Requirement::Branches,
            Requirement::BranchesArgued,
            Requirement::CriteriaScored,
            Requirement::TiesBroken,
            Requirement::LensesWalked,
        ],
        trunk_is_line: false,
        seed_hypotheses: false,
        second_answer: true,
        branch_nudges: true,
        branch_lenses: true,
        verdict: true,
        conclude: "ready; conclude with verdict, a reason for {0}, a trap per branch not kept, and flip",
        names_cause: false,
        playbook: "Set criteria before arguing, including one each rival can win. Give each option a branch, a hypothesis and grounded evidence. Check critical assumptions or leave them open. Score every branch on every criterion. Use versus only for each pair tied at the top of one criterion. Compare the strongest rivals, including equal runners-up. Pick, merge or reframe with reasons, rejected traps and a reversal condition.",
    },
    KindRule {
        kind: Kind::Debug,
        requires: &[
            Requirement::Hypotheses,
            Requirement::HypothesesChecked,
            Requirement::LensesWalked,
        ],
        trunk_is_line: false,
        seed_hypotheses: true,
        second_answer: false,
        branch_nudges: false,
        branch_lenses: false,
        verdict: false,
        conclude: "ready; conclude with causes (standing hypothesis ids) and a summary",
        names_cause: true,
        playbook: "1 One hypothesis node per candidate cause. 2 For each, add an assumption that states its prediction, with check saying how to falsify it, and link it: from the assumption, relation supports (depends_on works when the assumption comes first). 3 Run the checks and record each result as a check with its ref and basis; a falsified check flags what rests on it. 4 Branch only when a hypothesis needs its own line of work. 5 Conclude naming the causes (standing hypothesis ids), their evidence and the remaining check-items.",
    },
    KindRule {
        kind: Kind::Findings,
        requires: &[Requirement::Rows, Requirement::RowsComplete],
        trunk_is_line: false,
        seed_hypotheses: false,
        second_answer: false,
        branch_nudges: false,
        branch_lenses: false,
        verdict: false,
        conclude: "",
        names_cause: false,
        playbook: "One row node per finding or returned item: cause, red and what it measures, interfaces to seed, lane (disjoint files), order or collisions. Agent-reported changes also get keep, revert or change. Rule the whole set, then conclude.",
    },
    KindRule {
        kind: Kind::Review,
        requires: &[
            Requirement::Lenses,
            Requirement::LensesWalked,
            Requirement::RowsComplete,
        ],
        trunk_is_line: false,
        seed_hypotheses: false,
        second_answer: false,
        branch_nudges: false,
        branch_lenses: false,
        verdict: false,
        conclude: "",
        names_cause: false,
        playbook: "Set lenses and cite a walk for each. Record any findings as complete, grounded rows. A clean review needs no rows.",
    },
];

all_variants! {
    #[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
    #[serde(rename_all = "snake_case")]
    pub enum NudgeCode {
        SecondAnswer,
        FalsifiedDependency,
        ConfidenceWithoutEvidence,
        Lopsided,
        NoCounterEvidence,
        AllStrong,
        RunTheLeader,
        CriticalOpen,
        Budget,
    }
}

pub const RATING_POINTS: [(Rating, usize); 3] =
    [(Rating::Strong, 2), (Rating::Mixed, 1), (Rating::Weak, 0)];

all_variants! {
    #[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
    #[serde(rename_all = "snake_case")]
    pub enum RefusalCode {
        Empty,
        UnknownSession,
        Concluded,
        UnknownRef,
        BranchLimit,
        NodeLimit,
        SessionLimit,
        BadConfidence,
        NotAssumption,
        NotReady,
        VerdictIncomplete,
        KeyLooksLikeId,
        KeyReused,
        BadItem,
        Missing,
        NameTaken,
        AssumptionRefs,
        Entropy,
        ArchiveDelete,
        Unresolved,
        BadParameters,
    }
}

pub struct RefusalRule {
    pub code: RefusalCode,
    pub template: &'static str,
}

pub const REFUSALS: [RefusalRule; 21] = [
    RefusalRule {
        code: RefusalCode::Unresolved,
        template: "Session stays open. Address the gaps and retry. Omit require_resolved only for a deliberate uncertain close.\n{0}",
    },
    RefusalRule {
        code: RefusalCode::BadParameters,
        template: "Check {0}: {1}",
    },
    RefusalRule {
        code: RefusalCode::Entropy,
        template: "Cannot issue an unpredictable session handle. Retry start.",
    },
    RefusalRule {
        code: RefusalCode::ArchiveDelete,
        template: "Stored copy could not be removed. Retry drop after restoring history access.",
    },
    RefusalRule {
        code: RefusalCode::AssumptionRefs,
        template: "Record evidence for {0} with check (node, result, ref, basis).",
    },
    RefusalRule {
        code: RefusalCode::NameTaken,
        template: "{0} already names {1}; refer to it, or pick another name",
    },
    RefusalRule {
        code: RefusalCode::Missing,
        template: "{0} is missing; send {1}",
    },
    RefusalRule {
        code: RefusalCode::KeyLooksLikeId,
        template: "key {0} is shaped like an id; use a word key such as \"slow-disk\"",
    },
    RefusalRule {
        code: RefusalCode::KeyReused,
        template: "key {0} is already used by {1}; use a new key",
    },
    RefusalRule {
        code: RefusalCode::BadItem,
        template: "this item does not fit the add schema: {0}",
    },
    RefusalRule {
        code: RefusalCode::Empty,
        template: "{0} is empty; send it with text",
    },
    RefusalRule {
        code: RefusalCode::UnknownSession,
        template: "No matching live session. Use the exact handle from start or the current handoff. Expiry is {1} min idle or {2} min after conclusion.",
    },
    RefusalRule {
        code: RefusalCode::Concluded,
        template: "Session already concluded. Read it with show or start a new session to continue.",
    },
    RefusalRule {
        code: RefusalCode::UnknownRef,
        template: "{0} is not a {1} here; {2}",
    },
    RefusalRule {
        code: RefusalCode::BranchLimit,
        template: "{0} branches is the limit; argue the new answer inside the closest branch",
    },
    RefusalRule {
        code: RefusalCode::NodeLimit,
        template: "This request would exceed the node limit of {0}. Send fewer nodes or start a separate session. At the limit, conclude to retain gaps as check-items.",
    },
    RefusalRule {
        code: RefusalCode::SessionLimit,
        template: "Open session limit reached ({0}). Conclude or drop an open session before starting another.",
    },
    RefusalRule {
        code: RefusalCode::BadConfidence,
        template: "confidence {0} is outside 0 to 1; send a value from 0 to 1",
    },
    RefusalRule {
        code: RefusalCode::NotAssumption,
        template: "{0} is not an assumption; checks apply to assumptions, so add the claim as an assumption node and check that",
    },
    RefusalRule {
        code: RefusalCode::NotReady,
        template: "not ready to conclude: {0}; one add call can cover it",
    },
    RefusalRule {
        code: RefusalCode::VerdictIncomplete,
        template: "the verdict still needs: {0}",
    },
];

pub const READY: &str = "ready to conclude";
pub const READY_WITH_CRITICAL: &str = "check {0} or keep it as a check-item; {1}";
pub const CONCLUDED: &str = "concluded";
pub const NEXT: &str = "next: {0}";
pub const UNVERIFIED: &str = "{0} unverified";
pub const UNVERIFIED_CRITICAL: &str = "{0} unverified ({1} critical)";
pub const RULED_OUT: &str =
    "every hypothesis is ruled out: add another, or conclude naming what is still unknown";
pub const ORDER_NOTE: &str = "{0} follows {1}, not {2}";
pub const MORE: &str = "({0} more)";
pub const REPLAYED: &str = "{0} replayed";
pub const KEPT_FOR: &str = "live for {0} min after conclusion; resume with the exact handle";
pub const EXPIRES_IN: &str = "expires in {0}m";
pub const CREATED_MARK: &str = "+";
pub const QUESTION_MARK: &str = "? ";
pub const RANGE: &str = "–";
pub const SEPARATOR: &str = " · ";
pub const LIST_SEPARATOR: &str = "; ";
pub const ID_SEPARATOR: &str = ", ";
pub const FIELD_UNUSED: &str =
    "{0} is not used by op {1}; remove it, or send it with an op that uses it";
pub const FIELD_KIND: &str = "{0} applies only to {1} nodes. Remove it or use that kind.";
pub const FIELD_UNKNOWN: &str = "{0} is not a field; op {1} takes {2}";
pub const FIELD_ALIASES: [&str; 1] = ["dependsOn"];
const KIND_FIELDS: [(&str, NodeKind); 7] = [
    ("over", NodeKind::Note),
    ("prediction", NodeKind::Rival),
    ("observation", NodeKind::Rival),
    ("claim_type", NodeKind::Rival),
    ("critical", NodeKind::Assumption),
    ("check", NodeKind::Assumption),
    (ROW_FIELD, NodeKind::Row),
];
pub const LINE_JOIN: &str = " / ";
pub const ITEM_FIELDS: [&str; 2] = ["op", "key"];
pub const HINT_TEXT: &str = "it as text";
pub const HINT_REFERENCE: &str = "an id from a reply or a key sent earlier";
pub const HINT_CONFIDENCE: &str = "a value from 0 to 1";
pub const HINT_ONE_OF: &str = "one of: {0}";
pub const HINT_REVISION: &str = "at least one of them";

pub struct OpFields {
    pub op: OpKind,
    pub required: &'static [&'static str],
    pub optional: &'static [&'static str],
}

impl OpFields {
    pub fn takes(&self) -> impl Iterator<Item = &'static str> {
        self.required.iter().chain(self.optional).copied()
    }
}

pub const OP_FIELDS: [OpFields; 12] = [
    OpFields {
        op: OpKind::Promote,
        required: &["target_kind"],
        optional: &["answer_to"],
    },
    OpFields {
        op: OpKind::Branch,
        required: &["label", "hypothesis"],
        optional: &["from", "answer_to"],
    },
    OpFields {
        op: OpKind::Node,
        required: &["kind", "text"],
        optional: &[
            "over",
            "claim_type",
            "prediction",
            "observation",
            "answer_to",
            "branch",
            "confidence",
            "refs",
            "basis",
            "depends_on",
            "critical",
            "check",
            "row",
            "after",
            "supports",
            "contradicts",
        ],
    },
    OpFields {
        op: OpKind::Link,
        required: &["from", "to", "relation"],
        optional: &["answer_to"],
    },
    OpFields {
        op: OpKind::Check,
        required: &["node", "result", "ref", "basis"],
        optional: &["answer_to"],
    },
    OpFields {
        op: OpKind::Score,
        required: &["criterion", "branch", "rating", "reason"],
        optional: &["answer_to"],
    },
    OpFields {
        op: OpKind::Walk,
        required: &["lens", "note"],
        optional: &["branch", "refs"],
    },
    OpFields {
        op: OpKind::Revise,
        required: &["node"],
        optional: &[
            "text",
            "row",
            "refs",
            "basis",
            "prediction",
            "observation",
            "claim_type",
            "answer_to",
        ],
    },
    OpFields {
        op: OpKind::Criterion,
        required: &["text"],
        optional: &["answer_to"],
    },
    OpFields {
        op: OpKind::Lens,
        required: &["text"],
        optional: &["answer_to"],
    },
    OpFields {
        op: OpKind::Confidence,
        required: &["branch", "confidence"],
        optional: &["answer_to"],
    },
    OpFields {
        op: OpKind::Versus,
        required: &["criterion", "branch", "over", "reason"],
        optional: &["even", "answer_to"],
    },
];

pub fn op_fields(op: OpKind) -> &'static OpFields {
    row(&OP_FIELDS, op, |fields| fields.op)
}

pub fn field_owner(name: &str) -> Option<NodeKind> {
    KIND_FIELDS
        .iter()
        .find(|(field, _)| *field == name)
        .map(|(_, kind)| *kind)
}

pub fn op_description() -> String {
    OP_FIELDS
        .iter()
        .map(|fields| {
            let optional = fields
                .optional
                .iter()
                .map(|field| match field_owner(field) {
                    Some(kind) => format!("{field}? ({})", wire(&kind)),
                    None => format!("{field}?"),
                });
            let names: Vec<String> = fields
                .required
                .iter()
                .map(|field| (*field).to_string())
                .chain(optional)
                .collect();
            format!("{}: {}", wire(&fields.op), names.join(", "))
        })
        .collect::<Vec<_>>()
        .join(" | ")
}
pub const LIST_CAP: usize = 6;
pub const BUDGET_SHARE: f64 = 0.75;
pub const START_LABELS: [&str; 3] = ["criterion {0}", "lens {0}", "alternative {0}"];
pub const KEY_IN_LIST: &str = "an earlier item in this list";
pub const RESERVED_ID: &str = "a reserved ID";
pub const PREFLIGHT_OK: &str = "Preflight passed (batch size {0}). Nothing applied. Resend without preflight to commit against current state.";
pub const REVISE_FIELDS: &str = "text, row, refs or basis";
pub const REFERABLE_PREFIXES: [&str; 3] = [TRUNK_PREFIX, CRITERION_PREFIX, LENS_PREFIX];

pub mod label {
    pub const LINKS: &str = "links";
    pub const NODES: &str = "nodes";
    pub const CONFIDENCE: &str = "confidence";
    pub const CRITERIA: &str = "criteria";
    pub const LENSES: &str = "lenses";
    pub const PROBLEM: &str = "problem";
    pub const TRUNK: &str = "trunk";
    pub const WALKS: &str = "walks";
    pub const SCORES: &str = "scores";
    pub const RESTS_ON: &str = "rests on";
    pub const CHECK: &str = "check";
    pub const REFS: &str = "refs";
    pub const REFS_BY_BASIS: &str = "refs ran/read/derived";
    pub const NOT_RUN: &str = "not run";
    pub const RIVALS: &str = "rivals ruled out";
    pub const CRITICAL: &str = "critical";
    pub const FLAGGED: &str = "resting on a falsified assumption";
    pub const WAS: &str = "was";
    pub const FROM: &str = "from";
    pub const OPEN: &str = "open assumptions";
    pub const RECORD: &str = "record";
    pub const SUMMARY: &str = "summary";
    pub const VERDICT: &str = "verdict";
    pub const REASONS: &str = "reasons";
    pub const REJECTED: &str = "rejected";
    pub const TRAP: &str = "trap";
    pub const FLIP: &str = "flip";
    pub const CHECK_ITEMS: &str = "check-items";
    pub const OWNER_QUESTIONS: &str = "owner questions";
    pub const NOTES: &str = "notes";
    pub const IDLE: &str = "idle";
    pub const ON: &str = "on";
    pub const STANDING: &str = "standing";
    pub const RULED_OUT: &str = "ruled out";
    pub const BRANCHES: &str = "branches";
    pub const GRID: &str = "grid";
    pub const CAUSE: &str = "cause";
    pub const VERSUS: &str = "versus";
    pub const TIES: &str = "open ties";
    pub const KINDS: &str = "sessions by initial intent";
    pub const QUESTIONS: &str = "questions";
    pub const REFUSALS: &str = "refusals";
}
pub const UPDATED: &str = "updated {0}";
pub const ITEM_PREFIX: &str = "{0} (nothing in this list was applied): ";
pub const ITEM_LABEL: &str = "item {0}";
pub const STARTED: &str = "session {0} ({1})";
pub const DROPPED: &str = "dropped {0}";
pub const NO_SESSIONS: &str = "no open sessions";
pub const AFTER_ARGUING: &str = "added after arguing";
pub const PROMPT_TEXT: &str =
    "Use parallel-thinking: start a {0} session for the question in this conversation.";

pub const VERDICT_KIND: &str = "verdict (pick, merge or reframe)";
pub const VERDICT_CHOSEN: &str = "chosen branch";
pub const VERDICT_PARTS: &str = "parts from at least two branches";
pub const VERDICT_FRAMING: &str = "framing";
pub const VERDICT_REASON: &str = "reason for {0}";
pub const VERDICT_TRAP: &str = "trap for branch {0}";
pub const VERDICT_FLIP: &str = "flip (what would make a rejected branch win)";
pub const VERDICT_UNKNOWN: &str = "a {1} in place of {0}";
pub const VERDICT_CAUSE: &str = "causes (the standing hypothesis ids behind it)";
pub const VERDICT_NOT_CAUSE: &str = "a standing hypothesis in place of {0}";
pub const VERSUS_SAME: &str = "versus needs two different branches; {0} is on both sides";
pub const FIELD_HOME: &str = "{0} goes inside row, as row.{0}, on a row node";
pub const VERSUS_WON: &str = "{0}: {1} over {2}";
pub const VERSUS_EVEN: &str = "{0}: {1} even with {2}";
pub const TIE_ENTRY: &str = "{0}: {1}";
pub const CONTRADICTED_BY: &str = "contradicted by {0}";
pub const VERSUS_PREFIX: &str = "v";
pub const STATS_PATH: &str = "/stats";
pub const STATS_KIND: &str = "{0}: started {1}, concluded {2}";
pub const STATS_NUDGE: &str = "{0}: asked {1}, answered {2}, superseded {3}, open {4}";
pub const STATS_COUNT: &str = "{0}: {1}";
pub const STATS_VERSUS: &str = "versus: winner {0}, even {1}";

pub mod schema {
    pub const PREFLIGHT: &str = "Validate this batch without applying it. Resend without preflight to write. No IDs or keys are reserved.";
    pub const REQUIRE_RESOLVED: &str = "Close only if resolved. Otherwise keep the session editable and report gaps. Omit for provisional or inconclusive closure.";
    pub const RIVAL_ONLY: &str =
        "Only on a rival node or its revision. Prediction and observation must conflict.";
    pub const ANSWER_TO: &str =
        "Optional open question ID. Match its subject and response. Omit for unrelated items.";
    pub const ROW: &str = "Only for row nodes. Put agent_change and ruling inside row.";
    pub const HYPOTHESIS: &str = "One line: why this answer could be right.";
    pub const CRITERIA: &str = "Decision criteria, fixed before any branch is argued.";
    pub const LENSES: &str = "Perspectives to walk once each (user archetypes, review lenses).";
    pub const ALTERNATIVES: &str =
        "Each plausible answer that one checkable fact cannot rule out; up to four.";
    pub const KEY: &str = "Optional word key that later items and retries can use to refer to this item; never shaped like an id.";
    pub const TEXT: &str = "Terse, legible note: plain words, standard abbreviations and symbols, earlier ids by reference; no invented codes.";
    pub const REFS: &str = "Where the claim was checked: file:line, command, URL.";
    pub const BASIS: &str = "How you established it: ran (a command or test you ran), read (code or docs you read), derived (worked out from other claims). Required on check and on a node or revise with refs; walks take none.";
    pub const DEPENDS_ON: &str = "Node ids or keys this node rests on; falsifying an assumption flags everything resting on it.";
    pub const BRANCH_VIEW: &str = "Branch id or label, for view branch.";
    pub const RELATION: &str =
        "supports: from backs to; contradicts: from refutes to. Links join nodes.";
    pub const CHECK_ITEMS: &str =
        "Checks still to run; unverified assumptions are added on their own.";
    pub const CHECK: &str = "Assumption test plan. Record its evidence separately with op check, node, result, ref and basis.";
    pub const AFTER: &str =
        "The id you expect this node to follow; a mismatch is reported, not refused.";
    pub const REASONS: &str = "Array of {criterion, reason} objects, one per criterion.";
    pub const FLIP: &str = "What would make a rejected branch win.";
    pub const TRAPS: &str = "Array of {branch, trap} objects, one per rejected branch.";
    pub const OVER: &str = "For versus, the other branch tied at the top of this criterion. For a grounded note, the different rival with no advantage.";
    pub const EVEN: &str = "For versus: true when neither wins; the reason says why.";
    pub const SUPPORTS: &str = "Node ids or keys this node backs; each becomes a supports link.";
    pub const CONTRADICTS: &str =
        "Node ids or keys this node refutes; each becomes a contradicts link.";
    pub const CAUSES: &str = "Debug: the standing hypothesis ids behind the failure.";
}

pub const INSTRUCTIONS: &str = "Use parallel-thinking before consequential decisions, competing diagnoses or a batch of findings. Name the strongest alternative first. Verify one fact with a prediction and a conflicting observation, or compare live answers on criteria set before arguing. Include the criterion the rival wins. Ground behavioral claims with a run. Record what is known, never private reasoning. Reply to the actual challenge, linking answer_to when needed. An open check cannot count as an observation. Read the final outcome and gaps before relying on a result. Carry the exact live handle in the active handoff for compaction. Do not search history or other sessions through tools, shell, HTTP or database. An owner-supplied export gives context only.";
pub const TOOL_START: &str = "Open verify for a checked fact, decision for alternatives, debug for competing causes, findings for a batch of rulings or review for lenses. Supply optional project and milestone labels. Save the returned handle only in active context.";
pub const TOOL_ADD: &str = "Apply items atomically in order. Optional preflight only validates. A rival needs a conflicting prediction and observation, claim_type, refs and basis. Promote live alternatives with branches. Answer questions on the matching subject.";
pub const TOOL_COMPARE: &str =
    "Compare alternatives, basis, ties and open checks. May issue a tracked question.";
pub const TOOL_CONCLUDE: &str = "Send summary. A decision needs verdict, reasons, traps and flip for rejected options. Debug names standing causes. Use require_resolved to keep gaps repairable. For no answer use inconclusive with an open check or question. Read the outcome and gaps.";
pub const TOOL_SHOW: &str = "Read brief, full or branch using the exact live handle returned by start. Recovery uses the current handoff.";
pub const TOOL_DROP: &str = "Delete this live session and its stored copy.";

pub const PROMPT_DECIDE: &str =
    "Start a decision session: competing answers argued as branches and compared against criteria.";
pub const PROMPT_DEBUG: &str =
    "Start a debug session: competing causes, each with a falsifying check.";
pub const PROMPT_FINDINGS: &str =
    "Start a findings session: rule a set of findings or agent returns as one batch.";
pub const PROMPT_REVIEW: &str =
    "Start a review session: walk lenses over a scope and record findings.";

fn row<T, K: PartialEq>(table: &'static [T], key: K, of: fn(&T) -> K) -> &'static T {
    table
        .iter()
        .find(|candidate| of(candidate) == key)
        .unwrap_or(&table[0])
}

pub const REFERENCE_HINTS: [(IdKind, &str); 4] = [
    (
        IdKind::Branch,
        "use a branch id from a reply (A to D), its label, or a key sent earlier",
    ),
    (
        IdKind::Node,
        "links, checks and depends_on take node ids from a reply (A1, n2) or keys sent earlier; a branch id is not a node",
    ),
    (
        IdKind::Criterion,
        "use a criterion id from a reply (c1), its text, or a key sent earlier",
    ),
    (
        IdKind::Lens,
        "use a lens id from a reply (l1), its text, or a key sent earlier",
    ),
];

pub fn reference_hint(kind: IdKind) -> &'static str {
    row(&REFERENCE_HINTS, kind, |entry| entry.0).1
}

pub fn points(rating: Rating) -> usize {
    row(&RATING_POINTS, rating, |entry| entry.0).1
}

pub fn kind_rule(kind: Kind) -> &'static KindRule {
    row(&KINDS, kind, |rule| rule.kind)
}

pub fn requirement(requirement: Requirement) -> &'static RequirementRule {
    row(&REQUIREMENTS, requirement, |rule| rule.requirement)
}

pub fn nudge_rule(code: NudgeCode) -> &'static NudgeRule {
    row(&NUDGES, code, |rule| rule.code)
}

pub fn node_budget(max_nodes: usize) -> usize {
    NODE_BUDGET
        .min((max_nodes as f64 * BUDGET_SHARE) as usize)
        .max(1)
}

pub fn choices<T: Serialize>(all: &[T]) -> String {
    let names: Vec<String> = all.iter().map(wire).collect();
    fill(HINT_ONE_OF, &[names.join(ID_SEPARATOR)])
}

pub fn looks_like_id(text: &str) -> bool {
    let mut chars = text.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    let rest = chars.as_str();
    let first = first.to_string();
    let digits = rest.chars().all(|c| c.is_ascii_digit());
    let branch = BRANCH_IDS.iter().any(|id| id.eq_ignore_ascii_case(&first));
    let serial = REFERABLE_PREFIXES
        .iter()
        .any(|prefix| prefix.eq_ignore_ascii_case(&first));
    digits && (branch || (serial && !rest.is_empty()))
}

const NAMED_TARGETS: [(OpKind, IdKind); 3] = [
    (OpKind::Branch, IdKind::Branch),
    (OpKind::Criterion, IdKind::Criterion),
    (OpKind::Lens, IdKind::Lens),
];

pub fn named_target(op: OpKind) -> Option<IdKind> {
    NAMED_TARGETS
        .iter()
        .find(|(owner, _)| *owner == op)
        .map(|(_, kind)| *kind)
}

pub fn reserved_name(name: &str, kind: IdKind) -> bool {
    let prefix = match kind {
        IdKind::Branch => return BRANCH_IDS.iter().any(|id| name.eq_ignore_ascii_case(id)),
        IdKind::Criterion => CRITERION_PREFIX,
        IdKind::Lens => LENS_PREFIX,
        IdKind::Node => return false,
    };
    name.len() > prefix.len()
        && name
            .get(..prefix.len())
            .is_some_and(|p| p.eq_ignore_ascii_case(prefix))
        && looks_like_id(name)
}

pub fn refusal_template(code: RefusalCode) -> &'static str {
    row(&REFUSALS, code, |rule| rule.code).template
}

pub fn capped_or_none(items: &[String]) -> String {
    if items.is_empty() {
        EMPTY_LIST.to_owned()
    } else {
        capped(items)
    }
}

pub fn capped(items: &[String]) -> String {
    capped_by(items, ID_SEPARATOR)
}

pub fn capped_by(items: &[String], separator: &str) -> String {
    let shown = items
        .iter()
        .take(LIST_CAP)
        .cloned()
        .collect::<Vec<_>>()
        .join(separator);
    match items
        .len()
        .checked_sub(LIST_CAP)
        .filter(|hidden| *hidden > 0)
    {
        Some(hidden) => format!("{shown} {}", fill(MORE, &[hidden.to_string()])),
        None => shown,
    }
}

pub fn fill<S: AsRef<str>>(template: &str, args: &[S]) -> String {
    let mut filled = String::with_capacity(template.len());
    let mut rest = template;
    while let Some(open) = rest.find('{') {
        filled.push_str(&rest[..open]);
        let after = &rest[open + 1..];
        let slot = after.find('}').and_then(|close| {
            after[..close]
                .parse::<usize>()
                .ok()
                .and_then(|index| args.get(index))
                .map(|arg| (close, arg))
        });
        match slot {
            Some((close, arg)) => {
                filled.push_str(arg.as_ref());
                rest = &after[close + 1..];
            }
            None => {
                filled.push('{');
                rest = after;
            }
        }
    }
    filled.push_str(rest);
    filled
}

#[cfg(test)]
mod tests {
    use std::fmt::Debug;

    use super::*;

    fn exactly_once<T: PartialEq + Debug>(rows: Vec<T>, all: &[T]) {
        for wanted in all {
            let found = rows.iter().filter(|row| *row == wanted).count();
            assert_eq!(found, 1, "{wanted:?}");
        }
    }

    #[test]
    fn the_refs_label_follows_the_basis_order() {
        let order: Vec<String> = crate::model::Basis::ALL
            .iter()
            .map(crate::model::wire)
            .collect();
        assert_eq!(
            label::REFS_BY_BASIS,
            format!("{} {}", label::REFS, order.join("/"))
        );
    }

    #[test]
    fn every_variant_has_exactly_one_row() {
        exactly_once(KINDS.iter().map(|rule| rule.kind).collect(), Kind::ALL);
        exactly_once(
            REQUIREMENTS.iter().map(|rule| rule.requirement).collect(),
            Requirement::ALL,
        );
        exactly_once(
            NUDGES.iter().map(|rule| rule.code).collect(),
            NudgeCode::ALL,
        );
        exactly_once(
            REFUSALS.iter().map(|rule| rule.code).collect(),
            RefusalCode::ALL,
        );
        exactly_once(
            OP_FIELDS.iter().map(|fields| fields.op).collect(),
            OpKind::ALL,
        );
        exactly_once(
            RATING_POINTS.iter().map(|(rating, _)| *rating).collect(),
            Rating::ALL,
        );
        exactly_once(
            REFERENCE_HINTS.iter().map(|(kind, _)| *kind).collect(),
            crate::model::IdKind::ALL,
        );
    }

    #[test]
    fn every_op_field_is_an_item_property() {
        let schema = schemars::schema_for!(crate::input::Item);
        let properties = schema
            .as_value()
            .get("properties")
            .and_then(|value| value.as_object())
            .expect("the item schema lists its properties");
        let fields = OP_FIELDS
            .iter()
            .flat_map(OpFields::takes)
            .chain(ITEM_FIELDS);
        for field in fields {
            assert!(properties.contains_key(field), "{field}");
        }
    }

    #[test]
    fn every_question_names_what_answers_it() {
        assert!(NUDGES.iter().all(|rule| !rule.repair.is_empty()));
        exactly_once(
            NUDGES.iter().map(|rule| rule.response).collect(),
            Response::ALL,
        );
        exactly_once(
            OUTCOMES.iter().map(|(kind, _)| *kind).collect(),
            Outcome::ALL,
        );
    }

    #[test]
    fn only_debug_names_a_cause() {
        let naming: Vec<Kind> = KINDS
            .iter()
            .filter(|rule| rule.names_cause)
            .map(|rule| rule.kind)
            .collect();
        assert_eq!(naming, vec![Kind::Debug]);
    }

    #[test]
    fn fill_never_substitutes_inside_an_argument() {
        assert_eq!(fill("{0}-{1}", &["x{1}", "y"]), "x{1}-y");
    }

    #[test]
    fn the_node_budget_is_at_least_one() {
        assert_eq!(node_budget(1), 1);
    }

    #[test]
    fn the_op_description_names_every_op_and_field() {
        let description = op_description();
        for fields in &OP_FIELDS {
            assert!(description.contains(&wire(&fields.op)));
            for field in fields.takes() {
                assert!(description.contains(field), "{field}");
            }
        }
    }

    #[test]
    fn every_refusal_is_worded() {
        assert!(REFUSALS.iter().all(|rule| !rule.template.is_empty()));
    }

    #[test]
    fn only_decisions_require_branches() {
        let requiring: Vec<Kind> = KINDS
            .iter()
            .filter(|rule| rule.requires.contains(&Requirement::Branches))
            .map(|rule| rule.kind)
            .collect();
        assert_eq!(requiring, vec![Kind::Decision]);
    }

    #[test]
    fn fill_replaces_every_numbered_slot() {
        let filled = fill("{0}-{1}-{0}", &["a", "b"]);
        assert_eq!(filled.matches('a').count(), 2);
        assert_eq!(filled.matches('b').count(), 1);
        assert!(!filled.contains('{'));
    }
}
