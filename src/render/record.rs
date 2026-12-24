use super::{
    SEPARATOR, cause_text, challenge_lines, either, field, labelled, open_ties, rival_ids, truncate,
};
use crate::engine::{Progress, Table, progress};
use crate::model::{Basis, LinkKind, Node, NodeKind, Record, Session, VerdictKind, wire};
use crate::rules::{self, fill, label};

fn grounded_item(node: &Node) -> String {
    let text = truncate(&node.text, rules::PROBLEM_WIDTH);
    node.basis.map_or_else(
        || format!("{}: {text}", node.id),
        |basis| format!("{} ({}): {text}", node.id, wire(&basis)),
    )
}

fn grounded_items(session: &Session, keep: impl Fn(&Node) -> bool) -> Vec<String> {
    session
        .nodes
        .iter()
        .filter(|node| keep(node))
        .map(grounded_item)
        .collect()
}

fn not_run(session: &Session) -> Vec<String> {
    grounded_items(session, |node| {
        !matches!(node.kind, NodeKind::Row | NodeKind::Rival)
            && (node.kind == NodeKind::Evidence || !node.refs.is_empty() || node.basis.is_some())
            && node.basis != Some(Basis::Ran)
    })
}

fn original_runs(session: &Session) -> Vec<String> {
    grounded_items(session, Node::ran_original)
}

fn requirement_lines(session: &Session) -> Vec<String> {
    session
        .requirements
        .iter()
        .map(|requirement| {
            let fits: Vec<String> = session
                .branches
                .iter()
                .filter_map(|branch| {
                    let subject = session
                        .assessment(&requirement.id, &branch.id)
                        .and_then(|entry| entry.subject)
                        .map(|subject| format!(" ({})", wire(&subject)))
                        .unwrap_or_default();
                    session
                        .fit(&requirement.id, &branch.id)
                        .map(|fit| format!("{} {}{subject}", branch.id, wire(&fit)))
                })
                .collect();
            format!(
                "{} {}: {}",
                requirement.id,
                requirement.text,
                fits.join(rules::ID_SEPARATOR)
            )
        })
        .collect()
}

fn branch_name(session: &Session, id: &str) -> String {
    session
        .branch(id)
        .map_or_else(|| id.to_string(), |branch| format!("{id} {}", branch.label))
}

fn assumption_item(session: &Session, id: &str) -> String {
    session.node(id).map_or_else(
        || id.to_string(),
        |node| match &node.check {
            Some(check) => format!("{id} {} ({}: {check})", node.text, label::CHECK),
            None => format!("{id} {}", node.text),
        },
    )
}

fn contradicted_by(session: &Session, table: &Table, id: &str) -> Option<String> {
    let sources: Vec<&str> = session
        .links
        .iter()
        .filter(|link| link.kind == LinkKind::Contradicts && link.to == id)
        .map(|link| link.from.as_str())
        .filter(|from| table.row(from).is_none_or(|row| row.seen == Some(true)))
        .collect();
    (!sources.is_empty())
        .then(|| fill(rules::CONTRADICTED_BY, &[sources.join(rules::ID_SEPARATOR)]))
}

pub(super) fn hypothesis_status(node: &Node, state: &Progress) -> String {
    state.table.cause(&node.id).map_or_else(
        || either(node.flagged, label::RULED_OUT, label::STANDING).to_string(),
        cause_text,
    )
}

fn hypothesis_lines(session: &Session, state: &Progress) -> Vec<String> {
    session
        .nodes_of(NodeKind::Hypothesis)
        .map(|node| {
            let mut line = format!(
                "{} {} ({}): {}",
                wire(&node.kind),
                node.id,
                hypothesis_status(node, state),
                node.text
            );
            if let Some(detail) = contradicted_by(session, &state.table, &node.id) {
                line.push_str(SEPARATOR);
                line.push_str(&detail);
            }
            line
        })
        .collect()
}

pub fn concluded(session: &Session, kept_minutes: u64) -> String {
    let mut lines = vec![title(session)];
    if let Some(record) = &session.record {
        lines.extend(qualification(session, &record.gaps));
        lines.extend(answer_lines(session, &progress(session), record));
        lines.extend(open_checks(session, record));
        lines.extend(labelled(label::OWNER_QUESTIONS, &record.owner_questions));
    }
    lines.push(fill(rules::KEPT_FOR, &[kept_minutes.to_string()]));
    lines.join("\n")
}

pub(super) fn qualification(session: &Session, gaps: &[String]) -> Vec<String> {
    let Some(record) = &session.record else {
        return Vec::new();
    };
    let mut lines = vec![format!(
        "{}: {}",
        rules::OUTCOME_LABEL,
        wire(&record.outcome)
    )];
    lines.extend(labelled(rules::GAPS, gaps));
    lines
}

pub(super) fn headline_for(session: &Session, state: &Progress) -> Vec<String> {
    headline_with_gaps(session, state, &state.gaps)
}

