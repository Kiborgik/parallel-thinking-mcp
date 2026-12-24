mod support;

use std::collections::HashSet;
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use parallel_thinking::engine::Refusal;
use parallel_thinking::input::{OpKind, View};
use parallel_thinking::model::{IdKind, Kind, wire};
use parallel_thinking::render;
use parallel_thinking::rules::{self, NudgeCode, RefusalCode};
use parallel_thinking::service::{Limits, Service};
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

const BRANCHES: [&str; 4] = ["A", "B", "C", "D"];
const WRITES_PER_BRANCH: usize = 20;

#[test]
fn a_missing_handle_never_enumerates_another_clients_session() {
    let service = Service::new(Limits::default());
    let id = start(&service, "decision", 2);
    let anonymous = service.show(None, View::Brief, None);
    assert!(anonymous.listed.is_empty());
    assert!(anonymous.refused.is_some());
    assert_eq!(service.show(Some(&id), View::Brief, None).session, Some(id));
}

#[test]
fn unrelated_check_leaves_critical_question_pending_until_the_named_check() {
    let service = Service::new(Limits::default());
    let id = start(&service, "verify", 0);
    let response = service.add(&id, parse(json!([
        {"op":"node","kind":"rival","text":"other","prediction":"old","observation":"current","claim_type":"fact","refs":["doc"],"basis":"read"},
        {"op":"node","kind":"assumption","text":"key","critical":true,"check":"run"},
        {"op":"node","kind":"assumption","text":"other","check":"look"}
    ])));
    let q = NudgeCode::CriticalOpen;
    assert_eq!(response.nudge, Some(q));
    for (node, expected) in [("n3", 0), ("n2", 1)] {
        let r = service.add(
            &id,
            parse(json!([
                {"op":"check","node":node,"result":"verified","basis":"ran","ref":"run"}
            ])),
        );
        assert_eq!(r.refused, None);
        assert_eq!(service.stats_data().answered.get(q), expected);
    }
    let changed = service.add(
        &id,
        parse(json!([{"op":"revise","node":"n2","text":"new premise"}])),
    );
    assert_eq!(changed.refused, None);
    let counts = service.stats_data();
    assert_eq!((counts.asked.get(q), counts.answered.get(q)), (1, 0));
}

fn parse<T: DeserializeOwned>(value: Value) -> T {
    serde_json::from_value(value).expect("fixture matches the input schema")
}

fn start(service: &Service, kind: &str, alternatives: usize) -> String {
    let alternatives: Vec<Value> = (0..alternatives)
        .map(|index| json!({"label": format!("option {index}"), "hypothesis": "plausible"}))
        .collect();
    let answer = service.start(
        parse(json!({"problem": "pick one", "kind": kind, "alternatives": alternatives})),
        None,
    );
    answer.session.expect("session opens")
}

fn finish(service: &Service, id: &str) {
    service.conclude(id, parse(json!({"session": id, "summary": "done"})));
}

fn limits(max_sessions: usize, active: u64, concluded: u64) -> Limits {
    Limits {
        max_sessions,
        active_ttl: Duration::from_secs(active),
        concluded_ttl: Duration::from_secs(concluded),
        ..Limits::default()
    }
}

#[test]
fn history_survives_restart_without_reopening_sessions() {
    use parallel_thinking::archive::{Archive, HistoryFilter};
    let dir = tempfile::tempdir().unwrap();
    let archive = Archive::open(&dir.path().join("history.sqlite")).unwrap();
    let limits = Limits {
        history_days: 7,
        ..Limits::default()
    };
    let service = Service::with_archive(limits, archive.clone());
    let session = start(&service, "verify", 0);
    finish(&service, &session);
    let page = archive
        .page(&HistoryFilter::default(), 0, 10, None)
        .unwrap();
    let id = &page.rows[0].id;
    let stored = archive.lookup(id, 0).unwrap().unwrap();
    assert_eq!(stored.expires_at - stored.closed_at, 604800);
    assert!(stored.session.id.is_empty());
    assert_eq!(stored.metrics.counts.get("outcome.provisional"), Some(&1));
    assert!(archive.lookup(id, stored.expires_at).unwrap().is_none());
    assert_eq!(service.sweep(Instant::now() + Duration::from_secs(1900)), 1);
    drop(service);
    let next = Service::with_archive(limits, archive.clone());
    for handle in [id, &session] {
        assert_eq!(
            next.show(Some(handle), View::Brief, None).refused,
            Some(RefusalCode::UnknownSession)
        );
    }
    assert_eq!(support::completions(&archive, 0), 1);
    let second = start(&next, "verify", 0);
    finish(&next, &second);
    assert_eq!(next.drop_session(&second).refused, None);
    assert_eq!(support::completions(&archive, 0), 1);
}

