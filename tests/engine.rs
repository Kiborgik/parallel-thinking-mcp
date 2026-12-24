use std::time::Instant;

use parallel_thinking::engine::{self, Applied, Events, Phase, Refusal};
use parallel_thinking::input::StartInput;
use parallel_thinking::input::{ConcludeInput, Item};
use parallel_thinking::model::{
    AssumptionState, Basis, IdKind, Kind, LinkKind, NodeKind, Session, wire,
};
use parallel_thinking::rules::{self, NudgeCode, RefusalCode};
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

const NODE_CAP: usize = 256;

#[path = "engine/challenges.rs"]
mod challenges;
#[path = "engine/evidence.rs"]
mod evidence;
#[path = "engine/outcomes.rs"]
mod outcomes;
#[path = "engine/requirements.rs"]
mod requirements;
#[path = "engine/table.rs"]
mod table;

fn parse<T: DeserializeOwned>(value: Value) -> T {
    serde_json::from_value(value).expect("fixture matches the input schema")
}

fn begin(start: Value) -> Result<(Session, Applied), Refusal> {
    let id = "t1".to_string();
    engine::start(id, parse(start), None, NODE_CAP, Instant::now())
}

fn open(start: Value) -> Session {
    begin(start).expect("fixture starts").0
}

fn quick() -> Session {
    open(json!({"problem": "is the cache stale", "kind": "verify"}))
}

fn apply_with(session: &mut Session, items: Value, max_nodes: usize) -> Result<Applied, Refusal> {
    engine::apply(
        session,
        parse::<Vec<Item>>(items),
        max_nodes,
        Instant::now(),
    )
    .map(|(applied, _)| applied)
}

fn add(session: &mut Session, items: Value) -> Result<Applied, Refusal> {
    apply_with(session, items, NODE_CAP)
}

fn try_one(session: &mut Session, item: Value) -> Result<Applied, Refusal> {
    add(session, json!([item]))
}

fn add_one(session: &mut Session, item: Value) {
    try_one(session, item).unwrap();
}

fn nudge_after(session: &mut Session, items: Value) -> Option<NudgeCode> {
    let applied = add(session, items).expect("fixture applies");
    engine::nudge(session, Phase::Add, &applied.events, NODE_CAP).map(|nudge| nudge.code)
}

fn conclude(session: &mut Session, input: ConcludeInput, now: Instant) -> Result<(), Refusal> {
    engine::conclude(session, input, NODE_CAP, now)
}

fn finish(session: &mut Session, summary: &str) {
    let verdict = verdict_of(json!({"summary": summary}));
    conclude(session, verdict, Instant::now()).unwrap();
}

fn compare_nudge(session: &mut Session) -> Option<NudgeCode> {
    engine::nudge(session, Phase::Compare, &Events::default(), NODE_CAP).map(|nudge| nudge.code)
}

fn refusal_of(session: &mut Session, items: Value) -> RefusalCode {
    add(session, items).expect_err("fixture is refused").code
}

fn notes(branch: Option<&str>, count: usize) -> Value {
    Value::Array(
        (0..count)
            .map(|index| {
                let mut note =
                    json!({"op": "node", "kind": "note", "text": format!("point {index}")});
                if let Some(branch) = branch {
                    note["branch"] = json!(branch);
                }
                note
            })
            .collect(),
    )
}

fn falsifiable(session: &mut Session, dependent_branch: Option<&str>) {
    let mut dependent = json!({"op": "node", "kind": "evidence", "text": "fsync ok", "depends_on": ["writes-rare"]});
    if let Some(branch) = dependent_branch {
        dependent["branch"] = json!(branch);
    }
    add(
        session,
        json!([
            {"op": "node", "key": "writes-rare", "kind": "assumption", "text": "writes are rare", "critical": true},
            dependent
        ]),
    )
    .expect("fixture applies");
}

fn falsify() -> Value {
    json!([{"op": "check", "node": "writes-rare", "result": "falsified", "ref": "trace:12", "basis": "ran"}])
}

fn decision() -> Session {
    open(json!({
        "problem": "pick a session store",
        "kind": "decision",
        "criteria": ["latency", "cost"],
        "alternatives": [
            {"label": "sqlite", "hypothesis": "durable and simple"},
            {"label": "memory", "hypothesis": "fastest, records may vanish"}
        ]
    }))
}

fn argued() -> Value {
    json!([
        {"op": "node", "branch": "A", "kind": "evidence", "text": "one file on disk"},
        {"op": "node", "branch": "B", "kind": "evidence", "text": "no io at all"},
        {"op": "score", "criterion": "c1", "branch": "A", "rating": "mixed", "reason": "disk"},
        {"op": "score", "criterion": "c1", "branch": "B", "rating": "strong", "reason": "ram"},
        {"op": "score", "criterion": "c2", "branch": "A", "rating": "strong", "reason": "free"},
        {"op": "score", "criterion": "c2", "branch": "B", "rating": "strong", "reason": "free"}
    ])
}

fn argue_and_score(session: &mut Session) {
    add(session, argued()).expect("fixture applies");
    add(session, tie_broken()).expect("fixture applies");
}

fn settled() -> Value {
    json!([
        {"op": "node", "branch": "A", "kind": "evidence", "text": "bench", "refs": ["cargo bench"], "basis": "ran", "subject": "proposal"},
        {"op": "node", "branch": "B", "kind": "evidence", "text": "bench", "refs": ["cargo bench"], "basis": "ran", "subject": "proposal"},
        {"op": "link", "from": "B1", "to": "A1", "relation": "contradicts"},
        {"op": "score", "criterion": "c1", "branch": "A", "rating": "strong", "reason": "disk"},
        {"op": "score", "criterion": "c2", "branch": "A", "rating": "mixed", "reason": "free"},
        {"op": "score", "criterion": "c1", "branch": "B", "rating": "mixed", "reason": "ram"},
        {"op": "score", "criterion": "c2", "branch": "B", "rating": "strong", "reason": "free"}
    ])
}

fn alternatives(count: usize) -> Value {
    Value::Array(
        (0..count)
            .map(|index| json!({"label": format!("option {index}"), "hypothesis": "plausible"}))
            .collect(),
    )
}

fn critical_assumption(session: &mut Session) {
    add(
        session,
        json!([{"op": "node", "kind": "assumption", "text": "load stays low", "critical": true}]),
    )
    .expect("fixture applies");
}

fn verdict_of(mut input: Value) -> ConcludeInput {
    input["session"] = json!("t1");
    parse(input)
}

fn verdict() -> ConcludeInput {
    verdict_of(json!({
        "summary": "memory wins",
        "verdict": "pick",
        "chosen": "B",
        "reasons": [{"criterion": "c1", "reason": "ram"}, {"criterion": "c2", "reason": "tie"}],
        "traps": [{"branch": "A", "trap": "disk latency on every write"}],
        "flip": "records must survive restarts"
    }))
}

fn pick(chosen: &str, rejected: &str, guarded: bool) -> ConcludeInput {
    parse(json!({
        "session": "t1",
        "summary": "picked",
        "verdict": "pick",
        "chosen": chosen,
        "reasons": [{"criterion": "c1", "reason": "cost"}],
        "traps": [{"branch": rejected, "trap": "misses the requirement"}],
        "flip": "the other wins if previews stop repeating",
        "require_resolved": guarded
    }))
}

fn ids<T>(items: &[T], id: impl Fn(&T) -> &str) -> Vec<String> {
    items.iter().map(|item| id(item).to_string()).collect()
}

#[test]
fn decision_start_creates_criteria_and_branches() {
    let session = decision();
    assert_eq!(
        ids(&session.criteria, |criterion| &criterion.id),
        ["c1", "c2"]
    );
    assert_eq!(ids(&session.branches, |branch| &branch.id), ["A", "B"]);
    assert!(!engine::progress(&session).ready);
}

#[test]
fn decision_is_ready_once_every_branch_is_argued_and_scored() {
    let mut session = decision();
    argue_and_score(&mut session);
    assert!(engine::progress(&session).ready);
}

#[test]
fn verification_sessions_are_ready_at_once() {
    assert!(engine::progress(&quick()).ready);
}

#[test]
fn concluding_before_ready_is_refused_as_not_ready() {
    let mut session = decision();
    let refusal = conclude(&mut session, verdict(), Instant::now()).unwrap_err();
    assert_eq!(refusal.code, RefusalCode::NotReady);
}

#[test]
fn an_incomplete_verdict_is_refused_with_its_gaps() {
    let mut session = decision();
    argue_and_score(&mut session);
    let partial = verdict_of(json!({"summary": "memory", "verdict": "pick", "chosen": "B"}));
    let refusal = conclude(&mut session, partial, Instant::now()).unwrap_err();
    assert_eq!(refusal.code, RefusalCode::VerdictIncomplete);
}

#[test]
fn a_complete_verdict_concludes_and_carries_unverified_assumptions() {
    let mut session = decision();
    argue_and_score(&mut session);
    critical_assumption(&mut session);
    conclude(&mut session, verdict(), Instant::now()).unwrap();
    let record = session.record.clone().expect("record exists");
    assert_eq!(record.chosen.as_deref(), Some("B"));
    assert_eq!(record.open_assumptions, ["n1"]);
}

