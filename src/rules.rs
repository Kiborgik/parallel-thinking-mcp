mod challenges;
mod history;
mod live;
mod presentation;
mod runs;
mod verdicts;
pub use challenges::*;
pub use history::*;
pub use live::*;
pub use presentation::*;
pub use runs::*;
pub use verdicts::*;

use crate::model::Outcome;
use serde::{Deserialize, Serialize};

use crate::input::OpKind;
use crate::model::{Basis, IdKind, Kind, NodeKind, Rating, Ruling, wire};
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
pub const INVALID_VERSUS: &str = "{0} has no current top tie between {1} and {2}; scores set ties, so a rescore can remove one. Tied pairs now: {3}. Drop this versus item or use a tied pair.";
pub const EXCLUDED_VERSUS: &str =
    "{0} fails {1}, so it is out and needs no tie-break. Drop this versus item.";
pub const EMPTY_LIST: &str = "none";
pub const PAIR: &str = "{0} {1}/{2}";
pub const INVALID_ANSWER: &str =
    "Use an open question ID. Open IDs: {0}. Omit answer_to for unrelated work.";
pub const WRONG_ANSWER: &str = "{0} targets {1}. {2}";
pub const COMPARISON_BRANCH: &str =
    "Set branch to the chosen alternative and over to a different rival.";
pub const COMPARISON_PROOF: &str =
    "Ground this node with refs and basis or valid depends_on evidence.";
pub const INVALID_CLAIM: &str = "For a rival give a prediction, conflicting observation and fact or behavior claim_type. Renew refs and basis when changing the claim.";
pub const COMPARISON_SUMMARY: &str = "points {0}";
pub const VERDICT_SELECTION: &str = "Use chosen only for a decision pick, parts for a merge, framing for a reframe and causes for debug.";
pub const GAP_EXCLUSION: &str = "Supply a current checked rival exclusion.";
pub const GAP_NO_CAUSE: &str = "All proposed causes were ruled out.";
pub const GAP_NO_ANSWER: &str = "No recommendation pending the listed checks or questions.";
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
pub const GAP_REQUIREMENT_FAILED: &str =
    "{0} fails {1}; select an option that meets it, reframe, or close inconclusive.";
pub const GAP_REQUIREMENT_OPEN: &str = "Show with grounded evidence that {0} meets {1}.";
pub const NO_ELIGIBLE: &str =
    "no option meets every requirement: add or revise an option, reframe, or close inconclusive";
pub const COMPARISON_EXCLUDED: &str = "{0} {1} excluded";
pub const FIELD_CONCLUDE: &str = "{0} belongs to conclude, not add";
pub const SUBJECT_FIELD: &str = "subject";
pub const HINT_SUBJECT: &str =
    "original (a run of the current program) or proposal (a run of this branch's change)";
pub const HINT_FIT_EVIDENCE: &str =
    "a basis with refs or depends_on; met and failed need evidence, unknown does not";
pub const CONCLUDE_EXAMPLE: &str =
    r#"{"session":"<handle>","summary":"…","verdict":"pick","chosen":"A","flip":"B wins if …"}"#;
pub const EXAMPLE: &str = " · example: {0}";
pub const ROW_EXAMPLE: &str = r#"{"op":"node","kind":"row","text":"…","refs":["…"],"basis":"read","row":{"cause":"…","ruling":"keep"}}"#;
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
pub const REQUIREMENT_PREFIX: &str = "r";
pub const ASSESSMENT_PREFIX: &str = "a";
pub const LINK_PREFIX: &str = "k";
pub const SCORE_PREFIX: &str = "s";
pub const WALK_PREFIX: &str = "w";
pub const SECOND_ANSWER_CONFIDENCE: f64 = 0.7;
pub const LOPSIDED_SHARE: f64 = 0.75;
pub const LOPSIDED_MIN_NODES: usize = 4;
pub const NODE_BUDGET: usize = 48;
pub const WRITE_REPLY_BUDGET: usize = 300;
pub const COMPARE_BUDGET_BASE: usize = 1128;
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
pub const BASIS_HINTS: [(Basis, &str, &str); 3] = [
    (Basis::Ran, "refs", "the refs of the run, or drop the basis"),
    (Basis::Read, "refs", "the refs you read, or drop the basis"),
    (
        Basis::Derived,
        "depends_on",
        "the node ids this claim rests on, or refs with basis ran or read",
    ),
];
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
        RequirementsAssessed,
    }
}

