use std::time::Instant;

use parallel_thinking::archive::{Archive, CompletedSession, HistoryFilter};
use parallel_thinking::model::{Kind, Outcome, Record, Session, Status};
use parallel_thinking::rules;
use parallel_thinking::stats::Metrics;
use tempfile::tempdir;

fn completion(index: usize, closed_at: u64) -> CompletedSession {
    let mut session = Session::new(
        String::new(),
        "東京 100%_ \"quote\"".into(),
        Kind::Verify,
        Some("terminal".into()),
        Instant::now(),
    );
    session.status = Status::Concluded;
    session.project = Some("app".into());
    session.milestone = Some("ship".into());
    session.record = Some(Record {
        summary: "résumé".into(),
        outcome: Outcome::Resolved,
        ..Default::default()
    });
    CompletedSession {
        id: format!("h{index:032x}"),
        closed_at,
        expires_at: closed_at + 604_800,
        session,
        metrics: Metrics::default(),
    }
}

#[test]
fn history_cli_uses_the_native_directory_without_crossing_profiles() {
    let directory = tempdir().unwrap();
    let root = directory.path();
    let home = root.join("home");
    let local = root.join("local");
    let xdg = root.join("state");
    let cases = match std::env::consts::OS {
        "windows" => vec![(xdg.clone(), local.clone())],
        "macos" => vec![(xdg.clone(), home.join("Library/Application Support"))],
        _ => vec![
            (xdg.clone(), xdg),
            ("relative".into(), home.join(".local/state")),
        ],
    };
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs();
    for (index, (state, base)) in cases.into_iter().enumerate() {
        let db = Archive::open(&base.join(rules::SERVER_NAME).join(rules::HISTORY_FILE)).unwrap();
        let item = completion(index, now);
        db.save(&item).unwrap();
        let output = std::process::Command::new(env!("CARGO_BIN_EXE_parallel-thinking"))
            .current_dir(root)
            .env("LOCALAPPDATA", &local)
            .env("HOME", &home)
            .env("XDG_STATE_HOME", state)
            .args(["history", "show", &item.id])
            .output()
            .unwrap();
        assert!(output.status.success());
        assert!(String::from_utf8(output.stdout).unwrap().contains(&item.id));
    }
}

#[test]
#[cfg(unix)]
fn new_history_directories_are_private() {
    use std::os::unix::fs::PermissionsExt;
    let root = tempdir().unwrap();
    let parent = root.path().join(rules::SERVER_NAME);
    let db = Archive::open(&parent.join(rules::HISTORY_FILE)).unwrap();
    db.save(&completion(1, 100)).unwrap();
    assert_eq!(parent.metadata().unwrap().permissions().mode() & 0o077, 0);
}

#[test]
fn immutable_records_expire_at_the_original_deadline() {
    let directory = tempdir().unwrap();
    let path = directory.path().join("history.sqlite");
    let db = Archive::open(&path).unwrap();
    let mut item = completion(1, 100);
    assert!(!rules::is_session_id(&item.id));
    assert_eq!(db.prune(101).unwrap(), 0);
    assert!(db.lookup(&item.id, 101).unwrap().is_none());
    assert!(!path.exists());
    db.save(&item).unwrap();
    db.save(&item).unwrap();
    let deadline = item.expires_at;
    item.expires_at += 1;
    assert!(db.save(&item).is_err());
    let reopened = Archive::open(&path).unwrap();
    let saved = reopened.lookup(&item.id, deadline - 1).unwrap().unwrap();
    assert_eq!(saved.expires_at, deadline);
    assert_eq!(saved.session.record.unwrap().outcome, Outcome::Resolved);
    assert!(saved.session.keys.is_empty());
    assert!(saved.session.id.is_empty());
    assert!(reopened.lookup(&item.id, deadline).unwrap().is_none());
    assert_eq!(
        reopened
            .stats(&HistoryFilter::default(), deadline)
            .unwrap()
            .completions,
        0
    );
    assert!(
        reopened
            .page(&HistoryFilter::default(), deadline, 10, None)
            .unwrap()
            .rows
            .is_empty()
    );
    assert_eq!(reopened.prune(deadline).unwrap(), 1);
    assert_eq!(db.prune(deadline).unwrap(), 0);
}

