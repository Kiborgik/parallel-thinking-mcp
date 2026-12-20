mod history;

use std::fmt::Display;
use std::path::{Path, PathBuf};
use std::time::Duration;

use clap::Args;
use rusqlite::types::Value;
use rusqlite::{Connection, OpenFlags, OptionalExtension, params, params_from_iter};
use serde::{Deserialize, Serialize};

use crate::model::{Kind, Outcome, Session, Status, wire};
use crate::rules;
use crate::stats::Metrics;

pub use history::{HistoryArgs, run};

const SCHEMA: &str = "
    CREATE TABLE IF NOT EXISTS completions (
        id TEXT PRIMARY KEY NOT NULL,
        closed_at INTEGER NOT NULL,
        expires_at INTEGER NOT NULL,
        project TEXT, milestone TEXT, client TEXT,
        kind TEXT NOT NULL, outcome TEXT NOT NULL,
        snapshot TEXT NOT NULL
    );
    CREATE INDEX IF NOT EXISTS history_order ON completions(closed_at, id);
    CREATE INDEX IF NOT EXISTS history_expiry ON completions(expires_at);
    CREATE INDEX IF NOT EXISTS history_project ON completions(project);
    CREATE INDEX IF NOT EXISTS history_milestone ON completions(milestone);
    CREATE INDEX IF NOT EXISTS history_client ON completions(client);
    CREATE INDEX IF NOT EXISTS history_kind ON completions(kind);
    CREATE INDEX IF NOT EXISTS history_outcome ON completions(outcome);";

#[derive(Clone, Debug)]
pub struct Archive {
    path: PathBuf,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CompletedSession {
    pub id: String,
    pub closed_at: u64,
    pub expires_at: u64,
    pub session: Session,
    pub metrics: Metrics,
}

#[derive(Args, Default)]
pub struct HistoryFilter {
    #[arg(long)]
    pub project: Option<String>,
    #[arg(long)]
    pub milestone: Option<String>,
    #[arg(long)]
    pub client: Option<String>,
    #[arg(long, value_parser = history::kind)]
    pub kind: Option<Kind>,
    #[arg(long, value_parser = history::outcome)]
    pub outcome: Option<Outcome>,
    #[arg(long, help = rules::HISTORY_SINCE)]
    pub since: Option<u64>,
    #[arg(long, help = rules::HISTORY_BEFORE)]
    pub before: Option<u64>,
    #[arg(long, help = rules::HISTORY_SEARCH)]
    pub search: Option<String>,
}

pub struct HistoryRow {
    pub id: String,
    pub closed_at: u64,
    pub expires_at: u64,
    pub project: Option<String>,
    pub milestone: Option<String>,
    pub client: Option<String>,
    pub kind: String,
    pub outcome: String,
    pub problem: String,
}

#[derive(Default)]
pub struct HistoryPage {
    pub rows: Vec<HistoryRow>,
    pub next_cursor: Option<String>,
}

#[derive(Default)]
pub struct HistoryStats {
    pub completions: usize,
    pub metrics: Metrics,
}

fn message(error: impl Display) -> String {
    error.to_string()
}

fn timestamp(value: u64) -> Result<i64, String> {
    i64::try_from(value).map_err(message)
}

fn history_id(value: &str) -> bool {
    value.strip_prefix('h').is_some_and(rules::is_session_id)
}

impl HistoryFilter {
    fn selection(&self, now: u64) -> Result<(String, Vec<Value>), String> {
        let mut sql = String::from(" FROM completions WHERE expires_at > ?");
        let mut values = vec![Value::Integer(timestamp(now)?)];
        for (column, value) in [
            ("project", self.project.clone()),
            ("milestone", self.milestone.clone()),
            ("client", self.client.clone()),
            ("kind", self.kind.as_ref().map(wire)),
            ("outcome", self.outcome.as_ref().map(wire)),
        ] {
            if let Some(value) = value {
                sql.push_str(&format!(" AND {column} = ?"));
                values.push(Value::Text(value));
            }
        }
        if let Some(since) = self.since {
            sql.push_str(" AND closed_at >= ?");
            values.push(Value::Integer(timestamp(since)?));
        }
        if let Some(before) = self.before {
            sql.push_str(" AND closed_at < ?");
            values.push(Value::Integer(timestamp(before)?));
        }
        if let Some(term) = &self.search {
            sql.push_str(
                " AND EXISTS (SELECT 1 FROM json_tree(snapshot, '$.session')
                          WHERE type = 'text' AND instr(atom, ?) > 0)",
            );
            values.push(Value::Text(term.clone()));
        }
        Ok((sql, values))
    }
}