#[test]
fn failed_archival_retries_once_but_never_after_drop() {
    use parallel_thinking::archive::{Archive, HistoryFilter};
    let dir = tempfile::tempdir().unwrap();
    let blocked = dir.path().join("pending");
    std::fs::write(&blocked, []).unwrap();
    let archive = Archive::open(&blocked.join("history.sqlite")).unwrap();
    let service = Service::with_archive(
        Limits {
            history_days: 7,
            ..Default::default()
        },
        archive.clone(),
    );
    let keep = start(&service, "verify", 0);
    let discard = start(&service, "verify", 0);
    for id in [&keep, &discard] {
        let reply = service.conclude(id, parse(json!({"session":id,"summary":"pending"})));
        assert_eq!(reply.refused, None);
        assert_eq!(reply.archived, Some(false));
        assert_eq!(service.show(Some(id), View::Full, None).refused, None);
    }
    assert_eq!(service.drop_session(&discard).refused, None);
    std::fs::remove_file(&blocked).unwrap();
    service.sweep(Instant::now());
    service.sweep(Instant::now());
    let stored = archive.stats(&HistoryFilter::default(), 0).unwrap();
    assert_eq!(stored.completions, 1);
    assert_eq!(stored.metrics.counts.get("outcome.provisional"), Some(&1));
    assert_eq!(service.stats_data().concluded.get(Kind::Verify), 2);
    assert_eq!(service.drop_session(&keep).refused, None);
    assert_eq!(support::completions(&archive, 0), 0);
}

#[test]
fn retry_precedes_expiry_even_if_the_timer_fires_late() {
    use parallel_thinking::archive::Archive;
    let dir = tempfile::tempdir().unwrap();
    let parent = dir.path().join("locked");
    std::fs::write(&parent, []).unwrap();
    let db = Archive::open(&parent.join("test.sqlite")).unwrap();
    let service = Service::with_archive(
        Limits {
            history_days: 7,
            concluded_ttl: Duration::from_secs(5),
            ..Limits::default()
        },
        db.clone(),
    );
    let id = start(&service, "verify", 0);
    assert_eq!(
        service
            .conclude(&id, parse(json!({"session":id,"summary":"blocked"})))
            .archived,
        Some(false)
    );
    std::fs::remove_file(&parent).unwrap();
    assert_eq!(service.sweep(Instant::now() + Duration::from_secs(30)), 1);
    assert_eq!(support::completions(&db, 0), 1);
}

#[test]
fn disabled_history_never_creates_a_database() {
    use parallel_thinking::archive::Archive;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("history.sqlite");
    let service = Service::with_archive(Limits::default(), Archive::open(&path).unwrap());
    let id = start(&service, "verify", 0);
    let reply = service.conclude(&id, parse(json!({"session":id,"summary":"short lived"})));
    assert_eq!(reply.archived, None);
    service.sweep(Instant::now());
    assert!(!path.exists());
}

