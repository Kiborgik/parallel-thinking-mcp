mod record;
mod reply;
mod views;

pub use record::{concluded, headline, record};
pub use reply::{progress_line, refusal, started, write};
pub use views::{archived, branch, brief, compare, full, list_line, markdown, stats};

use crate::model::{ChallengeState, RowFields, Session, Versus, wire};
use crate::rules::{self, capped_by, label};

use crate::rules::{RANGE, SEPARATOR};

const NONE: &str = "—";
const INDENT: &str = "  ";
const PIPE: &str = "|";
const ESCAPED_PIPE: &str = "\\|";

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

fn versus_head(entry: &Versus) -> String {
    let template = if entry.even {
        rules::VERSUS_EVEN
    } else {
        rules::VERSUS_WON
    };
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
            if compact {
                format!("{} {}", challenge.id, rules::capped(&challenge.targets))
            } else {
                format!(
                    "{} {} {} {}",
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

fn labelled(label: &str, items: &[String]) -> Option<String> {
    (!items.is_empty()).then(|| format!("{label}: {}", items.join(rules::LIST_SEPARATOR)))
}