fn history_root() -> Option<PathBuf> {
    let absolute = |key: &str| {
        std::env::var_os(key)
            .map(PathBuf::from)
            .filter(|path| path.is_absolute())
    };
    match std::env::consts::OS {
        "windows" => absolute("LOCALAPPDATA"),
        "macos" => absolute("HOME").map(|home| home.join("Library/Application Support")),
        _ => absolute("XDG_STATE_HOME")
            .or_else(|| absolute("HOME").map(|home| home.join(".local/state"))),
    }
}

impl Archive {
    pub fn local() -> Result<Self, String> {
        let root = history_root().ok_or(rules::HISTORY_LOCATION_ERROR)?;
        Self::open(&root.join(rules::SERVER_NAME).join(rules::HISTORY_FILE))
    }

    pub fn open(path: &Path) -> Result<Self, String> {
        Ok(Self {
            path: std::path::absolute(path).map_err(message)?,
        })
    }

    fn connect(&self, flags: OpenFlags) -> Result<Connection, String> {
        let db = Connection::open_with_flags(&self.path, flags).map_err(message)?;
        db.busy_timeout(Duration::from_millis(rules::HISTORY_BUSY_MS))
            .map_err(message)?;
        Ok(db)
    }

    fn existing(&self, flags: OpenFlags) -> Result<Option<Connection>, String> {
        self.path
            .try_exists()
            .map_err(message)?
            .then(|| self.connect(flags))
            .transpose()
    }

    pub fn save(&self, snapshot: &CompletedSession) -> Result<(), String> {
        let session = &snapshot.session;
        let record = session.record.as_ref().ok_or(rules::HISTORY_INVALID)?;
        if !history_id(&snapshot.id)
            || session.status != Status::Concluded
            || !session.id.is_empty()
            || !session.keys.is_empty()
            || snapshot.closed_at >= snapshot.expires_at
        {
            return Err(rules::HISTORY_INVALID.into());
        }
        let payload = serde_json::to_string(snapshot).map_err(message)?;
        if let Some(parent) = self.path.parent() {
            let mut directories = std::fs::DirBuilder::new();
            #[cfg(unix)]
            std::os::unix::fs::DirBuilderExt::mode(&mut directories, 0o700);
            directories
                .recursive(true)
                .create(parent)
                .map_err(message)?;
        }
        let mut db =
            self.connect(OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_CREATE)?;
        let tx = db
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(message)?;
        tx.execute_batch(SCHEMA).map_err(message)?;
        let inserted = tx.execute(
            "INSERT INTO completions (id, closed_at, expires_at, project, milestone, client, kind, outcome, snapshot)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?) ON CONFLICT(id) DO NOTHING",
            params![
                snapshot.id, snapshot.closed_at, snapshot.expires_at, session.project,
                session.milestone, session.client, wire(&session.kind), wire(&record.outcome), payload,
            ],
        ).map_err(message)?;
        if inserted == 0 {
            let matches: bool = tx
                .query_row(
                    "SELECT snapshot = ? FROM completions WHERE id = ?",
                    params![payload, snapshot.id],
                    |row| row.get(0),
                )
                .map_err(message)?;
            if !matches {
                return Err(rules::HISTORY_CONFLICT.into());
            }
        }
        tx.commit().map_err(message)
    }

    pub fn lookup(&self, id: &str, now: u64) -> Result<Option<CompletedSession>, String> {
        let Some(db) = self.existing(OpenFlags::SQLITE_OPEN_READ_ONLY)? else {
            return Ok(None);
        };
        let payload: Option<String> = db
            .query_row(
                "SELECT snapshot FROM completions WHERE id = ? AND expires_at > ?",
                params![id, now],
                |row| row.get(0),
            )
            .optional()
            .map_err(message)?;
        payload
            .map(|text| serde_json::from_str(&text).map_err(message))
            .transpose()
    }

