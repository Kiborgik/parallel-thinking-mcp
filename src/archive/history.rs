use std::process::ExitCode;
use std::time::{SystemTime, UNIX_EPOCH};

use clap::{Args, Subcommand};

use super::{Archive, HistoryFilter, HistoryRow, message};
use crate::model::{Kind, Outcome, wire};
use crate::{render, rules};

#[derive(Args)]
pub struct HistoryArgs {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    List {
        #[command(flatten)]
        filter: HistoryFilter,
        #[arg(long, default_value_t = rules::PAGE_DEFAULT)]
        limit: usize,
        #[arg(long)]
        cursor: Option<String>,
    },
    Show {
        id: String,
    },
    Export {
        id: String,
    },
    Delete {
        id: String,
    },
    Stats {
        #[command(flatten)]
        filter: HistoryFilter,
    },
}

pub(super) fn kind(value: &str) -> Result<Kind, String> {
    serde_json::from_value(value.into()).map_err(message)
}

pub(super) fn outcome(value: &str) -> Result<Outcome, String> {
    serde_json::from_value(value.into()).map_err(message)
}

impl HistoryRow {
    fn metadata(&self) -> String {
        let label = |value: &Option<String>| {
            value
                .as_ref()
                .map_or_else(|| "-".into(), |text| format!("{text:?}"))
        };
        rules::fill(
            rules::HISTORY_METADATA,
            &[
                self.id.clone(),
                self.outcome.clone(),
                self.kind.clone(),
                self.closed_at.to_string(),
                self.expires_at.to_string(),
                label(&self.client),
                label(&self.project),
                label(&self.milestone),
            ],
        )
    }
}

impl Archive {
    fn display(&self, id: &str, now: u64, markdown: bool) -> Result<String, String> {
        let snapshot = self.lookup(id, now)?.ok_or(rules::HISTORY_MISSING)?;
        let session = snapshot.session;
        let record = session.record.as_ref().ok_or(rules::HISTORY_INVALID)?;
        let body = render::archived(&session, markdown);
        let row = HistoryRow {
            id: snapshot.id,
            closed_at: snapshot.closed_at,
            expires_at: snapshot.expires_at,
            project: session.project,
            milestone: session.milestone,
            client: session.client,
            kind: wire(&session.kind),
            outcome: wire(&record.outcome),
            problem: session.problem,
        };
        Ok(format!(
            "{}\n\n{}\n\n{body}",
            row.metadata(),
            rules::HISTORY_PROVENANCE
        ))
    }

    fn execute(&self, command: Command, now: u64) -> Result<String, String> {
        match command {
            Command::List {
                filter,
                limit,
                cursor,
            } => {
                let page = self.page(&filter, now, limit, cursor.as_deref())?;
                let mut lines = vec![rules::HISTORY_LIST.to_string()];
                for row in page.rows {
                    lines.push(format!("{}  {:?}", row.metadata(), row.problem));
                }
                if let Some(cursor) = page.next_cursor {
                    lines.push(rules::fill(rules::HISTORY_NEXT, &[cursor]));
                }
                Ok(lines.join("\n"))
            }
            Command::Show { id } => self.display(&id, now, false),
            Command::Export { id } => self.display(&id, now, true),
            Command::Delete { id } => {
                if !self.remove(&id, Some(now))? {
                    return Err(rules::HISTORY_MISSING.into());
                }
                Ok(rules::fill(rules::HISTORY_REMOVED, &[id]))
            }
            Command::Stats { filter } => {
                let stats = self.stats(&filter, now)?;
                let count = rules::fill(rules::HISTORY_SUMMARY, &[stats.completions.to_string()]);
                let saved = stats.original_bytes.saturating_sub(stats.stored_bytes);
                let percent = 100.0 * saved as f64 / stats.original_bytes.max(1) as f64;
                let storage = rules::fill(
                    rules::HISTORY_STORAGE,
                    &[
                        stats.compressed.to_string(),
                        stats.original_bytes.to_string(),
                        stats.stored_bytes.to_string(),
                        format!("{percent:.1}"),
                    ],
                );
                Ok(format!("{count}\n{}\n{storage}", stats.metrics.summary()))
            }
        }
    }
}

fn inspect(args: HistoryArgs) -> Result<String, String> {
    let db = Archive::local()?;
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(message)?
        .as_secs();
    db.execute(args.command, now)
}

pub fn run(args: HistoryArgs) -> ExitCode {
    match inspect(args) {
        Ok(text) => {
            println!("{text}");
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}
