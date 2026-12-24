use super::{CauseState, Measure, Progress, Row, Table, comparison_summary};
use crate::model::{CauseStatus, Node, NodeKind, Outcome, Session, Status};
use crate::rules::{self, Requirement, capped, fill, label};

fn measures<'a>(session: &'a Session, table: &'a Table) -> impl Iterator<Item = Measure> + 'a {
    rules::kind_rule(session.kind)
        .requires
        .iter()
        .map(|requirement| measure(session, *requirement, table))
}

pub(super) fn ready(session: &Session, table: &Table) -> bool {
    measures(session, table).all(|m| m.missing.is_empty())
}

pub fn progress(session: &Session) -> Progress {
    let table = Table::of(session);
    let measures: Vec<_> = measures(session, &table).collect();
    let ready = measures.iter().all(|measure| measure.missing.is_empty());
    let counted = |keep: fn(&Row) -> bool| table.rows.iter().filter(|row| keep(row)).count();
    let (planned, attempted) = (counted(|row| row.planned), counted(|row| row.attempted));
    let checked = counted(|row| row.seen.is_some() && row.checked());
    let unverified = session.unverified(false);
    let critical = unverified
        .iter()
        .filter(|id| session.node(id).is_some_and(|node| node.critical))
        .cloned()
        .collect();
    Progress {
        unsupported: unsupported(session),
        measures,
        run: table.next_run(),
        planned,
        attempted,
        checked,
        outcome: session.record.as_ref().map(|record| record.outcome),
        gaps: session
            .record
            .as_ref()
            .map(|record| record.gaps.clone())
            .unwrap_or_default(),
        comparison: comparison_summary(session),
        unverified,
        critical,
        flagged: session.flagged_nodes(),
        flagged_branches: session.flagged_branches(),
        ruled_out: !table.causes.is_empty() && table.causes.iter().all(CauseState::ruled_out),
        table,
        blocked: !session.requirements.is_empty()
            && !session.branches.is_empty()
            && session
                .branches
                .iter()
                .all(|branch| !session.eligible(&branch.id)),
        ready,
        concluded: session.status == Status::Concluded,
        conclude: conclude_shape(session),
    }
}

fn unsupported(session: &Session) -> Vec<String> {
    let required = rules::kind_rule(session.kind).requires;
    let mut missing = Vec::new();
    if required.contains(&Requirement::BranchesArgued) {
        let disproved = session.flagged_branches();
        missing.extend(
            session
                .branches
                .iter()
                .filter(|b| !session.branch_supported(&b.id) && !disproved.contains(&b.id))
                .map(|b| b.id.clone()),
        );
    }
    if required.contains(&Requirement::RowsComplete) {
        missing.extend(
            session
                .nodes_of(NodeKind::Row)
                .filter(|node| !session.grounded(node))
                .map(|node| node.id.clone()),
        );
    }
    if required.contains(&Requirement::Lenses) {
        missing.extend(
            session
                .lenses
                .iter()
                .filter(|lens| {
                    !session
                        .walks
                        .iter()
                        .any(|walk| walk.lens == lens.id && !walk.refs.is_empty())
                })
                .map(|lens| lens.id.clone()),
        );
    }
    missing
}

pub(super) fn needs_exclusion(session: &Session) -> bool {
    let mut rivals = session.nodes_of(NodeKind::Rival).peekable();
    (rules::kind_rule(session.kind).needs_rival && rivals.peek().is_none())
        || rivals.any(|node| !session.rival_promoted(node) && !session.rival_valid(node))
}

fn conclude_shape(session: &Session) -> Option<String> {
    let rule = rules::kind_rule(session.kind);
    if rule.needs_rival && session.branches.is_empty() && !needs_exclusion(session) {
        return None;
    }
    let template = rule.conclude;
    let criteria: Vec<String> = session
        .criteria
        .iter()
        .map(|criterion| criterion.id.clone())
        .collect();
    (!template.is_empty()).then(|| fill(template, &[capped(&criteria)]))
}

fn hints(requirement: Requirement, gaps: &[Vec<String>]) -> Vec<String> {
    let template = rules::requirement(requirement).next;
    gaps.iter().map(|args| fill(template, args)).collect()
}

fn at_least_one(count: usize) -> (usize, usize, Vec<Vec<String>>) {
    let gaps = if count == 0 {
        vec![Vec::new()]
    } else {
        Vec::new()
    };
    (count, 1, gaps)
}