pub struct RequirementRule {
    pub requirement: Requirement,
    pub label: &'static str,
    pub minimum: bool,
    pub next: &'static str,
}

pub const REQUIREMENTS: [RequirementRule; 12] = [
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
        next: "add a check or fact for {0}: supports if it predicts yes, contradicts if no",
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
    RequirementRule {
        requirement: Requirement::RequirementsAssessed,
        label: "assessed",
        minimum: false,
        next: "assess branch {0} on {1}: met, failed or unknown",
    },
];

pub struct KindRule {
    pub kind: Kind,
    pub promotes: &'static [Kind],
    pub with_alternatives: Option<Kind>,
    pub needs_rival: bool,
    pub requires: &'static [Requirement],
    pub trunk_is_line: bool,
    pub seed_hypotheses: bool,
    pub second_answer: bool,
    pub branch_nudges: bool,
    pub branch_lenses: bool,
    pub verdict: bool,
    pub conclude: &'static str,
    pub names_cause: bool,
    pub run_subject: bool,
    pub playbook: &'static str,
}

pub const KINDS: [KindRule; 5] = [
    KindRule {
        kind: Kind::Verify,
        promotes: &[Kind::Decision, Kind::Debug],
        with_alternatives: Some(Kind::Decision),
        needs_rival: true,
        requires: &[],
        trunk_is_line: true,
        seed_hypotheses: false,
        second_answer: true,
        branch_nudges: false,
        branch_lenses: false,
        verdict: false,
        conclude: "record a checked exclusion or promote live options",
        names_cause: false,
        run_subject: false,
        playbook: "Name the strongest rival. In one rival node give text, prediction, conflicting observation, claim_type fact or behavior, refs and basis. Behavior needs a run. If both options survive, promote to decision or debug and name both branches in one add.",
    },
    KindRule {
        kind: Kind::Decision,
        promotes: &[],
        with_alternatives: None,
        needs_rival: false,
        requires: &[
            Requirement::Criteria,
            Requirement::Branches,
            Requirement::BranchesArgued,
            Requirement::CriteriaScored,
            Requirement::RequirementsAssessed,
            Requirement::TiesBroken,
            Requirement::LensesWalked,
        ],
        trunk_is_line: false,
        seed_hypotheses: false,
        second_answer: true,
        branch_nudges: true,
        branch_lenses: true,
        verdict: true,
        conclude: "ready; conclude with require_resolved, verdict, reason for {0}, trap per branch not kept, flip",
        names_cause: false,
        run_subject: true,
        playbook: "Set criteria before arguing, including one each rival can win, and requirements every acceptable option must meet. Give each option a branch, a hypothesis and grounded evidence; a run names its subject, original or proposal. Check critical assumptions or leave them open. Score every branch on every criterion and assess it on every requirement. Use versus only for each pair tied at the top of one criterion; an option that fails a requirement never ties. Compare the strongest rivals, including equal runners-up. Pick, merge or reframe with reasons, rejected traps and a reversal condition.",
    },
    KindRule {
        kind: Kind::Debug,
        promotes: &[],
        with_alternatives: None,
        needs_rival: false,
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
        conclude: "ready; conclude with causes (supported hypothesis ids) and a summary",
        names_cause: true,
        run_subject: false,
        playbook: "1 One hypothesis node per candidate cause. 2 Add statements that are true or false: an assumption with check for a run to do, evidence for a known fact. Before you run it or open its log, link each with supports to the causes that predict it and contradicts to the causes that predict the opposite; leave out causes that say nothing. 3 Run the named check and record it here with check: verified or falsified only if it ran and reached the code, otherwise inconclusive. It rules out every cause that predicted otherwise. Keep this session open between runs: a new one forgets the causes already ruled out. 4 Branch only when a hypothesis needs its own line of work. 5 Conclude naming the supported causes and the remaining check-items.",
    },
    KindRule {
        kind: Kind::Findings,
        promotes: &[],
        with_alternatives: None,
        needs_rival: false,
        requires: &[Requirement::Rows, Requirement::RowsComplete],
        trunk_is_line: false,
        seed_hypotheses: false,
        second_answer: false,
        branch_nudges: false,
        branch_lenses: false,
        verdict: false,
        conclude: "",
        names_cause: false,
        run_subject: false,
        playbook: "One row node per finding or returned item: cause, red and what it measures, interfaces to seed, lane (disjoint files), order or collisions. Agent-reported changes also get keep, revert or change. Rule the whole set, then conclude.",
    },
    KindRule {
        kind: Kind::Review,
        promotes: &[],
        with_alternatives: None,
        needs_rival: false,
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
        run_subject: false,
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
    pub example: bool,
}

pub const REFUSALS: [RefusalRule; 21] = [
    RefusalRule {
        code: RefusalCode::Unresolved,
        template: "Session stays open. Address the gaps and retry. Omit require_resolved only for a deliberate uncertain close.\n{0}",
        example: false,
    },
    RefusalRule {
        code: RefusalCode::BadParameters,
        template: "Check {0}: {1}",
        example: false,
    },
    RefusalRule {
        code: RefusalCode::Entropy,
        template: "Cannot issue an unpredictable session handle. Retry start.",
        example: false,
    },
    RefusalRule {
        code: RefusalCode::ArchiveDelete,
        template: "Stored copy could not be removed. Retry drop after restoring history access.",
        example: false,
    },
    RefusalRule {
        code: RefusalCode::AssumptionRefs,
        template: "Record evidence for {0} with check (node, result, ref, basis).",
        example: true,
    },
    RefusalRule {
        code: RefusalCode::NameTaken,
        template: "{0} already names {1}; refer to it, or pick another name",
        example: true,
    },
    RefusalRule {
        code: RefusalCode::Missing,
        template: "{0} is missing; send {1}",
        example: true,
    },
    RefusalRule {
        code: RefusalCode::KeyLooksLikeId,
        template: "key {0} is shaped like an id; use a word key such as \"slow-disk\"",
        example: false,
    },
    RefusalRule {
        code: RefusalCode::KeyReused,
        template: "key {0} is already used by {1}; use a new key",
        example: false,
    },
    RefusalRule {
        code: RefusalCode::BadItem,
        template: "this item does not fit the add schema: {0}",
        example: true,
    },
    RefusalRule {
        code: RefusalCode::Empty,
        template: "{0} is empty; send it with text",
        example: true,
    },
    RefusalRule {
        code: RefusalCode::UnknownSession,
        template: "No matching live session. Use the exact handle from start or the current handoff. Expiry is {1} min idle or {2} min after conclusion.",
        example: false,
    },
    RefusalRule {
        code: RefusalCode::Concluded,
        template: "Session already concluded. Read it with show or start a new session to continue.",
        example: false,
    },
    RefusalRule {
        code: RefusalCode::UnknownRef,
        template: "{0} is not a {1} here; {2}",
        example: true,
    },
    RefusalRule {
        code: RefusalCode::BranchLimit,
        template: "{0} branches is the limit; argue the new answer inside the closest branch",
        example: false,
    },
    RefusalRule {
        code: RefusalCode::NodeLimit,
        template: "This request would exceed the node limit of {0}. Send fewer nodes or start a separate session. At the limit, conclude to retain gaps as check-items.",
        example: false,
    },
    RefusalRule {
        code: RefusalCode::SessionLimit,
        template: "Open session limit reached ({0}). Conclude or drop an open session before starting another.",
        example: false,
    },
    RefusalRule {
        code: RefusalCode::BadConfidence,
        template: "confidence {0} is outside 0 to 1; send a value from 0 to 1",
        example: true,
    },
    RefusalRule {
        code: RefusalCode::NotAssumption,
        template: "{0} is not an assumption; checks apply to assumptions, so add the claim as an assumption node and check that",
        example: true,
    },
    RefusalRule {
        code: RefusalCode::NotReady,
        template: "not ready to conclude: {0}; one add call can cover it",
        example: false,
    },
    RefusalRule {
        code: RefusalCode::VerdictIncomplete,
        template: "the verdict still needs: {0}",
        example: false,
    },
];

pub const READY: &str = "ready to conclude";
pub const READY_WITH_CRITICAL: &str = "check {0} or keep it as a check-item; {1}";
pub const CONCLUDED: &str = "concluded";
pub const NEXT: &str = "next: {0}";
pub const UNVERIFIED: &str = "{0} unverified";
pub const UNVERIFIED_CRITICAL: &str = "{0} unverified ({1} critical)";
pub const RULED_OUT: &str = "every cause is ruled out on its own: add a missing one, or two together as one, with a new check, or conclude naming what is unknown";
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
pub const KIND_SEPARATOR: &str = " or ";
pub const FIELD_UNUSED: &str =
    "{0} is not used by op {1}; remove it, or send it with an op that uses it";
pub const FIELD_KIND: &str = "{0} applies only to {1} nodes. Remove it or use that kind.";
pub const FIELD_UNKNOWN: &str = "{0} is not a field; op {1} takes {2}";
pub const FIELD_ALIASES: [&str; 1] = ["dependsOn"];
const KIND_FIELDS: [(&str, &[NodeKind]); 7] = [
    ("over", &[NodeKind::Note, NodeKind::Evidence]),
    ("prediction", &[NodeKind::Rival]),
    ("observation", &[NodeKind::Rival]),
    ("claim_type", &[NodeKind::Rival]),
    ("critical", &[NodeKind::Assumption]),
    ("check", &[NodeKind::Assumption]),
    (ROW_FIELD, &[NodeKind::Row]),
];
const UNNAMED_OPS: [OpKind; 5] = [
    OpKind::Link,
    OpKind::Score,
    OpKind::Walk,
    OpKind::Versus,
    OpKind::Assess,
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
    pub example: &'static str,
}

impl OpFields {
    pub fn takes(&self) -> impl Iterator<Item = &'static str> {
        self.required.iter().chain(self.optional).copied()
    }
}