#[test]
fn writes_to_a_concluded_session_are_refused() {
    let mut session = quick();
    finish(&mut session, "fresh");
    let late = json!({"op": "node", "kind": "note", "text": "late"});
    let refusal = try_one(&mut session, late).unwrap_err();
    assert_eq!(refusal.code, RefusalCode::Concluded);
}

#[test]
fn a_batch_with_one_bad_item_changes_nothing() {
    let mut session = decision();
    let refusal = add(
        &mut session,
        json!([
            {"op": "node", "branch": "A", "kind": "note", "text": "fine"},
            {"op": "node", "branch": "Z", "kind": "note", "text": "no such branch"}
        ]),
    )
    .unwrap_err();
    assert_eq!(
        (refusal.code, refusal.item),
        (
            RefusalCode::UnknownRef,
            Some(rules::fill(rules::ITEM_LABEL, &["2"]))
        )
    );
    assert!(session.nodes.is_empty());
}

#[test]
fn one_list_can_open_a_branch_and_argue_it() {
    let mut session = quick();
    let applied = add(
        &mut session,
        json!([
            {"op": "branch", "key": "alt", "label": "ttl too long", "hypothesis": "entries outlive edits"},
            {"op": "node", "branch": "alt", "kind": "evidence", "text": "ttl is 1h"}
        ]),
    )
    .unwrap();
    assert_eq!(applied.created, ["A", "A1"]);
}

#[test]
fn retried_keys_do_not_duplicate() {
    let mut session = quick();
    let item = json!([{"op": "node", "key": "once", "kind": "note", "text": "once"}]);
    add(&mut session, item.clone()).unwrap();
    let again = add(&mut session, item).unwrap();
    assert_eq!(session.nodes.len(), 1);
    assert_eq!(again.created, ["n1"]);
}

#[test]
fn a_fifth_branch_is_refused() {
    let mut session =
        open(json!({"problem": "p", "kind": "decision", "alternatives": alternatives(4)}));
    let fifth = json!({"op": "branch", "label": "fifth", "hypothesis": "one more"});
    let refusal = try_one(&mut session, fifth).unwrap_err();
    assert_eq!(refusal.code, RefusalCode::BranchLimit);
}

#[test]
fn the_node_limit_is_refused() {
    let mut session = quick();
    let refusal = apply_with(
        &mut session,
        json!([
            {"op": "node", "kind": "note", "text": "first"},
            {"op": "node", "kind": "note", "text": "second"}
        ]),
        1,
    )
    .unwrap_err();
    assert_eq!(refusal.code, RefusalCode::NodeLimit);
}

#[test]
fn confidence_outside_zero_to_one_is_refused() {
    let mut session = decision();
    let refusal = add(
        &mut session,
        json!([{"op": "confidence", "branch": "A", "confidence": 1.5}]),
    )
    .unwrap_err();
    assert_eq!(refusal.code, RefusalCode::BadConfidence);
}

#[test]
fn checks_apply_only_to_assumptions() {
    let mut session = quick();
    let refusal = add(
        &mut session,
        json!([
            {"op": "node", "kind": "note", "text": "plain"},
            {"op": "check", "node": "n1", "result": "verified", "ref": "log", "basis": "ran"}
        ]),
    )
    .unwrap_err();
    assert_eq!(refusal.code, RefusalCode::NotAssumption);
}

#[test]
fn a_falsified_assumption_flags_its_dependents() {
    let mut session = decision();
    falsifiable(&mut session, Some("A"));
    let code = nudge_after(&mut session, falsify());
    assert!(session.node("A1").expect("node exists").flagged);
    assert_eq!(code, Some(NudgeCode::FalsifiedDependency));
}

#[test]
fn a_contradiction_on_the_only_line_asks_for_a_second_answer() {
    let mut session = quick();
    let code = nudge_after(
        &mut session,
        json!([
            {"op": "node", "kind": "hypothesis", "text": "stale entries"},
            {"op": "node", "kind": "evidence", "text": "entries are fresh"},
            {"op": "link", "from": "n2", "to": "n1", "relation": "contradicts"}
        ]),
    );
    assert_eq!(code, Some(NudgeCode::SecondAnswer));
}

#[test]
fn low_confidence_on_the_only_line_asks_for_a_second_answer() {
    let mut session = quick();
    let code = nudge_after(
        &mut session,
        json!([{"op": "node", "kind": "hypothesis", "text": "stale entries", "confidence": 0.5}]),
    );
    assert_eq!(code, Some(NudgeCode::SecondAnswer));
}

#[test]
fn nudges_never_fire_on_two_replies_in_a_row() {
    let mut session = quick();
    let low = json!([{"op": "node", "kind": "note", "text": "unsure", "confidence": 0.3}]);
    let codes: Vec<Option<NudgeCode>> = (0..3)
        .map(|_| nudge_after(&mut session, low.clone()))
        .collect();
    assert_eq!(
        codes,
        [
            Some(NudgeCode::SecondAnswer),
            None,
            Some(NudgeCode::SecondAnswer)
        ]
    );
}

fn confidence(value: f64) -> Value {
    json!([{"op": "confidence", "branch": "A", "confidence": value}])
}

#[test]
fn rising_confidence_without_evidence_is_questioned() {
    let mut session = decision();
    add(&mut session, confidence(0.4)).unwrap();
    let code = nudge_after(&mut session, confidence(0.8));
    assert_eq!(code, Some(NudgeCode::ConfidenceWithoutEvidence));
}

#[test]
fn lopsided_development_is_asked_about_at_compare_not_while_writing() {
    let mut session = decision();
    assert_eq!(nudge_after(&mut session, notes(Some("A"), 4)), None);
    assert_eq!(compare_nudge(&mut session), Some(NudgeCode::Lopsided));
}

#[test]
fn the_opening_write_of_a_verification_line_asks_for_a_rival() {
    let mut session = quick();
    assert_eq!(
        nudge_after(&mut session, notes(None, 1)),
        Some(NudgeCode::SecondAnswer)
    );
}

#[test]
fn only_the_opening_write_of_a_verification_line_asks_for_a_rival() {
    let mut session = quick();
    let asked: Vec<NudgeCode> = (0..4)
        .filter_map(|_| nudge_after(&mut session, notes(None, 1)))
        .collect();
    assert_eq!(asked, [NudgeCode::SecondAnswer]);
}

#[test]
fn a_decision_started_with_one_branch_is_asked_for_a_rival() {
    let mut session = open(json!({
        "problem": "pick a session store",
        "kind": "decision",
        "criteria": ["latency"],
        "alternatives": [{"label": "sqlite", "hypothesis": "durable and simple"}]
    }));
    assert_eq!(
        nudge_after(&mut session, notes(Some("A"), 1)),
        Some(NudgeCode::SecondAnswer)
    );
}

#[test]
fn a_decision_branch_write_is_not_asked_for_a_rival() {
    let mut session = decision();
    assert_eq!(nudge_after(&mut session, notes(Some("A"), 1)), None);
}

fn graded(a_second: &str) -> Value {
    json!([
        {"op": "node", "branch": "A", "kind": "evidence", "text": "one file on disk"},
        {"op": "node", "branch": "B", "kind": "evidence", "text": "no io at all","refs":["memory.rs:1"],"basis":"read"},
        {"op": "link", "from": "B1", "to": "A1", "relation": "contradicts"},
        {"op": "score", "criterion": "c1", "branch": "A", "rating": "strong", "reason": "disk"},
        {"op": "score", "criterion": "c2", "branch": "A", "rating": a_second, "reason": "free"},
        {"op": "score", "criterion": "c1", "branch": "B", "rating": "weak", "reason": "ram"},
        {"op": "score", "criterion": "c2", "branch": "B", "rating": "mixed", "reason": "ram"}
    ])
}

#[test]
fn a_branch_strong_on_every_criterion_is_questioned_at_compare() {
    let mut session = decision();
    add(&mut session, graded("strong")).unwrap();
    assert_eq!(compare_nudge(&mut session), Some(NudgeCode::AllStrong));
}

#[test]
fn a_branch_with_one_weaker_score_is_not_questioned_as_all_strong() {
    let mut session = decision();
    add(&mut session, graded("mixed")).unwrap();
    let asked: Vec<NudgeCode> = (0..4).filter_map(|_| compare_nudge(&mut session)).collect();
    assert!(!asked.contains(&NudgeCode::AllStrong));
}

#[test]
fn comparing_without_counter_evidence_asks_what_would_flip_it() {
    let mut session = decision();
    argue_and_score(&mut session);
    let rescore = json!([{"op": "score", "criterion": "c2", "branch": "B", "rating": "mixed", "reason": "ram cost"}]);
    add(&mut session, rescore).unwrap();
    let nudge = engine::nudge(&mut session, Phase::Compare, &Events::default(), NODE_CAP);
    assert_eq!(
        nudge.map(|nudge| nudge.code),
        Some(NudgeCode::NoCounterEvidence)
    );
}