fn write_in_parallel(targets: &[&'static str]) -> Vec<Vec<String>> {
    let service = Arc::new(Service::new(Limits::default()));
    let id = start(&service, "decision", BRANCHES.len());
    let workers: Vec<_> = targets
        .iter()
        .map(|branch| {
            let service = Arc::clone(&service);
            let id = id.clone();
            let branch = *branch;
            thread::spawn(move || {
                (0..WRITES_PER_BRANCH)
                    .flat_map(|index| {
                        let item = json!([{"op": "node", "branch": branch, "kind": "note", "text": format!("point {index}")}]);
                        service.add(&id, parse(item)).created
                    })
                    .collect::<Vec<String>>()
            })
        })
        .collect();
    workers
        .into_iter()
        .map(|worker| worker.join().expect("worker finishes"))
        .collect()
}

#[test]
fn parallel_writes_on_one_branch_all_land_with_distinct_ids() {
    let created = write_in_parallel(&["A"; 4]);
    let unique: HashSet<&String> = created.iter().flatten().collect();
    assert_eq!(unique.len(), 4 * WRITES_PER_BRANCH);
}

#[test]
fn parallel_writes_on_different_branches_all_land_in_order() {
    let created = write_in_parallel(&BRANCHES);
    for (branch, ids) in BRANCHES.iter().zip(&created) {
        let expected: Vec<String> = (1..=WRITES_PER_BRANCH)
            .map(|index| format!("{branch}{index}"))
            .collect();
        assert_eq!(ids, &expected);
    }
    let unique: HashSet<&String> = created.iter().flatten().collect();
    assert_eq!(unique.len(), BRANCHES.len() * WRITES_PER_BRANCH);
}

#[test]
fn idle_sessions_are_swept() {
    let service = Service::new(limits(rules::MAX_SESSIONS, 60, 1));
    let id = start(&service, "verify", 0);
    assert_eq!(service.sweep(Instant::now() + Duration::from_secs(61)), 1);
    assert_eq!(
        service.compare(&id).refused,
        Some(RefusalCode::UnknownSession)
    );
}

#[test]
fn concluded_sessions_expire_on_the_shorter_ttl() {
    let service = Service::new(limits(rules::MAX_SESSIONS, 600, 5));
    let id = start(&service, "verify", 0);
    finish(&service, &id);
    assert_eq!(service.sweep(Instant::now() + Duration::from_secs(6)), 1);
}

#[test]
fn the_session_limit_is_refused() {
    let service = Service::new(limits(1, 60, 60));
    start(&service, "verify", 0);
    let second = service.start(parse(json!({"problem": "another", "kind": "verify"})), None);
    assert_eq!(second.refused, Some(RefusalCode::SessionLimit));
}

#[test]
fn an_unknown_session_is_refused() {
    let service = Service::new(Limits::default());
    let answer = service.add(
        "zzzz",
        parse(json!([{"op": "node", "kind": "note", "text": "x"}])),
    );
    assert_eq!(answer.refused, Some(RefusalCode::UnknownSession));
}

#[test]
fn an_empty_handle_is_refused_as_missing_by_every_call() {
    let service = Service::new(Limits::default());
    let note = || parse(json!([{"op": "node", "kind": "note", "text": "x"}]));
    let verdict = parse(json!({"session": "", "summary": "done"}));
    let answers = [
        service.add("", note()),
        service.preflight("", note()),
        service.compare(" "),
        service.conclude("", verdict),
        service.drop_session(""),
        service.show(None, View::Brief, None),
    ];
    for answer in answers {
        assert_eq!(answer.refused, Some(RefusalCode::Missing));
    }
}

#[test]
fn drop_removes_the_whole_session() {
    let service = Service::new(Limits::default());
    let id = start(&service, "decision", 2);
    assert_eq!(service.drop_session(&id).refused, None);
    assert_eq!(
        service.show(Some(&id), View::Brief, None).refused,
        Some(RefusalCode::UnknownSession)
    );
}

#[test]
fn owner_listing_without_a_session_never_refuses() {
    let service = Service::new(Limits::default());
    assert_eq!(service.sessions().refused, None);
}

#[test]
fn branch_views_need_an_existing_branch() {
    let service = Service::new(Limits::default());
    let id = start(&service, "decision", 2);
    let unknown = service.show(Some(&id), View::Branch, Some("Q"));
    let missing = service.show(Some(&id), View::Branch, None);
    assert_eq!(unknown.refused, Some(RefusalCode::UnknownRef));
    assert_eq!(missing.refused, Some(RefusalCode::Missing));
    let expected = Refusal::new(
        RefusalCode::UnknownRef,
        &[
            "Q".to_string(),
            wire(&IdKind::Branch),
            rules::reference_hint(IdKind::Branch).to_string(),
        ],
    );
    assert_eq!(unknown.text, render::refusal(&expected));
}

#[test]
fn reading_an_open_session_keeps_it_alive() {
    let service = Service::new(Limits {
        active_ttl: Duration::from_millis(400),
        ..Limits::default()
    });
    let id = start(&service, "verify", 0);
    thread::sleep(Duration::from_millis(300));
    service.show(Some(&id), View::Brief, None);
    assert_eq!(
        service.sweep(Instant::now() + Duration::from_millis(200)),
        0
    );
}

#[test]
fn the_session_list_includes_concluded_sessions() {
    let service = Service::new(Limits::default());
    let done = start(&service, "verify", 0);
    let open = start(&service, "verify", 0);
    finish(&service, &done);
    let mut listed = service.sessions().listed;
    listed.sort();
    let mut expected = vec![done, open];
    expected.sort();
    assert_eq!(listed, expected);
}

#[test]
fn an_item_with_an_unknown_field_is_refused_with_its_number() {
    let service = Service::new(Limits::default());
    let id = start(&service, "decision", 2);
    let items = json!([
        {"op": "node", "kind": "note", "text": "fine"},
        {"op": "node", "brnach": "A", "kind": "note", "text": "typo"}
    ]);
    let answer = service.add(&id, parse(items));
    assert_eq!(
        (answer.refused, answer.item),
        (
            Some(RefusalCode::BadItem),
            Some(rules::fill(rules::ITEM_LABEL, &["2"]))
        )
    );
}

#[test]
fn a_misspelled_field_is_answered_with_the_fields_of_its_op() {
    let service = Service::new(Limits::default());
    let id = start(&service, "decision", 2);
    let item =
        json!([{"op": "score", "criterion": "c1", "brnach": "A", "rating": "weak", "reason": "r"}]);
    let answer = service.add(&id, parse(item));
    let takes: Vec<&str> = rules::op_fields(OpKind::Score).takes().collect();
    let reason = rules::fill(
        rules::FIELD_UNKNOWN,
        &[
            "brnach".to_string(),
            wire(&OpKind::Score),
            takes.join(rules::ID_SEPARATOR),
        ],
    );
    let expected = Refusal::new(RefusalCode::BadItem, &[reason])
        .at(&rules::fill(rules::ITEM_LABEL, &["1"]))
        .or_example(rules::op_fields(OpKind::Score).example);
    assert_eq!(answer.text, render::refusal(&expected));
}

#[test]
fn the_owner_list_includes_concluded_sessions() {
    let service = Service::new(Limits::default());
    let done = start(&service, "verify", 0);
    finish(&service, &done);
    assert_eq!(service.sessions().listed, [done]);
}

#[test]
fn a_concluded_record_states_its_lifetime() {
    let service = Service::new(Limits::default());
    let id = start(&service, "verify", 0);
    let minutes = (rules::CONCLUDED_TTL_SECS / 60).to_string();
    let reply = service.conclude(&id, parse(json!({"session": id, "summary": "done"})));
    assert!(
        reply
            .text
            .contains(&rules::fill(rules::KEPT_FOR, &[&minutes]))
    );
    let list = service.sessions().text;
    assert!(list.contains(&rules::fill(rules::EXPIRES_IN, &[&minutes])));
}

#[test]
fn an_unknown_session_reply_names_both_lifetimes() {
    let service = Service::new(Limits::default());
    let args = [
        "zzzz".to_string(),
        (rules::ACTIVE_TTL_SECS / 60).to_string(),
        (rules::CONCLUDED_TTL_SECS / 60).to_string(),
    ];
    let expected = render::refusal(&Refusal::new(RefusalCode::UnknownSession, &args));
    assert_eq!(service.compare("zzzz").text, expected);
}

#[test]
fn session_ids_require_exact_handles() {
    let service = Service::new(Limits::default());
    let id = start(&service, "verify", 0);
    let altered = format!(" {id}");
    assert_eq!(
        service.compare(&altered).refused,
        Some(RefusalCode::UnknownSession)
    );
}

#[test]
fn the_session_cap_counts_open_sessions_only() {
    let service = Service::new(limits(1, 60, 60));
    let first = start(&service, "verify", 0);
    finish(&service, &first);
    let second = service.start(parse(json!({"problem": "next", "kind": "verify"})), None);
    assert_eq!(second.refused, None);
}

#[test]
fn comparing_a_concluded_session_does_not_extend_it() {
    let service = Service::new(Limits {
        concluded_ttl: Duration::from_millis(400),
        ..Limits::default()
    });
    let id = start(&service, "verify", 0);
    finish(&service, &id);
    thread::sleep(Duration::from_millis(300));
    service.compare(&id);
    let swept = service.sweep(Instant::now() + Duration::from_millis(200));
    assert_eq!(swept, 1);
}

#[test]
fn an_unknown_session_is_reported_before_a_bad_item() {
    let service = Service::new(Limits::default());
    let answer = service.add("zzzz", parse(json!([{"op": "node", "brnach": "A"}])));
    assert_eq!(answer.refused, Some(RefusalCode::UnknownSession));
}

#[test]
fn a_concluded_record_outlives_a_six_minute_interruption() {
    let service = Service::new(Limits::default());
    let id = start(&service, "verify", 0);
    finish(&service, &id);
    assert_eq!(service.sweep(Instant::now() + Duration::from_secs(360)), 0);
}

#[test]
fn an_op_named_after_a_node_kind_adds_that_node() {
    let service = Service::new(Limits::default());
    let id = start(&service, "verify", 0);
    let item = json!([{"op": "rival", "text": "stale", "refs": ["log:1"], "basis": "read"}]);
    let answer = service.add(&id, parse(item));
    assert_eq!(
        (answer.refused, answer.created),
        (None, vec!["n1".to_string()])
    );
}

#[test]
fn a_row_field_sent_on_the_item_is_told_where_it_goes() {
    let service = Service::new(Limits::default());
    let id = start(&service, "findings", 0);
    let item = json!([{"op": "node", "kind": "row", "text": "t", "ruling": "keep"}]);
    let answer = service.add(&id, parse(item));
    let expected = Refusal::new(
        RefusalCode::BadItem,
        &[rules::fill(rules::FIELD_HOME, &["ruling"])],
    )
    .at(&rules::fill(rules::ITEM_LABEL, &["1"]))
    .or_example(rules::ROW_EXAMPLE);
    assert_eq!(answer.text, render::refusal(&expected));
}

#[test]
fn seeded_hypotheses_respect_capacity_before_opening() {
    let service = Service::new(Limits {
        max_nodes: 1,
        ..Limits::default()
    });
    let input = json!({"problem":"latency","kind":"debug","alternatives":[
        {"label":"disk","hypothesis":"slow"},{"label":"network","hypothesis":"busy"}]});
    let reply = service.start(parse(input), None);
    assert_eq!(reply.refused, Some(RefusalCode::NodeLimit));
    assert_eq!(service.sessions().open_count, 0);
    assert_eq!(service.stats_data().started.get(Kind::Debug), 0);
}

#[test]
fn closed_writes_omit_the_handle() {
    let service = Service::new(Limits::default());
    let id = start(&service, "verify", 0);
    finish(&service, &id);
    for reply in [
        service.add(&id, vec![]),
        service.conclude(&id, parse(json!({"session":id,"summary":"retry"}))),
    ] {
        assert_eq!(reply.refused, Some(RefusalCode::Concluded));
        assert!(!reply.text.contains(&id));
    }
}

#[test]
fn completions_use_the_same_intent_as_starts_after_promotion() {
    let service = Service::new(Limits::default());
    let id = start(&service, "verify", 0);
    let added = service.add(
        &id,
        parse(json!([
            {"op":"promote","target_kind":"debug"},
            {"op":"branch","label":"disk","hypothesis":"slow"},
            {"op":"branch","label":"network","hypothesis":"busy"}
        ])),
    );
    assert_eq!(added.refused, None);
    let reply = service.conclude(
        &id,
        parse(json!({"session":id,"inconclusive":true,
        "summary":"unknown","check_items":["trace"]})),
    );
    assert_eq!(reply.refused, None);
    let stats = service.stats_data();
    assert_eq!(stats.started.get(Kind::Verify), 1);
    assert_eq!(stats.concluded.get(Kind::Verify), 1);
    assert_eq!(stats.concluded.get(Kind::Debug), 0);
    assert_eq!(stats.metrics.counts.get("kind.debug"), Some(&1));
}

#[test]
fn invalid_comparisons_name_the_eligible_pair_in_the_draft() {
    let service = Service::new(Limits::default());
    let id = start(&service, "decision", 2);
    let reply = service.add(
        &id,
        parse(json!([
            {"op":"criterion","text":"latency"},{"op":"criterion","text":"cost"},
            {"op":"score","criterion":"c1","branch":"A","rating":"strong","reason":"one"},
            {"op":"score","criterion":"c1","branch":"B","rating":"mixed","reason":"two"},
            {"op":"score","criterion":"c2","branch":"A","rating":"mixed","reason":"one"},
            {"op":"score","criterion":"c2","branch":"B","rating":"mixed","reason":"one"},
            {"op":"versus","criterion":"c1","branch":"A","over":"B","reason":"faster"}
        ])),
    );
    assert_eq!(reply.refused, Some(RefusalCode::BadItem));
    for value in ["c1", "c2", "A", "B"] {
        assert!(reply.text.contains(value));
    }
    assert!(!service.compare(&id).text.contains("c2"));
}

#[test]
fn stats_count_sessions_refusals_and_questions() {
    let service = Service::new(Limits::default());
    let id = start(&service, "verify", 0);
    let unsure = json!([{"op": "node", "kind": "note", "text": "unsure", "confidence": 0.3}]);
    service.add(&id, parse(unsure));
    service.add(
        "zzzz",
        parse(json!([{"op": "node", "kind": "note", "text": "x"}])),
    );
    finish(&service, &id);
    let stats = service.stats_data();
    assert_eq!(
        (
            stats.started.get(Kind::Verify),
            stats.concluded.get(Kind::Verify),
            stats.asked.get(NudgeCode::SecondAnswer),
            stats.refused.get(RefusalCode::UnknownSession)
        ),
        (1, 1, 1, 1)
    );
}

#[test]
fn the_service_reports_which_nudge_it_asked() {
    let service = Service::new(Limits::default());
    let id = start(&service, "verify", 0);
    let item = json!([{"op": "node", "kind": "note", "text": "unsure", "confidence": 0.3}]);
    assert_eq!(
        service.add(&id, parse(item)).nudge,
        Some(NudgeCode::SecondAnswer)
    );
}

fn refused_twice(
    service: &Service,
    id: &str,
    items: Value,
    code: RefusalCode,
) -> parallel_thinking::service::Answer {
    let checked = service.preflight(id, parse(items.clone()));
    let committed = service.add(id, parse(items));
    assert_eq!(checked.text, committed.text);
    assert_eq!(committed.refused, Some(code));
    assert!(committed.created.is_empty());
    committed
}

fn refused_alike(service: &Service, id: &str, items: Value, code: RefusalCode) -> Value {
    let committed = refused_twice(service, id, items, code);
    serde_json::from_str(
        committed
            .example
            .as_deref()
            .expect("refusal carries an example"),
    )
    .expect("example is JSON")
}

fn decision_with(service: &Service, criteria: Value) -> String {
    service
        .start(
            parse(json!({"problem": "pick one", "kind": "decision", "criteria": criteria,
                "alternatives": [{"label": "ledger", "hypothesis": "replays"}, {"label": "totals", "hypothesis": "simpler"}]})),
            None,
        )
        .session
        .expect("session opens")
}

fn argued_and_scored(
    service: &Service,
    id: &str,
    ratings: &[(&str, &str, &str)],
    extra: Value,
) -> parallel_thinking::service::Answer {
    let mut items: Vec<Value> = ["A", "B"]
        .iter()
        .map(|branch| json!({"op":"node","branch":branch,"kind":"evidence","text":"measured","refs":["bench"],"basis":"read"}))
        .collect();
    items.extend(ratings.iter().map(|(criterion, branch, rating)| {
        json!({"op":"score","criterion":criterion,"branch":branch,"rating":rating,"reason":"measured"})
    }));
    items.extend(extra.as_array().cloned().unwrap_or_default());
    service.add(id, items)
}

fn archived() -> (
    tempfile::TempDir,
    parallel_thinking::archive::Archive,
    Service,
) {
    let dir = tempfile::tempdir().unwrap();
    let archive =
        parallel_thinking::archive::Archive::open(&dir.path().join("history.sqlite")).unwrap();
    let service = Service::with_archive(
        Limits {
            history_days: 7,
            ..Limits::default()
        },
        archive.clone(),
    );
    (dir, archive, service)
}

fn stored_json(archive: &parallel_thinking::archive::Archive) -> String {
    let filter = parallel_thinking::archive::HistoryFilter::default();
    let page = archive.page(&filter, 0, 10, None).unwrap();
    serde_json::to_string(&archive.lookup(&page.rows[0].id, 0).unwrap().unwrap()).unwrap()
}

fn parallel<T: Send + 'static>(
    count: usize,
    task: impl Fn() -> T + Send + Sync + 'static,
) -> Vec<T> {
    let task = Arc::new(task);
    (0..count)
        .map(|_| {
            let task = Arc::clone(&task);
            thread::spawn(move || task())
        })
        .collect::<Vec<_>>()
        .into_iter()
        .map(|handle| handle.join().unwrap())
        .collect()
}