pub const OP_FIELDS: [OpFields; 14] = [
    OpFields {
        op: OpKind::Promote,
        required: &["target_kind"],
        optional: &["answer_to"],
        example: r#"{"op":"promote","target_kind":"decision"}"#,
    },
    OpFields {
        op: OpKind::Branch,
        required: &["label", "hypothesis"],
        optional: &["from", "answer_to"],
        example: r#"{"op":"branch","label":"Option C","hypothesis":"why it could win"}"#,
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
            "subject",
            "depends_on",
            "critical",
            "check",
            "row",
            "after",
            "supports",
            "contradicts",
        ],
        example: r#"{"op":"node","kind":"evidence","branch":"A","text":"p99 3 ms","refs":["bench.txt:4"],"basis":"ran","subject":"proposal"}"#,
    },
    OpFields {
        op: OpKind::Link,
        required: &["from", "to", "relation"],
        optional: &["answer_to"],
        example: r#"{"op":"link","from":"B1","to":"A1","relation":"contradicts"}"#,
    },
    OpFields {
        op: OpKind::Check,
        required: &["node", "result", "ref", "basis"],
        optional: &["subject", "answer_to"],
        example: r#"{"op":"check","node":"n2","result":"verified","ref":"test.log:12","basis":"ran","subject":"proposal"}"#,
    },
    OpFields {
        op: OpKind::Score,
        required: &["criterion", "branch", "rating", "reason"],
        optional: &["answer_to"],
        example: r#"{"op":"score","criterion":"c1","branch":"A","rating":"strong","reason":"3 ms"}"#,
    },
    OpFields {
        op: OpKind::Walk,
        required: &["lens", "note"],
        optional: &["branch", "refs"],
        example: r#"{"op":"walk","lens":"l1","note":"checked expiry","refs":["store.rs:77"]}"#,
    },
    OpFields {
        op: OpKind::Revise,
        required: &["node"],
        optional: &[
            "text",
            "row",
            "refs",
            "basis",
            "subject",
            "prediction",
            "observation",
            "claim_type",
            "answer_to",
        ],
        example: r#"{"op":"revise","node":"A1","text":"p99 4 ms","refs":["bench.txt:9"],"basis":"ran","subject":"proposal"}"#,
    },
    OpFields {
        op: OpKind::Criterion,
        required: &["text"],
        optional: &["answer_to"],
        example: r#"{"op":"criterion","text":"latency"}"#,
    },
    OpFields {
        op: OpKind::Lens,
        required: &["text"],
        optional: &["answer_to"],
        example: r#"{"op":"lens","text":"first-timer"}"#,
    },
    OpFields {
        op: OpKind::Confidence,
        required: &["branch", "confidence"],
        optional: &["answer_to"],
        example: r#"{"op":"confidence","branch":"A","confidence":0.6}"#,
    },
    OpFields {
        op: OpKind::Versus,
        required: &["criterion", "branch", "over", "reason"],
        optional: &["even", "answer_to"],
        example: r#"{"op":"versus","criterion":"c1","branch":"A","over":"B","reason":"3 ms vs 4 ms"}"#,
    },
    OpFields {
        op: OpKind::Requirement,
        required: &["text"],
        optional: &[],
        example: r#"{"op":"requirement","text":"reuse previews"}"#,
    },
    OpFields {
        op: OpKind::Assess,
        required: &["requirement", "branch", "fit", "reason"],
        optional: &["refs", "basis", "subject", "depends_on"],
        example: r#"{"op":"assess","requirement":"r1","branch":"A","fit":"met","reason":"frames cached","refs":["design.md:20"],"basis":"read"}"#,
    },
];

