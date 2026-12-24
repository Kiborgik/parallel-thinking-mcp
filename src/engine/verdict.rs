use std::time::Instant;

use super::apply::{clean, line, trimmed};
use super::nudge::{answered, material_gaps, unexplained_rivals};
use super::readiness::{needs_exclusion, progress};
use super::{Progress, Refusal, Table};
use crate::input::{ConcludeInput, Part, Reason, Trap};
use crate::model::{CauseStatus, Fit, IdKind, Outcome, Record, Session, Status, wire};
use crate::rules::{self, KindRule, RefusalCode, fill, label};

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
    let has_room = session.nodes.len() < max_nodes;
    if !input.inconclusive && !missing.is_empty() && has_room {
        return Err(Refusal::new(
            RefusalCode::NotReady,
            &[missing.join(rules::LIST_SEPARATOR)],
        ));
    }
    let inconclusive = input.inconclusive || state.ruled_out;
    let require_resolved = input.require_resolved;
    let mut record = record(session, input, &state, has_room).map_err(|gaps| {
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
    let kind = rules::kind_rule(session.kind);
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
    if !kind.promotes.is_empty() && !session.branches.is_empty() {
        record.gaps.push(rules::GAP_PROMOTION.to_string());
    }
    if state.ruled_out {
        record.gaps.push(rules::GAP_NO_CAUSE.to_string());
    } else if kind.names_cause {
        let unresolved: Vec<_> = state
            .table
            .causes
            .iter()
            .filter(|cause| !cause.ruled_out())
            .filter(|cause| {
                cause.status != CauseStatus::Supported || !record.causes.contains(&cause.id)
            })
            .map(|cause| cause.id.as_str())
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
    requirement_gaps(session, record);
}

fn requirement_gaps(session: &Session, record: &mut Record) {
    let kept = record.selected();
    if kept.is_empty() {
        return;
    }
    for requirement in &session.requirements {
        let with = |wanted: Fit| -> Vec<&str> {
            kept.iter()
                .filter(|branch| session.fit(&requirement.id, branch) == Some(wanted))
                .map(String::as_str)
                .collect()
        };
        let failed = with(Fit::Failed);
        let gap = if !failed.is_empty() {
            Some((
                rules::GAP_REQUIREMENT_FAILED,
                failed.join(rules::ID_SEPARATOR),
            ))
        } else if with(Fit::Met).is_empty() {
            Some((rules::GAP_REQUIREMENT_OPEN, kept.join(rules::ID_SEPARATOR)))
        } else {
            None
        };
        if let Some((template, named)) = gap {
            record
                .gaps
                .push(fill(template, &[named.as_str(), requirement.id.as_str()]));
        }
    }
}

fn invalid_dependency(session: &Session, record: &Record, flagged_branches: &[String]) -> bool {
    if rules::kind_rule(session.kind).names_cause {
        return session
            .kept(record)
            .iter()
            .any(|id| flagged_branches.contains(id));
    }
    let rejected = session.rejected(record);
    record
        .flagged
        .iter()
        .chain(flagged_branches)
        .any(|id| !session.confined(id, &rejected))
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

fn causes(
    session: &Session,
    table: &Table,
    named: &[String],
    gaps: &mut Vec<String>,
) -> Vec<String> {
    if !rules::kind_rule(session.kind).names_cause {
        return Vec::new();
    }
    let standing = table.ids(|cause| !cause.ruled_out());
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

fn names_a_choice(draft: &Record) -> bool {
    rules::VERDICTS.iter().any(|rule| (rule.named)(draft) > 0)
}

fn misplaced(kind: &KindRule, draft: &Record, names_causes: bool) -> bool {
    (!kind.verdict && draft.verdict.is_some())
        || (!kind.names_cause && names_causes)
        || rules::VERDICTS
            .iter()
            .any(|rule| (rule.named)(draft) > 0 && draft.verdict != Some(rule.verdict))
}

fn verdict_gaps(session: &Session, draft: &Record) -> Vec<String> {
    let rule = draft.verdict.map(rules::verdict_rule);
    let unnamed = match rule {
        None => Some(rules::VERDICT_KIND),
        Some(rule) => ((rule.named)(draft) < rule.minimum).then_some(rule.gap),
    };
    let mut gaps: Vec<String> = unnamed.map(str::to_string).into_iter().collect();
    for criterion in &session.criteria {
        if !draft.reasons.iter().any(|(id, _)| *id == criterion.id) {
            gaps.push(fill(rules::VERDICT_REASON, &[criterion.id.as_str()]));
        }
    }
    let rejected = session.others(&draft.selected());
    for branch in &rejected {
        if !draft.traps.iter().any(|(id, _)| id == branch) {
            gaps.push(fill(rules::VERDICT_TRAP, &[branch]));
        }
    }
    if !rejected.is_empty() && rule.is_none_or(|rule| rule.needs_flip) && draft.flip.is_none() {
        gaps.push(rules::VERDICT_FLIP.to_string());
    }
    gaps
}

fn note_gaps(session: &Session, draft: &Record) -> Vec<String> {
    unexplained_rivals(session, draft)
        .into_iter()
        .map(|(chosen, rival)| {
            let note = fill(rules::RIVAL_NOTE, &[&chosen, &rival]);
            fill(rules::VERDICT_NOTE, &[chosen, rival, note])
        })
        .collect()
}

fn record(
    session: &Session,
    input: ConcludeInput,
    state: &Progress,
    has_room: bool,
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
    let kind = rules::kind_rule(session.kind);
    let mut unmatched = Vec::new();
    let reasons = pairs(session, input.reasons, IdKind::Criterion, &mut unmatched);
    let traps = pairs(session, input.traps, IdKind::Branch, &mut unmatched);
    if !kind.verdict && !unmatched.is_empty() {
        unmatched = vec![fill(rules::VERDICT_UNUSED, &[wire(&session.kind)])];
    }
    let draft = Record {
        summary,
        verdict: input.verdict,
        chosen,
        parts: pairs(session, input.parts, IdKind::Branch, &mut gaps),
        reasons,
        traps,
        framing: trimmed(input.framing),
        flip: trimmed(input.flip),
        check_items: clean(input.check_items),
        owner_questions: clean(input.owner_questions),
        ..Record::default()
    };
    gaps.extend(unmatched);
    let names_causes = !input.causes.is_empty();
    if input.inconclusive {
        let open = !draft.check_items.is_empty() || !draft.owner_questions.is_empty();
        if !open || draft.verdict.is_some() || names_a_choice(&draft) || names_causes {
            gaps.push(rules::GAP_INCONCLUSIVE.to_string());
        }
    } else if misplaced(kind, &draft, names_causes) {
        gaps.push(rules::VERDICT_SELECTION.to_string());
    }
    if kind.verdict && !input.inconclusive {
        gaps.extend(verdict_gaps(session, &draft));
        if has_room {
            gaps.extend(note_gaps(session, &draft));
        }
    }
    let causes = if input.inconclusive {
        Vec::new()
    } else {
        causes(session, &state.table, &input.causes, &mut gaps)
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
        brings,
        check_items: draft
            .check_items
            .into_iter()
            .filter(|item| !names_open_assumption(session, state, item))
            .collect(),
        open_assumptions: state.unverified.clone(),
        flagged: state.flagged.clone(),
        causes,
        ..draft
    })
}