    pub fn page(
        &self,
        filter: &HistoryFilter,
        now: u64,
        limit: usize,
        cursor: Option<&str>,
    ) -> Result<HistoryPage, String> {
        let (mut selection, mut values) = filter.selection(now)?;
        if let Some(cursor) = cursor {
            let (time, id) = cursor
                .split_once('.')
                .filter(|(_, id)| history_id(id))
                .ok_or(rules::HISTORY_CURSOR_ERROR)?;
            let time = time
                .parse::<u64>()
                .map_err(|_| rules::HISTORY_CURSOR_ERROR)?;
            selection.push_str(" AND (closed_at, id) < (?, ?)");
            values.extend([Value::Integer(timestamp(time)?), Value::Text(id.into())]);
        }
        let Some(db) = self.existing(OpenFlags::SQLITE_OPEN_READ_ONLY)? else {
            return Ok(HistoryPage::default());
        };
        let limit = limit.clamp(1, rules::PAGE_MAX);
        values.push(Value::Integer((limit + 1) as i64));
        let sql = format!(
            "SELECT id, closed_at, expires_at, project, milestone, client, kind, outcome,
                substr(json_extract(snapshot, '$.session.problem'), 1, {})
             {selection} ORDER BY closed_at DESC, id DESC LIMIT ?",
            rules::HISTORY_PREVIEW_CHARS
        );
        let mut statement = db.prepare(&sql).map_err(message)?;
        let mut rows = statement
            .query_map(params_from_iter(values), |row| {
                Ok(HistoryRow {
                    id: row.get(0)?,
                    closed_at: row.get(1)?,
                    expires_at: row.get(2)?,
                    project: row.get(3)?,
                    milestone: row.get(4)?,
                    client: row.get(5)?,
                    kind: row.get(6)?,
                    outcome: row.get(7)?,
                    problem: row.get(8)?,
                })
            })
            .map_err(message)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(message)?;
        let next_cursor = (rows.len() > limit).then(|| {
            rows.truncate(limit);
            let row = &rows[limit - 1];
            format!("{}.{}", row.closed_at, row.id)
        });
        Ok(HistoryPage { rows, next_cursor })
    }

    pub fn stats(&self, filter: &HistoryFilter, now: u64) -> Result<HistoryStats, String> {
        let (selection, values) = filter.selection(now)?;
        let mut result = HistoryStats::default();
        let Some(db) = self.existing(OpenFlags::SQLITE_OPEN_READ_ONLY)? else {
            return Ok(result);
        };
        let sql = format!("SELECT json_extract(snapshot, '$.metrics'){selection}");
        let mut statement = db.prepare(&sql).map_err(message)?;
        let rows = statement
            .query_map(params_from_iter(values), |row| row.get::<_, String>(0))
            .map_err(message)?;
        for row in rows {
            let metrics = serde_json::from_str(&row.map_err(message)?).map_err(message)?;
            result.metrics.accumulate(&metrics);
            result.completions += 1;
        }
        Ok(result)
    }

    fn remove(&self, id: &str, now: Option<u64>) -> Result<bool, String> {
        let Some(db) = self.existing(OpenFlags::SQLITE_OPEN_READ_WRITE)? else {
            return Ok(false);
        };
        db.execute(
            "DELETE FROM completions WHERE id = ?1 AND (?2 IS NULL OR expires_at > ?2)",
            params![id, now],
        )
        .map(|rows| rows != 0)
        .map_err(message)
    }

    pub fn delete(&self, id: &str) -> Result<(), String> {
        self.remove(id, None).map(|_| ())
    }

    pub fn prune(&self, now: u64) -> Result<usize, String> {
        let Some(db) = self.existing(OpenFlags::SQLITE_OPEN_READ_WRITE)? else {
            return Ok(0);
        };
        db.execute("DELETE FROM completions WHERE expires_at <= ?", [now])
            .map_err(message)
    }
}
