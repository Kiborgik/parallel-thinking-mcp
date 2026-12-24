use std::collections::HashMap;
use std::time::Instant;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::rules::{self, NudgeCode};
use crate::variants::all_variants;

pub fn wire<T: Serialize>(value: &T) -> String {
    match serde_json::to_value(value) {
        Ok(serde_json::Value::String(text)) => text,
        _ => String::new(),
    }
}

all_variants! {
    #[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
    #[serde(rename_all = "lowercase")]
    #[schemars(inline)]
    pub enum Kind {
        Verify,
        Decision,
        Debug,
        Findings,
        Review,
    }
}

all_variants! {
    #[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
    #[serde(rename_all = "lowercase")]
    #[schemars(inline)]
    pub enum ClaimType { Fact, Behavior }
}

all_variants! {
    #[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
    #[serde(rename_all = "lowercase")]
    pub enum Outcome { Resolved, #[default] Provisional, Inconclusive }
}

all_variants! {
    #[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
    #[serde(rename_all = "snake_case")]
    pub enum CauseStatus { Standing, Tentative, Supported, Confirmed, RuledOut }
}

all_variants! {
    #[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
    #[serde(rename_all = "lowercase")]
    pub enum ChallengeState { Open, Answered, Superseded }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Challenge {
    pub answered_by: Option<String>,
    pub id: String,
    pub code: NudgeCode,
    pub targets: Vec<String>,
    pub state: ChallengeState,
}

all_variants! {
    #[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
    #[serde(rename_all = "lowercase")]
    #[schemars(inline)]
    pub enum NodeKind {
        Note,
        Hypothesis,
        Evidence,
        Rival,
        Assumption,
        Risk,
        Principle,
        Row,
    }
}

all_variants! {
    #[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
    #[serde(rename_all = "lowercase")]
    #[schemars(inline)]
    pub enum Rating {
        Strong,
        Mixed,
        Weak,
    }
}

all_variants! {
    #[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
    #[serde(rename_all = "lowercase")]
    #[schemars(inline)]
    pub enum Basis {
        Ran,
        Read,
        Derived,
    }
}

all_variants! {
    #[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
    #[serde(rename_all = "lowercase")]
    #[schemars(inline)]
    pub enum Subject {
        Original,
        Proposal,
    }
}

all_variants! {
    #[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
    #[serde(rename_all = "lowercase")]
    #[schemars(inline)]
    pub enum Fit {
        Met,
        Failed,
        Unknown,
    }
}

pub fn measured(basis: Option<Basis>, subject: Option<Subject>) -> bool {
    basis == Some(Basis::Ran) && subject != Some(Subject::Original)
}

all_variants! {
    #[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
    #[serde(rename_all = "lowercase")]
    #[schemars(inline)]
    pub enum LinkKind {
        Supports,
        Contradicts,
    }
}

all_variants! {
    #[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
    #[serde(rename_all = "lowercase")]
    pub enum IdKind {
        Branch,
        Node,
        Criterion,
        Lens,
        Requirement,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
#[schemars(inline)]
pub enum Ruling {
    Keep,
    Revert,
    Change,
    Reject,
}

all_variants! {
    #[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
    #[serde(rename_all = "lowercase")]
    #[schemars(inline)]
    pub enum VerdictKind {
        Pick,
        Merge,
        Reframe,
    }
}

all_variants! {
    #[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
    #[serde(rename_all = "lowercase")]
    #[schemars(inline)]
    pub enum CheckResult {
        Verified,
        Falsified,
        #[serde(alias = "unverified")]
        Inconclusive,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AssumptionState {
    Unverified,
    Verified,
    Falsified,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    Open,
    Concluded,
}

macro_rules! row_fields {
    ($($field:ident: $required:literal),* $(,)?) => {
        #[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
        #[serde(deny_unknown_fields)]
        #[schemars(inline)]
        pub struct RowFields {
            $(pub $field: Option<String>,)*
            #[serde(alias = "agentChange")]
            pub agent_change: Option<bool>,
            pub ruling: Option<Ruling>,
        }

        impl RowFields {
            pub fn map(self, change: impl Fn(&str) -> String) -> Self {
                Self {
                    $($field: self.$field.as_deref().map(&change),)*
                    ..self
                }
            }

            pub fn merge(&mut self, other: RowFields) {
                $(self.$field = other.$field.or(self.$field.take());)*
                self.agent_change = other.agent_change.or(self.agent_change.take());
                self.ruling = other.ruling.or(self.ruling.take());
            }

            pub const NAMES: &'static [&'static str] =
                &[$(stringify!($field),)* "agent_change", "ruling"];

            pub fn fields(&self) -> Vec<(&'static str, bool, Option<&str>)> {
                vec![$((stringify!($field), $required, self.$field.as_deref()),)*]
            }
        }
    };
}

row_fields!(
    title: false,
    cause: true,
    red: true,
    measures: true,
    interfaces: true,
    lane: true,
    order: true,
);

impl RowFields {
    pub fn missing(&self) -> Vec<&'static str> {
        let cause_only = self
            .ruling
            .is_some_and(|ruling| rules::CAUSE_ONLY_RULINGS.contains(&ruling));
        let mut missing: Vec<&'static str> = self
            .fields()
            .into_iter()
            .filter(|(name, required, _)| *required && (!cause_only || *name == rules::CAUSE_FIELD))
            .filter(|(_, _, value)| value.is_none_or(|text| text.trim().is_empty()))
            .map(|(name, _, _)| name)
            .collect();
        if self.agent_change == Some(true) && self.ruling.is_none() {
            missing.push(rules::ROW_RULING);
        }
        missing
    }
}

#[derive(Clone, Debug)]
pub struct KeyEntry {
    pub id: String,
    pub visible: bool,
    pub fingerprint: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Revision {
    pub prediction: Option<String>,
    pub observation: Option<String>,
    pub claim_type: Option<ClaimType>,
    pub text: String,
    pub refs: Vec<String>,
    pub basis: Option<Basis>,
    #[serde(default)]
    pub subject: Option<Subject>,
    pub state: Option<AssumptionState>,
    pub row: Option<RowFields>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Criterion {
    pub id: String,
    pub text: String,
    pub after_arguing: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Lens {
    pub id: String,
    pub text: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Requirement {
    pub id: String,
    pub text: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Assessment {
    pub id: String,
    pub requirement: String,
    pub branch: String,
    pub fit: Fit,
    pub reason: String,
    #[serde(default)]
    pub refs: Vec<String>,
    pub basis: Option<Basis>,
    #[serde(default)]
    pub subject: Option<Subject>,
    #[serde(default)]
    pub depends_on: Vec<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Branch {
    pub id: String,
    pub label: String,
    pub hypothesis: String,
    pub confidence: Option<f64>,
    pub evidence_at_confidence: usize,
    pub unexplained: bool,
    pub from: Option<String>,
    pub next_node: usize,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Node {
    pub over: Option<String>,
    pub prediction: Option<String>,
    pub observation: Option<String>,
    pub claim_type: Option<ClaimType>,
    pub answer_to: Option<String>,
    pub id: String,
    pub branch: Option<String>,
    pub kind: NodeKind,
    pub text: String,
    pub confidence: Option<f64>,
    pub refs: Vec<String>,
    pub basis: Option<Basis>,
    #[serde(default)]
    pub subject: Option<Subject>,
    pub depends_on: Vec<String>,
    pub critical: bool,
    pub state: Option<AssumptionState>,
    pub check: Option<String>,
    pub row: Option<RowFields>,
    pub history: Vec<Revision>,
    #[serde(default)]
    pub stated_at: usize,
    #[serde(default)]
    pub checked_at: usize,
    pub flagged: bool,
}

impl Node {
    pub fn measured(&self) -> bool {
        measured(self.basis, self.subject)
    }

    pub fn ran_original(&self) -> bool {
        self.basis == Some(Basis::Ran) && !self.measured()
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Link {
    pub id: String,
    pub from: String,
    pub to: String,
    pub kind: LinkKind,
    #[serde(default)]
    pub stated_at: usize,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Score {
    pub id: String,
    pub criterion: String,
    pub branch: String,
    pub rating: Rating,
    pub reason: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Walk {
    pub id: String,
    pub lens: String,
    pub target: Option<String>,
    pub note: String,
    pub refs: Vec<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Record {
    pub outcome: Outcome,
    pub gaps: Vec<String>,
    pub summary: String,
    pub verdict: Option<VerdictKind>,
    pub chosen: Option<String>,
    pub parts: Vec<(String, String)>,
    pub framing: Option<String>,
    pub reasons: Vec<(String, String)>,
    pub flip: Option<String>,
    pub traps: Vec<(String, String)>,
    pub brings: Vec<(String, Vec<String>)>,
    pub check_items: Vec<String>,
    pub owner_questions: Vec<String>,
    pub open_assumptions: Vec<String>,
    pub flagged: Vec<String>,
    pub causes: Vec<String>,
}

impl Record {
    pub(crate) fn selected(&self) -> Vec<String> {
        match self.verdict {
            Some(VerdictKind::Pick) => self.chosen.iter().cloned().collect(),
            Some(VerdictKind::Merge) => self.parts.iter().map(|(id, _)| id.clone()).collect(),
            _ => Vec::new(),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Versus {
    pub id: String,
    pub criterion: String,
    pub winner: String,
    pub loser: String,
    pub even: bool,
    pub reason: String,
}

impl Versus {
    pub fn settles(&self, criterion: &str, one: &str, other: &str) -> bool {
        self.criterion == criterion
            && ((self.winner == one && self.loser == other)
                || (self.winner == other && self.loser == one))
    }

    pub fn current(&self, pairs: &[(String, String, String)]) -> bool {
        pairs
            .iter()
            .any(|(criterion, one, other)| self.settles(criterion, one, other))
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct NudgeState {
    pub challenges: Vec<Challenge>,
    #[serde(skip)]
    pub nudged_last: bool,
    #[serde(skip)]
    pub budget_nudged: bool,
    #[serde(skip)]
    pub held: Vec<(NudgeCode, Vec<String>)>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Session {
    pub project: Option<String>,
    pub milestone: Option<String>,
    pub initial_kind: Kind,
    #[serde(skip, default = "Instant::now")]
    pub started_at: Instant,
    #[serde(skip)]
    pub metrics: crate::stats::Metrics,
    #[serde(skip)]
    pub id: String,
    pub problem: String,
    pub kind: Kind,
    pub client: Option<String>,
    pub status: Status,
    pub criteria: Vec<Criterion>,
    pub lenses: Vec<Lens>,
    pub branches: Vec<Branch>,
    pub nodes: Vec<Node>,
    pub links: Vec<Link>,
    pub scores: Vec<Score>,
    pub walks: Vec<Walk>,
    pub versus: Vec<Versus>,
    #[serde(default)]
    pub requirements: Vec<Requirement>,
    #[serde(default)]
    pub assessments: Vec<Assessment>,
    pub record: Option<Record>,
    #[serde(skip)]
    pub run_label: Option<String>,
    #[serde(skip)]
    pub keys: HashMap<String, KeyEntry>,
    #[serde(skip)]
    pub trunk_serial: usize,
    #[serde(skip)]
    pub serial: usize,
    #[serde(skip)]
    pub steps: usize,
    pub nudges: NudgeState,
    #[serde(skip, default = "Instant::now")]
    pub last_activity: Instant,
}

pub struct Standings<'a> {
    session: &'a Session,
    pub totals: Vec<(String, usize)>,
}

impl Standings<'_> {
    fn highest(&self, eligible: impl Fn(&str) -> bool) -> Vec<String> {
        let candidates = self.totals.iter().filter(|(id, _)| eligible(id));
        let top = candidates.clone().map(|(_, score)| *score).max();
        candidates
            .filter(|(_, score)| Some(*score) == top)
            .map(|(id, _)| id.clone())
            .collect()
    }

    pub(crate) fn leading(&self) -> Vec<String> {
        self.highest(|id| self.session.eligible(id))
    }

    pub(crate) fn leader(&self) -> Option<String> {
        let mut leaders = self.leading();
        (leaders.len() == 1 && !self.session.scores.is_empty()).then(|| leaders.remove(0))
    }

    pub fn challengers(&self, chosen: &str, kept: &[String]) -> Vec<(String, Option<String>)> {
        self.highest(|id| {
            id != chosen && !kept.iter().any(|other| other == id) && self.session.eligible(id)
        })
        .into_iter()
        .map(|id| {
            let edge = self.session.advantage(chosen, &id);
            (id, edge)
        })
        .collect()
    }
}

impl Session {
    pub fn rival_promoted(&self, node: &Node) -> bool {
        rules::kind_rule(self.initial_kind)
            .promotes
            .contains(&self.kind)
            && node.kind == NodeKind::Rival
            && self
                .branches
                .iter()
                .any(|b| b.from.as_ref() == Some(&node.id))
    }
    pub fn question_states(&self) -> Vec<ChallengeState> {
        self.nudges.challenges.iter().map(|q| q.state).collect()
    }
    pub fn new(
        id: String,
        problem: String,
        kind: Kind,
        client: Option<String>,
        now: Instant,
    ) -> Self {
        Self {
            id,
            problem,
            kind,
            client,
            initial_kind: kind,
            started_at: now,
            metrics: crate::stats::Metrics::default(),
            project: None,
            milestone: None,
            status: Status::Open,
            criteria: Vec::new(),
            lenses: Vec::new(),
            branches: Vec::new(),
            nodes: Vec::new(),
            links: Vec::new(),
            scores: Vec::new(),
            walks: Vec::new(),
            versus: Vec::new(),
            requirements: Vec::new(),
            assessments: Vec::new(),
            record: None,
            run_label: None,
            keys: HashMap::new(),
            trunk_serial: 0,
            serial: 0,
            steps: 0,
            nudges: NudgeState::default(),
            last_activity: now,
        }
    }

    pub fn only_line(&self) -> bool {
        let trunk =
            rules::kind_rule(self.kind).trunk_is_line && self.nodes_on(None).next().is_some();
        self.branches.len() + usize::from(trunk) <= 1
    }

    pub fn next_branch_id(&self) -> String {
        rules::BRANCH_IDS
            .get(self.branches.len())
            .map_or_else(String::new, |id| (*id).to_string())
    }

    pub fn names(&self, kind: IdKind) -> Vec<(&String, &String)> {
        match kind {
            IdKind::Branch => self
                .branches
                .iter()
                .map(|branch| (&branch.id, &branch.label))
                .collect(),
            IdKind::Criterion => self
                .criteria
                .iter()
                .map(|criterion| (&criterion.id, &criterion.text))
                .collect(),
            IdKind::Lens => self
                .lenses
                .iter()
                .map(|lens| (&lens.id, &lens.text))
                .collect(),
            IdKind::Requirement => self
                .requirements
                .iter()
                .map(|requirement| (&requirement.id, &requirement.text))
                .collect(),
            IdKind::Node => Vec::new(),
        }
    }

    pub fn find(&self, reference: &str, kind: IdKind) -> Option<String> {
        self.find_exact(reference, kind).or_else(|| {
            reference
                .split_whitespace()
                .next()
                .filter(|first| *first != reference.trim())
                .and_then(|first| self.find_id(first, kind))
        })
    }

    pub fn find_exact(&self, reference: &str, kind: IdKind) -> Option<String> {
        self.find_id(reference, kind).or_else(|| {
            let trimmed = reference.trim();
            let mut named = self
                .names(kind)
                .into_iter()
                .filter(|(_, name)| name.eq_ignore_ascii_case(trimmed));
            match (named.next(), named.next()) {
                (Some((id, _)), None) => Some(id.clone()),
                _ => None,
            }
        })
    }

    fn find_id(&self, reference: &str, kind: IdKind) -> Option<String> {
        let trimmed = reference.trim();
        let key = self.keys.get(trimmed);
        let matches = |id: &&String| {
            key.is_some_and(|entry| entry.id == **id) || id.eq_ignore_ascii_case(trimmed)
        };
        match kind {
            IdKind::Branch => self.branches.iter().map(|b| &b.id).find(matches),
            IdKind::Node => self.nodes.iter().map(|n| &n.id).find(matches),
            IdKind::Criterion => self.criteria.iter().map(|c| &c.id).find(matches),
            IdKind::Lens => self.lenses.iter().map(|l| &l.id).find(matches),
            IdKind::Requirement => self.requirements.iter().map(|r| &r.id).find(matches),
        }
        .cloned()
    }

    pub fn on_only_line(&self, id: &str) -> bool {
        let Some(node) = self.node(id) else {
            return false;
        };
        self.only_line()
            && match &node.branch {
                Some(branch) => self.branches.iter().any(|only| &only.id == branch),
                None => self.branches.is_empty() || rules::kind_rule(self.kind).trunk_is_line,
            }
    }

    pub fn branch(&self, id: &str) -> Option<&Branch> {
        self.branches.iter().find(|branch| branch.id == id)
    }

    pub fn branch_mut(&mut self, id: &str) -> Option<&mut Branch> {
        self.branches.iter_mut().find(|branch| branch.id == id)
    }

    pub fn node(&self, id: &str) -> Option<&Node> {
        self.nodes.iter().find(|node| node.id == id)
    }

    pub fn node_mut(&mut self, id: &str) -> Option<&mut Node> {
        self.nodes.iter_mut().find(|node| node.id == id)
    }

    pub fn score(&self, criterion: &str, branch: &str) -> Option<&Score> {
        self.scores
            .iter()
            .find(|score| score.criterion == criterion && score.branch == branch)
    }

    pub fn nodes_on<'a>(&'a self, branch: Option<&'a str>) -> impl Iterator<Item = &'a Node> + 'a {
        self.nodes
            .iter()
            .filter(move |node| node.branch.as_deref() == branch)
    }

    pub fn nodes_of(&self, kind: NodeKind) -> impl Iterator<Item = &Node> {
        self.nodes.iter().filter(move |node| node.kind == kind)
    }

    pub fn versus_between(&self, criterion: &str, one: &str, other: &str) -> Option<&Versus> {
        self.versus
            .iter()
            .find(|entry| entry.settles(criterion, one, other))
    }

    pub fn tie_pairs(&self) -> Vec<(String, String, String)> {
        let mut pairs = Vec::new();
        for (criterion, tied) in self.ties() {
            for (index, one) in tied.iter().enumerate() {
                for other in &tied[index + 1..] {
                    pairs.push((criterion.clone(), one.clone(), other.clone()));
                }
            }
        }
        pairs
    }

    pub fn prune_versus(&mut self) {
        if self.versus.is_empty() {
            return;
        }
        let pairs = self.tie_pairs();
        self.versus.retain(|entry| entry.current(&pairs));
    }

    pub fn assessment(&self, requirement: &str, branch: &str) -> Option<&Assessment> {
        self.assessments
            .iter()
            .find(|entry| entry.requirement == requirement && entry.branch == branch)
    }

    pub fn open_tie_pairs(&self) -> Vec<(String, String, String)> {
        self.tie_pairs()
            .into_iter()
            .filter(|(criterion, one, other)| self.versus_between(criterion, one, other).is_none())
            .collect()
    }

    pub fn ties(&self) -> Vec<(String, Vec<String>)> {
        self.criteria
            .iter()
            .filter_map(|criterion| {
                let rated: Vec<(&str, usize)> = self
                    .branches
                    .iter()
                    .filter(|branch| self.eligible(&branch.id))
                    .filter_map(|branch| {
                        self.score(&criterion.id, &branch.id)
                            .map(|score| (branch.id.as_str(), rules::points(score.rating)))
                    })
                    .collect();
                let top = rated.iter().map(|(_, points)| *points).max()?;
                let tied: Vec<String> = rated
                    .iter()
                    .filter(|(_, points)| *points == top)
                    .map(|(id, _)| (*id).to_string())
                    .collect();
                (tied.len() > 1).then(|| (criterion.id.clone(), tied))
            })
            .collect()
    }

    pub fn totals(&self) -> Vec<(String, usize)> {
        self.branches
            .iter()
            .map(|branch| {
                let rated: usize = self
                    .scores
                    .iter()
                    .filter(|score| score.branch == branch.id)
                    .map(|score| rules::points(score.rating))
                    .sum();
                let won = self
                    .versus
                    .iter()
                    .filter(|entry| !entry.even && entry.winner == branch.id)
                    .count();
                (branch.id.clone(), rated + won)
            })
            .collect()
    }

    pub fn leader(&self) -> Option<String> {
        self.standings().leader()
    }

    pub fn standings(&self) -> Standings<'_> {
        Standings {
            session: self,
            totals: self.totals(),
        }
    }

    fn advantage(&self, chosen: &str, rival: &str) -> Option<String> {
        self.criteria
            .iter()
            .filter_map(|c| {
                let a = rules::points(self.score(&c.id, chosen)?.rating);
                let b = rules::points(self.score(&c.id, rival)?.rating);
                (b > a).then(|| (c.id.clone(), b - a))
            })
            .max_by(|(a, x), (b, y)| x.cmp(y).then_with(|| b.cmp(a)))
            .map(|(id, _)| id)
    }

    pub fn count_on(&self, branch: &str, kind: Option<NodeKind>) -> usize {
        self.nodes_on(Some(branch))
            .filter(|node| kind.is_none_or(|wanted| node.kind == wanted))
            .count()
    }

    pub fn tip(&self, branch: Option<&str>) -> Option<String> {
        self.nodes_on(branch).last().map(|node| node.id.clone())
    }

    pub fn next_node_id(&mut self, branch: Option<&str>) -> String {
        match branch.and_then(|id| self.branch_mut(id)) {
            Some(branch) => {
                let id = format!("{}{}", branch.id, branch.next_node);
                branch.next_node += 1;
                id
            }
            None => {
                self.trunk_serial += 1;
                format!("{}{}", rules::TRUNK_PREFIX, self.trunk_serial)
            }
        }
    }

    pub fn next_serial(&mut self, prefix: &str) -> String {
        self.serial += 1;
        format!("{prefix}{}", self.serial)
    }

    pub fn downstream(&self, id: &str) -> Vec<String> {
        let mut found: Vec<String> = Vec::new();
        let mut frontier = vec![id.to_string()];
        while let Some(current) = frontier.pop() {
            let dependents = self
                .nodes
                .iter()
                .filter(|node| node.depends_on.contains(&current))
                .map(|node| node.id.clone());
            let supported = self
                .links
                .iter()
                .filter(|link| link.kind == LinkKind::Supports && link.from == current)
                .map(|link| link.to.clone());
            for next in dependents.chain(supported) {
                if next != id && !found.contains(&next) {
                    found.push(next.clone());
                    frontier.push(next);
                }
            }
        }
        found
    }

    pub fn affected(&self, id: &str) -> Vec<String> {
        let mut found = self.downstream(id);
        let roots: Vec<&str> = std::iter::once(id)
            .chain(found.iter().map(String::as_str))
            .collect();
        let branches: Vec<String> = self
            .branches
            .iter()
            .filter(|branch| {
                branch
                    .from
                    .as_deref()
                    .is_some_and(|from| roots.contains(&from))
            })
            .map(|branch| branch.id.clone())
            .collect();
        found.extend(branches);
        found
    }

    pub(crate) fn others(&self, kept: &[String]) -> Vec<&str> {
        self.branches
            .iter()
            .map(|branch| branch.id.as_str())
            .filter(|id| !kept.iter().any(|kept| kept == id))
            .collect()
    }

    pub(crate) fn kept(&self, record: &Record) -> Vec<String> {
        if rules::kind_rule(self.kind).names_cause {
            record
                .causes
                .iter()
                .filter_map(|id| self.node(id)?.branch.clone())
                .collect()
        } else {
            record.selected()
        }
    }

    pub(crate) fn rejected(&self, record: &Record) -> Vec<&str> {
        let kept = self.kept(record);
        if kept.is_empty() {
            Vec::new()
        } else {
            self.others(&kept)
        }
    }

    pub(crate) fn reached(&self, id: &str) -> Vec<String> {
        std::iter::once(id.to_string())
            .chain(self.affected(id))
            .filter_map(|id| match self.node(&id) {
                Some(node) => node.branch.clone(),
                None => Some(id),
            })
            .collect()
    }

    pub(crate) fn confined(&self, id: &str, branches: &[&str]) -> bool {
        let reached = self.reached(id);
        !reached.is_empty() && reached.iter().all(|id| branches.contains(&id.as_str()))
    }

    pub fn cross_branch_links(&self) -> Vec<&Link> {
        let branch_of = |id: &str| self.node(id).map(|node| node.branch.clone());
        self.links
            .iter()
            .filter(|link| branch_of(&link.from) != branch_of(&link.to))
            .collect()
    }

    pub fn flagged_nodes(&self) -> Vec<String> {
        self.nodes
            .iter()
            .filter(|node| node.flagged)
            .map(|node| node.id.clone())
            .collect()
    }

    pub fn flagged_branches(&self) -> Vec<String> {
        let rests_on_false = |branch: &Branch| {
            branch
                .from
                .as_deref()
                .and_then(|from| self.node(from))
                .is_some_and(|node| {
                    node.flagged || self.check_state(node) == Some(AssumptionState::Falsified)
                })
        };
        self.branches
            .iter()
            .filter(|branch| {
                rests_on_false(branch) || self.nodes_on(Some(&branch.id)).any(|node| node.flagged)
            })
            .map(|branch| branch.id.clone())
            .collect()
    }

    pub fn unverified(&self, critical_only: bool) -> Vec<String> {
        self.nodes
            .iter()
            .filter(|node| self.check_state(node) == Some(AssumptionState::Unverified))
            .filter(|node| !critical_only || node.critical)
            .map(|node| node.id.clone())
            .collect()
    }
}