#[test]
fn criteria_added_after_arguing_are_marked() {
    let mut session = decision();
    argue_and_score(&mut session);
    add(
        &mut session,
        json!([{"op": "criterion", "text": "ops burden"}]),
    )
    .unwrap();
    let marked: Vec<bool> = session
        .criteria
        .iter()
        .map(|criterion| criterion.after_arguing)
        .collect();
    assert_eq!(marked, [false, false, true]);
}

#[test]
fn a_mismatched_after_is_reported_not_refused() {
    let mut session = decision();
    let applied = add(
        &mut session,
        json!([
            {"op": "node", "branch": "A", "kind": "note", "text": "first"},
            {"op": "node", "branch": "A", "kind": "note", "text": "second"},
            {"op": "node", "branch": "A", "kind": "note", "text": "third", "after": "A1"}
        ]),
    )
    .unwrap();
    assert_eq!(applied.created, ["A1", "A2", "A3"]);
    assert_eq!(applied.notes.len(), 1);
}

#[test]
fn debug_needs_a_falsifying_check_per_hypothesis() {
    let mut session = open(json!({"problem": "flaky test", "kind": "debug"}));
    add_one(
        &mut session,
        json!({"op": "node", "kind": "hypothesis", "text": "race on port"}),
    );
    assert!(!engine::progress(&session).ready);
    add(
        &mut session,
        json!([
            {"op": "node", "kind": "assumption", "text": "fails only in parallel", "check": "run single-threaded"},
            {"op": "link", "from": "n2", "to": "n1", "relation": "supports"}
        ]),
    )
    .unwrap();
    assert!(engine::progress(&session).ready);
}

#[test]
fn findings_rows_need_every_field_and_a_ruling_for_agent_changes() {
    let mut session = open(json!({"problem": "review wave", "kind": "findings"}));
    let row = json!({
        "title": "dup helper", "cause": "copy", "red": "dup test", "measures": "one owner",
        "interfaces": "none", "lane": "engine", "order": "first", "agent_change": true
    });
    add(
        &mut session,
        json!([{"op": "node", "kind": "row", "text": "dup helper", "row": row}]),
    )
    .unwrap();
    assert!(!engine::progress(&session).ready);
    add(
        &mut session,
        json!([{"op": "revise", "node": "n1", "row": {"ruling": "keep"}}]),
    )
    .unwrap();
    assert!(engine::progress(&session).ready);
}

#[test]
fn review_needs_every_lens_walked() {
    let mut session =
        open(json!({"problem": "review", "kind": "review", "lenses": ["spec", "bugs"]}));
    add_one(
        &mut session,
        json!({"op": "walk", "lens": "l1", "note": "matches"}),
    );
    assert!(!engine::progress(&session).ready);
    add_one(
        &mut session,
        json!({"op": "walk", "lens": "l2", "note": "none found"}),
    );
    assert!(engine::progress(&session).ready);
}

#[test]
fn revising_a_verified_assumption_resets_its_verification() {
    let mut session = quick();
    add(
        &mut session,
        json!([
            {"op": "node", "key": "load-low", "kind": "assumption", "text": "load stays low"},
            {"op": "check", "node": "load-low", "result": "verified", "ref": "metrics:3", "basis": "ran"},
            {"op": "revise", "node": "load-low", "text": "load stays below 10 rps"}
        ]),
    )
    .unwrap();
    let node = session.node("n1").expect("node exists");
    assert_eq!(node.state, Some(AssumptionState::Unverified));
    assert!(node.refs.is_empty());
    assert_eq!(node.history[0].refs.len(), 1);
}

#[test]
fn a_hypothesis_linked_only_to_plain_evidence_is_not_checked() {
    let mut session = open(json!({"problem": "flaky test", "kind": "debug"}));
    add(
        &mut session,
        json!([
            {"op": "node", "kind": "hypothesis", "text": "race on port"},
            {"op": "node", "kind": "evidence", "text": "saw it once"},
            {"op": "link", "from": "n2", "to": "n1", "relation": "supports"}
        ]),
    )
    .unwrap();
    assert!(!engine::progress(&session).ready);
}

#[test]
fn falsification_flags_dependents_transitively_and_their_branch() {
    let mut session = decision();
    add(
        &mut session,
        json!([
            {"op": "node", "key": "base", "kind": "assumption", "text": "disk is local"},
            {"op": "node", "key": "middle", "kind": "assumption", "text": "fsync is cheap", "depends_on": ["base"]},
            {"op": "node", "branch": "B", "kind": "evidence", "text": "writes stay fast", "depends_on": ["middle"]},
            {"op": "check", "node": "base", "result": "falsified", "ref": "mount:1", "basis": "ran"}
        ]),
    )
    .unwrap();
    assert!(session.node("B1").expect("node exists").flagged);
    assert_eq!(engine::progress(&session).flagged_branches, ["B"]);
}

#[test]
fn matching_generated_names_are_unambiguous() {
    let mut session = quick();
    let result = add(
        &mut session,
        json!([
            {"op":"branch","label":"A","hypothesis":"first"},
            {"op":"branch","label":"b","hypothesis":"second"},
            {"op":"criterion","text":"c1"},
            {"op":"lens","text":"L1"}
        ]),
    )
    .unwrap();
    assert_eq!(result.created, ["A", "B", "c1", "l1"]);
    assert_eq!(session.find("B", IdKind::Branch).as_deref(), Some("B"));
}

#[test]
fn later_labels_cannot_shadow_retry_keys_by_case() {
    let mut session = quick();
    add_one(
        &mut session,
        json!({"op":"branch","label":"local","key":"DISK","hypothesis":"first"}),
    );
    let other = json!([{"op":"branch","label":"disk","hypothesis":"second"}]);
    assert_eq!(refusal_of(&mut session, other), RefusalCode::NameTaken);
}

#[test]
fn names_cannot_shadow_future_ids_or_existing_labels() {
    for item in [
        json!({"op":"branch","label":"b","hypothesis":"fast"}),
        json!({"op":"criterion","text":"C2"}),
        json!({"op":"lens","text":"l2"}),
    ] {
        assert_eq!(
            refusal_of(&mut quick(), json!([item])),
            RefusalCode::NameTaken
        );
    }
    let mut session = decision();
    let alias = json!([{"op":"branch","key":"memory","label":"cached","hypothesis":"fast"}]);
    assert_eq!(refusal_of(&mut session, alias), RefusalCode::NameTaken);
    assert_eq!(session.find("memory", IdKind::Branch).as_deref(), Some("B"));
}

#[test]
fn malformed_items_are_refused_with_their_code() {
    let cases = [
        (
            json!({"op": "node", "key": "c1", "kind": "note", "text": "x"}),
            RefusalCode::KeyLooksLikeId,
        ),
        (
            json!({"op": "score", "criterion": "c1", "branch": "A", "reason": "slow"}),
            RefusalCode::Missing,
        ),
        (
            json!({"op": "branch", "label": "x", "hypothesis": "y", "confidence": 0.6}),
            RefusalCode::BadItem,
        ),
        (
            json!({"op": "node", "kind": "note", "text": "plain", "critical": true}),
            RefusalCode::BadItem,
        ),
    ];
    for (item, code) in cases {
        let refused = refusal_of(&mut decision(), json!([item]));
        assert_eq!(refused, code, "{item}");
    }
}

#[test]
fn a_key_reused_for_different_content_is_refused() {
    let mut session = quick();
    add_one(
        &mut session,
        json!({"op": "node", "key": "first", "kind": "note", "text": "one"}),
    );
    let item = json!([{"op": "node", "key": "first", "kind": "note", "text": "two"}]);
    assert_eq!(refusal_of(&mut session, item), RefusalCode::KeyReused);
}

#[test]
fn a_key_used_twice_in_one_list_is_refused() {
    let mut session = quick();
    let items = json!([
        {"op": "node", "key": "same", "kind": "note", "text": "one"},
        {"op": "node", "key": "same", "kind": "note", "text": "one"}
    ]);
    assert_eq!(refusal_of(&mut session, items), RefusalCode::KeyReused);
}

#[test]
fn concluding_too_early_lists_every_gap() {
    let mut session = decision();
    let gaps: usize = engine::progress(&session)
        .measures
        .iter()
        .map(|measure| measure.missing.len())
        .sum();
    let refusal = conclude(&mut session, verdict(), Instant::now()).unwrap_err();
    assert_eq!(gaps, 6);
    assert_eq!(refusal.args[0].split(rules::LIST_SEPARATOR).count(), gaps);
}

#[test]
fn becoming_ready_with_a_critical_assumption_open_asks_to_verify_it() {
    let mut session = decision();
    critical_assumption(&mut session);
    assert_eq!(
        nudge_after(&mut session, settled()),
        Some(NudgeCode::CriticalOpen)
    );
}

#[test]
fn selection_questions_come_before_critical_open() {
    let mut session = decision();
    critical_assumption(&mut session);
    add(&mut session, graded("strong")).unwrap();
    assert_eq!(compare_nudge(&mut session), Some(NudgeCode::AllStrong));
}