pub fn op_fields(op: OpKind) -> &'static OpFields {
    row(&OP_FIELDS, op, |fields| fields.op)
}

fn lookup<K: PartialEq, V: Copy>(table: &[(K, V)], key: K) -> Option<V> {
    table
        .iter()
        .find(|(owner, _)| *owner == key)
        .map(|(_, value)| *value)
}

pub const START_EXAMPLES: [(OpKind, &str); 4] = [
    (
        OpKind::Branch,
        r#"{"label":"Option C","hypothesis":"why it could win"}"#,
    ),
    (OpKind::Criterion, r#""latency""#),
    (OpKind::Lens, r#""first-timer""#),
    (OpKind::Requirement, r#""reuse previews""#),
];

pub fn start_example(op: OpKind) -> Option<&'static str> {
    lookup(&START_EXAMPLES, op)
}

pub fn add_example(op: OpKind) -> Option<&'static str> {
    Some(op_fields(op).example)
}

pub fn field_owners(name: &str) -> Option<&'static [NodeKind]> {
    lookup(&KIND_FIELDS, name)
}

pub fn kind_names(kinds: &[NodeKind]) -> String {
    let names: Vec<String> = kinds.iter().map(wire).collect();
    names.join(KIND_SEPARATOR)
}

pub fn op_description() -> String {
    OP_FIELDS
        .iter()
        .map(|fields| {
            let optional = fields
                .optional
                .iter()
                .map(|field| match field_owners(field) {
                    Some(kinds) => format!("{field}? ({})", kind_names(kinds)),
                    None => format!("{field}?"),
                });
            let names: Vec<String> = fields
                .required
                .iter()
                .map(|field| (*field).to_string())
                .chain(optional)
                .collect();
            format!("{}: {}", wire(&fields.op), names.join(ID_SEPARATOR))
        })
        .collect::<Vec<_>>()
        .join(" | ")
}
pub const LIST_CAP: usize = 6;
pub const BUDGET_SHARE: f64 = 0.75;
pub const START_LABELS: [&str; 4] = [
    "criterion {0}",
    "lens {0}",
    "alternative {0}",
    "requirement {0}",
];
pub const KEY_IN_LIST: &str = "an earlier item in this list";
pub const RESERVED_ID: &str = "a reserved {0} ID (IDs are assigned in order; this one is {1})";
pub const PREFLIGHT_OK: &str = "Preflight passed (batch size {0}). Nothing applied. Resend without preflight to commit against current state.";
pub const REVISE_FIELDS: &str = "text, row, refs or basis";
pub const REFERABLE_PREFIXES: [&str; 4] = [
    TRUNK_PREFIX,
    CRITERION_PREFIX,
    LENS_PREFIX,
    REQUIREMENT_PREFIX,
];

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
    pub const STATEMENT: &str = "statement";
    pub const SEEN: &str = "seen";
    pub const YES: &str = "yes";
    pub const NO: &str = "no";
    pub const UNKNOWN: &str = "?";
    pub const UNSEEN: &str = "open";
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
pub const VERDICT_NOTE: &str = "a note on why {1} wins nothing against {0}, sent with add as {2}";
pub const VERDICT_UNKNOWN: &str = "a {1} in place of {0}";
pub const VERDICT_CAUSE: &str = "causes (the hypothesis ids behind it)";
pub const VERDICT_UNUSED: &str = "no reasons and no traps; a {0} session takes neither";
pub const VERDICT_NOT_CAUSE: &str = "a cause that is not ruled out in place of {0}";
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
    pub const BASIS: &str = "How you established it: ran (a command or test you ran, or the recorded output of one), read (code or docs you read), derived (worked out from the claims in depends_on). Required on check and on a node or revise with refs; walks take none.";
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
    pub const OVER: &str = "For versus, the other branch tied at the top of this criterion. For a grounded note or evidence, the different rival with no advantage.";
    pub const EVEN: &str = "For versus: true when neither wins; the reason says why.";
    pub const SUPPORTS: &str =
        "Node ids or keys this node backs. In debug: the causes that predict this statement.";
    pub const CONTRADICTS: &str =
        "Node ids or keys this node refutes. In debug: the causes that predict the opposite.";
    pub const CAUSES: &str =
        "Debug: the hypothesis ids behind the failure, none of them ruled out.";
    pub const REQUIREMENTS: &str =
        "Decision: what every acceptable option must do. A failed one excludes an option.";
    pub const SUBJECT: &str = "What the evidence observed: original (the current program, shared by every option) or proposal (this branch's own change). Only a proposal run measures that option.";
    pub const RESULT: &str = "For check: verified or falsified only if the check ran and reached what it tests; otherwise inconclusive, which also withdraws an earlier result.";
    pub const FIT: &str =
        "For assess: met or failed with refs and basis or depends_on, or unknown.";
}

