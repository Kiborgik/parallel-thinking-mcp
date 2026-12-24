use crate::archive::Archive;
use crate::retention::Retention;
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};

use serde::Deserialize;
use serde_json::Value;

use crate::engine::{self, Events, Phase, Refusal};
use crate::input::{ConcludeInput, Item, OpKind, StartInput, View};
use crate::model::{IdKind, NodeKind, RowFields, Session, Status, wire};
use crate::render::{self, minutes};
use crate::rules::{self, NudgeCode, RefusalCode, fill};
use crate::stats::{Metrics, Stats};
use crate::store::Store;

#[derive(Clone, Copy, Debug)]
pub struct Limits {
    pub max_sessions: usize,
    pub max_nodes: usize,
    pub active_ttl: Duration,
    pub concluded_ttl: Duration,
    pub history_days: u32,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            max_sessions: rules::MAX_SESSIONS,
            max_nodes: rules::MAX_NODES,
            active_ttl: Duration::from_secs(rules::ACTIVE_TTL_SECS),
            concluded_ttl: Duration::from_secs(rules::CONCLUDED_TTL_SECS),
            history_days: 0,
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct Answer {
    pub archived: Option<bool>,
    pub text: String,
    pub refused: Option<RefusalCode>,
    pub nudge: Option<NudgeCode>,
    pub created: Vec<String>,
    pub session: Option<String>,
    pub listed: Vec<String>,
    pub item: Option<String>,
    pub example: Option<String>,
    pub open_count: usize,
    pub next_offset: Option<usize>,
}

impl Answer {
    fn refused(refusal: &Refusal) -> Self {
        Self {
            text: render::refusal(refusal),
            refused: Some(refusal.code),
            item: refusal.item.clone(),
            example: refusal.example.clone(),
            ..Self::default()
        }
    }

    fn about(session: &Session, text: String) -> Self {
        Self {
            text,
            session: Some(session.id.clone()),
            ..Self::default()
        }
    }
}

fn node_alias(mut value: Value) -> Value {
    if let Some(object) = value.as_object_mut()
        && !object.contains_key(rules::KIND_FIELD)
        && let Some(op) = object
            .get(rules::ITEM_FIELDS[0])
            .and_then(Value::as_str)
            .map(str::to_string)
        && NodeKind::ALL.iter().any(|kind| wire(kind) == op)
    {
        object.insert(rules::KIND_FIELD.to_string(), Value::String(op));
        object.insert(
            rules::ITEM_FIELDS[0].to_string(),
            Value::String(wire(&OpKind::Node)),
        );
    }
    value
}

fn parse(items: Vec<Value>) -> Result<Vec<Item>, Refusal> {
    items
        .into_iter()
        .map(node_alias)
        .enumerate()
        .map(|(index, value)| {
            Item::deserialize(&value).map_err(|error| {
                let refusal = match unknown_field(&value) {
                    Some((reason, example)) => {
                        Refusal::new(RefusalCode::BadItem, &[reason]).or_example(example)
                    }
                    None => Refusal::new(RefusalCode::BadItem, &[error.to_string()]),
                };
                refusal.at(&fill(rules::ITEM_LABEL, &[(index + 1).to_string()]))
            })
        })
        .collect()
}

fn concludes(name: &str) -> bool {
    name != rules::SESSION_FIELD
        && schemars::schema_for!(ConcludeInput)
            .as_value()
            .get("properties")
            .and_then(Value::as_object)
            .is_some_and(|properties| properties.contains_key(name))
}

fn unknown_field(value: &Value) -> Option<(String, &'static str)> {
    let object = value.as_object()?;
    let op = OpKind::deserialize(object.get(rules::ITEM_FIELDS[0])?).ok()?;
    let known = |name: &str| {
        rules::ITEM_FIELDS
            .iter()
            .chain(&rules::FIELD_ALIASES)
            .copied()
            .chain(rules::OP_FIELDS.iter().flat_map(rules::OpFields::takes))
            .any(|field| field == name)
    };
    let name = object.keys().find(|name| !known(name))?;
    let fields = rules::op_fields(op);
    if RowFields::NAMES.contains(&name.as_str()) {
        return Some((
            fill(rules::FIELD_HOME, &[name.as_str()]),
            rules::ROW_EXAMPLE,
        ));
    }
    if concludes(name) {
        return Some((
            fill(rules::FIELD_CONCLUDE, &[name.as_str()]),
            rules::CONCLUDE_EXAMPLE,
        ));
    }
    let takes: Vec<&str> = fields.takes().collect();
    Some((
        fill(
            rules::FIELD_UNKNOWN,
            &[name.clone(), wire(&op), takes.join(rules::ID_SEPARATOR)],
        ),
        fields.example,
    ))
}

#[test]
fn live_minutes_round_partial_periods_up() {
    for (secs, expected) in [(0, 0), (5, 1), (60, 1), (61, 2), (1800, 30)] {
        assert_eq!(minutes(Duration::from_secs(secs)), expected);
    }
}

fn touch(session: &mut Session) {
    if session.status == Status::Open {
        session.last_activity = Instant::now();
    }
}

pub struct Service {
    store: Store,
    limits: Limits,
    stats: Mutex<Stats>,
    retention: Mutex<Retention>,
}

impl Service {
    pub fn new(limits: Limits) -> Self {
        Self {
            store: Store::default(),
            limits,
            stats: Mutex::new(Stats::default()),
            retention: Mutex::default(),
        }
    }
    pub fn with_archive(limits: Limits, archive: Archive) -> Self {
        Self {
            retention: Mutex::new(Retention::new(archive)),
            ..Self::new(limits)
        }
    }
    fn retention(&self) -> MutexGuard<'_, Retention> {
        self.retention
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    pub fn start(&self, input: StartInput, client: Option<String>) -> Answer {
        let now = Instant::now();
        let kind = input.kind;
        let created = self.store.create(
            self.limits.max_sessions,
            |id| engine::start(id, input, client, self.limits.max_nodes, now),
            |session, applied| {
                let progress = engine::progress(session);
                Answer {
                    created: applied.created.clone(),
                    ..Answer::about(
                        session,
                        render::started(session, &applied.created, &progress),
                    )
                }
            },
        );
        match created {
            Ok(answer) => {
                self.count(|stats| stats.started.bump(kind));
                answer
            }
            Err(refusal) => self.refuse(&refusal),
        }
    }