#[test]
fn debug_sessions_never_ask_for_a_second_branch() {
    let mut session = open(json!({"problem": "flaky test", "kind": "debug"}));
    let item = json!([{"op": "node", "kind": "hypothesis", "text": "race", "confidence": 0.4}]);
    assert_eq!(nudge_after(&mut session, item), None);
}

#[test]
fn falsification_on_the_only_line_asks_what_changes() {
    let mut session = quick();
    falsifiable(&mut session, None);
    assert_eq!(
        nudge_after(&mut session, falsify()),
        Some(NudgeCode::FalsifiedDependency)
    );
}

#[test]
fn a_nudge_held_back_by_the_quiet_reply_is_delivered_next() {
    let mut session = quick();
    let low = json!([{"op": "node", "kind": "note", "text": "unsure", "confidence": 0.3}]);
    assert_eq!(
        nudge_after(&mut session, low),
        Some(NudgeCode::SecondAnswer)
    );
    falsifiable(&mut session, None);
    assert_eq!(nudge_after(&mut session, falsify()), None);
    assert_eq!(
        nudge_after(&mut session, notes(None, 1)),
        Some(NudgeCode::FalsifiedDependency)
    );
}

#[test]
fn a_concluded_session_is_never_nudged() {
    let mut session = quick();
    critical_assumption(&mut session);
    finish(&mut session, "done");
    assert_eq!(compare_nudge(&mut session), None);
}

#[test]
fn the_budget_nudge_follows_the_node_cap() {
    let mut session = quick();
    add(&mut session, notes(None, 1)).unwrap();
    let applied = apply_with(&mut session, notes(None, 5), 8).unwrap();
    let code = engine::nudge(&mut session, Phase::Add, &applied.events, 8).map(|nudge| nudge.code);
    assert_eq!(code, Some(NudgeCode::Budget));
}

#[test]
fn a_retried_check_is_not_reported_as_created() {
    let mut session = quick();
    add_one(
        &mut session,
        json!({"op": "node", "key": "cache-warm", "kind": "assumption", "text": "cache is warm"}),
    );
    let check = json!([{"op": "check", "key": "warm-check", "node": "cache-warm", "result": "verified", "ref": "log:9", "basis": "ran"}]);
    add(&mut session, check.clone()).unwrap();
    assert!(add(&mut session, check).unwrap().created.is_empty());
}

#[test]
fn a_revise_without_text_row_or_refs_is_refused() {
    let mut session = quick();
    let items = json!([
        {"op": "node", "kind": "note", "text": "plain"},
        {"op": "revise", "node": "n1"}
    ]);
    assert_eq!(refusal_of(&mut session, items), RefusalCode::Missing);
}

#[test]
fn ids_resolve_without_regard_to_case() {
    let mut session = decision();
    add(
        &mut session,
        json!([
            {"op": "node", "branch": "a", "kind": "evidence", "text": "on disk"},
            {"op": "score", "criterion": "C1", "branch": "b", "rating": "weak", "reason": "slow"},
            {"op": "node", "kind": "note", "text": "follows", "depends_on": ["a1"]}
        ]),
    )
    .unwrap();
    assert_eq!(session.scores.len(), 1);
}

#[test]
fn start_refusals_name_the_field_they_came_from() {
    let start = json!({"problem": "p", "kind": "decision", "criteria": ["c"], "alternatives": alternatives(5)});
    let refusal = begin(start).unwrap_err();
    assert_eq!(
        refusal.item,
        Some(rules::fill(rules::START_LABELS[2], &["5"]))
    );
}

#[test]
fn merge_and_reframe_verdicts_conclude() {
    let reasons =
        json!([{"criterion": "c1", "reason": "split"}, {"criterion": "c2", "reason": "tie"}]);
    let verdicts = [
        json!({"summary": "both", "verdict": "merge", "reasons": reasons,
               "parts": [{"branch": "A", "part": "durability"}, {"branch": "B", "part": "speed"}]}),
        json!({"summary": "neither", "verdict": "reframe", "reasons": reasons, "framing": "cache in front of disk",
               "traps": [{"branch": "A", "trap": "slow"}, {"branch": "B", "trap": "lossy"}]}),
    ];
    for input in verdicts {
        let mut session = decision();
        argue_and_score(&mut session);
        conclude(&mut session, verdict_of(input), Instant::now()).unwrap();
        assert!(session.record.is_some());
    }
}

#[test]
fn the_record_names_nodes_resting_on_a_falsified_assumption() {
    let mut session = decision();
    falsifiable(&mut session, Some("A"));
    add(&mut session, falsify()).unwrap();
    argue_and_score(&mut session);
    conclude(&mut session, verdict(), Instant::now()).unwrap();
    assert_eq!(session.record.expect("record exists").flagged, ["A1"]);
}

#[test]
fn a_node_on_branch_c_does_not_hide_criterion_c1() {
    let mut session = open(
        json!({"problem": "p", "kind": "decision", "criteria": ["cost"], "alternatives": alternatives(3)}),
    );
    add(
        &mut session,
        json!([
            {"op": "node", "branch": "C", "kind": "evidence", "text": "cheap"},
            {"op": "score", "criterion": "c1", "branch": "A", "rating": "weak", "reason": "dear"}
        ]),
    )
    .unwrap();
    assert_eq!(session.scores.len(), 1);
}

#[test]
fn revising_evidence_requires_fresh_refs_and_revise_can_replace_them() {
    let mut session = quick();
    add(
        &mut session,
        json!([
            {"op": "node", "kind": "evidence", "text": "fast", "refs": ["bench:1"], "basis": "ran"},
            {"op": "node", "kind": "evidence", "text": "small", "refs": ["size:1"], "basis": "ran"},
            {"op": "revise", "node": "n1", "text": "fast enough"},
            {"op": "revise", "node": "n2", "text": "small enough", "refs": ["size:2"], "basis": "ran"}
        ]),
    )
    .unwrap();
    let first = session.node("n1").unwrap();
    assert!(first.refs.is_empty());
    assert_eq!(first.history[0].refs, ["bench:1"]);
    assert_eq!(session.node("n2").expect("node exists").refs, ["size:2"]);
}

#[test]
fn falsifying_a_linked_check_flags_the_hypothesis_without_asking() {
    let mut session = open(json!({"problem": "flaky test", "kind": "debug"}));
    add(
        &mut session,
        json!([
            {"op": "node", "key": "port-race", "kind": "hypothesis", "text": "race on port"},
            {"op": "node", "key": "single", "kind": "assumption", "text": "passes alone", "check": "run alone"},
            {"op": "link", "from": "single", "to": "port-race", "relation": "supports"}
        ]),
    )
    .unwrap();
    let falsified = json!([{"op": "check", "node": "single", "result": "falsified", "ref": "run:2", "basis": "ran"}]);
    let code = nudge_after(&mut session, falsified);
    assert!(session.node("n1").expect("node exists").flagged);
    assert_eq!(code, None);
}

#[test]
fn a_key_never_hides_a_name_of_another_kind() {
    let mut session = open(json!({"problem": "p", "kind": "review", "lenses": ["budget"]}));
    let items = json!([
        {"op": "node", "key": "budget", "kind": "note", "text": "a note keyed budget"},
        {"op": "walk", "lens": "budget", "note": "walked by name"}
    ]);
    add(&mut session, items).unwrap();
    assert_eq!(session.walks[0].lens, "l1");
}

#[test]
fn debug_alternatives_start_as_hypotheses() {
    let session =
        open(json!({"problem": "flaky", "kind": "debug", "alternatives": alternatives(2)}));
    let progress = engine::progress(&session);
    let hypotheses = progress
        .measures
        .iter()
        .find(|measure| measure.requirement == rules::Requirement::Hypotheses)
        .map(|measure| measure.done);
    assert_eq!(hypotheses, Some(2));
    assert_eq!(
        session.node("A1").map(|node| node.kind),
        Some(NodeKind::Hypothesis)
    );
}

#[test]
fn start_and_conclude_inputs_refuse_unknown_fields() {
    let start = json!({"problem": "p", "kind": "verify", "alternative": []});
    let verdict = json!({"session": "t1", "summary": "s", "trap": []});
    assert!(serde_json::from_value::<StartInput>(start).is_err());
    assert!(serde_json::from_value::<ConcludeInput>(verdict).is_err());
}

#[test]
fn a_verdict_without_a_session_does_not_parse() {
    let verdict = json!({"summary": "s"});
    assert!(serde_json::from_value::<ConcludeInput>(verdict).is_err());
}

#[test]
fn a_verdict_naming_an_unknown_branch_is_incomplete() {
    let mut session = decision();
    argue_and_score(&mut session);
    let reasons = json!([{"criterion": "c1", "reason": "x"}, {"criterion": "c2", "reason": "y"}]);
    let input = json!({"summary": "s", "verdict": "pick", "chosen": "B", "reasons": reasons, "flip": "f",
                       "traps": [{"branch": "A", "trap": "t"}, {"branch": "E", "trap": "ghost"}]});
    let refusal = conclude(&mut session, verdict_of(input), Instant::now()).unwrap_err();
    assert_eq!(refusal.code, RefusalCode::VerdictIncomplete);
}

