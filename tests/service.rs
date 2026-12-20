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
    assert_eq!(
        archive
            .stats(&HistoryFilter::default(), 0)
            .unwrap()
            .completions,
        1
    );
    let second = start(&next, "verify", 0);
    finish(&next, &second);
    assert_eq!(next.drop_session(&second).refused, None);
    assert_eq!(
        archive
            .stats(&HistoryFilter::default(), 0)
            .unwrap()
            .completions,
        1
    );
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
    assert_eq!(
        archive
            .stats(&HistoryFilter::default(), 0)
            .unwrap()
            .completions,
        0
    );
}

#[test]
fn retry_precedes_expiry_even_if_the_timer_fires_late() {
    use parallel_thinking::archive::{Archive, HistoryFilter};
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
    assert_eq!(
        db.stats(&HistoryFilter::default(), 0).unwrap().completions,
        1
    );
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
    let expected =
        Refusal::new(RefusalCode::BadItem, &[reason]).at(&rules::fill(rules::ITEM_LABEL, &["1"]));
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
    .at(&rules::fill(rules::ITEM_LABEL, &["1"]));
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
