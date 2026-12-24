use std::collections::HashMap;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::archive::{Archive, CompletedSession};
use crate::model::Session;
use crate::rules;
use crate::stats::Metrics;
use crate::store::{Store, new_id};

#[derive(Default)]
pub struct Retention {
    archive: Option<Archive>,
    copies: HashMap<String, String>,
    pending: HashMap<String, CompletedSession>,
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

impl Retention {
    pub fn new(archive: Archive) -> Self {
        let retention = Self {
            archive: Some(archive),
            ..Self::default()
        };
        retention.prune(now());
        retention
    }

    fn prune(&self, at: u64) {
        if let Some(db) = &self.archive
            && let Err(err) = db.prune(at)
        {
            eprintln!("{err}");
        }
    }

    pub fn save(&mut self, mut session: Session, metrics: Metrics, days: u32) -> bool {
        let live_id = std::mem::take(&mut session.id);
        session.keys.clear();
        let closed_at = now();
        let snapshot = CompletedSession {
            id: String::new(),
            closed_at,
            expires_at: closed_at + u64::from(days) * rules::DAY_SECONDS,
            session,
            metrics,
        };
        self.pending.insert(live_id.clone(), snapshot);
        self.retry(&live_id)
    }

    fn retry(&mut self, live_id: &str) -> bool {
        let (Some(db), Some(snapshot)) = (&self.archive, self.pending.get_mut(live_id)) else {
            return false;
        };
        if snapshot.id.is_empty() {
            let Ok(id) = new_id() else { return false };
            snapshot.id = format!("{}{id}", rules::HISTORY_ID_PREFIX);
        }
        if db.save(snapshot).is_err() {
            return false;
        }
        self.copies.insert(live_id.to_owned(), snapshot.id.clone());
        self.pending.remove(live_id);
        true
    }

    pub fn remove(&mut self, id: &str) -> Result<(), String> {
        if let (Some(db), Some(saved)) = (&self.archive, self.copies.get(id)) {
            db.delete(saved)?;
        }
        self.copies.remove(id);
        self.pending.remove(id);
        Ok(())
    }

    pub fn retry_pending(&mut self) {
        let at = now();
        self.pending.retain(|_, s| s.expires_at > at);
        for id in self.pending.keys().cloned().collect::<Vec<_>>() {
            self.retry(&id);
        }
    }

    pub fn sweep(&mut self, store: &Store) {
        self.copies.retain(|id, _| store.with(id, |_| ()).is_some());
        self.pending
            .retain(|id, _| store.with(id, |_| ()).is_some());
        self.prune(now());
    }
}