#[test]
fn a_held_nudge_survives_new_candidates_and_quiet_replies() {
    let mut session = quick();
    let low = json!([{"op": "node", "kind": "note", "text": "unsure", "confidence": 0.3}]);
    assert_eq!(
        nudge_after(&mut session, low.clone()),
        Some(NudgeCode::SecondAnswer)
    );
    falsifiable(&mut session, None);
    assert_eq!(nudge_after(&mut session, falsify()), None);
    let mut asked = Vec::new();
    for _ in 0..4 {
        asked.extend(nudge_after(&mut session, low.clone()));
    }
    assert!(asked.contains(&NudgeCode::FalsifiedDependency));
}

#[test]
fn a_held_falsification_question_is_dropped_once_verified() {
    let mut session = quick();
    let low = json!([{"op": "node", "kind": "note", "text": "unsure", "confidence": 0.3}]);
    nudge_after(&mut session, low);
    falsifiable(&mut session, None);
    nudge_after(&mut session, falsify());
    let verified = json!([{"op": "check", "node": "writes-rare", "result": "verified", "ref": "trace:13", "basis": "ran"}]);
    assert_eq!(nudge_after(&mut session, verified), None);
}

type CompareCase = (fn(&mut Session), NudgeCode);

#[test]
fn the_first_compare_question_follows_the_session_state() {
    let cases: [CompareCase; 2] = [
        (critical_assumption, NudgeCode::CriticalOpen),
        (argue_and_score, NudgeCode::AllStrong),
    ];
    for (setup, expected) in cases {
        let mut session = decision();
        setup(&mut session);
        assert_eq!(compare_nudge(&mut session), Some(expected));
    }
}

#[test]
fn a_verification_session_with_a_second_answer_open_is_not_one_line() {
    let mut session = quick();
    add(&mut session, notes(None, 1)).unwrap();
    add_one(
        &mut session,
        json!({"op": "branch", "label": "other", "hypothesis": "maybe"}),
    );
    let low = json!([{"op": "node", "kind": "note", "text": "unsure", "confidence": 0.3}]);
    assert_eq!(nudge_after(&mut session, low), None);
}

#[test]
fn a_lens_walked_on_a_branch_counts_in_kinds_without_branch_lenses() {
    let mut session = open(json!({"problem": "flaky", "kind": "debug", "lenses": ["timing"]}));
    add(
        &mut session,
        json!([
            {"op": "branch", "label": "race", "hypothesis": "port"},
            {"op": "node", "kind": "assumption", "text": "alone passes", "check": "run alone","supports":["A1"]},
            {"op": "walk", "lens": "l1", "branch": "A", "note": "timing checked"}
        ]),
    )
    .unwrap();
    assert!(engine::progress(&session).ready);
}

#[test]
fn a_decision_without_branches_lists_both_missing_branches() {
    let session = open(json!({"problem": "p", "kind": "decision", "criteria": ["cost"]}));
    let progress = engine::progress(&session);
    let branches = progress
        .measures
        .iter()
        .find(|measure| measure.requirement == rules::Requirement::Branches)
        .expect("decisions require branches");
    assert_eq!(branches.missing.len(), 2);
}

#[test]
fn concluding_at_the_node_cap_records_the_remaining_gaps() {
    let mut session = decision();
    apply_with(&mut session, notes(Some("A"), 2), 2).unwrap();
    engine::conclude(&mut session, verdict(), 2, Instant::now()).unwrap();
    assert!(
        !session
            .record
            .expect("record exists")
            .check_items
            .is_empty()
    );
}

#[test]
fn cross_branch_links_leave_out_links_inside_one_branch() {
    let mut session = decision();
    add(
        &mut session,
        json!([
            {"op": "node", "branch": "A", "kind": "evidence", "text": "one"},
            {"op": "node", "branch": "A", "kind": "evidence", "text": "two"},
            {"op": "node", "branch": "B", "kind": "evidence", "text": "three"},
            {"op": "link", "from": "A2", "to": "A1", "relation": "supports"},
            {"op": "link", "from": "B1", "to": "A1", "relation": "contradicts"}
        ]),
    )
    .unwrap();
    let ends: Vec<(&str, &str)> = session
        .cross_branch_links()
        .iter()
        .map(|link| (link.from.as_str(), link.to.as_str()))
        .collect();
    assert_eq!(ends, [("B1", "A1")]);
}

#[test]
fn a_criterion_key_never_names_a_node() {
    let mut session =
        open(json!({"problem": "p", "kind": "decision", "alternatives": alternatives(3)}));
    add(
        &mut session,
        json!([
            {"op": "criterion", "key": "cost", "text": "cost"},
            {"op": "node", "branch": "C", "kind": "evidence", "text": "cheap"}
        ]),
    )
    .unwrap();
    let revise = json!([{"op": "revise", "node": "cost", "text": "dearer"}]);
    assert_eq!(refusal_of(&mut session, revise), RefusalCode::UnknownRef);
}

#[test]
fn a_check_linked_from_the_hypothesis_does_not_count() {
    let mut session = open(json!({"problem": "flaky test", "kind": "debug"}));
    add(
        &mut session,
        json!([
            {"op": "node", "kind": "hypothesis", "text": "race on port"},
            {"op": "node", "kind": "assumption", "text": "fails only in parallel", "check": "run single-threaded"},
            {"op": "link", "from": "n1", "to": "n2", "relation": "supports"}
        ]),
    )
    .unwrap();
    assert!(!engine::progress(&session).ready);
}

fn rested_hypothesis() -> Session {
    let mut session = open(json!({"problem": "flaky test", "kind": "debug"}));
    add(
        &mut session,
        json!([
            {"op": "node", "key": "parallel-only", "kind": "assumption", "text": "fails only in parallel", "check": "run single-threaded"},
            {"op": "node", "kind": "hypothesis", "text": "race on port", "depends_on": ["parallel-only"]}
        ]),
    )
    .unwrap();
    session
}

#[test]
fn a_hypothesis_resting_on_a_checked_assumption_counts_as_checked() {
    assert!(engine::progress(&rested_hypothesis()).ready);
}

#[test]
fn ruling_out_every_hypothesis_is_reported() {
    let mut session = rested_hypothesis();
    let falsified = json!([{"op": "check", "node": "parallel-only", "result": "falsified", "ref": "run:1", "basis": "ran"}]);
    add(&mut session, falsified).unwrap();
    assert!(engine::progress(&session).ruled_out);
}

#[test]
fn minimum_requirements_report_the_real_count() {
    let session = open(json!({
        "problem": "p", "kind": "decision", "criteria": ["a", "b", "c"],
        "alternatives": alternatives(3)
    }));
    let progress = engine::progress(&session);
    let done = |wanted: rules::Requirement| {
        progress
            .measures
            .iter()
            .find(|measure| measure.requirement == wanted)
            .map(|measure| measure.done)
    };
    assert_eq!(done(rules::Requirement::Criteria), Some(3));
    assert_eq!(done(rules::Requirement::Branches), Some(3));
}

#[test]
fn criteria_lenses_and_branches_answer_to_their_names() {
    let mut session = open(json!({
        "problem": "p", "kind": "decision", "criteria": ["cost"], "lenses": ["budget"],
        "alternatives": alternatives(2)
    }));
    add(
        &mut session,
        json!([
            {"op": "score", "criterion": "Cost", "branch": "option 1", "rating": "weak", "reason": "dear"},
            {"op": "walk", "lens": "budget", "branch": "option 0", "note": "fits"}
        ]),
    )
    .unwrap();
    let score = &session.scores[0];
    assert_eq!(
        (score.criterion.as_str(), score.branch.as_str()),
        ("c1", "B")
    );
    assert_eq!(session.walks[0].lens, "l1");
}

#[test]
fn a_near_miss_name_is_refused_instead_of_matching_its_first_word() {
    let mut session = open(json!({
        "problem": "p", "kind": "decision", "criteria": ["cost"],
        "alternatives": [
            {"label": "cache", "hypothesis": "keep it"},
            {"label": "cache warm", "hypothesis": "prefill it"}
        ]
    }));
    let score = json!([
        {"op": "score", "criterion": "c1", "branch": "cache warm-up", "rating": "weak", "reason": "r"}
    ]);
    assert_eq!(refusal_of(&mut session, score), RefusalCode::UnknownRef);
}

#[test]
fn two_criteria_cannot_share_a_name() {
    let start = json!({
        "problem": "p", "kind": "decision", "criteria": ["cost", "Cost"],
        "alternatives": alternatives(2)
    });
    let refusal = begin(start).unwrap_err();
    assert_eq!(
        (refusal.code, refusal.item),
        (
            RefusalCode::NameTaken,
            Some(rules::fill(rules::START_LABELS[0], &["2"]))
        )
    );
}

