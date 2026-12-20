use std::time::{Duration, Instant};

use super::record::{headline_for, hypothesis_status, record_text};
use super::reply::with_footer;
use super::{
    ESCAPED_PIPE, INDENT, NONE, PIPE, SEPARATOR, challenge_lines, labelled, listed, open_ties,
    problem_head, row_text, truncate, versus_heads, versus_reasoned, walk_lines,
};
use crate::engine::{Nudge, Progress};
use crate::model::{
    Basis, Branch, ClaimType, Kind, Link, Node, NodeKind, Revision, Session, Status, wire,
};
use crate::rules::{self, label};
use crate::stats::Stats;

fn table_row(cells: &[String]) -> String {
    format!("| {} |", cells.join(" | "))
}

fn cell(id: &str, text: &str) -> String {
    format!(
        "{id} {}",
        truncate(text, rules::LABEL_WIDTH).replace(PIPE, ESCAPED_PIPE)
    )
}

fn branch_column(session: &Session, cell: impl Fn(&str) -> Option<String>) -> Vec<String> {
    session
        .branches
        .iter()
        .map(|branch| cell(&branch.id).unwrap_or_else(|| NONE.to_string()))
        .collect()
}

fn grid(session: &Session, progress: &Progress) -> Vec<String> {
    if session.branches.is_empty() {
        return Vec::new();
    }
    let mut header = vec![String::new()];
    header.extend(
        session
            .branches
            .iter()
            .map(|branch| cell(&branch.id, &branch.label)),
    );
    let mut lines = vec![
        table_row(&header),
        format!("|---|{}", "---|".repeat(session.branches.len())),
    ];
    for criterion in &session.criteria {
        let mut cells = vec![cell(&criterion.id, &criterion.text)];
        cells.extend(branch_column(session, |branch| {
            session
                .score(&criterion.id, branch)
                .map(|score| wire(&score.rating))
        }));
        lines.push(table_row(&cells));
    }
    if !session.scores.is_empty() {
        let mut row = vec![rules::TOTALS_LABEL.to_string()];
        row.extend(
            session
                .totals()
                .into_iter()
                .map(|(_, total)| total.to_string()),
        );
        lines.push(table_row(&row));
    }
    if session.kind == Kind::Debug {
        let mut row = vec![label::CAUSE.to_string()];
        row.extend(branch_column(session, |branch| {
            let statuses: Vec<_> = session
                .nodes_on(Some(branch))
                .filter(|node| node.kind == NodeKind::Hypothesis)
                .map(|node| format!("{} {}", node.id, hypothesis_status(node, progress)))
                .collect();
            (!statuses.is_empty()).then(|| rules::capped(&statuses))
        }));
        lines.push(table_row(&row));
    }
    for (name, value) in FOOTER {
        let mut row = vec![name.to_string()];
        row.extend(branch_column(session, |branch| value(session, branch)));
        lines.push(table_row(&row));
    }
    lines
}

type FooterRow = (&'static str, fn(&Session, &str) -> Option<String>);

const FOOTER: [FooterRow; 3] = [
    (label::NODES, |session, branch| {
        Some(session.count_on(branch, None).to_string())
    }),
    (label::REFS_BY_BASIS, |session, branch| {
        let counts: Vec<String> = Basis::ALL
            .iter()
            .map(|basis| {
                session
                    .nodes_on(Some(branch))
                    .filter(|node| node.basis == Some(*basis))
                    .count()
                    .to_string()
            })
            .collect();
        Some(counts.join("/"))
    }),
    (label::CONFIDENCE, |session, branch| {
        session
            .branch(branch)
            .and_then(|found| found.confidence)
            .map(|value| value.to_string())
    }),
];

pub(super) fn link_lines<'a>(links: impl IntoIterator<Item = &'a Link>) -> Vec<String> {
    links
        .into_iter()
        .map(|link| format!("{} {} {}", link.from, wire(&link.kind), link.to))
        .collect()
}

fn open_assumptions(session: &Session, progress: &Progress) -> Vec<String> {
    progress
        .unverified
        .iter()
        .filter_map(|id| session.node(id))
        .map(|node| {
            let critical = if node.critical {
                format!(" ({})", label::CRITICAL)
            } else {
                String::new()
            };
            format!(
                "{}{critical}: {}",
                node.id,
                truncate(&node.text, rules::LABEL_WIDTH)
            )
        })
        .collect()
}