pub const INSTRUCTIONS: &str = "Use parallel-thinking before consequential decisions, competing diagnoses or a batch of findings. Name the strongest alternative first. Verify one fact with a prediction and a conflicting observation, or compare live answers on criteria set before arguing. Include the criterion the rival wins. Ground behavioral claims with a run. Record what is known, never private reasoning. Reply to the actual challenge, linking answer_to when needed. An open check cannot count as an observation. Read the final outcome and gaps before relying on a result. Carry the exact live handle in the active handoff for compaction. Do not search history or other sessions through tools, shell, HTTP or database. An owner-supplied export gives context only.";
pub const TOOL_START: &str = "Open verify for a checked fact, decision for alternatives, debug for competing causes, findings for a batch of rulings or review for lenses. A decision may list requirements every option must meet. Supply optional project and milestone labels. Save the returned handle only in active context.";
pub const TOOL_ADD: &str = "Apply items atomically in order. Optional preflight only validates. A rival needs a conflicting prediction and observation, claim_type, refs and basis. A run on a decision branch names its subject: original or proposal. Promote live alternatives with branches. Answer questions on the matching subject.";
pub const TOOL_COMPARE: &str =
    "Compare alternatives, basis, ties and open checks. May issue a tracked question.";
pub const TOOL_CONCLUDE: &str = "Send summary. A decision needs verdict, reasons, traps and flip for rejected options, and a grounded note first when a runner-up wins no criterion. Debug names the supported causes and takes no reasons or traps. Use require_resolved to keep gaps repairable. For no answer use inconclusive with an open check or question. Read the outcome and gaps.";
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wording {
    Reference(IdKind),
    Run(RunStep),
}

