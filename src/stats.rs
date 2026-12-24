use crate::engine::{Applied, Table};
use crate::input::OpKind;
use crate::model::{ChallengeState, Kind, NodeKind, Outcome, Session, VerdictKind, wire};
use crate::rules::{self, NudgeCode, RefusalCode};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Metrics {
    pub counts: BTreeMap<String, u64>,
}

impl Metrics {
    fn add(&mut self, key: &str, amount: u64) {
        *self.counts.entry(key.to_owned()).or_default() += amount;
    }

    fn category<T: Serialize>(&mut self, name: &str, value: &T) {
        self.add(&format!("{name}.{}", wire(value)), 1);
    }

    pub fn accumulate(&mut self, other: &Self) {
        for (key, n) in &other.counts {
            self.add(key, *n);
        }
    }

    pub fn summary(&self) -> String {
        self.counts
            .iter()
            .map(|(key, n)| format!("{key}={n}"))
            .collect::<Vec<_>>()
            .join(rules::LIST_SEPARATOR)
    }

    pub(crate) fn write(&mut self, applied: &Applied) {
        self.add("rating_changes", applied.rating_changes as u64);
        self.add("causes_returned", applied.returned as u64);
        for change in &applied.changes {
            if let Some(result) = change
                .item
                .result
                .filter(|_| change.item.op == OpKind::Check)
            {
                self.category("check", &result);
            }
        }
    }

    pub(crate) fn completion(session: &Session, bytes: usize) -> Self {
        let mut result = session.metrics.clone();
        let Some(record) = &session.record else {
            return result;
        };
        result.category("intent", &session.initial_kind);
        result.category("kind", &session.kind);
        result.category("outcome", &record.outcome);
        let table = Table::of(session);
        result.add("causes_contradicted", table.contradicted() as u64);
        for row in table.rows.iter().filter(|row| row.checked()) {
            result.add("checks_two_sided", u64::from(row.separates()));
            result.add("checks_one_sided", u64::from(!row.separates()));
        }
        result.add(
            "promotions",
            u64::from(session.kind != session.initial_kind),
        );
        result.add(
            "unsupported",
            u64::from(record.outcome == Outcome::Provisional),
        );
        for node in session.nodes_of(NodeKind::Rival) {
            if let Some(basis) = node.basis {
                result.category("rival", &basis);
            }
            result.add("valid_exclusions", u64::from(session.rival_valid(node)));
        }
        for q in &session.nudges.challenges {
            result.category(&format!("question.{}", wire(&q.code)), &q.state);
        }
        for requirement in &session.requirements {
            for branch in &session.branches {
                if let Some(fit) = session.fit(&requirement.id, &branch.id) {
                    result.category("requirement", &fit);
                }
            }
        }
        if record.verdict == Some(VerdictKind::Pick)
            && let Some(chosen) = record.chosen.as_deref()
        {
            result.add("picks", 1);
            result.add(
                "first_picks",
                u64::from(session.branches.first().is_some_and(|b| b.id == chosen)),
            );
            result.add("picks_excluded", u64::from(!session.eligible(chosen)));
            if let Some(leader) = session.leader() {
                result.add("picks_with_leader", 1);
                result.add("departures", u64::from(leader != chosen));
            }
        }
        result.add(
            "duration_ms",
            session
                .last_activity
                .saturating_duration_since(session.started_at)
                .as_millis() as u64,
        );
        result.add("record_bytes", bytes as u64);
        result
    }
}

#[derive(Clone, Debug)]
pub struct Counts<K: 'static> {
    rows: Vec<(K, usize)>,
}

impl<K: Copy + PartialEq> Counts<K> {
    fn new(all: &[K]) -> Self {
        Self {
            rows: all.iter().map(|key| (*key, 0)).collect(),
        }
    }

    pub fn get(&self, key: K) -> usize {
        self.rows
            .iter()
            .find(|(candidate, _)| *candidate == key)
            .map_or(0, |(_, count)| *count)
    }

    pub fn rows(&self) -> &[(K, usize)] {
        &self.rows
    }

    fn count_mut(&mut self, key: K) -> &mut usize {
        self.rows
            .iter_mut()
            .find(|(candidate, _)| *candidate == key)
            .map(|(_, count)| count)
            .expect("every variant has a row")
    }

    pub(crate) fn bump(&mut self, key: K) {
        *self.count_mut(key) += 1;
    }
}

#[derive(Clone, Debug)]
pub struct Stats {
    pub started: Counts<Kind>,
    pub metrics: Metrics,
    pub superseded: Counts<NudgeCode>,
    pub concluded: Counts<Kind>,
    pub asked: Counts<NudgeCode>,
    pub answered: Counts<NudgeCode>,
    pub refused: Counts<RefusalCode>,
    pub versus_won: usize,
    pub versus_even: usize,
}

impl Stats {
    pub(crate) fn wrote(&mut self, before: &[ChallengeState], session: &Session, versus: &[bool]) {
        for (i, q) in session.nudges.challenges.iter().enumerate() {
            if i >= before.len() {
                self.asked.bump(q.code);
            }
            if before.get(i) == Some(&q.state) {
                continue;
            }
            if before.get(i) == Some(&ChallengeState::Answered) {
                *self.answered.count_mut(q.code) -= 1;
            }
            match q.state {
                ChallengeState::Answered => self.answered.bump(q.code),
                ChallengeState::Superseded => self.superseded.bump(q.code),
                ChallengeState::Open => {}
            }
        }
        let even = versus.iter().filter(|even| **even).count();
        self.versus_even += even;
        self.versus_won += versus.len() - even;
    }
}

impl Default for Stats {
    fn default() -> Self {
        Self {
            started: Counts::new(Kind::ALL),
            metrics: Metrics::default(),
            superseded: Counts::new(NudgeCode::ALL),
            concluded: Counts::new(Kind::ALL),
            asked: Counts::new(NudgeCode::ALL),
            answered: Counts::new(NudgeCode::ALL),
            refused: Counts::new(RefusalCode::ALL),
            versus_won: 0,
            versus_even: 0,
        }
    }
}