    pub fn preflight(&self, id: &str, items: Vec<Value>) -> Answer {
        self.on(id, |session| {
            let count = items.len();
            engine::prepare_add(
                session,
                parse(items)?,
                self.limits.max_nodes,
                Instant::now(),
            )?;
            Ok(Answer::about(
                session,
                fill(rules::PREFLIGHT_OK, &[count.to_string()]),
            ))
        })
    }

    pub fn add(&self, id: &str, items: Vec<Value>) -> Answer {
        let max_nodes = self.limits.max_nodes;
        self.on(id, |session| {
            let (applied, progress) =
                engine::apply(session, parse(items)?, max_nodes, Instant::now())?;
            let before = session.question_states();
            engine::answered(session, &applied.changes, None);
            session.metrics.write(&applied);
            let nudge = engine::nudge(session, Phase::Add, &applied.events, max_nodes);
            self.count(|stats| stats.wrote(&before, session, &applied.events.versus));
            let text = render::write(&applied, &progress, nudge.as_ref());
            Ok(Answer {
                nudge: nudge.map(|nudge| nudge.code),
                created: applied.created,
                ..Answer::about(session, text)
            })
        })
    }

    pub fn compare(&self, id: &str) -> Answer {
        let max_nodes = self.limits.max_nodes;
        self.on(id, |session| {
            touch(session);
            let before = session.question_states();
            let progress = engine::progress(session);
            let nudge = engine::nudge(session, Phase::Compare, &Events::default(), max_nodes);
            self.count(|stats| stats.wrote(&before, session, &[]));
            let text = render::compare(session, &progress, nudge.as_ref());
            Ok(Answer {
                nudge: nudge.map(|nudge| nudge.code),
                ..Answer::about(session, text)
            })
        })
    }

    pub fn conclude(&self, id: &str, input: ConcludeInput) -> Answer {
        let max_nodes = self.limits.max_nodes;
        let kept = minutes(self.limits.concluded_ttl);
        let mut retention = self.retention();
        let mut snapshot = None;
        let mut answer = self.on(id, |session| {
            let before = session.question_states();
            engine::conclude(session, input, max_nodes, Instant::now())?;
            let text = render::concluded(session, kept);
            let metrics = Metrics::completion(session, text.len());
            self.count(|stats| {
                stats.wrote(&before, session, &[]);
                stats.concluded.bump(session.initial_kind);
                stats.metrics.accumulate(&metrics);
            });
            if self.limits.history_days != 0 {
                snapshot = Some((session.clone(), metrics));
            }
            Ok(Answer::about(session, text))
        });
        if answer.refused.is_none() {
            answer.archived = snapshot.map(|(session, metrics)| {
                retention.save(session, metrics, self.limits.history_days)
            });
            let state = match answer.archived {
                Some(true) => rules::ARCHIVE_SAVED,
                Some(false) => rules::ARCHIVE_FAILED,
                None => rules::ARCHIVE_DISABLED,
            };
            answer.text.push_str(rules::SEPARATOR);
            answer.text.push_str(state);
        }
        answer
    }