pub(super) fn score_lines(session: &Session) -> Vec<String> {
    session
        .criteria
        .iter()
        .flat_map(|criterion| {
            session
                .branches
                .iter()
                .filter_map(move |branch| session.score(&criterion.id, &branch.id))
        })
        .map(|score| {
            format!(
                "{}/{} {}: {}",
                score.criterion,
                score.branch,
                wire(&score.rating),
                score.reason
            )
        })
        .collect()
}

pub fn compare(session: &Session, progress: &Progress, nudge: Option<&Nudge>) -> String {
    let mut lines = super::record::qualification(session, &progress.gaps);
    lines.extend(grid(session, progress));
    lines.extend(listed(
        label::LINKS,
        &link_lines(session.cross_branch_links()),
    ));
    lines.extend(listed(label::VERSUS, &versus_heads(session)));
    lines.extend(listed(label::TIES, &open_ties(session)));
    lines.extend(listed(label::OPEN, &open_assumptions(session, progress)));
    super::reply::grid_footer(lines, progress, nudge)
}

pub fn list_line(session: &Session, now: Instant, concluded_ttl: Duration) -> String {
    let idle = now.saturating_duration_since(session.last_activity);
    let expiry = if session.status == Status::Concluded {
        format!(
            "{SEPARATOR}{}",
            rules::fill(
                rules::EXPIRES_IN,
                &[concluded_ttl
                    .saturating_sub(idle)
                    .as_secs()
                    .div_ceil(60)
                    .to_string()]
            )
        )
    } else {
        String::new()
    };
    let outcome = session
        .record
        .as_ref()
        .map(|record| format!(" {}", wire(&record.outcome)))
        .unwrap_or_default();
    format!(
        "{} {} {}{outcome} {} {} {}m{expiry}{SEPARATOR}{}",
        session.id,
        wire(&session.kind),
        wire(&session.status),
        session.client.as_deref().unwrap_or(NONE),
        label::IDLE,
        idle.as_secs() / 60,
        problem_head(session)
    )
}

fn header(session: &Session) -> Vec<String> {
    let criteria: Vec<String> = session
        .criteria
        .iter()
        .map(|criterion| {
            let late = if criterion.after_arguing {
                format!(" ({})", rules::AFTER_ARGUING)
            } else {
                String::new()
            };
            format!("{} {}{late}", criterion.id, criterion.text)
        })
        .collect();
    let lenses: Vec<String> = session
        .lenses
        .iter()
        .map(|lens| format!("{} {}", lens.id, lens.text))
        .collect();
    let handle = if session.id.is_empty() {
        String::new()
    } else {
        format!("{} ", session.id)
    };
    let mut lines = vec![format!(
        "{handle}{} {}{SEPARATOR}{}",
        wire(&session.kind),
        wire(&session.status),
        session.client.as_deref().unwrap_or(NONE)
    )];
    if session.kind != session.initial_kind {
        lines.push(format!(
            "{}: {}",
            rules::INTENT_LABEL,
            wire(&session.initial_kind)
        ));
    }
    lines.extend(labelled(label::CRITERIA, &criteria));
    lines.extend(labelled(label::LENSES, &lenses));
    lines
}

fn branch_line(session: &Session, id: &str, flagged: &[String]) -> Option<String> {
    session.branch(id).map(|branch| {
        let mut tags = vec![format!(
            "{} {}",
            label::NODES,
            session.count_on(&branch.id, None)
        )];
        tags.extend(
            branch
                .confidence
                .map(|value| format!("{} {value}", label::CONFIDENCE)),
        );
        tags.extend(
            branch
                .from
                .as_ref()
                .map(|from| format!("{} {from}", label::FROM)),
        );
        if flagged.contains(&branch.id) {
            tags.push(label::FLAGGED.to_string());
        }
        format!(
            "{} {}: {}{SEPARATOR}{}",
            branch.id,
            branch.label,
            branch.hypothesis,
            tags.join(SEPARATOR)
        )
    })
}