const fn wording(key: Wording) -> &'static str {
    match key {
        Wording::Reference(IdKind::Branch) => {
            "use a branch id from a reply (A to D), its label, or a key sent earlier"
        }
        Wording::Reference(IdKind::Node) => {
            "links, checks and depends_on take node ids from a reply (A1, n2) or keys sent earlier; a branch id is not a node"
        }
        Wording::Reference(IdKind::Criterion) => {
            "use a criterion id from a reply (c1), its text, or a key sent earlier"
        }
        Wording::Reference(IdKind::Lens) => {
            "use a lens id from a reply (l1), its text, or a key sent earlier"
        }
        Wording::Reference(IdKind::Requirement) => {
            "use a requirement id from a reply (r1), its text, or a key sent earlier"
        }
        Wording::Run(RunStep::Separate) => {
            "run {0} first: it separates {1} from {2}; add the result here with check"
        }
        Wording::Run(RunStep::Test) => {
            "run {0} and add each result here with check; {1} still open. A check that two causes answer differently tells more"
        }
        Wording::Run(RunStep::Repeat) => {
            "{0} was checked before {1} was written or linked, so it cannot support {1} yet: run it again or add a new check, or conclude with {1} open"
        }
        Wording::Run(RunStep::Vouch) => {
            "not marked ran: {0}. That can rule out but not support {1}. If it came from a run, yours or a recorded one, send it again with basis ran; if not, run it"
        }
        Wording::Run(RunStep::Divide) => {
            "{1} still open: flip one condition of the failing case that they disagree on and run it again, or conclude with them open"
        }
        Wording::Run(RunStep::Confirm) => {
            "{1} still open: flip one condition it needs and run the failing case again, or conclude with it open"
        }
    }
}