    pub fn show(&self, id: Option<&str>, view: View, branch: Option<&str>) -> Answer {
        self.on(id.unwrap_or_default(), |session| {
            touch(session);
            let progress = engine::progress(session);
            let text = match view {
                View::Brief => render::brief(session, &progress),
                View::Full => render::full(session, &progress),
                View::Markdown => render::markdown(session, &progress),
                View::Branch => {
                    let wanted = branch
                        .map(str::trim)
                        .filter(|wanted| !wanted.is_empty())
                        .ok_or_else(|| {
                            Refusal::new(RefusalCode::Missing, &["branch", rules::HINT_REFERENCE])
                        })?;
                    session
                        .find(wanted, IdKind::Branch)
                        .and_then(|found| render::branch(session, &found, &progress))
                        .ok_or_else(|| Refusal::unknown(wanted, IdKind::Branch))?
                }
            };
            Ok(Answer::about(session, text))
        })
    }

    pub fn drop_session(&self, id: &str) -> Answer {
        let mut retention = self.retention();
        if retention.remove(id).is_err() {
            return self.refuse(&Refusal::new::<&str>(RefusalCode::ArchiveDelete, &[]));
        }
        if self.store.remove(id) {
            Answer {
                text: fill(rules::DROPPED, &[id.trim()]),
                ..Answer::default()
            }
        } else {
            self.refuse(&self.unknown_session(id))
        }
    }

    fn unknown_session(&self, id: &str) -> Refusal {
        let id = id.trim();
        if id.is_empty() {
            return Refusal::new(
                RefusalCode::Missing,
                &[rules::SESSION_FIELD, rules::LIVE_HANDLE],
            );
        }
        Refusal::new(
            RefusalCode::UnknownSession,
            &[
                id.to_string(),
                minutes(self.limits.active_ttl).to_string(),
                minutes(self.limits.concluded_ttl).to_string(),
            ],
        )
    }

    pub fn stats_data(&self) -> Stats {
        self.stats
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }

    pub fn stats(&self) -> Answer {
        Answer {
            text: render::stats(&self.stats_data()),
            ..Answer::default()
        }
    }

    fn count(&self, change: impl FnOnce(&mut Stats)) {
        change(
            &mut self
                .stats
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner),
        );
    }

    pub(crate) fn refuse(&self, refusal: &Refusal) -> Answer {
        self.count(|stats| stats.refused.bump(refusal.code));
        Answer::refused(refusal)
    }

    pub fn sweep(&self, now: Instant) -> usize {
        let mut retention = self.retention();
        retention.retry_pending();
        let removed = self
            .store
            .sweep(now, self.limits.active_ttl, self.limits.concluded_ttl);
        retention.sweep(&self.store);
        removed
    }

    pub fn sessions(&self) -> Answer {
        self.sessions_page(false, 0, rules::PAGE_DEFAULT)
    }

    pub fn sessions_page(&self, open_only: bool, offset: usize, limit: usize) -> Answer {
        let now = Instant::now();
        let (rows, open_count, next_offset) = self.store.page(open_only, offset, limit, |s| {
            render::list_line(s, now, self.limits.concluded_ttl)
        });
        let mut lines: Vec<_> = rows.iter().map(|(_, s)| s.clone()).collect();
        if lines.is_empty() {
            lines.push(rules::NO_SESSIONS.to_string());
        }
        lines.push(match next_offset {
            Some(next) => fill(
                rules::PAGE_INFO,
                &[open_count.to_string(), next.to_string()],
            ),
            None => fill(rules::PAGE_LAST, &[open_count.to_string()]),
        });
        Answer {
            text: lines.join("\n"),
            open_count,
            next_offset,
            listed: rows.into_iter().map(|(id, _)| id).collect(),
            ..Answer::default()
        }
    }

    fn on(&self, id: &str, action: impl FnOnce(&mut Session) -> Result<Answer, Refusal>) -> Answer {
        match self.store.with(id, action) {
            Some(Ok(answer)) => answer,
            Some(Err(refusal)) => self.refuse(&refusal),
            None => self.refuse(&self.unknown_session(id)),
        }
    }
}