#[test]
fn item_refusals_name_the_field_and_give_a_valid_example_of_the_op() {
    let service = Service::new(Limits::default());
    let id = decision_with(&service, json!([]));
    let reserved = rules::fill(
        rules::RESERVED_ID,
        &[wire(&IdKind::Branch), "C".to_string()],
    );
    let derived_field = rules::basis_hint(parallel_thinking::model::Basis::Derived).0;
    let cases = [
        (
            json!([{"op":"branch","label":"D","hypothesis":"third"}]),
            RefusalCode::NameTaken,
            OpKind::Branch,
            Some(reserved.as_str()),
            json!([{"op":"branch","label":"Option D","hypothesis":"third"}]),
        ),
        (
            json!([{"op":"criterion","label":"cost"}]),
            RefusalCode::BadItem,
            OpKind::Criterion,
            None,
            json!([{"op":"criterion","text":"cost"}]),
        ),
        (
            json!([{"op":"node","kind":"evidence","branch":"A","text":"same path","basis":"derived"}]),
            RefusalCode::Missing,
            OpKind::Node,
            Some(derived_field),
            json!([
                {"op":"node","kind":"evidence","branch":"A","key":"seen","text":"trace","refs":["run"],"basis":"read"},
                {"op":"node","kind":"evidence","branch":"A","text":"same path","basis":"derived","depends_on":["seen"]}
            ]),
        ),
    ];
    for (bad, code, op, named, good) in cases {
        let example = refused_alike(&service, &id, bad.clone(), code);
        assert_eq!(example["op"], json!(wire(&op)));
        if let Some(fragment) = named {
            assert!(service.add(&id, parse(bad)).text.contains(fragment));
        }
        assert_eq!(service.add(&id, parse(good)).refused, None);
    }
}

