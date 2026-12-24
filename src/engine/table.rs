use std::cmp::Reverse;
use std::collections::HashSet;
use std::iter::once;

use crate::model::{AssumptionState, Basis, CauseStatus, LinkKind, Node, NodeKind, Session};
use crate::rules::{self, RunStep};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CauseState {
    pub id: String,
    pub status: CauseStatus,
    pub by: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    pub id: String,
    pub yes: Vec<String>,
    pub no: Vec<String>,
    pub late: Vec<String>,
    pub seen: Option<bool>,
    pub tested: bool,
    pub planned: bool,
    pub attempted: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NextRun {
    pub step: RunStep,
    pub checks: Vec<String>,
    pub causes: Vec<String>,
    pub against: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Table {
    pub causes: Vec<CauseState>,
    pub rows: Vec<Row>,
}

impl Row {
    fn of(session: &Session, node: &Node, causes: &[String]) -> Option<Self> {
        let check = node.kind == NodeKind::Assumption;
        let planned = check && node.check.is_some();
        let attempted = check && !node.refs.is_empty();
        let (seen, tested) = match node.kind {
            _ if planned || attempted => {
                let seen = match session.check_state(node)? {
                    AssumptionState::Verified => Some(true),
                    AssumptionState::Falsified => Some(false),
                    AssumptionState::Unverified => None,
                };
                (seen, node.basis == Some(Basis::Ran))
            }
            NodeKind::Evidence if session.grounded(node) => (Some(true), false),
            _ => return None,
        };
        let mut yes = session.downstream(&node.id);
        yes.retain(|id| causes.contains(id));
        let opposed: HashSet<String> = session
            .links
            .iter()
            .filter(|link| link.kind == LinkKind::Contradicts && link.from == node.id)
            .flat_map(|link| once(link.to.clone()).chain(session.downstream(&link.to)))
            .collect();
        let no: Vec<String> = causes
            .iter()
            .filter(|id| opposed.contains(*id))
            .cloned()
            .collect();
        let late = causes
            .iter()
            .filter_map(|id| session.node(id))
            .filter(|cause| !session.foretold(node, cause))
            .map(|cause| cause.id.clone())
            .collect();
        (!yes.is_empty() || !no.is_empty()).then(|| Self {
            id: node.id.clone(),
            yes,
            no,
            late,
            seen,
            tested,
            planned,
            attempted,
        })
    }

    pub fn checked(&self) -> bool {
        self.planned || self.attempted
    }

    pub fn separates(&self) -> bool {
        !self.yes.is_empty() && !self.no.is_empty()
    }

    fn said(&self, outcome: bool, cause: &str) -> bool {
        let side = if outcome { &self.yes } else { &self.no };
        side.iter().any(|id| id == cause)
    }

    pub fn predicts(&self, cause: &str) -> Option<bool> {
        [true, false]
            .into_iter()
            .find(|outcome| self.said(*outcome, cause))
    }

    pub fn refutes(&self, cause: &str) -> bool {
        self.seen.is_some_and(|seen| self.said(!seen, cause))
    }

    fn fits(&self, cause: &str, causes: &[String], live: &[String]) -> bool {
        self.tested && self.agrees(cause, causes, live)
    }

    fn agrees(&self, cause: &str, causes: &[String], live: &[String]) -> bool {
        self.seen.is_some_and(|seen| {
            self.said(seen, cause)
                && (causes.len() == 1 || causes.iter().any(|other| !self.said(seen, other)))
                && !live
                    .iter()
                    .any(|other| other != cause && self.said(seen, other))
        })
    }

    fn came_early(&self, cause: &str) -> bool {
        self.late.iter().any(|id| id == cause)
    }

    fn lacks(&self, cause: &str, causes: &[String], live: &[String]) -> Option<RunStep> {
        if !self.checked() || !self.agrees(cause, causes, live) {
            None
        } else if self.tested {
            self.came_early(cause).then_some(RunStep::Repeat)
        } else {
            Some(RunStep::Vouch)
        }
    }
}

impl CauseState {
    fn of(
        session: &Session,
        node: &Node,
        causes: &[String],
        live: &[String],
        rows: &[Row],
    ) -> Self {
        let by = rows.iter().find(|row| row.refutes(&node.id));
        let proven = session.holds_up(node)
            && rows
                .iter()
                .any(|row| row.fits(&node.id, causes, live) && !row.came_early(&node.id));
        Self {
            id: node.id.clone(),
            status: session.judged(node, by.is_some(), proven),
            by: by.map(|row| row.id.clone()),
        }
    }

    pub fn ruled_out(&self) -> bool {
        self.status == CauseStatus::RuledOut
    }

    fn unsettled(&self) -> bool {
        matches!(self.status, CauseStatus::Standing | CauseStatus::Tentative)
    }
}

impl Table {
    pub fn of(session: &Session) -> Self {
        if !rules::kind_rule(session.kind).names_cause {
            return Self::default();
        }
        let hypotheses: Vec<&Node> = session.nodes_of(NodeKind::Hypothesis).collect();
        let ids: Vec<String> = hypotheses.iter().map(|node| node.id.clone()).collect();
        let rows: Vec<Row> = session
            .nodes
            .iter()
            .filter_map(|node| Row::of(session, node, &ids))
            .collect();
        let live: Vec<String> = ids
            .iter()
            .filter(|id| !rows.iter().any(|row| row.refutes(id)))
            .cloned()
            .collect();
        let causes = hypotheses
            .into_iter()
            .map(|node| CauseState::of(session, node, &ids, &live, &rows))
            .collect();
        Self { causes, rows }
    }

    pub fn in_play_first(&self) -> Vec<&CauseState> {
        let mut causes: Vec<_> = self.causes.iter().collect();
        if causes.len() > rules::LIST_CAP {
            causes.sort_by_key(|cause| (cause.ruled_out(), cause.unsettled()));
        }
        causes
    }

    pub fn cause(&self, id: &str) -> Option<&CauseState> {
        self.causes.iter().find(|cause| cause.id == id)
    }

    pub fn row(&self, id: &str) -> Option<&Row> {
        self.rows.iter().find(|row| row.id == id)
    }

    pub fn covers(&self, cause: &str) -> bool {
        self.rows.iter().any(|row| row.predicts(cause).is_some())
    }

    pub fn contradicted(&self) -> usize {
        let by_fact = |row: &Row, cause: &str| row.seen == Some(true) && row.refutes(cause);
        self.causes
            .iter()
            .filter(|cause| self.rows.iter().any(|row| by_fact(row, &cause.id)))
            .count()
    }

    pub fn returned(&self, after: &Self) -> usize {
        self.causes
            .iter()
            .filter(|cause| cause.ruled_out())
            .filter(|cause| !after.cause(&cause.id).is_some_and(CauseState::ruled_out))
            .count()
    }

    pub fn ids(&self, keep: impl Fn(&CauseState) -> bool) -> Vec<String> {
        self.causes
            .iter()
            .filter(|cause| keep(cause))
            .map(|cause| cause.id.clone())
            .collect()
    }

    pub fn next_run(&self) -> Option<NextRun> {
        let mut open: Vec<&Row> = self.rows.iter().filter(|row| row.seen.is_none()).collect();
        let side = |row: &Row, outcome| {
            self.ids(|cause| !cause.ruled_out() && row.said(outcome, &cause.id))
        };
        let split = open
            .iter()
            .map(|row| (row, side(row, true), side(row, false)))
            .filter(|(_, yes, no)| !yes.is_empty() && !no.is_empty())
            .min_by_key(|(_, yes, no)| Reverse((yes.len().min(no.len()), yes.len() + no.len())));
        if let Some((row, causes, against)) = split {
            return Some(NextRun {
                step: RunStep::Separate,
                checks: vec![row.id.clone()],
                causes,
                against,
            });
        }
        let unsettled = self.ids(CauseState::unsettled);
        if unsettled.is_empty() {
            return None;
        }
        open.retain(|row| unsettled.iter().any(|id| row.predicts(id).is_some()));
        let (all, live) = (self.ids(|_| true), self.ids(|cause| !cause.ruled_out()));
        let waiting = [RunStep::Repeat, RunStep::Vouch]
            .into_iter()
            .find_map(|step| {
                let waits = |row: &Row, id: &str| row.lacks(id, &all, &live) == Some(step);
                let mut causes = unsettled.clone();
                causes.retain(|id| self.rows.iter().any(|row| waits(row, id)));
                let rows: Vec<&Row> = self
                    .rows
                    .iter()
                    .filter(|row| causes.iter().any(|id| waits(row, id)))
                    .collect();
                (!rows.is_empty()).then_some((step, rows, causes))
            });
        let (step, rows, causes) = match waiting {
            _ if !open.is_empty() => (RunStep::Test, open, unsettled),
            Some(found) => found,
            None if unsettled.len() == 1 => (RunStep::Confirm, open, unsettled),
            None => (RunStep::Divide, open, unsettled),
        };
        Some(NextRun {
            step,
            checks: rows.iter().map(|row| row.id.clone()).collect(),
            causes,
            against: Vec::new(),
        })
    }
}
