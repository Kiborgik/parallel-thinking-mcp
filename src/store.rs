use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use crate::engine::Refusal;
use crate::model::{Session, Status};
use crate::rules::{self, RefusalCode};

#[derive(Default)]
pub struct Store {
    sessions: Mutex<HashMap<String, Session>>,
}

impl Store {
    fn lock(&self) -> MutexGuard<'_, HashMap<String, Session>> {
        self.sessions.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn create<A, R>(
        &self,
        max_sessions: usize,
        make: impl FnOnce(String) -> Result<(Session, A), Refusal>,
        then: impl FnOnce(&mut Session, A) -> R,
    ) -> Result<R, Refusal> {
        let mut sessions = self.lock();
        if open_count(&sessions) >= max_sessions {
            return Err(Refusal::new(
                RefusalCode::SessionLimit,
                &[max_sessions.to_string()],
            ));
        }
        let id = fresh(new_id, |candidate| sessions.contains_key(candidate))?;
        let (mut session, made) = make(id.clone())?;
        if session.milestone.is_none() {
            session.run_label = Some(fresh(new_label, |candidate| {
                sessions
                    .values()
                    .any(|live| live.run_label.as_deref() == Some(candidate))
            })?);
        }
        let session = sessions.entry(id).or_insert(session);
        Ok(then(session, made))
    }

    pub fn with<R>(&self, id: &str, action: impl FnOnce(&mut Session) -> R) -> Option<R> {
        self.lock().get_mut(id).map(action)
    }

    pub fn each<R>(&self, view: impl Fn(&Session) -> R) -> Vec<R> {
        let sessions = self.lock();
        ordered(&sessions, false).into_iter().map(view).collect()
    }

    pub fn page(
        &self,
        open_only: bool,
        offset: usize,
        limit: usize,
        view: impl Fn(&Session) -> String,
    ) -> (Vec<(String, String)>, usize, Option<usize>) {
        let sessions = self.lock();
        let open_count = open_count(&sessions);
        let ordered = ordered(&sessions, open_only);
        let limit = limit.clamp(1, rules::PAGE_MAX);
        let end = offset.saturating_add(limit);
        let next = (end < ordered.len()).then_some(end);
        let rows = ordered
            .into_iter()
            .skip(offset)
            .take(limit)
            .map(|session| (session.id.clone(), view(session)))
            .collect();
        (rows, open_count, next)
    }

    pub fn remove(&self, id: &str) -> bool {
        self.lock().remove(id).is_some()
    }

    pub fn sweep(&self, now: Instant, active: Duration, concluded: Duration) -> usize {
        let mut sessions = self.lock();
        let before = sessions.len();
        sessions.retain(|_, session| {
            let ttl = if session.status == Status::Concluded {
                concluded
            } else {
                active
            };
            now.saturating_duration_since(session.last_activity) < ttl
        });
        before - sessions.len()
    }
}

fn open_count(sessions: &HashMap<String, Session>) -> usize {
    sessions
        .values()
        .filter(|session| session.status == Status::Open)
        .count()
}

fn ordered(sessions: &HashMap<String, Session>, open_only: bool) -> Vec<&Session> {
    let mut rows: Vec<_> = sessions
        .values()
        .filter(|session| !open_only || session.status == Status::Open)
        .collect();
    rows.sort_unstable_by_key(|session| (std::cmp::Reverse(session.last_activity), &session.id));
    rows
}

fn random(bytes: &mut [u8]) -> Result<(), Refusal> {
    getrandom::fill(bytes).map_err(|_| Refusal::new::<&str>(RefusalCode::Entropy, &[]))
}

fn fresh(
    mut draw: impl FnMut() -> Result<String, Refusal>,
    taken: impl Fn(&str) -> bool,
) -> Result<String, Refusal> {
    loop {
        let candidate = draw()?;
        if !taken(&candidate) {
            return Ok(candidate);
        }
    }
}

fn new_label() -> Result<String, Refusal> {
    let mut bytes = [0; 3];
    random(&mut bytes)?;
    let word = rules::RUN_LABEL_WORDS[usize::from(bytes[0]) % rules::RUN_LABEL_WORDS.len()];
    let (low, span) = rules::RUN_LABEL_NUMBERS;
    let number = low + u16::from_le_bytes([bytes[1], bytes[2]]) % span;
    Ok(rules::fill(
        rules::RUN_LABEL,
        &[word.to_string(), number.to_string()],
    ))
}

pub(crate) fn new_id() -> Result<String, Refusal> {
    let mut bytes = [0; rules::SESSION_ID_LEN / 2];
    random(&mut bytes)?;
    Ok(bytes
        .into_iter()
        .flat_map(|byte| [byte >> 4, byte & 15])
        .map(|digit| char::from(rules::SESSION_ID_ALPHABET[usize::from(digit)]))
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Kind;

    #[test]
    fn live_pages_order_equal_activity_by_handle() {
        let store = Store::default();
        let now = Instant::now();
        for (id, seconds, status) in [
            ("b", 1, Status::Open),
            ("a", 1, Status::Concluded),
            ("c", 2, Status::Open),
            ("d", 0, Status::Open),
        ] {
            let mut session = Session::new(
                id.into(),
                String::new(),
                Kind::Verify,
                None,
                now + Duration::from_secs(seconds),
            );
            session.status = status;
            store.lock().insert(id.into(), session);
        }
        let page = |open, offset| {
            let (rows, count, next) = store.page(open, offset, 2, |_| String::new());
            assert_eq!(count, 3);
            (rows.into_iter().map(|(id, _)| id).collect::<Vec<_>>(), next)
        };
        let (rows, next) = page(false, 0);
        assert_eq!(rows, ["c", "a"]);
        assert_eq!(next, Some(2));
        let (rows, next) = page(false, next.unwrap());
        assert_eq!(rows, ["b", "d"]);
        assert!(next.is_none());
        assert_eq!(page(true, 0).0, ["c", "b"]);
        assert_eq!(page(true, usize::MAX), (vec![], None));
    }

    #[test]
    fn a_taken_candidate_is_drawn_again() {
        let mut draws = ["taken", "free"].into_iter().map(String::from);
        let chosen = fresh(
            || Ok(draws.next().unwrap()),
            |candidate| candidate == "taken",
        );
        assert_eq!(chosen.unwrap(), "free");
    }
}