#[test]
fn a_run_without_a_subject_gets_an_example_that_names_one() {
    let service = Service::new(Limits::default());
    let id = decision_with(&service, json!([]));
    let claim = json!([{"op":"node","key":"load","kind":"assumption","branch":"A","text":"load stays low","check":"bench"}]);
    assert_eq!(service.add(&id, parse(claim)).refused, None);
    let bare =
        json!([{"op":"check","node":"load","result":"verified","ref":"bench","basis":"ran"}]);
    let example = refused_alike(&service, &id, bare, RefusalCode::Missing);
    assert!(example[rules::SUBJECT_FIELD].is_string());
}

#[test]
fn a_wrong_answer_gets_an_example_that_answers_its_question() {
    let service = Service::new(Limits::default());
    let id = decision_with(&service, json!(["speed", "cost"]));
    let even = json!([{"op":"versus","criterion":"c2","branch":"A","over":"B","even":true,"reason":"both free"}]);
    let ratings = [
        ("c1", "A", "strong"),
        ("c1", "B", "weak"),
        ("c2", "A", "strong"),
        ("c2", "B", "strong"),
    ];
    assert_eq!(
        argued_and_scored(&service, &id, &ratings, even).nudge,
        Some(NudgeCode::AllStrong)
    );
    let stray = json!([{"op":"node","kind":"note","branch":"B","text":"B is lighter","refs":["notes"],"basis":"read","answer_to":"q1"}]);
    let example = refused_alike(&service, &id, stray, RefusalCode::BadItem);
    assert_eq!(example["answer_to"], json!("q1"));
    assert_eq!(example["branch"], json!("A"));
    assert_eq!(service.add(&id, vec![example]).refused, None);
}

