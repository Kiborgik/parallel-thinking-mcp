use std::collections::HashSet;
use std::time::Instant;

use super::apply::{clean, line, trimmed};
use super::nudge::{answered, material_gaps};
use super::readiness::{needs_exclusion, progress};
use super::{Progress, Refusal};
use crate::input::{ConcludeInput, Part, Reason, Trap};
use crate::model::{
    CauseStatus, IdKind, Kind, NodeKind, Outcome, Record, Session, Status, VerdictKind, wire,
};
use crate::rules::{self, RefusalCode, fill, label};

trait Entry {
    fn split(self) -> (String, String);
}

macro_rules! entries {
    ($($kind:ty => $target:ident, $text:ident);* $(;)?) => {
        $(
            impl Entry for $kind {
                fn split(self) -> (String, String) {
                    (self.$target, self.$text)
                }
            }
        )*
    };
}

entries!(Part => branch, part; Reason => criterion, reason; Trap => branch, trap);

pub fn conclude(
    session: &mut Session,
    input: ConcludeInput,
    max_nodes: usize,
    now: Instant,
) -> Result<(), Refusal> {
    if session.status == Status::Concluded {
        return Err(Refusal::new::<&str>(RefusalCode::Concluded, &[]));
    }
    let state = progress(session);
    let missing: Vec<String> = state
        .measures
        .iter()
        .flat_map(|measure| measure.missing.iter().cloned())
        .collect();
    if !input.inconclusive && !missing.is_empty() && session.nodes.len() < max_nodes {
        return Err(Refusal::new(
            RefusalCode::NotReady,
            &[missing.join(rules::LIST_SEPARATOR)],
        ));
    }
    let inconclusive = input.inconclusive || state.ruled_out;
    let require_resolved = input.require_resolved;
    let mut record = record(session, input, &state).map_err(|gaps| {
        Refusal::new(
            RefusalCode::VerdictIncomplete,
            &[gaps.join(rules::LIST_SEPARATOR)],
        )
    })?;
    record.check_items.extend(missing.iter().cloned());
    record.gaps = missing;
    let previous = require_resolved.then(|| session.nudges.challenges.clone());
    answered(session, &[], Some(&record));
    record.gaps.extend(material_gaps(session, &record));
    evidence_gaps(session, &mut record, &state);
    if inconclusive && record.gaps.is_empty() {
        record.gaps.push(rules::GAP_NO_ANSWER.to_string());
    }
    record.outcome = rules::outcome(inconclusive, !record.gaps.is_empty());
    if record.outcome != Outcome::Resolved
        && let Some(challenges) = previous
    {
        session.nudges.challenges = challenges;
        return Err(Refusal::new(
            RefusalCode::Unresolved,
            &[record.gaps.join(rules::LIST_SEPARATOR)],
        ));
    }
    session.record = Some(record);
    session.status = Status::Concluded;
    session.last_activity = now;
    Ok(())
}

fn evidence_gaps(session: &Session, record: &mut Record, state: &Progress) {
    if !state.critical.is_empty() {
        record
            .gaps
            .push(fill(rules::GAP_CRITICAL, &[rules::capped(&state.critical)]));
    }
    if invalid_dependency(session, record, &state.flagged_branches) {
        record.gaps.push(rules::GAP_INVALID.to_string());
    }
    if needs_exclusion(session) {
        record.gaps.push(rules::GAP_EXCLUSION.to_string());
    }
    if session.kind == Kind::Verify && !session.branches.is_empty() {
        record.gaps.push(rules::GAP_PROMOTION.to_string());
    }
    if state.ruled_out {
        record.gaps.push(rules::GAP_NO_CAUSE.to_string());
    } else if session.kind == Kind::Debug {
        let unresolved: Vec<_> = state
            .causes
            .iter()
            .filter(|(id, status)| {
                *status != CauseStatus::RuledOut
                    && (*status != CauseStatus::Supported || !record.causes.contains(id))
            })
            .map(|(id, _)| id.as_str())
            .collect();
        if !unresolved.is_empty() {
            record.gaps.push(fill(
                rules::GAP_CAUSE,
                &[unresolved.join(rules::ID_SEPARATOR)],
            ));
        }
    }
    if !state.unsupported.is_empty() {
        record.gaps.push(fill(
            rules::GAP_SUPPORT,
            &[state.unsupported.join(rules::ID_SEPARATOR)],
        ));
    }
}

fn invalid_dependency(session: &Session, record: &Record, flagged_branches: &[String]) -> bool {
    match session.kind {
        Kind::Debug => record
            .causes
            .iter()
            .filter_map(|id| session.node(id)?.branch.as_ref())
            .any(|id| flagged_branches.contains(id)),
        _ => !record.flagged.is_empty() || !flagged_branches.is_empty(),
    }
}

fn pairs<T: Entry>(
    session: &Session,
    entries: Vec<T>,
    kind: IdKind,
    gaps: &mut Vec<String>,
) -> Vec<(String, String)> {
    entries
        .into_iter()
        .map(Entry::split)
        .filter_map(|(reference, text)| match session.find(&reference, kind) {
            Some(id) => Some((id, line(&text))),
            None => {
                gaps.push(unknown(&reference, kind));
                None
            }
        })
        .filter(|(_, text)| !text.is_empty())
        .collect()
}

fn names_open_assumption(session: &Session, state: &Progress, item: &str) -> bool {
    item.split(|c: char| c.is_whitespace() || c == ':')
        .next()
        .and_then(|first| session.find(first, IdKind::Node))
        .is_some_and(|id| state.unverified.contains(&id))
}

