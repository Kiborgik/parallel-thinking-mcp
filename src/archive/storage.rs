use miniz_oxide::deflate::compress_to_vec_zlib;
use miniz_oxide::inflate::decompress_to_vec_zlib_with_limit;
use rusqlite::functions::FunctionFlags;
use rusqlite::{Connection, Error};

use super::CompletedSession;
use crate::rules;

pub(super) fn pack(record: &CompletedSession, raw: &str) -> Option<(String, Vec<u8>)> {
    if raw.len() > rules::HISTORY_INFLATE_LIMIT {
        return None;
    }
    let body = compress_to_vec_zlib(raw.as_bytes(), rules::HISTORY_COMPRESSION_LEVEL);
    let preview: String = record
        .session
        .problem
        .chars()
        .take(rules::HISTORY_PREVIEW_CHARS)
        .collect();
    let summary = serde_json::json!({
        "source_bytes": raw.len(),
        "metrics": record.metrics,
        "session": {"problem": preview}
    })
    .to_string();
    (body.len() + summary.len() < raw.len()).then_some((summary, body))
}

pub(super) fn has_packed(db: &Connection) -> rusqlite::Result<bool> {
    db.column_exists(None, "completions", "packed")
}

pub(super) fn payload_sql(db: &Connection) -> rusqlite::Result<&'static str> {
    if !has_packed(db)? {
        return Ok("snapshot");
    }
    db.create_scalar_function(
        "history_unpack",
        1,
        FunctionFlags::SQLITE_UTF8
            | FunctionFlags::SQLITE_DETERMINISTIC
            | FunctionFlags::SQLITE_DIRECTONLY,
        |ctx| {
            let damaged = || Error::UserFunctionError(rules::HISTORY_DAMAGED.into());
            let bytes = ctx.get_raw(0).as_blob().map_err(|_| damaged())?;
            let raw = decompress_to_vec_zlib_with_limit(bytes, rules::HISTORY_INFLATE_LIMIT)
                .map_err(|_| damaged())?;
            String::from_utf8(raw).map_err(|_| damaged())
        },
    )?;
    Ok("CASE WHEN packed IS NULL THEN snapshot ELSE history_unpack(packed) END")
}