fn measure(session: &Session, requirement: Requirement, table: &Table) -> Measure {
    let count_kind = |kind: NodeKind| session.nodes_of(kind).count();
    let (done, total, subjects) = match requirement {
        Requirement::Criteria => at_least_one(session.criteria.len()),
        Requirement::Lenses => at_least_one(session.lenses.len()),
        Requirement::Hypotheses => at_least_one(count_kind(NodeKind::Hypothesis)),
        Requirement::Rows => at_least_one(count_kind(NodeKind::Row)),
        Requirement::Branches => {
            let gaps = rules::BRANCH_IDS
                .iter()
                .take(2)
                .skip(session.branches.len())
                .map(|id| vec![(*id).to_string()])
                .collect();
            (session.branches.len(), 2, gaps)
        }
        Requirement::BranchesArgued => {
            let gaps: Vec<Vec<String>> = session
                .branches
                .iter()
                .filter(|branch| session.count_on(&branch.id, None) == 0)
                .map(|branch| vec![branch.id.clone()])
                .collect();
            let total = session.branches.len();
            (total - gaps.len(), total, gaps)
        }
        Requirement::CriteriaScored => grid_gaps(
            session,
            session
                .criteria
                .iter()
                .map(|criterion| criterion.id.as_str()),
            |branch, criterion| session.score(criterion, branch).is_some(),
        ),
        Requirement::RequirementsAssessed => grid_gaps(
            session,
            session
                .requirements
                .iter()
                .map(|requirement| requirement.id.as_str()),
            |branch, requirement| session.assessment(requirement, branch).is_some(),
        ),
        Requirement::TiesBroken => {
            let total = session.tie_pairs().len();
            let gaps: Vec<Vec<String>> = session
                .open_tie_pairs()
                .into_iter()
                .map(|(criterion, one, other)| vec![criterion, one, other])
                .collect();
            (total - gaps.len(), total, gaps)
        }
        Requirement::LensesWalked => {
            let per_branch =
                rules::kind_rule(session.kind).branch_lenses && !session.branches.is_empty();
            let targets: Vec<Option<&str>> = if per_branch {
                session
                    .branches
                    .iter()
                    .map(|branch| Some(branch.id.as_str()))
                    .collect()
            } else {
                vec![None]
            };
            let gaps: Vec<Vec<String>> = session
                .lenses
                .iter()
                .flat_map(|lens| {
                    targets
                        .iter()
                        .map(move |target| (lens.id.as_str(), *target))
                })
                .filter(|(lens, target)| {
                    !session.walks.iter().any(|walk| {
                        walk.lens == *lens && (!per_branch || walk.target.as_deref() == *target)
                    })
                })
                .map(|(lens, target)| {
                    vec![target.map_or_else(
                        || lens.to_string(),
                        |target| format!("{lens} {} {target}", label::ON),
                    )]
                })
                .collect();
            let total = session.lenses.len() * targets.len();
            (total - gaps.len(), total, gaps)
        }
        Requirement::HypothesesChecked => {
            let hypotheses: Vec<&str> = session
                .nodes_of(NodeKind::Hypothesis)
                .map(|node| node.id.as_str())
                .collect();
            let gaps: Vec<Vec<String>> = hypotheses
                .iter()
                .filter(|hypothesis| !table.covers(hypothesis))
                .map(|id| vec![(*id).to_string()])
                .collect();
            (hypotheses.len() - gaps.len(), hypotheses.len(), gaps)
        }
        Requirement::RowsComplete => {
            let rows: Vec<_> = session.nodes_of(NodeKind::Row).collect();
            let gaps: Vec<Vec<String>> = rows
                .iter()
                .map(|node| {
                    vec![
                        node.id.clone(),
                        node.row
                            .clone()
                            .unwrap_or_default()
                            .missing()
                            .join(rules::ID_SEPARATOR),
                    ]
                })
                .filter(|pair| !pair[1].is_empty())
                .collect();
            (rows.len() - gaps.len(), rows.len(), gaps)
        }
    };
    Measure {
        requirement,
        done,
        total,
        missing: hints(requirement, &subjects),
        subjects,
    }
}

fn grid_gaps<'a>(
    session: &'a Session,
    columns: impl Iterator<Item = &'a str> + Clone,
    done: impl Fn(&str, &str) -> bool,
) -> (usize, usize, Vec<Vec<String>>) {
    let cells: Vec<Vec<String>> = session
        .branches
        .iter()
        .flat_map(|branch| {
            columns
                .clone()
                .map(move |column| vec![branch.id.clone(), column.to_string()])
        })
        .collect();
    let total = cells.len();
    let gaps: Vec<Vec<String>> = cells
        .into_iter()
        .filter(|pair| !done(&pair[0], &pair[1]))
        .collect();
    (total - gaps.len(), total, gaps)
}

impl Session {
    pub(super) fn judged(&self, node: &Node, refuted: bool, proven: bool) -> CauseStatus {
        if refuted {
            return CauseStatus::RuledOut;
        }
        let named = self
            .record
            .as_ref()
            .filter(|record| record.causes.contains(&node.id));
        if proven {
            if named.is_some_and(|record| record.outcome == Outcome::Resolved) {
                CauseStatus::Confirmed
            } else {
                CauseStatus::Supported
            }
        } else if named.is_some() {
            CauseStatus::Tentative
        } else {
            CauseStatus::Standing
        }
    }

    pub fn cause_status(&self, node: &Node) -> CauseStatus {
        Table::of(self)
            .cause(&node.id)
            .map_or(CauseStatus::Standing, |cause| cause.status)
    }
}
