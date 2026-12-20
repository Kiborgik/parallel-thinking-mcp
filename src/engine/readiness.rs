use std::collections::HashSet;

use super::{Measure, Progress, comparison_summary};
use crate::model::{
    AssumptionState, Basis, CauseStatus, Kind, Node, NodeKind, Outcome, Session, Status,
};
use crate::rules::{self, Requirement, capped, fill, label};

fn measures<'a>(
    session: &'a Session,
    checks: &'a Predictions,
) -> impl Iterator<Item = Measure> + 'a {
    rules::kind_rule(session.kind)
        .requires
        .iter()
        .map(|requirement| measure(session, *requirement, checks))
}

pub(super) fn ready(session: &Session) -> bool {
    measures(session, &Predictions::for_session(session)).all(|m| m.missing.is_empty())
}

pub fn progress(session: &Session) -> Progress {
    let checks = Predictions::for_session(session);
    let measures: Vec<_> = measures(session, &checks).collect();
    let ready = measures.iter().all(|measure| measure.missing.is_empty());
    let causes: Vec<_> = session
        .nodes_of(NodeKind::Hypothesis)
        .filter(|_| rules::kind_rule(session.kind).names_cause)
        .map(|node| (node.id.clone(), checks.status(session, node)))
        .collect();
    let ruled_out = !causes.is_empty()
        && causes
            .iter()
            .all(|(_, status)| *status == CauseStatus::RuledOut);
    let unverified = session.unverified(false);
    let critical = unverified
        .iter()
        .filter(|id| session.node(id).is_some_and(|node| node.critical))
        .cloned()
        .collect();
    Progress {
        unsupported: unsupported(session),
        measures,
        causes,
        planned: checks.planned,
        attempted: checks.attempted,
        checked: checks.checked,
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
        ruled_out,
        ready,
        concluded: session.status == Status::Concluded,
        conclude: conclude_shape(session),
    }
}

fn unsupported(session: &Session) -> Vec<String> {
    let required = rules::kind_rule(session.kind).requires;
    let mut missing = Vec::new();
    if required.contains(&Requirement::BranchesArgued) {
        missing.extend(
            session
                .branches
                .iter()
                .filter(|b| !session.branch_supported(&b.id))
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
    (session.kind == Kind::Verify && rivals.peek().is_none())
        || rivals.any(|node| !session.rival_promoted(node) && !session.rival_valid(node))
}

fn conclude_shape(session: &Session) -> Option<String> {
    if session.kind == Kind::Verify && session.branches.is_empty() && !needs_exclusion(session) {
        return None;
    }
    let template = rules::kind_rule(session.kind).conclude;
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

fn measure(session: &Session, requirement: Requirement, checks: &Predictions) -> Measure {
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
        Requirement::CriteriaScored => {
            let gaps: Vec<Vec<String>> = session
                .branches
                .iter()
                .flat_map(|branch| {
                    session
                        .criteria
                        .iter()
                        .map(move |criterion| vec![branch.id.clone(), criterion.id.clone()])
                })
                .filter(|pair| session.score(&pair[1], &pair[0]).is_none())
                .collect();
            let total = session.branches.len() * session.criteria.len();
            (total - gaps.len(), total, gaps)
        }
        Requirement::TiesBroken => {
            let pairs = session.tie_pairs();
            let total = pairs.len();
            let gaps: Vec<Vec<String>> = pairs
                .into_iter()
                .filter(|(criterion, one, other)| {
                    session.versus_between(criterion, one, other).is_none()
                })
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
                .filter(|hypothesis| !checks.covered.contains(**hypothesis))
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
                        node.row.clone().unwrap_or_default().missing().join(", "),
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

#[derive(Default)]
struct Predictions {
    covered: HashSet<String>,
    observed: HashSet<String>,
    planned: usize,
    attempted: usize,
    checked: usize,
}

impl Predictions {
    fn for_session(session: &Session) -> Self {
        let mut checks = Self::default();
        if !rules::kind_rule(session.kind).names_cause {
            return checks;
        }
        let hypotheses: HashSet<&str> = session
            .nodes_of(NodeKind::Hypothesis)
            .map(|node| node.id.as_str())
            .collect();
        for node in session.nodes_of(NodeKind::Assumption) {
            let planned = node.check.is_some();
            let attempted = !node.refs.is_empty();
            if !planned && !attempted {
                continue;
            }
            let mut targets = session.downstream(&node.id);
            targets.retain(|id| hypotheses.contains(id.as_str()));
            if targets.is_empty() {
                continue;
            }
            checks.planned += usize::from(planned);
            checks.attempted += usize::from(attempted);
            let state = session.check_state(node);
            checks.checked += usize::from(matches!(
                state,
                Some(AssumptionState::Verified | AssumptionState::Falsified)
            ));
            if state == Some(AssumptionState::Verified) && node.basis == Some(Basis::Ran) {
                checks.observed.extend(targets.iter().cloned());
            }
            checks.covered.extend(targets);
        }
        checks
    }

    fn status(&self, session: &Session, node: &Node) -> CauseStatus {
        if node.flagged {
            return CauseStatus::RuledOut;
        }
        let named = session
            .record
            .as_ref()
            .filter(|record| record.causes.contains(&node.id));
        if self.observed.contains(&node.id) && session.grounded(node) {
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
}

impl Session {
    pub fn cause_status(&self, node: &Node) -> CauseStatus {
        Predictions::for_session(self).status(self, node)
    }
}