#[test]
fn a_branch_named_like_an_existing_branch_is_refused() {
    let mut session = decision();
    let item = json!([{"op": "branch", "label": "A", "hypothesis": "same as A"}]);
    assert_eq!(refusal_of(&mut session, item), RefusalCode::NameTaken);
}

#[test]
fn retrying_a_keyed_item_reports_a_replay() {
    let mut session = quick();
    let keyed = json!([{"op": "node", "key": "warm", "kind": "note", "text": "cache warm"}]);
    add(&mut session, keyed.clone()).unwrap();
    assert_eq!(add(&mut session, keyed).unwrap().replayed, 1);
}

#[test]
fn a_link_to_a_branch_names_the_type_it_needs() {
    let mut session = decision();
    let items = json!([
        {"op": "node", "branch": "A", "kind": "note", "text": "a"},
        {"op": "link", "from": "A1", "to": "B", "relation": "contradicts"}
    ]);
    let refusal = add(&mut session, items).unwrap_err();
    assert_eq!(
        (refusal.code, refusal.args.get(1).cloned()),
        (RefusalCode::UnknownRef, Some(wire(&IdKind::Node)))
    );
}

#[test]
fn an_unchanged_state_question_is_asked_once() {
    let mut session = decision();
    critical_assumption(&mut session);
    let asked: Vec<NudgeCode> = (0..6).filter_map(|_| compare_nudge(&mut session)).collect();
    let critical = asked
        .iter()
        .filter(|code| **code == NudgeCode::CriticalOpen)
        .count();
    assert_eq!(critical, 1);
}

#[test]
fn a_walk_keeps_its_refs() {
    let mut session = open(json!({"problem": "p", "kind": "review", "lenses": ["spec"]}));
    let walk = json!([{"op": "walk", "lens": "spec", "note": "matches", "refs": ["spec.md:10"]}]);
    add(&mut session, walk).unwrap();
    assert_eq!(session.walks[0].refs, ["spec.md:10"]);
}

#[test]
fn a_finding_ruled_reject_or_keep_needs_only_its_cause() {
    for ruling in ["reject", "keep"] {
        let mut session = open(json!({"problem": "p", "kind": "findings"}));
        let row = json!([{"op": "node", "kind": "row", "text": "claim", "row": {"cause": "code says otherwise", "ruling": ruling}}]);
        add(&mut session, row).unwrap();
        assert!(engine::progress(&session).ready);
    }
}

#[test]
fn a_reference_copied_from_the_grid_resolves() {
    let mut session = decision();
    let score = json!([{"op": "score", "criterion": "c1 latency", "branch": "A", "rating": "weak", "reason": "r"}]);
    add(&mut session, score).unwrap();
    assert_eq!(session.scores[0].criterion, "c1");
}

#[test]
fn a_check_item_naming_an_open_assumption_is_not_listed_twice() {
    let mut session = quick();
    critical_assumption(&mut session);
    let input = verdict_of(json!({"summary": "done", "check_items": ["n1: measure load"]}));
    conclude(&mut session, input, Instant::now()).unwrap();
    let record = session.record.expect("record exists");
    assert_eq!(
        (record.check_items.len(), record.open_assumptions.len()),
        (0, 1)
    );
}

#[test]
fn a_branch_opened_from_a_falsified_assumption_is_flagged() {
    let mut session = decision();
    add(
        &mut session,
        json!([
            {"op": "node", "key": "warm", "kind": "assumption", "text": "cache warm"},
            {"op": "branch", "label": "cache", "hypothesis": "warm cache wins", "from": "warm"}
        ]),
    )
    .unwrap();
    let falsified = json!([{"op": "check", "node": "warm", "result": "falsified", "ref": "log:2", "basis": "ran"}]);
    assert_eq!(
        nudge_after(&mut session, falsified),
        Some(NudgeCode::FalsifiedDependency)
    );
    assert_eq!(engine::progress(&session).flagged_branches, ["C"]);
}

#[test]
fn row_fields_on_a_note_are_refused() {
    let mut session = quick();
    let items = json!([
        {"op": "node", "kind": "note", "text": "plain"},
        {"op": "revise", "node": "n1", "row": {"cause": "copy"}}
    ]);
    assert_eq!(refusal_of(&mut session, items), RefusalCode::BadItem);
}

#[test]
fn replacing_refs_keeps_the_old_ones_in_history() {
    let mut session = quick();
    add(
        &mut session,
        json!([
            {"op": "node", "kind": "evidence", "text": "fast", "refs": ["bench:1"], "basis": "ran"},
            {"op": "revise", "node": "n1", "refs": ["bench:2"], "basis": "ran"}
        ]),
    )
    .unwrap();
    let node = session.node("n1").expect("node exists");
    assert_eq!(node.history.len(), 1);
    assert_eq!(node.history[0].refs, ["bench:1"]);
}

#[test]
fn a_queued_confidence_question_is_dropped_once_evidence_arrives() {
    let mut session = decision();
    add(&mut session, confidence(0.4)).unwrap();
    critical_assumption(&mut session);
    assert!(compare_nudge(&mut session).is_some());
    assert_eq!(nudge_after(&mut session, confidence(0.8)), None);
    let backed = json!([
        {"op": "node", "branch": "A", "kind": "evidence", "text": "bench 2x"},
        {"op": "confidence", "branch": "A", "confidence": 0.9}
    ]);
    let mut asked: Vec<NudgeCode> = nudge_after(&mut session, backed).into_iter().collect();
    for _ in 0..2 {
        asked.extend(nudge_after(&mut session, notes(Some("B"), 1)));
    }
    assert!(!asked.contains(&NudgeCode::ConfidenceWithoutEvidence));
}

#[test]
fn a_contradiction_beside_the_only_branch_is_not_on_the_line() {
    let mut session =
        open(json!({"problem": "p", "kind": "decision", "alternatives": alternatives(1)}));
    add(&mut session, notes(Some("A"), 1)).unwrap();
    let items = json!([
        {"op": "node", "kind": "note", "text": "load is low"},
        {"op": "node", "kind": "note", "text": "load spikes at noon"},
        {"op": "link", "from": "n2", "to": "n1", "relation": "contradicts"}
    ]);
    assert_eq!(nudge_after(&mut session, items), None);
}

#[test]
fn a_line_resting_on_a_falsified_assumption_is_asked_for_a_second_answer() {
    let mut session = quick();
    falsifiable(&mut session, None);
    let mut asked: Vec<NudgeCode> = nudge_after(&mut session, falsify()).into_iter().collect();
    for _ in 0..2 {
        asked.extend(nudge_after(&mut session, notes(None, 1)));
    }
    assert_eq!(
        asked,
        [NudgeCode::FalsifiedDependency, NudgeCode::SecondAnswer]
    );
}

fn field_value(field: &str) -> Value {
    match field {
        "kind" => json!("note"),
        "relation" => json!("supports"),
        "result" => json!("verified"),
        "rating" => json!("weak"),
        "confidence" => json!(0.5),
        "node" | "to" => json!("n1"),
        "from" => json!("n2"),
        "criterion" => json!("c1"),
        "branch" => json!("A"),
        "over" => json!("B"),
        "lens" => json!("l1"),
        "requirement" => json!("r1"),
        "fit" => json!("unknown"),
        "basis" => json!("ran"),
        _ => json!("x"),
    }
}

#[test]
fn a_grounded_claim_without_its_basis_is_refused() {
    let unfounded = [
        json!({"op": "node", "kind": "evidence", "text": "seen", "refs": ["a.rs:3"]}),
        json!({"op": "check", "node": "n1", "result": "verified", "ref": "a.rs:3"}),
        json!({"op": "revise", "node": "n2", "refs": ["a.rs:4"]}),
    ];
    for item in unfounded {
        let mut session = quick();
        critical_assumption(&mut session);
        add_one(
            &mut session,
            json!({"op": "node", "kind": "evidence", "text": "seen", "refs": ["a.rs:2"], "basis": "read"}),
        );
        let refusal = add(&mut session, json!([item])).expect_err("item is refused");
        assert_eq!(
            (refusal.code, refusal.args.first().map(String::as_str)),
            (RefusalCode::Missing, Some("basis"))
        );
    }
}

#[test]
fn the_first_note_asks_for_a_rival_only_on_one_declared_line_without_a_rival_note() {
    let cases = [
        (
            json!({"problem": "p", "kind": "verify"}),
            json!([
                {"op": "branch", "label": "other", "hypothesis": "maybe"},
                {"op": "node", "branch": "A", "kind": "note", "text": "argued"}
            ]),
        ),
        (
            json!({"problem": "p", "kind": "decision"}),
            json!([{"op": "node", "kind": "note", "text": "first"}]),
        ),
        (
            json!({"problem": "p", "kind": "verify"}),
            json!([
                {"op": "node", "kind": "rival", "prediction":"old", "observation":"current", "claim_type":"fact", "text": "stale cache", "refs": ["deploy.log:8"], "basis": "read"},
                {"op": "node", "kind": "note", "text": "fresh"}
            ]),
        ),
    ];
    for (start, items) in cases {
        let mut session = open(start);
        assert_eq!(nudge_after(&mut session, items), None);
    }
}

