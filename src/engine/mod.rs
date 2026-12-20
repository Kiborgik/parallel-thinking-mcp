mod apply;
mod evidence;
mod nudge;
mod readiness;
mod verdict;

pub(crate) use apply::prepare_add;
pub use apply::{apply, start};
pub use nudge::{answered, material_gaps, nudge};
pub use readiness::progress;
pub use verdict::conclude;

use crate::model::{CauseStatus, IdKind, Outcome, Session, wire};
use crate::rules::{self, NudgeCode, RefusalCode, Requirement};

#[derive(Clone, Debug, PartialEq)]
pub struct Refusal {
    pub code: RefusalCode,
    pub item: Option<String>,
    pub args: Vec<String>,
}

impl Refusal {
    pub fn new<S: AsRef<str>>(code: RefusalCode, args: &[S]) -> Self {
        Self {
            code,
            item: None,
            args: args.iter().map(|arg| arg.as_ref().to_string()).collect(),
        }
    }

    pub fn unknown(reference: &str, kind: IdKind) -> Self {
        Self::new(
            RefusalCode::UnknownRef,
            &[
                reference.trim().to_string(),
                wire(&kind),
                rules::reference_hint(kind).to_string(),
            ],
        )
    }

    pub fn at(mut self, label: &str) -> Self {
        self.item = Some(label.to_string());
        self
    }
}

#[derive(Debug, Default)]
pub struct Events {
    pub falsified: Vec<String>,
    pub contradicted_only_line: bool,
    pub low_confidence_only_line: bool,
    pub confidence_without_evidence: Vec<String>,
    pub became_ready: bool,
    pub first_note: bool,
    pub critical_added: bool,
    pub rival_added: bool,
    pub versus: Vec<bool>,
}

#[derive(Debug, Default)]
pub struct Applied {
    pub created: Vec<String>,
    pub updated: usize,
    pub replayed: usize,
    pub notes: Vec<String>,
    pub events: Events,
    pub changes: Vec<Change>,
    pub rating_changes: usize,
}

#[derive(Clone, Debug)]
pub struct Change {
    pub item: crate::input::Item,
    pub id: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Add,
    Compare,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Nudge {
    pub id: String,
    pub code: NudgeCode,
    pub question: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Measure {
    pub subjects: Vec<Vec<String>>,
    pub requirement: Requirement,
    pub done: usize,
    pub total: usize,
    pub missing: Vec<String>,
}

impl Measure {
    pub fn next(&self) -> Option<&String> {
        self.missing.first()
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Progress {
    pub gaps: Vec<String>,
    pub unsupported: Vec<String>,
    pub outcome: Option<Outcome>,
    pub planned: usize,
    pub attempted: usize,
    pub checked: usize,
    pub comparison: Option<String>,
    pub causes: Vec<(String, CauseStatus)>,
    pub measures: Vec<Measure>,
    pub unverified: Vec<String>,
    pub critical: Vec<String>,
    pub flagged: Vec<String>,
    pub flagged_branches: Vec<String>,
    pub ruled_out: bool,
    pub ready: bool,
    pub concluded: bool,
    pub conclude: Option<String>,
}

fn comparison_summary(session: &Session) -> Option<String> {
    if session.branches.len() < 2
        || session.criteria.is_empty()
        || session.scores.len() != session.branches.len() * session.criteria.len()
    {
        return None;
    }
    let standings = session.standings();
    let scores = standings
        .totals
        .iter()
        .map(|(id, score)| format!("{id} {score}"))
        .collect::<Vec<_>>()
        .join(rules::ID_SEPARATOR);
    let mut summary = rules::fill(rules::COMPARISON_SUMMARY, &[scores]);
    if session.record.is_none()
        && let Some(leader) = standings.leader()
    {
        let mut rivals = standings.challengers(&leader, &[]);
        rivals.retain(|(id, edge)| {
            edge.is_some() || !nudge::comparison_evidence(session, &leader, id)
        });
        let question = match rivals.as_slice() {
            [] => return Some(summary),
            [(rival, Some(criterion))] => {
                rules::fill(rules::RIVAL_EDGE, &[&leader, rival, criterion])
            }
            [(rival, None)] => rules::fill(rules::MISSING_EDGE, &[&leader, rival]),
            _ => {
                let targets = rivals
                    .iter()
                    .map(|(id, edge)| match edge {
                        Some(criterion) => rules::fill(rules::EDGE, &[id, criterion]),
                        None => rules::fill(rules::NO_EDGE, &[id]),
                    })
                    .collect::<Vec<_>>();
                rules::fill(
                    rules::TIED_RIVALS,
                    &[leader, targets.join(rules::ID_SEPARATOR)],
                )
            }
        };
        summary.push_str(rules::SEPARATOR);
        summary.push_str(&question);
    }
    Some(summary)
}