#[test]
fn packed_and_plain_history_share_search_pagination_and_expiry() {
    let directory = tempdir().unwrap();
    let path = directory.path().join("archive");
    let db = Archive::open(&path).unwrap();
    let old = completion(1, 100);
    let original = serde_json::to_string(&old).unwrap();
    let conn = rusqlite::Connection::open(&path).unwrap();
    conn.execute_batch(
        "CREATE TABLE completions (
            id TEXT PRIMARY KEY, closed_at INTEGER, expires_at INTEGER, project TEXT,
            milestone TEXT, client TEXT, kind TEXT, outcome TEXT, snapshot TEXT NOT NULL
        )",
    )
    .unwrap();
    conn.execute(
        "INSERT INTO completions VALUES (?, ?, ?, NULL, NULL, NULL, 'verify', 'resolved', ?)",
        rusqlite::params![old.id, old.closed_at, old.expires_at, original],
    )
    .unwrap();
    let mut filter = HistoryFilter {
        search: Some("résumé".into()),
        ..Default::default()
    };
    assert_eq!(db.page(&filter, 102, 1, None).unwrap().rows[0].id, old.id);
    let plain = db.stats(&filter, 102).unwrap();
    assert_eq!(plain.completions, 1);
    assert_eq!(plain.compressed, 0);
    assert_eq!(plain.original_bytes, original.len() as u64);
    assert_eq!(plain.stored_bytes, plain.original_bytes);
    assert!(db.lookup(&old.id, 102).unwrap().is_some());
    let mut new = completion(2, 101);
    new.session.problem = "東京".repeat(rules::HISTORY_PREVIEW_CHARS);
    new.session.problem.push_str("tail-only");
    new.session.record.as_mut().unwrap().summary = "résumé".repeat(800);
    new.metrics.counts.insert("picks".into(), 7);
    db.save(&new).unwrap();
    db.save(&old).unwrap();
    let size: i64 = conn
        .query_row(
            "SELECT octet_length(snapshot) + octet_length(packed) FROM completions WHERE id = ?",
            [&new.id],
            |row| row.get(0),
        )
        .unwrap();
    let new_bytes = serde_json::to_vec(&new).unwrap().len() as u64;
    assert!((size as u64) < new_bytes);
    let first = db.page(&filter, 102, 1, None).unwrap();
    assert_eq!(
        first.rows[0].problem.chars().count(),
        rules::HISTORY_PREVIEW_CHARS
    );
    let next = db
        .page(&filter, 102, 1, first.next_cursor.as_deref())
        .unwrap();
    assert_eq!(next.rows[0].id, old.id);
    let both = db.stats(&filter, 102).unwrap();
    assert_eq!(both.metrics.counts["picks"], 7);
    assert_eq!(both.compressed, 1);
    assert_eq!(both.original_bytes, plain.original_bytes + new_bytes);
    assert_eq!(both.stored_bytes, plain.stored_bytes + size as u64);
    filter.search = Some("tail-only".into());
    let matched = db.stats(&filter, 102).unwrap();
    assert_eq!(matched.completions, 1);
    assert_eq!(matched.stored_bytes, size as u64);
    assert_eq!(
        db.lookup(&new.id, 102).unwrap().unwrap().session.problem,
        new.session.problem
    );
    assert_eq!(db.prune(old.expires_at).unwrap(), 1);
    assert_eq!(
        db.lookup(&new.id, old.expires_at).unwrap().unwrap().id,
        new.id
    );
}

#[test]
fn a_damaged_body_fails_closed_but_listing_and_counters_stay_readable() {
    let directory = tempdir().unwrap();
    let path = directory.path().join("archive");
    let db = Archive::open(&path).unwrap();
    let mut item = completion(5, 100);
    item.session.record.as_mut().unwrap().summary = "trace".repeat(500);
    db.save(&item).unwrap();
    let conn = rusqlite::Connection::open(&path).unwrap();
    conn.execute("UPDATE completions SET packed = x'000102'", [])
        .unwrap();
    let mut filter = HistoryFilter::default();
    assert_eq!(db.page(&filter, 101, 1, None).unwrap().rows[0].id, item.id);
    assert_eq!(db.stats(&filter, 101).unwrap().completions, 1);
    assert!(db.lookup(&item.id, 101).is_err());
    assert!(db.save(&item).is_err());
    filter.search = Some("東京 100%_".into());
    assert_eq!(db.page(&filter, 101, 1, None).unwrap().rows[0].id, item.id);
    assert_eq!(db.stats(&filter, 101).unwrap().completions, 1);
    filter.search = Some("trace".into());
    assert!(db.page(&filter, 101, 1, None).is_err());
    assert!(db.stats(&filter, 101).is_err());
    assert!(db.lookup(&item.id, item.expires_at).unwrap().is_none());
    assert_eq!(db.prune(item.expires_at).unwrap(), 1);
}