pub fn brief(session: &Session, progress: &Progress) -> String {
    let rendered = brief_with_gaps(session, progress, &progress.gaps);
    let budget = rules::BRIEF_BUDGET_BASE
        + session.branches.len() * rules::BRIEF_BUDGET_PER_BRANCH
        + (session.criteria.len() + session.lenses.len()) * rules::BRIEF_BUDGET_PER_NAME;
    if rendered.len() <= budget || progress.gaps.is_empty() {
        return rendered;
    }
    let condensed = |gaps: &[String]| {
        let mut lines = header(session);
        lines.extend(super::record::headline_with_gaps(session, progress, gaps));
        lines.extend(challenge_lines(session, true));
        lines.push(rules::FULL_DETAIL_HINT.to_owned());
        lines.join("\n")
    };
    let qualified = condensed(&progress.gaps);
    if qualified.len() <= budget {
        return qualified;
    }
    let mut gaps = progress.gaps.clone();
    for measure in &progress.measures {
        let Some(first) = measure.subjects.first() else {
            continue;
        };
        if first.is_empty() {
            continue;
        }
        let name = match measure.requirement {
            rules::Requirement::TiesBroken => label::TIES,
            rules::Requirement::CriteriaScored => rules::MISSING_SCORES,
            requirement => rules::requirement(requirement).label,
        };
        gaps.retain(|gap| !measure.missing.contains(gap));
        gaps.push(rules::fill(
            rules::GROUPED_GAPS,
            &[
                &measure.missing.len().to_string(),
                name,
                &grouped_subjects(measure),
            ],
        ));
    }
    let grouped = brief_with_gaps(session, progress, &gaps);
    if grouped.len() <= budget {
        return grouped;
    }
    let abbreviated = condensed(&gaps);
    if abbreviated.len() <= budget {
        return abbreviated;
    }
    let Some(record) = &session.record else {
        return grouped;
    };
    rules::fill(
        rules::BRIEF_GAP_LIMIT,
        &[
            session.id.as_str(),
            &wire(&session.kind),
            &wire(&record.outcome),
            &progress.gaps.len().to_string(),
            &record.summary,
        ],
    )
}

fn grouped_subjects(measure: &crate::engine::Measure) -> String {
    let mut by_criterion = std::collections::BTreeMap::<&str, Vec<String>>::new();
    for ids in &measure.subjects {
        let (criterion, entry) = match (measure.requirement, ids.as_slice()) {
            (rules::Requirement::TiesBroken, [criterion, a, b]) => (criterion, format!("{a}{b}")),
            (rules::Requirement::CriteriaScored, [branch, criterion]) => {
                (criterion, branch.clone())
            }
            _ => {
                return measure
                    .subjects
                    .iter()
                    .filter_map(|args| args.first().cloned())
                    .collect::<Vec<_>>()
                    .join(" ");
            }
        };
        by_criterion.entry(criterion).or_default().push(entry);
    }
    let mut grouped = std::collections::BTreeMap::<Vec<String>, Vec<&str>>::new();
    for (criterion, ids) in by_criterion {
        grouped.entry(ids).or_default().push(criterion);
    }
    grouped
        .into_iter()
        .map(|(ids, criteria)| format!("{}: {}", criteria.join(","), ids.join(" ")))
        .collect::<Vec<_>>()
        .join(rules::LIST_SEPARATOR)
}

fn brief_with_gaps(session: &Session, progress: &Progress, gaps: &[String]) -> String {
    let mut lines = header(session);
    lines.insert(1, format!("{}: {}", label::PROBLEM, problem_head(session)));
    lines.extend(super::record::headline_with_gaps(session, progress, gaps));
    lines.extend(challenge_lines(session, true));
    lines.extend(listed(label::OPEN, &progress.unverified));
    for (label, excluded) in [(rules::VIABLE_RIVALS, false), (label::RIVALS, true)] {
        let ids: Vec<_> = session
            .nodes_of(NodeKind::Rival)
            .filter(|node| !session.rival_promoted(node))
            .filter(|node| session.rival_valid(node) == excluded)
            .map(|node| node.id.clone())
            .collect();
        lines.extend(listed(label, &ids));
    }
    lines.extend(
        session
            .branches
            .iter()
            .filter_map(|branch| branch_line(session, &branch.id, &progress.flagged_branches)),
    );
    lines.push(format!(
        "{} {} {}",
        label::TRUNK,
        label::NODES,
        session.nodes_on(None).count()
    ));
    with_footer(lines, progress, None)
}

fn revision_line(revision: &Revision) -> String {
    let state = revision
        .state
        .map(|state| format!(" ({})", wire(&state)))
        .unwrap_or_default();
    let mut parts = vec![format!("{}{state}: {}", label::WAS, revision.text)];
    parts.extend(claim_details(
        revision.claim_type,
        revision.prediction.as_deref(),
        revision.observation.as_deref(),
    ));
    parts.extend(refs_part(&revision.refs, revision.basis));
    parts.extend(revision.row.as_ref().map(row_text));
    parts.retain(|part| !part.is_empty());
    parts.join(SEPARATOR)
}