fn causes(session: &Session, named: &[String], gaps: &mut Vec<String>) -> Vec<String> {
    if !rules::kind_rule(session.kind).names_cause {
        return Vec::new();
    }
    let standing: Vec<String> = session
        .nodes_of(NodeKind::Hypothesis)
        .filter(|node| !node.flagged)
        .map(|node| node.id.clone())
        .collect();
    let found: Vec<String> = named
        .iter()
        .filter_map(|reference| {
            let id = session
                .find(reference, IdKind::Node)
                .filter(|id| standing.contains(id));
            if id.is_none() {
                gaps.push(fill(rules::VERDICT_NOT_CAUSE, &[reference.trim()]));
            }
            id
        })
        .collect();
    if named.is_empty() && !standing.is_empty() {
        gaps.push(rules::VERDICT_CAUSE.to_string());
    }
    found
}

fn unknown(reference: &str, kind: IdKind) -> String {
    fill(
        rules::VERDICT_UNKNOWN,
        &[reference.trim().to_string(), wire(&kind)],
    )
}

fn record(
    session: &Session,
    input: ConcludeInput,
    state: &Progress,
) -> Result<Record, Vec<String>> {
    let mut gaps: Vec<String> = Vec::new();
    let summary = line(&input.summary);
    if summary.is_empty() {
        gaps.push(label::SUMMARY.to_string());
    }
    let chosen = input.chosen.as_deref().and_then(|reference| {
        let found = session.find(reference, IdKind::Branch);
        if found.is_none() {
            gaps.push(unknown(reference, IdKind::Branch));
        }
        found
    });
    let parts = pairs(session, input.parts, IdKind::Branch, &mut gaps);
    let reasons = pairs(session, input.reasons, IdKind::Criterion, &mut gaps);
    let traps = pairs(session, input.traps, IdKind::Branch, &mut gaps);
    let framing = trimmed(input.framing);
    let flip = trimmed(input.flip);
    let check_items = clean(input.check_items);
    let owner_questions = clean(input.owner_questions);
    let kind = rules::kind_rule(session.kind);
    if input.inconclusive {
        if (check_items.is_empty() && owner_questions.is_empty())
            || input.verdict.is_some()
            || chosen.is_some()
            || !parts.is_empty()
            || framing.is_some()
            || !input.causes.is_empty()
        {
            gaps.push(rules::GAP_INCONCLUSIVE.to_string());
        }
    } else if (!kind.verdict && input.verdict.is_some())
        || (chosen.is_some() && input.verdict != Some(VerdictKind::Pick))
        || (!parts.is_empty() && input.verdict != Some(VerdictKind::Merge))
        || (framing.is_some() && input.verdict != Some(VerdictKind::Reframe))
        || (!kind.names_cause && !input.causes.is_empty())
    {
        gaps.push(rules::VERDICT_SELECTION.to_string());
    }
    if kind.verdict && !input.inconclusive {
        let kept: Vec<String> = match input.verdict {
            None => {
                gaps.push(rules::VERDICT_KIND.to_string());
                Vec::new()
            }
            Some(VerdictKind::Pick) => {
                if chosen.is_none() {
                    gaps.push(rules::VERDICT_CHOSEN.to_string());
                }
                chosen.iter().cloned().collect()
            }
            Some(VerdictKind::Merge) => {
                let distinct: HashSet<&String> = parts.iter().map(|(branch, _)| branch).collect();
                if distinct.len() < 2 {
                    gaps.push(rules::VERDICT_PARTS.to_string());
                }
                distinct.into_iter().cloned().collect()
            }
            Some(VerdictKind::Reframe) => {
                if framing.is_none() {
                    gaps.push(rules::VERDICT_FRAMING.to_string());
                }
                Vec::new()
            }
        };
        for criterion in &session.criteria {
            if !reasons.iter().any(|(id, _)| *id == criterion.id) {
                gaps.push(fill(rules::VERDICT_REASON, &[criterion.id.as_str()]));
            }
        }
        let rejected: Vec<&str> = session
            .branches
            .iter()
            .map(|branch| branch.id.as_str())
            .filter(|id| !kept.iter().any(|kept| kept == id))
            .collect();
        for branch in &rejected {
            if !traps.iter().any(|(id, _)| id == branch) {
                gaps.push(fill(rules::VERDICT_TRAP, &[branch]));
            }
        }
        if !rejected.is_empty() && input.verdict != Some(VerdictKind::Reframe) && flip.is_none() {
            gaps.push(rules::VERDICT_FLIP.to_string());
        }
    }
    let causes = if input.inconclusive {
        Vec::new()
    } else {
        causes(session, &input.causes, &mut gaps)
    };
    if !gaps.is_empty() {
        return Err(gaps);
    }
    let brings = input
        .brings
        .labelled()
        .into_iter()
        .map(|(label, items)| (label.to_string(), clean(items)))
        .filter(|(_, items)| !items.is_empty())
        .collect();
    Ok(Record {
        summary,
        verdict: input.verdict,
        chosen,
        parts,
        framing,
        reasons,
        flip,
        traps,
        brings,
        check_items: check_items
            .into_iter()
            .filter(|item| !names_open_assumption(session, state, item))
            .collect(),
        owner_questions,
        open_assumptions: state.unverified.clone(),
        flagged: state.flagged.clone(),
        causes,
        ..Record::default()
    })
}