#[test]
fn a_hypothetical_reversal_is_pointed_to_a_real_counterexample_or_conclude() {
    let service = Service::new(Limits::default());
    let id = decision_with(&service, json!(["speed", "cost"]));
    let ratings = [
        ("c1", "A", "strong"),
        ("c1", "B", "weak"),
        ("c2", "A", "weak"),
        ("c2", "B", "strong"),
    ];
    assert_eq!(
        argued_and_scored(&service, &id, &ratings, json!([])).nudge,
        Some(NudgeCode::NoCounterEvidence)
    );
    let hypothetical = json!([{"op":"node","kind":"note","branch":"A","text":"would lose if B got faster","answer_to":"q1"}]);
    let example = refused_alike(&service, &id, hypothetical, RefusalCode::BadItem);
    assert!(example["contradicts"].is_array());
    let on_add = json!([{"op":"node","kind":"note","branch":"A","text":"reversal","flip":"B wins under 3 ms"}]);
    assert!(refused_alike(&service, &id, on_add, RefusalCode::BadItem)["flip"].is_string());
    assert_eq!(service.add(&id, vec![example]).refused, None);
}

#[test]
fn a_versus_after_a_rescore_that_removed_the_tie_is_refused_with_the_live_ties() {
    let service = Service::new(Limits::default());
    let id = decision_with(&service, json!(["speed"]));
    let ratings = [("c1", "A", "strong"), ("c1", "B", "strong")];
    assert_eq!(
        argued_and_scored(&service, &id, &ratings, json!([])).refused,
        None
    );
    let rescore =
        json!({"op":"score","criterion":"c1","branch":"B","rating":"weak","reason":"rerun 9 ms"});
    let stale = json!([rescore.clone(), {"op":"versus","criterion":"c1","branch":"A","over":"B","reason":"A faster"}]);
    let refused = refused_twice(&service, &id, stale, RefusalCode::BadItem);
    assert_eq!(refused.example, None);
    assert_eq!(service.add(&id, vec![rescore]).refused, None);
}

#[test]
fn a_reserved_label_at_start_names_the_assigned_id_and_a_valid_alternative() {
    let service = Service::new(Limits::default());
    let opening = json!({"problem":"pick one","kind":"decision",
        "alternatives":[{"label":"C","hypothesis":"third"},{"label":"D","hypothesis":"fourth"}]});
    let refused = service.start(parse(opening), None);
    assert_eq!(refused.refused, Some(RefusalCode::NameTaken));
    let reserved = rules::fill(
        rules::RESERVED_ID,
        &[wire(&IdKind::Branch), "A".to_string()],
    );
    assert!(refused.text.contains(&reserved));
    let example: Value = serde_json::from_str(refused.example.as_deref().expect("start example"))
        .expect("example is JSON");
    let fixed = json!({"problem":"pick one","kind":"decision",
        "alternatives":[example, {"label":"Option D","hypothesis":"fourth"}]});
    assert_eq!(service.start(parse(fixed), None).refused, None);
}

fn run_label(text: &str) -> Option<String> {
    let prefix = rules::RUN_LABEL.split("{0}").next().unwrap_or_default();
    text.split(|c: char| c.is_whitespace() || c == '·')
        .find(|token| token.starts_with(prefix) && token.len() > prefix.len())
        .map(str::to_string)
}