#[test]
fn a_rival_answers_a_queued_rival_question() {
    let mut session =
        open(json!({"problem": "p", "kind": "decision", "alternatives": alternatives(1)}));
    add(&mut session, confidence(0.4)).unwrap();
    nudge_after(&mut session, confidence(0.8));
    nudge_after(&mut session, notes(Some("A"), 1));
    let rival = json!([{"op": "node", "kind": "rival", "prediction":"old", "observation":"current", "claim_type":"fact", "text": "stale cache", "refs": ["log:1"], "basis": "read"}]);
    assert_eq!(nudge_after(&mut session, rival), None);
}

#[test]
fn a_later_check_replaces_the_evidence_and_keeps_the_earlier_one_in_history() {
    let mut session = quick();
    critical_assumption(&mut session);
    let checks = json!([
        {"op": "check", "node": "n1", "result": "verified", "ref": "a.rs:3", "basis": "read"},
        {"op": "check", "node": "n1", "result": "verified", "ref": "cargo test", "basis": "ran"}
    ]);
    add(&mut session, checks).unwrap();
    let node = session.node("n1").expect("node exists");
    let earlier = node
        .history
        .last()
        .map(|revision| (revision.refs.clone(), revision.basis));
    assert_eq!(
        (node.refs.clone(), node.basis, earlier),
        (
            vec!["cargo test".to_string()],
            Some(Basis::Ran),
            Some((vec!["a.rs:3".to_string()], Some(Basis::Read)))
        )
    );
}

#[test]
fn a_rival_needs_its_ruling_out_ref() {
    let mut session = quick();
    let refusal = add(
        &mut session,
        json!([{"op": "node", "kind": "rival", "text": "stale cache"}]),
    )
    .expect_err("item is refused");
    assert_eq!(
        (refusal.code, refusal.args.first().map(String::as_str)),
        (RefusalCode::Missing, Some("refs"))
    );
}

#[test]
fn a_basis_without_refs_is_refused() {
    let mut session = quick();
    let refusal = add(
        &mut session,
        json!([{"op": "node", "kind": "evidence", "text": "seen", "basis": "read"}]),
    )
    .expect_err("item is refused");
    assert_eq!(
        (refusal.code, refusal.args.first().map(String::as_str)),
        (RefusalCode::Missing, Some("refs"))
    );
}

#[test]
fn a_revised_basis_regrounds_the_kept_refs() {
    let mut session = quick();
    let items = json!([
        {"op": "node", "kind": "evidence", "text": "fast", "refs": ["bench"], "basis": "ran"},
        {"op": "revise", "node": "n1", "basis": "read"}
    ]);
    add(&mut session, items).unwrap();
    assert_eq!(
        session.node("n1").and_then(|node| node.basis),
        Some(Basis::Read)
    );
}

#[test]
fn an_assumption_takes_its_evidence_through_check() {
    let mut session = quick();
    critical_assumption(&mut session);
    let item = json!([{"op": "revise", "node": "n1", "refs": ["a.rs:3"], "basis": "read"}]);
    assert_eq!(refusal_of(&mut session, item), RefusalCode::AssumptionRefs);
}

#[test]
fn a_critical_assumption_in_verification_is_asked_to_be_settled() {
    let mut session = quick();
    add(&mut session, notes(None, 1)).unwrap();
    let item =
        json!([{"op": "node", "kind": "assumption", "text": "load stays low", "critical": true}]);
    assert_eq!(
        nudge_after(&mut session, item),
        Some(NudgeCode::CriticalOpen)
    );
}

#[test]
fn a_grounded_claim_keeps_its_basis() {
    let mut session = quick();
    critical_assumption(&mut session);
    let items = json!([
        {"op": "node", "kind": "evidence", "text": "seen", "refs": ["a.rs:3"], "basis": "read"},
        {"op": "check", "node": "n1", "result": "verified", "ref": "cargo test", "basis": "ran"}
    ]);
    add(&mut session, items).unwrap();
    let bases: Vec<Option<Basis>> = ["n1", "n2"]
        .iter()
        .map(|id| session.node(id).and_then(|node| node.basis))
        .collect();
    assert_eq!(bases, [Some(Basis::Ran), Some(Basis::Read)]);
}

#[test]
fn every_missing_required_field_is_named() {
    let mut base = open(json!({
        "problem": "p", "kind": "decision", "criteria": ["cost"], "lenses": ["spec"],
        "requirements": ["reuse"], "alternatives": alternatives(2)
    }));
    add(
        &mut base,
        json!([
            {"op": "node", "kind": "assumption", "text": "base"},
            {"op": "node", "kind": "note", "text": "other"}
        ]),
    )
    .unwrap();
    for fields in &rules::OP_FIELDS {
        for omitted in fields.required.iter().copied() {
            let mut item = json!({"op": wire(&fields.op)});
            for field in fields
                .required
                .iter()
                .copied()
                .filter(|field| *field != omitted)
            {
                item[field] = field_value(field);
            }
            let refusal = add(&mut base.clone(), json!([item])).expect_err("item is refused");
            assert_eq!(
                (refusal.code, refusal.args.first().map(String::as_str)),
                (RefusalCode::Missing, Some(omitted))
            );
        }
    }
}

fn tie_broken() -> Value {
    json!([{"op": "versus", "criterion": "c2", "branch": "B", "over": "A", "even": true, "reason": "same cost"}])
}

fn led_by_a() -> Value {
    json!([{"op": "versus", "criterion": "c2", "branch": "A", "over": "B", "reason": "cheaper"}])
}

fn measure_of(session: &Session, wanted: rules::Requirement) -> Option<(usize, usize)> {
    engine::progress(session)
        .measures
        .iter()
        .find(|measure| measure.requirement == wanted)
        .map(|measure| (measure.done, measure.total))
}

fn debug_ready() -> Session {
    let mut session = open(json!({"problem": "flaky test", "kind": "debug"}));
    add(
        &mut session,
        json!([
            {"op": "node", "key": "race", "kind": "hypothesis", "text": "race on port"},
            {"op": "node", "key": "alone", "kind": "assumption", "text": "passes alone", "check": "run alone"},
            {"op": "link", "from": "alone", "to": "race", "relation": "supports"},
            {"op": "node", "key": "clock", "kind": "hypothesis", "text": "clock skew"},
            {"op": "node", "key": "synced", "kind": "assumption", "text": "fails with synced clocks", "check": "sync and rerun"},
            {"op": "link", "from": "synced", "to": "clock", "relation": "supports"}
        ]),
    )
    .expect("fixture applies");
    session
}

fn asked_critical() -> Session {
    let mut session = quick();
    add(
        &mut session,
        json!([{"op": "node", "kind": "rival", "prediction":"old", "observation":"current", "claim_type":"fact", "text": "stale", "refs": ["log:1"], "basis": "read"}]),
    )
    .expect("fixture applies");
    let critical = json!([{"op": "node", "key": "low", "kind": "assumption", "text": "load stays low", "critical": true}]);
    assert_eq!(
        nudge_after(&mut session, critical),
        Some(NudgeCode::CriticalOpen)
    );
    session
}

#[test]
fn a_ready_decision_names_what_its_verdict_needs() {
    let mut session = decision();
    add(&mut session, argued()).unwrap();
    add(&mut session, tie_broken()).unwrap();
    let criteria = ["c1", "c2"].join(rules::ID_SEPARATOR);
    let expected = rules::fill(rules::kind_rule(Kind::Decision).conclude, &[criteria]);
    assert_eq!(engine::progress(&session).conclude, Some(expected));
}

#[test]
fn tied_top_ratings_need_a_versus_item() {
    let mut session = decision();
    add(&mut session, argued()).unwrap();
    assert_eq!(
        measure_of(&session, rules::Requirement::TiesBroken),
        Some((0, 1))
    );
    assert!(!engine::progress(&session).ready);
    let won = json!([{"op": "versus", "criterion": "c2", "branch": "B", "over": "A", "reason": "cheaper"}]);
    add(&mut session, won).unwrap();
    assert!(engine::progress(&session).ready);
}

#[test]
fn an_even_versus_breaks_a_tie() {
    let mut session = decision();
    add(&mut session, argued()).unwrap();
    let even = json!([{"op": "versus", "criterion": "c2", "branch": "A", "over": "B", "even": true, "reason": "both free"}]);
    add(&mut session, even).unwrap();
    assert!(engine::progress(&session).ready);
}

#[test]
fn a_versus_needs_two_different_branches() {
    let mut session = decision();
    let same =
        json!([{"op": "versus", "criterion": "c1", "branch": "A", "over": "a", "reason": "r"}]);
    let refusal = add(&mut session, same).expect_err("item is refused");
    assert_eq!(
        (refusal.code, refusal.args),
        (
            RefusalCode::BadItem,
            vec![rules::fill(rules::VERSUS_SAME, &["A"])]
        )
    );
}

