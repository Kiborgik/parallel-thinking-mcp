use super::views::{link_lines, node_line, score_lines};
use super::{
    SEPARATOR, challenge_lines, labelled, open_ties, truncate, versus_reasoned, walk_lines,
};
use crate::engine::{Progress, progress};
use crate::model::{Basis, LinkKind, Node, NodeKind, Record, Session, VerdictKind, wire};
use crate::rules::{self, fill, label};

fn grounded_item(node: &Node) -> String {
    let text = truncate(&node.text, rules::PROBLEM_WIDTH);
    node.basis.map_or_else(
        || format!("{}: {text}", node.id),
        |basis| format!("{} ({}): {text}", node.id, wire(&basis)),
    )
}

fn not_run(session: &Session) -> Vec<String> {
    session
        .nodes
        .iter()
        .filter(|node| !matches!(node.kind, NodeKind::Row | NodeKind::Rival))
        .filter(|node| {
            node.kind == NodeKind::Evidence || !node.refs.is_empty() || node.basis.is_some()
        })
        .filter(|node| node.basis != Some(Basis::Ran))
        .map(grounded_item)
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

fn contradicted_by(session: &Session, id: &str) -> Option<String> {
    let sources: Vec<&str> = session
        .links
        .iter()
        .filter(|link| link.kind == LinkKind::Contradicts && link.to == id)
        .map(|link| link.from.as_str())
        .collect();
    (!sources.is_empty())
        .then(|| fill(rules::CONTRADICTED_BY, &[sources.join(rules::ID_SEPARATOR)]))
}

pub(super) fn hypothesis_status(node: &Node, state: &Progress) -> String {
    state
        .causes
        .iter()
        .find(|(id, _)| *id == node.id)
        .map(|(_, status)| wire(status))
        .unwrap_or_else(|| {
            if node.flagged {
                label::RULED_OUT
            } else {
                label::STANDING
            }
            .to_string()
        })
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
            if let Some(detail) = contradicted_by(session, &node.id) {
                line.push_str(SEPARATOR);
                line.push_str(&detail);
            }
            line
        })
        .collect()
}

pub fn concluded(session: &Session, kept_minutes: u64) -> String {
    [
        record(session),
        fill(rules::KEPT_FOR, &[kept_minutes.to_string()]),
    ]
    .join("\n")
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

pub fn headline(session: &Session) -> Vec<String> {
    headline_for(session, &progress(session))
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
    lines.extend(labelled(label::CAUSE, &causes));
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

pub fn record(session: &Session) -> String {
    record_text(session, &progress(session), true)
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

pub(super) fn record_text(session: &Session, state: &Progress, standalone: bool) -> String {
    let Some(record) = &session.record else {
        return String::new();
    };
    let handle = if session.id.is_empty() {
        String::new()
    } else {
        format!(" {}", session.id)
    };
    let mut lines = vec![format!(
        "{}{handle} ({})",
        label::RECORD,
        wire(&session.kind)
    )];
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
    lines.extend(selection_lines(session, record));
    if standalone {
        lines.extend(state.comparison.clone());
        lines.extend(labelled(label::SCORES, &score_lines(session)));
        lines.extend(labelled(label::VERSUS, &versus_reasoned(session)));
        lines.extend(labelled(label::LINKS, &link_lines(&session.links)));
        lines.extend(labelled(label::WALKS, &walk_lines(session)));
        let evidence: Vec<_> = session
            .nodes
            .iter()
            .filter(|node| {
                node.kind != NodeKind::Rival
                    && (node.kind == NodeKind::Row
                        || node.basis.is_some()
                        || !node.refs.is_empty()
                        || node.state.is_some())
            })
            .map(|node| node_line(session, node))
            .collect();
        lines.extend(labelled(rules::EVIDENCE_LABEL, &evidence));
    }
    lines.extend(labelled(label::TIES, &open_ties(session)));
    lines.extend(challenge_lines(session, false));
    lines.extend(
        record
            .flip
            .as_ref()
            .map(|flip| format!("{}: {flip}", label::FLIP)),
    );
    for (name, items) in &record.brings {
        lines.extend(labelled(name, items));
    }
    let mut checks: Vec<String> = record.check_items.clone();
    checks.extend(
        record
            .open_assumptions
            .iter()
            .map(|id| assumption_item(session, id)),
    );
    lines.extend(hypothesis_lines(session, state));
    lines.extend(labelled(label::CHECK_ITEMS, &checks));
    let rival_detail = |node: &Node| {
        if standalone {
            node_line(session, node)
        } else {
            node.id.clone()
        }
    };
    let (developed, remaining): (Vec<_>, Vec<_>) = session
        .nodes_of(NodeKind::Rival)
        .partition(|node| session.rival_promoted(node));
    let promoted: Vec<_> = developed
        .into_iter()
        .map(|node| {
            let branches: Vec<_> = session
                .branches
                .iter()
                .filter(|branch| branch.from.as_ref() == Some(&node.id))
                .map(|branch| branch.id.as_str())
                .collect();
            let detail = rival_detail(node);
            format!("{}: {detail}", branches.join(rules::ID_SEPARATOR))
        })
        .collect();
    lines.extend(labelled(rules::DEVELOPED_RIVALS, &promoted));
    let (excluded, viable): (Vec<_>, Vec<_>) = remaining
        .into_iter()
        .partition(|node| session.rival_valid(node));
    for (label, rivals) in [(label::RIVALS, excluded), (rules::VIABLE_RIVALS, viable)] {
        let items: Vec<_> = rivals.into_iter().map(rival_detail).collect();
        lines.extend(labelled(label, &items));
    }
    lines.extend(labelled(label::NOT_RUN, &not_run(session)));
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