#[test]
fn supplied_labels_appear_on_start_and_in_live_views() {
    let service = Service::new(Limits::default());
    let opened = service.start(
        parse(json!({"problem":"pick one","kind":"verify","project":"zq-project","milestone":"zq-milestone"})),
        None,
    );
    let id = opened.session.clone().unwrap();
    for text in [
        opened.text,
        service.show(Some(&id), View::Brief, None).text,
        service.show(Some(&id), View::Full, None).text,
    ] {
        assert!(text.contains("zq-project") && text.contains("zq-milestone"));
        assert_eq!(run_label(&text), None);
    }
}

#[test]
fn a_session_without_a_milestone_keeps_one_run_label_out_of_history() {
    let (_dir, archive, service) = archived();
    let opened = service.start(parse(json!({"problem":"pick one","kind":"verify"})), None);
    let id = opened.session.clone().unwrap();
    let label = run_label(&opened.text).expect("start shows a run label");
    for view in [View::Brief, View::Full] {
        assert_eq!(
            run_label(&service.show(Some(&id), view, None).text),
            Some(label.clone())
        );
    }
    finish(&service, &id);
    let stored = stored_json(&archive);
    assert!(serde_json::from_str::<Value>(&stored).unwrap()["session"]["milestone"].is_null());
    assert!(!stored.contains(&label));
}

#[test]
fn concurrent_starts_get_distinct_run_labels() {
    let service = Arc::new(Service::new(Limits::default()));
    let labels: HashSet<String> = parallel(16, move || {
        let opened = service.start(parse(json!({"problem":"same","kind":"verify"})), None);
        run_label(&opened.text).expect("start shows a run label")
    })
    .into_iter()
    .collect();
    assert_eq!(labels.len(), 16);
}

#[test]
fn concurrent_retries_with_one_key_create_one_node() {
    let service = Arc::new(Service::new(Limits::default()));
    let id = start(&service, "verify", 0);
    let shared = Arc::clone(&service);
    let task_id = id.clone();
    let created = parallel(8, move || {
        let item = json!([{"op":"node","key":"warm","kind":"note","text":"cache warm"}]);
        shared.add(&task_id, parse(item)).created
    });
    assert!(created.iter().all(|ids| ids == &["n1"]));
    let next = service.add(
        &id,
        parse(json!([{"op":"node","kind":"note","text":"other"}])),
    );
    assert_eq!(next.created, ["n2"]);
}

#[test]
fn identical_items_with_their_own_keys_stay_separate() {
    let service = Service::new(Limits::default());
    let id = start(&service, "verify", 0);
    let twins = json!([
        {"op":"node","key":"first-look","kind":"note","text":"cache warm"},
        {"op":"node","key":"second-look","kind":"note","text":"cache warm"}
    ]);
    assert_eq!(service.add(&id, parse(twins.clone())).created, ["n1", "n2"]);
    assert_eq!(service.add(&id, parse(twins)).created, ["n1", "n2"]);
}

#[test]
fn preflight_then_commit_then_retry_returns_the_same_ids() {
    let service = Service::new(Limits::default());
    let id = start(&service, "verify", 0);
    let batch = json!([{"op":"node","key":"warm","kind":"note","text":"cache warm"}]);
    assert_eq!(service.preflight(&id, parse(batch.clone())).refused, None);
    assert_eq!(service.add(&id, parse(batch.clone())).created, ["n1"]);
    assert_eq!(service.add(&id, parse(batch)).created, ["n1"]);
}

#[test]
fn retry_keys_never_reach_owner_history() {
    let (_dir, archive, service) = archived();
    let id = start(&service, "verify", 0);
    service.add(
        &id,
        parse(json!([{"op":"node","key":"zq-retry-key","kind":"note","text":"cache warm"}])),
    );
    finish(&service, &id);
    assert!(!stored_json(&archive).contains("zq-retry-key"));
}