fn node_block(session: &Session, node: &Node, indent: &str) -> Vec<String> {
    let mut lines = vec![format!("{indent}{}", node_line(session, node))];
    lines.extend(
        node.history
            .iter()
            .map(|revision| format!("{indent}{INDENT}{}", revision_line(revision))),
    );
    lines
}

fn branch_block(session: &Session, id: &str, indent: &str, flagged: &[String]) -> Vec<String> {
    let mut lines: Vec<String> = branch_line(session, id, flagged)
        .map(|line| format!("{indent}{line}"))
        .into_iter()
        .collect();
    let inner = format!("{indent}{INDENT}");
    lines.extend(
        session
            .nodes_on(Some(id))
            .flat_map(|node| node_block(session, node, &inner)),
    );
    lines
}

fn tree(session: &Session, flagged: &[String]) -> Vec<String> {
    let on_trunk = |branch: &Branch| {
        branch
            .from
            .as_deref()
            .and_then(|from| session.node(from))
            .is_some_and(|node| node.branch.is_none())
    };
    let mut lines = Vec::new();
    for node in session.nodes_on(None) {
        lines.extend(node_block(session, node, ""));
        for branch in session
            .branches
            .iter()
            .filter(|branch| branch.from.as_deref() == Some(node.id.as_str()))
        {
            lines.extend(branch_block(session, &branch.id, INDENT, flagged));
        }
    }
    for branch in session.branches.iter().filter(|branch| !on_trunk(branch)) {
        lines.extend(branch_block(session, &branch.id, "", flagged));
    }
    lines
}

fn notes_below_grid(session: &Session) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    lines.extend(labelled(label::SCORES, &score_lines(session)));
    lines.extend(labelled(label::VERSUS, &versus_reasoned(session)));
    lines.extend(labelled(label::LINKS, &link_lines(&session.links)));
    lines.extend(labelled(label::WALKS, &walk_lines(session)));
    if session.record.is_none() {
        lines.extend(challenge_lines(session, false));
    }
    lines
}

pub fn archived(session: &Session, as_markdown: bool) -> String {
    let progress = crate::engine::progress(session);
    if as_markdown {
        markdown(session, &progress)
    } else {
        full(session, &progress)
    }
}

pub fn full(session: &Session, progress: &Progress) -> String {
    let mut lines = header(session);
    lines.insert(1, format!("{}: {}", label::PROBLEM, session.problem));
    let record = record_text(session, progress, false);
    if !record.is_empty() {
        lines.push(record);
    }
    lines.extend(tree(session, &progress.flagged_branches));
    lines.extend(grid(session, progress));
    lines.extend(notes_below_grid(session));
    with_footer(lines, progress, None)
}

pub fn markdown(session: &Session, progress: &Progress) -> String {
    let bullet = |line: &String| {
        let depth = line.len() - line.trim_start().len();
        format!("{}- {}", " ".repeat(depth), line.trim_start())
    };
    let mut problem = session.problem.lines();
    let mut lines = vec![
        format!("# {}", problem.next().unwrap_or_default()),
        String::new(),
    ];
    let rest: Vec<&str> = problem.collect();
    if !rest.is_empty() {
        lines.push(rest.join("\n"));
        lines.push(String::new());
    }
    lines.extend(header(session).iter().map(bullet));
    let record = record_text(session, progress, false);
    if !record.is_empty() {
        lines.push(format!("\n## {}\n", label::RECORD));
        lines.extend(record.lines().map(|line| format!("- {line}")));
    }
    lines.push(format!("\n## {}\n", label::BRANCHES));
    lines.extend(tree(session, &progress.flagged_branches).iter().map(bullet));
    lines.push(format!("\n## {}\n", label::GRID));
    lines.extend(grid(session, progress));
    lines.push(String::new());
    lines.extend(notes_below_grid(session));
    lines.push(String::new());
    lines.push(super::progress_line(progress));
    lines.join("\n")
}