#[test]
fn history_filters_do_not_expose_other_scopes() {
    let directory = tempdir().unwrap();
    let db = Archive::open(&directory.path().join("archive")).unwrap();
    let first = completion(1, 100);
    db.save(&first).unwrap();
    for index in 2..=10 {
        let mut item = completion(index, 100);
        match index {
            2 => item.session.project = None,
            3 => item.session.project = Some("app2".into()),
            4 => item.session.milestone = Some("shipping".into()),
            5 => item.session.client = None,
            6 => item.session.kind = Kind::Debug,
            7 => item.session.record.as_mut().unwrap().outcome = Outcome::Provisional,
            8 => item.closed_at = 99,
            9 => item.closed_at = 101,
            _ => item.session.problem = "東京 1001a \"quote\"".into(),
        }
        db.save(&item).unwrap();
    }
    let mut filter = HistoryFilter {
        project: Some("app".into()),
        milestone: Some("ship".into()),
        client: Some("terminal".into()),
        kind: Some(Kind::Verify),
        outcome: Some(Outcome::Resolved),
        since: Some(100),
        before: Some(101),
        search: Some("東京 100%_ \"quote\"".into()),
    };
    let page = db.page(&filter, 102, 10, None).unwrap();
    assert_eq!(page.rows.len(), 1);
    assert_eq!(page.rows[0].id, first.id);
    assert_eq!(db.stats(&filter, 102).unwrap().completions, 1);
    filter.search = Some("résumé".into());
    assert_eq!(db.stats(&filter, 102).unwrap().completions, 2);
    filter.search = Some("' OR 1=1 --".into());
    assert_eq!(db.stats(&filter, 102).unwrap().completions, 0);
    db.delete(&first.id).unwrap();
    assert!(db.lookup(&first.id, 102).unwrap().is_none());
    assert_eq!(
        db.stats(&HistoryFilter::default(), 102)
            .unwrap()
            .completions,
        9
    );
}

#[test]
fn cursor_survives_new_records_and_deleted_boundaries() {
    let directory = tempdir().unwrap();
    let db = Archive::open(&directory.path().join("archive")).unwrap();
    let filter = HistoryFilter::default();
    for index in 0..=rules::PAGE_MAX {
        db.save(&completion(index, 100)).unwrap();
    }
    let first = db.page(&filter, 105, usize::MAX, None).unwrap();
    assert_eq!(first.rows.len(), rules::PAGE_MAX);
    db.delete(&first.rows.last().unwrap().id).unwrap();
    db.save(&completion(1000, 102)).unwrap();
    let second = db
        .page(&filter, 105, 10, first.next_cursor.as_deref())
        .unwrap();
    assert_eq!(second.rows.len(), 1);
    assert_eq!(second.rows[0].id, completion(0, 100).id);
    assert!(second.next_cursor.is_none());
    assert!(db.page(&filter, 105, 10, Some("invalid")).is_err());
}

#[test]
fn invalid_records_and_unusable_databases_fail_without_replacement() {
    let directory = tempdir().unwrap();
    let path = directory.path().join("archive");
    let db = Archive::open(&path).unwrap();
    let mut item = completion(1, 100);
    item.session.status = Status::Open;
    assert!(db.save(&item).is_err());
    item.session.status = Status::Concluded;
    std::fs::write(&path, [0xff; 256]).unwrap();
    assert!(db.save(&item).is_err());
    assert!(db.delete(&item.id).is_err());
    assert!(db.lookup(&item.id, 101).is_err());
    assert_eq!(std::fs::metadata(&path).unwrap().len(), 256);
}

#[test]
fn failed_writes_do_not_report_success_or_lose_previous_records() {
    let directory = tempdir().unwrap();
    let path = directory.path().join("archive");
    let db = Archive::open(&path).unwrap();
    let first = completion(1, 100);
    let second = completion(2, 101);
    db.save(&first).unwrap();
    let mut blocker = rusqlite::Connection::open(&path).unwrap();
    let lock = blocker
        .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
        .unwrap();
    assert!(db.save(&second).is_err());
    assert!(db.delete(&first.id).is_err());
    lock.rollback().unwrap();
    assert!(db.lookup(&first.id, 102).unwrap().is_some());
    assert!(db.lookup(&second.id, 102).unwrap().is_none());
    db.save(&second).unwrap();
    assert!(db.lookup(&second.id, 102).unwrap().is_some());
}

#[test]
fn concurrent_completions_commit_independently() {
    let directory = tempdir().unwrap();
    let db = Archive::open(&directory.path().join("archive")).unwrap();
    let gate = std::sync::Barrier::new(4);
    std::thread::scope(|threads| {
        for index in 0..4 {
            let db = &db;
            let gate = &gate;
            threads.spawn(move || {
                let snapshot = completion(index, 100);
                gate.wait();
                db.save(&snapshot).unwrap();
            });
        }
    });
    assert_eq!(
        db.stats(&HistoryFilter::default(), 102)
            .unwrap()
            .completions,
        4
    );
}