pub fn reference_hint(kind: IdKind) -> &'static str {
    wording(Wording::Reference(kind))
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

pub fn challenge_tag(code: NudgeCode) -> &'static str {
    row(&CHALLENGE_TAGS, nudge_rule(code).material, |entry| entry.0).1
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

pub fn ambiguous_key(op: OpKind, key: &str) -> bool {
    !UNNAMED_OPS.contains(&op) && looks_like_id(key)
}

fn looks_like_id(text: &str) -> bool {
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

const NAMED_TARGETS: [(OpKind, IdKind); 4] = [
    (OpKind::Branch, IdKind::Branch),
    (OpKind::Criterion, IdKind::Criterion),
    (OpKind::Lens, IdKind::Lens),
    (OpKind::Requirement, IdKind::Requirement),
];

pub fn named_target(op: OpKind) -> Option<IdKind> {
    lookup(&NAMED_TARGETS, op)
}

pub fn reserved_name(name: &str, kind: IdKind) -> bool {
    let prefix = match kind {
        IdKind::Branch => return BRANCH_IDS.iter().any(|id| name.eq_ignore_ascii_case(id)),
        IdKind::Criterion => CRITERION_PREFIX,
        IdKind::Lens => LENS_PREFIX,
        IdKind::Requirement => REQUIREMENT_PREFIX,
        IdKind::Node => return false,
    };
    name.len() > prefix.len()
        && name
            .get(..prefix.len())
            .is_some_and(|p| p.eq_ignore_ascii_case(prefix))
        && looks_like_id(name)
}

pub fn refusal_rule(code: RefusalCode) -> &'static RefusalRule {
    row(&REFUSALS, code, |rule| rule.code)
}