pub fn branch(session: &Session, id: &str, progress: &Progress) -> Option<String> {
    session.branch(id)?;
    let on_branch = |node: &str| {
        session
            .node(node)
            .is_some_and(|node| node.branch.as_deref() == Some(id))
    };
    let touching = session
        .links
        .iter()
        .filter(|link| on_branch(&link.from) || on_branch(&link.to));
    let mut lines = headline_for(session, progress);
    lines.extend(challenge_lines(session, true));
    lines.extend(branch_block(session, id, "", &progress.flagged_branches));
    lines.extend(labelled(label::LINKS, &link_lines(touching)));
    Some(with_footer(lines, progress, None))
}

fn claim_details(
    claim_type: Option<ClaimType>,
    prediction: Option<&str>,
    observation: Option<&str>,
) -> Vec<String> {
    let mut parts = Vec::new();
    parts.extend(claim_type.map(|kind| wire(&kind)));
    parts.extend(prediction.map(|value| format!("{}: {value}", rules::CLAIM_PREDICTION)));
    parts.extend(observation.map(|value| format!("{}: {value}", rules::CLAIM_OBSERVATION)));
    parts
}

pub(super) fn node_line(session: &Session, node: &Node) -> String {
    let mut tags: Vec<String> = Vec::new();
    tags.extend(session.check_state(node).map(|state| wire(&state)));
    if node.critical {
        tags.push(label::CRITICAL.to_string());
    }
    tags.extend(
        node.confidence
            .map(|value| format!("{} {value}", label::CONFIDENCE)),
    );
    if node.flagged {
        tags.push(label::FLAGGED.to_string());
    }
    let tags = if tags.is_empty() {
        String::new()
    } else {
        format!(" ({})", tags.join(", "))
    };
    let mut parts = vec![format!(
        "{} {}{tags}: {}",
        node.id,
        wire(&node.kind),
        node.text
    )];
    parts.extend(claim_details(
        node.claim_type,
        node.prediction.as_deref(),
        node.observation.as_deref(),
    ));
    parts.extend(
        node.answer_to
            .as_ref()
            .map(|id| format!("{} {id}", rules::ANSWERS_LABEL)),
    );
    parts.extend(
        node.over
            .as_ref()
            .map(|id| format!("{} {id}", rules::OVER_LABEL)),
    );
    parts.extend(labelled(label::RESTS_ON, &node.depends_on));
    parts.extend(
        node.check
            .as_ref()
            .map(|check| format!("{}: {check}", label::CHECK)),
    );
    parts.extend(refs_part(&node.refs, node.basis));
    parts.extend(node.row.as_ref().map(row_text));
    parts.retain(|part| !part.is_empty());
    parts.join(SEPARATOR)
}

fn refs_part(refs: &[String], basis: Option<Basis>) -> Option<String> {
    if refs.is_empty() {
        return basis.map(|basis| wire(&basis));
    }
    let name = basis.map_or_else(
        || label::REFS.to_string(),
        |basis| format!("{} ({})", label::REFS, wire(&basis)),
    );
    labelled(&name, refs)
}

pub fn stats(stats: &Stats) -> String {
    let kinds: Vec<String> = stats
        .started
        .rows()
        .iter()
        .map(|(kind, started)| {
            rules::fill(
                rules::STATS_KIND,
                &[
                    wire(kind),
                    started.to_string(),
                    stats.concluded.get(*kind).to_string(),
                ],
            )
        })
        .collect();
    let questions: Vec<String> = stats
        .asked
        .rows()
        .iter()
        .map(|(code, asked)| {
            let answered = stats.answered.get(*code);
            let superseded = stats.superseded.get(*code);
            let open = asked.saturating_sub(answered + superseded);
            rules::fill(
                rules::STATS_NUDGE,
                &[
                    wire(code),
                    asked.to_string(),
                    answered.to_string(),
                    superseded.to_string(),
                    open.to_string(),
                ],
            )
        })
        .collect();
    let refusals: Vec<String> = stats
        .refused
        .rows()
        .iter()
        .filter(|(_, count)| *count > 0)
        .map(|(code, count)| rules::fill(rules::STATS_COUNT, &[wire(code), count.to_string()]))
        .collect();
    let mut lines: Vec<String> = [
        (label::KINDS, kinds),
        (label::QUESTIONS, questions),
        (label::REFUSALS, refusals),
    ]
    .iter()
    .filter_map(|(name, items)| labelled(name, items))
    .collect();
    lines.push(rules::fill(
        rules::STATS_VERSUS,
        &[stats.versus_won.to_string(), stats.versus_even.to_string()],
    ));
    lines.insert(0, rules::LIVE_STATS.to_string());
    lines.push(stats.metrics.summary());
    lines.join("\n")
}
