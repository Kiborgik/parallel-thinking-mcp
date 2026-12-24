use super::views::{cell, table_row};
use super::{cause_text, either};
use crate::engine::Table;
use crate::model::Session;
use crate::rules::{self, LIST_CAP, label};

fn answer(said: Option<bool>, missing: &'static str) -> String {
    said.map_or(missing, |yes| either(yes, label::YES, label::NO))
        .to_string()
}

pub(super) fn cause_table(session: &Session, table: &Table) -> Vec<String> {
    if table.causes.is_empty() {
        return Vec::new();
    }
    let mut causes = table.in_play_first();
    causes.truncate(LIST_CAP);
    let more =
        |hidden: usize| (hidden > 0).then(|| rules::fill(rules::MORE, &[hidden.to_string()]));
    let row = |first: String, cells: Vec<String>, last: String| {
        table_row(&[vec![first], cells, vec![last]].concat())
    };
    let ids = causes.iter().map(|cause| cause.id.clone()).collect();
    let mut lines = vec![
        row(label::STATEMENT.to_string(), ids, label::SEEN.to_string()),
        format!("|---|{}---|", "---|".repeat(causes.len())),
    ];
    let mut rows: Vec<_> = table.rows.iter().collect();
    rows.sort_by_key(|row| {
        let decides = table.causes.iter().any(|cause| row.refutes(&cause.id));
        row.seen.is_some() && !decides
    });
    let hidden = rows.len().saturating_sub(LIST_CAP);
    lines.extend(rows.into_iter().take(LIST_CAP).map(|statement| {
        let text = session.node(&statement.id).map_or("", |node| &node.text);
        let said = causes
            .iter()
            .map(|cause| answer(statement.predicts(&cause.id), label::UNKNOWN))
            .collect();
        row(
            cell(&statement.id, text),
            said,
            answer(statement.seen, label::UNSEEN),
        )
    }));
    let status = causes.iter().map(|cause| cause_text(cause)).collect();
    let unseen = more(table.causes.len() - causes.len()).unwrap_or_default();
    lines.push(row(label::CAUSE.to_string(), status, unseen));
    lines.extend(more(hidden));
    lines
}