#[test]
fn a_decision_becoming_ready_asks_its_selection_question_without_a_compare() {
    let mut session = decision();
    assert_eq!(
        nudge_after(&mut session, graded("strong")),
        Some(NudgeCode::AllStrong)
    );
}

#[test]
fn a_leader_resting_on_reading_is_asked_for_a_run() {
    let mut session = decision();
    add(&mut session, graded("mixed")).unwrap();
    assert_eq!(
        nudge_after(&mut session, led_by_a()),
        Some(NudgeCode::RunTheLeader)
    );
}

#[test]
fn a_leader_with_a_run_is_not_asked_for_one() {
    let mut session = decision();
    add(&mut session, graded("mixed")).unwrap();
    add(
        &mut session,
        json!([{"op": "node", "branch": "A", "kind": "evidence", "text": "bench ok", "refs": ["cargo bench"], "basis": "ran", "subject": "proposal"}]),
    )
    .unwrap();
    assert_eq!(nudge_after(&mut session, led_by_a()), None);
}

#[test]
fn debug_lists_open_checks_until_every_cause_is_settled() {
    let mut session =
        open(json!({"problem": "flaky", "kind": "debug", "alternatives": alternatives(2)}));
    add(
        &mut session,
        json!([
            {"op": "node", "key": "port", "kind": "assumption", "text": "port busy", "check": "run alone", "supports": ["A1"]},
            {"op": "node", "key": "clock", "kind": "assumption", "text": "clock drifts", "check": "pin it", "supports": ["B1"]},
            {"op": "node", "kind": "assumption", "text": "unrelated", "check": "later"}
        ]),
    )
    .unwrap();
    let pending = |session: &Session| {
        let run = engine::progress(session).run;
        run.map(|run| run.checks).unwrap_or_default()
    };
    assert!(engine::progress(&session).ready);
    assert_eq!(pending(&session), ["n1", "n2"]);
    let result = |node: &str, result: &str| json!({"op": "check", "node": node, "result": result, "ref": "run", "basis": "ran"});
    add_one(&mut session, result("clock", "inconclusive"));
    assert_eq!(pending(&session), ["n1", "n2"]);
    add_one(&mut session, result("clock", "falsified"));
    assert_eq!(pending(&session), ["n1"]);
    add_one(&mut session, result("port", "verified"));
    assert!(pending(&session).is_empty());
}

#[test]
fn a_debug_conclusion_names_a_standing_cause() {
    let mut session = debug_ready();
    let refusal = conclude(
        &mut session,
        verdict_of(json!({"summary": "race"})),
        Instant::now(),
    )
    .unwrap_err();
    assert_eq!(refusal.code, RefusalCode::VerdictIncomplete);
    conclude(
        &mut session,
        verdict_of(json!({"summary": "race", "causes": ["race"]})),
        Instant::now(),
    )
    .unwrap();
    assert_eq!(session.record.expect("record exists").causes, ["n1"]);
}

#[test]
fn a_debug_conclusion_says_once_that_it_takes_no_reasons_or_traps() {
    let mut session = debug_ready();
    let extra = json!({"summary": "race", "causes": ["race"],
        "reasons": [{"criterion": "records", "reason": "seen"}],
        "traps": [{"branch": "A1", "trap": "clock"}, {"branch": "B1", "trap": "port"}]});
    let refusal = conclude(&mut session, verdict_of(extra), Instant::now()).unwrap_err();
    assert_eq!(refusal.code, RefusalCode::VerdictIncomplete);
    let unused = parallel_thinking::rules::VERDICT_UNUSED;
    assert_eq!(
        refusal.args,
        [parallel_thinking::rules::fill(unused, &["debug"])]
    );
}

#[test]
fn a_ruled_out_hypothesis_is_not_a_cause() {
    let mut session = debug_ready();
    add_one(
        &mut session,
        json!({"op": "check", "node": "alone", "result": "falsified", "ref": "run:1", "basis": "ran"}),
    );
    let refusal = conclude(
        &mut session,
        verdict_of(json!({"summary": "s", "causes": ["race"]})),
        Instant::now(),
    )
    .unwrap_err();
    assert_eq!(refusal.code, RefusalCode::VerdictIncomplete);
}

#[test]
fn a_debug_with_every_hypothesis_ruled_out_concludes_without_a_cause() {
    let mut session = debug_ready();
    add(
        &mut session,
        json!([
            {"op": "check", "node": "alone", "result": "falsified", "ref": "run:1", "basis": "ran"},
            {"op": "check", "node": "synced", "result": "falsified", "ref": "run:2", "basis": "ran"}
        ]),
    )
    .unwrap();
    finish(&mut session, "unknown cause");
}

#[test]
fn an_inconclusive_check_keeps_the_assumption_unverified_with_its_attempt() {
    for result in ["inconclusive", "unverified"] {
        let mut session = quick();
        critical_assumption(&mut session);
        add(
            &mut session,
            json!([{"op": "check", "node": "n1", "result": result, "ref": "run:1", "basis": "ran"}]),
        )
        .unwrap();
        let node = session.node("n1").expect("node exists");
        assert_eq!(
            (node.state, node.refs.len()),
            (Some(AssumptionState::Unverified), 1)
        );
    }
}

#[test]
fn a_derived_claim_rests_on_its_depends_on_without_refs() {
    let mut session = quick();
    add(
        &mut session,
        json!([
            {"op": "node", "kind": "evidence", "text": "measured", "refs": ["bench"], "basis": "ran"},
            {"op": "node", "kind": "evidence", "text": "so it fits", "basis": "derived", "depends_on": ["n1"]}
        ]),
    )
    .unwrap();
    assert_eq!(
        session.node("n2").and_then(|node| node.basis),
        Some(Basis::Derived)
    );
}

#[test]
fn a_node_can_name_what_it_supports_and_contradicts() {
    let mut session = quick();
    add(
        &mut session,
        json!([
            {"op": "node", "kind": "hypothesis", "text": "stale"},
            {"op": "node", "kind": "hypothesis", "text": "fresh"},
            {"op": "node", "kind": "evidence", "text": "ttl 1h", "supports": ["n1"], "contradicts": ["n2"]}
        ]),
    )
    .unwrap();
    let links: Vec<(&str, &str, LinkKind)> = session
        .links
        .iter()
        .map(|link| (link.from.as_str(), link.to.as_str(), link.kind))
        .collect();
    assert_eq!(
        links,
        [
            ("n3", "n1", LinkKind::Supports),
            ("n3", "n2", LinkKind::Contradicts)
        ]
    );
}

#[test]
fn keys_shaped_like_hidden_ids_are_accepted() {
    let mut session = quick();
    let items = json!([
        {"op": "node", "key": "w35", "kind": "note", "text": "a"},
        {"op": "node", "key": "k255", "kind": "note", "text": "b"}
    ]);
    assert!(add(&mut session, items).is_ok());
}

#[test]
fn a_question_answered_with_its_structure_is_counted_as_answered() {
    let cases = [
        (
            json!([{"op": "check", "node": "low", "result": "verified", "ref": "r", "basis": "ran"}]),
            true,
        ),
        (notes(None, 1), false),
    ];
    for (reply, expected) in cases {
        let mut session = asked_critical();
        let applied = add(&mut session, reply).unwrap();
        assert_eq!(
            {
                engine::answered(&mut session, &applied.changes, None);
                session.nudges.challenges.last().map(|q| {
                    (
                        q.code,
                        q.state == parallel_thinking::model::ChallengeState::Answered,
                    )
                })
            },
            Some((NudgeCode::CriticalOpen, expected))
        );
    }
}

#[test]
fn a_link_to_a_branch_id_is_told_that_links_join_nodes() {
    let mut session = decision();
    let item = json!([{"op": "node", "kind": "evidence", "text": "fast", "contradicts": ["A"]}]);
    let refusal = add(&mut session, item).expect_err("item is refused");
    assert_eq!(
        (refusal.code, refusal.args.get(2).map(String::as_str)),
        (
            RefusalCode::UnknownRef,
            Some(rules::reference_hint(IdKind::Node))
        )
    );
}

#[test]
fn a_note_saying_why_no_rival_criterion_exists_answers_all_strong() {
    let mut session = decision();
    assert_eq!(
        nudge_after(&mut session, graded("strong")),
        Some(NudgeCode::AllStrong)
    );
    let applied = add(
        &mut session,
        json!([{"op": "node", "kind":"note","branch":"A","answer_to":"q1","refs":["arithmetic"],"basis":"read", "text": "a calculation: no criterion favours a wrong total"}]),
    )
    .unwrap();
    assert_eq!(
        {
            engine::answered(&mut session, &applied.changes, None);
            session.nudges.challenges.last().map(|q| {
                (
                    q.code,
                    q.state == parallel_thinking::model::ChallengeState::Answered,
                )
            })
        },
        Some((NudgeCode::AllStrong, true))
    );
}

#[test]
fn a_verification_session_names_its_own_next_step_instead_of_ready() {
    assert_eq!(
        engine::progress(&quick()).conclude,
        Some(rules::kind_rule(Kind::Verify).conclude.to_string())
    );
}