pub fn refusal_template(code: RefusalCode) -> &'static str {
    refusal_rule(code).template
}

pub fn basis_hint(basis: Basis) -> (&'static str, &'static str) {
    let entry = row(&BASIS_HINTS, basis, |entry| entry.0);
    (entry.1, entry.2)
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
            VERDICTS.iter().map(|rule| rule.verdict).collect(),
            crate::model::VerdictKind::ALL,
        );
        exactly_once(
            RATING_POINTS.iter().map(|(rating, _)| *rating).collect(),
            Rating::ALL,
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

    fn takes_only(value: &serde_json::Value) {
        let item: crate::input::Item =
            serde_json::from_value(value.clone()).expect("example parses as an item");
        let fields = op_fields(item.op);
        for key in value.as_object().expect("example is an object").keys() {
            assert!(
                ITEM_FIELDS.contains(&key.as_str()) || fields.takes().any(|field| field == key),
                "{key}"
            );
        }
    }

    #[test]
    fn every_op_example_is_a_valid_item_of_that_op() {
        for fields in &OP_FIELDS {
            let value = serde_json::from_str(fields.example).expect("example is JSON");
            takes_only(&value);
            assert_eq!(value["op"], serde_json::json!(wire(&fields.op)));
        }
    }

    #[test]
    fn every_question_example_is_a_valid_answer_once_filled() {
        let examples = NUDGES
            .iter()
            .map(|rule| fill(rule.example, &["q1", "A", "B", "c1"]))
            .chain([CONCLUDE_EXAMPLE, ROW_EXAMPLE].map(String::from))
            .chain([fill(RIVAL_NOTE, &["A", "B"])]);
        for example in examples {
            let value: serde_json::Value = serde_json::from_str(&example).expect("example is JSON");
            if value.get("op").is_some() {
                takes_only(&value);
            } else {
                serde_json::from_value::<crate::input::ConcludeInput>(value)
                    .expect("example parses as a conclusion");
            }
        }
    }

    #[test]
    fn every_start_example_parses_as_its_start_entry() {
        for (op, example) in START_EXAMPLES {
            let value: serde_json::Value = serde_json::from_str(example).expect("example is JSON");
            if op == OpKind::Branch {
                serde_json::from_value::<crate::input::Alternative>(value)
                    .expect("example is an alternative");
            } else {
                assert!(value.is_string(), "{op:?}");
            }
        }
        exactly_once(
            START_EXAMPLES.iter().map(|(op, _)| *op).collect(),
            &NAMED_TARGETS.map(|(op, _)| op),
        );
    }

    #[test]
    fn every_basis_and_challenge_weight_has_one_row() {
        exactly_once(
            BASIS_HINTS.iter().map(|(basis, _, _)| *basis).collect(),
            Basis::ALL,
        );
        exactly_once(
            CHALLENGE_TAGS
                .iter()
                .map(|(material, _)| *material)
                .collect(),
            &[true, false],
        );
    }

    #[test]
    fn fill_replaces_every_numbered_slot() {
        let filled = fill("{0}-{1}-{0}", &["a", "b"]);
        assert_eq!(filled.matches('a').count(), 2);
        assert_eq!(filled.matches('b').count(), 1);
        assert!(!filled.contains('{'));
    }
}
