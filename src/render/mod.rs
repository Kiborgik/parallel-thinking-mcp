mod causes;
mod record;
mod reply;
mod views;

pub use record::concluded;
pub use reply::{progress_line, refusal, started, write};
pub use views::{archived, branch, brief, compare, full, list_line, markdown, stats};

use std::fmt::Display;
use std::time::Duration;

use crate::engine::CauseState;
use crate::model::{ChallengeState, NodeKind, RowFields, Session, Versus, wire};
use crate::rules::{self, capped_by, label};

use crate::rules::{RANGE, SEPARATOR};

const NONE: &str = "—";
const INDENT: &str = "  ";
const PIPE: &str = "|";
const ESCAPED_PIPE: &str = "\\|";

pub(crate) fn minutes(duration: Duration) -> u64 {
    duration.as_secs().div_ceil(60)
}

fn field(label: &str, value: Option<impl Display>) -> Option<String> {
    value.map(|value| format!("{label}: {value}"))
}

fn tag(label: &str, value: Option<impl Display>) -> Option<String> {
    value.map(|value| format!("{label} {value}"))
}

fn rival_ids(session: &Session, excluded: bool) -> Vec<String> {
    session
        .nodes_of(NodeKind::Rival)
        .filter(|node| !session.rival_promoted(node))
        .filter(|node| session.rival_valid(node) == excluded)
        .map(|node| node.id.clone())
        .collect()
}

fn handle(session: &Session) -> Option<&str> {
    (!session.id.is_empty()).then_some(session.id.as_str())
}

fn cause_text(cause: &CauseState) -> String {
    let status = wire(&cause.status);
    match &cause.by {
        Some(by) => rules::fill(rules::RULED_OUT_BY, &[&status, by]),
        None => status,
    }
}

fn listed(label: &str, items: &[String]) -> Option<String> {
    (!items.is_empty())
        .then(|| capped_by(items, rules::LIST_SEPARATOR))
        .and_then(|joined| labelled(label, &[joined]))
}

fn truncate(text: &str, width: usize) -> String {
    if text.chars().count() <= width {
        return text.to_string();
    }
    let cut: String = text.chars().take(width.saturating_sub(1)).collect();
    format!("{cut}…")
}

fn problem_head(session: &Session) -> String {
    let line = session.problem.lines().next().unwrap_or_default();
    truncate(line, rules::PROBLEM_WIDTH)
}

fn row_text(row: &RowFields) -> String {
    row.fields()
        .into_iter()
        .filter_map(|(name, _, value)| value.map(|value| format!("{name}: {value}")))
        .chain(
            row.ruling
                .map(|ruling| format!("{}: {}", rules::ROW_RULING, wire(&ruling))),
        )
        .collect::<Vec<_>>()
        .join(rules::LIST_SEPARATOR)
}

fn walk_lines(session: &Session) -> Vec<String> {
    session
        .walks
        .iter()
        .map(|walk| {
            let line = match &walk.target {
                Some(target) => format!("{} {} {target}: {}", walk.lens, label::ON, walk.note),
                None => format!("{}: {}", walk.lens, walk.note),
            };
            [line]
                .into_iter()
                .chain(labelled(label::REFS, &walk.refs))
                .collect::<Vec<_>>()
                .join(SEPARATOR)
        })
        .collect()
}

const fn either(chosen: bool, yes: &'static str, no: &'static str) -> &'static str {
    if chosen { yes } else { no }
}

fn versus_head(entry: &Versus) -> String {
    let template = either(entry.even, rules::VERSUS_EVEN, rules::VERSUS_WON);
    rules::fill(template, &[&entry.criterion, &entry.winner, &entry.loser])
}

fn versus_heads(session: &Session) -> Vec<String> {
    session.versus.iter().map(versus_head).collect()
}

fn versus_reasoned(session: &Session) -> Vec<String> {
    session
        .versus
        .iter()
        .map(|entry| format!("{}: {}", versus_head(entry), entry.reason))
        .collect()
}

fn open_ties(session: &Session) -> Vec<String> {
    session
        .open_tie_pairs()
        .into_iter()
        .map(|(criterion, one, other)| {
            rules::fill(
                rules::TIE_ENTRY,
                &[criterion, [one, other].join(rules::ID_SEPARATOR)],
            )
        })
        .collect()
}

fn challenge_lines(session: &Session, compact: bool) -> Option<String> {
    let items: Vec<String> = session
        .nudges
        .challenges
        .iter()
        .filter(|challenge| !compact || challenge.state == ChallengeState::Open)
        .map(|challenge| {
            let tag = rules::challenge_tag(challenge.code);
            if compact {
                format!(
                    "{} {tag} {}",
                    challenge.id,
                    rules::capped(&challenge.targets)
                )
            } else {
                let repair = if challenge.state == ChallengeState::Open {
                    format!(" ({})", rules::nudge_rule(challenge.code).repair)
                } else {
                    String::new()
                };
                format!(
                    "{} {} {tag} {} {}{repair}",
                    challenge.id,
                    wire(&challenge.state),
                    wire(&challenge.code),
                    challenge.targets.join(",")
                )
            }
        })
        .collect();
    if compact {
        listed(rules::OPEN_CHALLENGES, &items)
    } else {
        labelled(rules::CHALLENGES_LABEL, &items)
    }
}

type LabelRow = (&'static str, fn(&Session) -> Option<&str>);

const SESSION_LABELS: [LabelRow; 3] = [
    (rules::PROJECT_LABEL, |session| session.project.as_deref()),
    (rules::MILESTONE_LABEL, |session| {
        session.milestone.as_deref()
    }),
    (rules::RUN_LABEL_SHOWN, |session| {
        session.run_label.as_deref()
    }),
];

fn with_labels(session: &Session, line: String) -> String {
    SESSION_LABELS
        .iter()
        .filter_map(|(template, value)| value(session).map(|value| rules::fill(template, &[value])))
        .fold(line, |line, label| format!("{line}{SEPARATOR}{label}"))
}

fn labelled(label: &str, items: &[String]) -> Option<String> {
    (!items.is_empty()).then(|| format!("{label}: {}", items.join(rules::LIST_SEPARATOR)))
}