#[test]
fn the_documented_decision_resolves_with_an_optional_question_open() {
    let service = Service::new(Limits::default());
    let opened = service.start(
        parse(json!({"problem":"pick an editor cache","kind":"decision","criteria":["cost"],
            "requirements":["reuse previews"],
            "alternatives":[{"label":"cache","hypothesis":"keeps frames"},{"label":"replay","hypothesis":"recomputes"}]})),
        None,
    );
    let id = opened.session.expect("session opens");
    let label = run_label(&opened.text).expect("start shows a run label");
    assert_eq!(
        service.show(Some(&label), View::Brief, None).refused,
        Some(RefusalCode::UnknownSession)
    );
    let evidence = json!([
        {"op":"node","key":"cache-design","branch":"A","kind":"evidence","text":"cache keeps rendered frames","refs":["design.md:20"],"basis":"read"},
        {"op":"node","key":"starter-run","branch":"B","kind":"evidence","text":"starter recomputes 2,501 ticks per preview","refs":["bench:9"],"basis":"ran","subject":"original"},
        {"op":"node","key":"frames-fit","kind":"assumption","text":"frames fit in 64 MB","critical":true,"check":"profile 10k ticks"},
        {"op":"assess","key":"cache-reuse","requirement":"r1","branch":"A","fit":"met","reason":"frames reused","refs":["design.md:20"],"basis":"read"},
        {"op":"assess","key":"replay-reuse","requirement":"r1","branch":"B","fit":"failed","reason":"replays from tick 0","refs":["bench:9"],"basis":"ran","subject":"original"},
        {"op":"score","key":"cache-cost","criterion":"c1","branch":"A","rating":"weak","reason":"frame memory"},
        {"op":"score","key":"replay-cost","criterion":"c1","branch":"B","rating":"strong","reason":"no state"}
    ]);
    let first = service.add(&id, parse(evidence.clone()));
    assert_eq!(first.nudge, Some(NudgeCode::RunTheLeader));
    assert_eq!(service.add(&id, parse(evidence)).created, first.created);
    let ticket = json!([
        {"op":"requirement","key":"restart","text":"survive restart"},
        {"op":"assess","key":"cache-restart","requirement":"r2","branch":"A","fit":"met","reason":"frames rebuilt on open","refs":["design.md:31"],"basis":"read"},
        {"op":"assess","key":"replay-restart","requirement":"r2","branch":"B","fit":"unknown","reason":"not designed"},
        {"op":"check","key":"fit-check","node":"frames-fit","result":"verified","ref":"profile.txt:3","basis":"ran","subject":"proposal"}
    ]);
    assert_eq!(service.add(&id, parse(ticket)).refused, None);
    let close = json!({"session":id,"summary":"cache meets both requirements","verdict":"pick","chosen":"A",
        "reasons":[{"criterion":"c1","reason":"memory accepted to meet r1 and r2"}],
        "traps":[{"branch":"B","trap":"cheaper but fails r1"}],
        "flip":"B wins if previews stop repeating","require_resolved":true});
    let record = service.conclude(&id, parse(close));
    assert_eq!(record.refused, None);
    assert!(
        record
            .text
            .contains(&wire(&parallel_thinking::model::Outcome::Resolved))
    );
    let full = service.show(Some(&id), View::Full, None).text;
    let challenges = full
        .lines()
        .find(|line| line.starts_with(rules::CHALLENGES_LABEL))
        .expect("challenges line");
    assert!(challenges.contains(rules::challenge_tag(NudgeCode::RunTheLeader)));
}

fn question_id(text: &str) -> String {
    text.lines()
        .find_map(|line| line.strip_prefix(rules::QUESTION_MARK))
        .and_then(|rest| rest.split_whitespace().next())
        .expect("reply asks a question")
        .to_string()
}

#[test]
fn every_question_example_answers_its_own_question() {
    let pair = json!([{"label":"ledger","hypothesis":"a"},{"label":"totals","hypothesis":"b"}]);
    let read = |branch: &str| json!({"op":"node","kind":"evidence","branch":branch,"text":"read","refs":["doc"],"basis":"read"});
    let score = |criterion: &str, branch: &str, rating: &str| json!({"op":"score","criterion":criterion,"branch":branch,"rating":rating,"reason":"measured"});
    let measured = json!({"op":"node","kind":"evidence","branch":"A","text":"ran","refs":["bench"],"basis":"ran","subject":"proposal"});
    let cases = [
        (
            NudgeCode::SecondAnswer,
            json!({"problem":"p","kind":"verify"}),
            vec![json!([{"op":"node","kind":"note","text":"cache stale"}])],
        ),
        (
            NudgeCode::CriticalOpen,
            json!({"problem":"p","kind":"verify"}),
            vec![json!([
                {"op":"node","kind":"rival","text":"other","prediction":"old","observation":"current","claim_type":"fact","refs":["doc"],"basis":"read"},
                {"op":"node","kind":"assumption","text":"key","critical":true,"check":"run"}
            ])],
        ),
        (
            NudgeCode::FalsifiedDependency,
            json!({"problem":"p","kind":"decision","alternatives":pair}),
            vec![
                json!([
                    {"op":"node","key":"rare","kind":"assumption","text":"writes are rare"},
                    {"op":"node","kind":"evidence","branch":"A","text":"fsync ok","depends_on":["rare"]}
                ]),
                json!([{"op":"check","node":"rare","result":"falsified","ref":"trace","basis":"read"}]),
            ],
        ),
        (
            NudgeCode::ConfidenceWithoutEvidence,
            json!({"problem":"p","kind":"decision","alternatives":pair}),
            vec![
                json!([read("A"), {"op":"confidence","branch":"A","confidence":0.5}]),
                json!([{"op":"confidence","branch":"A","confidence":0.8}]),
            ],
        ),
        (
            NudgeCode::RunTheLeader,
            json!({"problem":"p","kind":"decision","criteria":["fixes","cost"],"alternatives":pair}),
            vec![json!([
                read("A"),
                read("B"),
                score("c1", "A", "strong"),
                score("c1", "B", "weak"),
                score("c2", "A", "mixed"),
                score("c2", "B", "strong")
            ])],
        ),
        (
            NudgeCode::Lopsided,
            json!({"problem":"p","kind":"decision","criteria":["cost"],"alternatives":pair}),
            vec![json!([
                measured,
                read("A"),
                read("A"),
                read("A"),
                read("B"),
                score("c1", "A", "mixed"),
                score("c1", "B", "weak")
            ])],
        ),
    ];
    for (code, opening, batches) in cases {
        let service = Service::new(Limits::default());
        let id = service
            .start(parse(opening), None)
            .session
            .expect("session opens");
        let last = batches
            .into_iter()
            .map(|batch| service.add(&id, parse(batch)))
            .last()
            .expect("fixture writes");
        assert_eq!(last.nudge, Some(code), "{}", last.text);
        let stray = json!([{"op":"lens","text":"zq-stray","answer_to":question_id(&last.text)}]);
        let example = refused_alike(&service, &id, stray, RefusalCode::BadItem);
        assert_eq!(service.add(&id, vec![example]).refused, None, "{code:?}");
    }
}