pub(super) fn headline_with_gaps(
    session: &Session,
    state: &Progress,
    gaps: &[String],
) -> Vec<String> {
    let Some(record) = &session.record else {
        return Vec::new();
    };
    let mut lines = qualification(session, gaps);
    lines.push(format!("{}: {}", label::SUMMARY, record.summary));
    lines.extend(answer_lines(session, state, record));
    lines
}

fn answer_lines(session: &Session, state: &Progress, record: &Record) -> Vec<String> {
    let causes: Vec<String> = record
        .causes
        .iter()
        .map(|id| {
            session.node(id).map_or_else(
                || id.clone(),
                |node| format!("{id} ({}) {}", hypothesis_status(node, state), node.text),
            )
        })
        .collect();
    let mut lines: Vec<String> = labelled(label::CAUSE, &causes).into_iter().collect();
    let verdict = record.verdict.and_then(|kind| {
        let detail = match kind {
            VerdictKind::Pick => record.chosen.as_deref().map(|id| branch_name(session, id)),
            VerdictKind::Merge => Some(
                record
                    .parts
                    .iter()
                    .map(|(branch, part)| format!("{} ({part})", branch_name(session, branch)))
                    .collect::<Vec<_>>()
                    .join(rules::LIST_SEPARATOR),
            ),
            VerdictKind::Reframe => record.framing.clone(),
        };
        detail.map(|detail| format!("{}: {} {detail}", label::VERDICT, wire(&kind)))
    });
    lines.extend(verdict);
    lines
}

fn selection_lines(session: &Session, record: &Record) -> Vec<String> {
    let kept = record.selected();
    let standings = session.standings();
    kept.iter()
        .flat_map(|chosen| {
            standings
                .challengers(chosen, &kept)
                .into_iter()
                .map(move |(rival, criterion)| match criterion {
                    Some(id) => fill(rules::CHALLENGER_ADVANTAGE, &[chosen, &rival, &id]),
                    None => fill(rules::CHALLENGER_NO_EDGE, &[chosen, &rival]),
                })
        })
        .collect()
}

fn title(session: &Session) -> String {
    let handle = super::handle(session).map_or_else(String::new, |id| format!(" {id}"));
    format!("{}{handle} ({})", label::RECORD, wire(&session.kind))
}

fn open_checks(session: &Session, record: &Record) -> Option<String> {
    let mut checks = record.check_items.clone();
    let open = record.open_assumptions.iter();
    checks.extend(open.map(|id| assumption_item(session, id)));
    labelled(label::CHECK_ITEMS, &checks)
}

pub(super) fn record_text(session: &Session, state: &Progress) -> String {
    let Some(record) = &session.record else {
        return String::new();
    };
    let mut lines = vec![title(session)];
    lines.extend(headline_for(session, state));
    let reasons: Vec<String> = record
        .reasons
        .iter()
        .map(|(criterion, reason)| format!("{criterion}: {reason}"))
        .collect();
    let rejected: Vec<String> = record
        .traps
        .iter()
        .map(|(branch, trap)| format!("{}, {}: {trap}", branch_name(session, branch), label::TRAP))
        .collect();
    lines.extend(labelled(label::REASONS, &reasons));
    lines.extend(labelled(label::REJECTED, &rejected));
    lines.extend(labelled(
        rules::REQUIREMENTS_LABEL,
        &requirement_lines(session),
    ));
    lines.extend(selection_lines(session, record));
    lines.extend(labelled(label::TIES, &open_ties(session)));
    lines.extend(challenge_lines(session, false));
    lines.extend(field(label::FLIP, record.flip.as_ref()));
    for (name, items) in &record.brings {
        lines.extend(labelled(name, items));
    }
    lines.extend(hypothesis_lines(session, state));
    lines.extend(open_checks(session, record));
    let promoted: Vec<_> = session
        .nodes_of(NodeKind::Rival)
        .filter(|node| session.rival_promoted(node))
        .map(|node| {
            let branches: Vec<_> = session
                .branches
                .iter()
                .filter(|branch| branch.from.as_ref() == Some(&node.id))
                .map(|branch| branch.id.as_str())
                .collect();
            format!("{}: {}", branches.join(rules::ID_SEPARATOR), node.id)
        })
        .collect();
    lines.extend(labelled(rules::DEVELOPED_RIVALS, &promoted));
    for (label, excluded) in [(label::RIVALS, true), (rules::VIABLE_RIVALS, false)] {
        lines.extend(labelled(label, &rival_ids(session, excluded)));
    }
    lines.extend(labelled(label::NOT_RUN, &not_run(session)));
    lines.extend(labelled(rules::ORIGINAL_RUNS, &original_runs(session)));
    lines.extend(labelled(label::FLAGGED, &record.flagged));
    lines.extend(labelled(label::OWNER_QUESTIONS, &record.owner_questions));
    let late: Vec<String> = session
        .criteria
        .iter()
        .filter(|criterion| criterion.after_arguing)
        .map(|criterion| format!("{} {}", criterion.id, rules::AFTER_ARGUING))
        .collect();
    lines.extend(labelled(label::NOTES, &late));
    lines.join("\n")
}
