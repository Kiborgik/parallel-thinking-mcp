use super::*;
use parallel_thinking::engine::progress;
use parallel_thinking::model::{Fit, Outcome};

fn previews(requirements: Value) -> Session {
    open(json!({
        "problem": "pick an editor cache",
        "kind": "decision",
        "criteria": ["cost"],
        "requirements": requirements,
        "alternatives": [
            {"label": "cache", "hypothesis": "keeps rendered frames"},
            {"label": "replay", "hypothesis": "recomputes every preview"}
        ]
    }))
}

fn argued(session: &mut Session) {
    add(
        session,
        json!([
            {"op":"node","branch":"A","kind":"evidence","key":"frames","text":"cache keeps frames","refs":["design.md:20"],"basis":"read"},
            {"op":"node","branch":"B","kind":"evidence","text":"replay costs 900 ms","refs":["bench"],"basis":"ran","subject":"proposal"},
            {"op":"score","criterion":"c1","branch":"A","rating":"weak","reason":"memory"},
            {"op":"score","criterion":"c1","branch":"B","rating":"strong","reason":"no state"}
        ]),
    )
    .expect("fixture applies");
}

fn assess(session: &mut Session, requirement: &str, branch: &str, fit: Fit) {
    let mut item = json!({"op":"assess","requirement":requirement,"branch":branch,"fit":fit,"reason":"checked"});
    if fit != Fit::Unknown {
        item["refs"] = json!(["design.md:31"]);
        item["basis"] = json!("read");
    }
    add_one(session, item);
}

fn gaps(session: &Session) -> Vec<String> {
    session
        .record
        .as_ref()
        .map(|record| record.gaps.clone())
        .unwrap_or_default()
}

#[test]
fn replay_cannot_beat_required_preview_reuse_on_preference_points() {
    let mut session = previews(json!(["reuse previews"]));
    argued(&mut session);
    assess(&mut session, "r1", "A", Fit::Met);
    assess(&mut session, "r1", "B", Fit::Failed);
    let totals = session.totals();
    assert!(totals[1].1 > totals[0].1);
    assert_eq!(session.leader().as_deref(), Some("A"));
    assert!(!session.eligible("B"));
    add_one(&mut session, json!({"op":"criterion","text":"safety"}));
    add(
        &mut session,
        json!([
            {"op":"score","criterion":"c2","branch":"A","rating":"strong","reason":"tested"},
            {"op":"score","criterion":"c2","branch":"B","rating":"strong","reason":"tested"}
        ]),
    )
    .unwrap();
    assert!(session.tie_pairs().is_empty());
}

#[test]
fn selecting_an_option_that_fails_a_requirement_stays_provisional() {
    for guarded in [false, true] {
        let mut session = previews(json!(["reuse previews"]));
        argued(&mut session);
        assess(&mut session, "r1", "A", Fit::Met);
        assess(&mut session, "r1", "B", Fit::Failed);
        let failed = rules::fill(rules::GAP_REQUIREMENT_FAILED, &["B", "r1"]);
        let result = conclude(&mut session, pick("B", "A", guarded), Instant::now());
        if guarded {
            let refusal = result.expect_err("a failed requirement blocks a guarded close");
            assert_eq!(refusal.code, RefusalCode::Unresolved);
            assert!(refusal.args[0].contains(&failed));
            assert!(session.record.is_none());
        } else {
            result.unwrap();
            assert_eq!(
                session.record.as_ref().unwrap().outcome,
                Outcome::Provisional
            );
            assert!(gaps(&session).contains(&failed));
        }
    }
}

#[test]
fn unknown_support_blocks_a_guarded_close() {
    let mut session = previews(json!(["reuse previews"]));
    argued(&mut session);
    assess(&mut session, "r1", "A", Fit::Unknown);
    assess(&mut session, "r1", "B", Fit::Failed);
    let refusal = conclude(&mut session, pick("A", "B", true), Instant::now()).unwrap_err();
    assert_eq!(refusal.code, RefusalCode::Unresolved);
    assert!(refusal.args[0].contains(&rules::fill(rules::GAP_REQUIREMENT_OPEN, &["A", "r1"])));
}

#[test]
fn a_merge_needs_each_requirement_met_by_a_part_and_failed_by_none() {
    let cases = [
        ([Fit::Met, Fit::Unknown, Fit::Unknown, Fit::Met], None),
        (
            [Fit::Met, Fit::Unknown, Fit::Unknown, Fit::Unknown],
            Some(rules::fill(rules::GAP_REQUIREMENT_OPEN, &["A, B", "r2"])),
        ),
        (
            [Fit::Met, Fit::Failed, Fit::Unknown, Fit::Met],
            Some(rules::fill(rules::GAP_REQUIREMENT_FAILED, &["B", "r1"])),
        ),
    ];
    let cells = [("r1", "A"), ("r1", "B"), ("r2", "A"), ("r2", "B")];
    for (fits, expected) in cases {
        let mut session = previews(json!(["reuse previews", "survive restart"]));
        argued(&mut session);
        for ((requirement, branch), fit) in cells.into_iter().zip(fits) {
            assess(&mut session, requirement, branch, fit);
        }
        conclude(
            &mut session,
            parse(json!({
                "session": "t1",
                "summary": "merged",
                "verdict": "merge",
                "parts": [{"branch": "A", "part": "frame cache"}, {"branch": "B", "part": "stateless replay"}],
                "reasons": [{"criterion": "c1", "reason": "cost"}]
            })),
            Instant::now(),
        )
        .unwrap();
        let found: Vec<String> = gaps(&session)
            .into_iter()
            .filter(|gap| gap.contains("r1") || gap.contains("r2"))
            .collect();
        assert_eq!(found, Vec::from_iter(expected));
    }
}

#[test]
fn when_no_option_qualifies_the_blocker_is_named_and_an_honest_close_remains() {
    let mut session = previews(json!(["reuse previews"]));
    argued(&mut session);
    assess(&mut session, "r1", "A", Fit::Failed);
    assess(&mut session, "r1", "B", Fit::Failed);
    let state = progress(&session);
    assert!(state.ready && state.blocked);
    assert_eq!(session.leader(), None);
    assert_eq!(compare_nudge(&mut session), None);
    conclude(
        &mut session,
        parse(json!({"session": "t1", "summary": "neither qualifies", "inconclusive": true, "owner_questions": ["relax reuse?"]})),
        Instant::now(),
    )
    .unwrap();
    assert_eq!(
        session.record.as_ref().unwrap().outcome,
        Outcome::Inconclusive
    );
}

#[test]
fn withdrawn_support_turns_a_met_requirement_unknown() {
    let mut session = previews(json!(["reuse previews"]));
    argued(&mut session);
    add_one(
        &mut session,
        json!({"op":"assess","requirement":"r1","branch":"A","fit":"met","reason":"frames kept","basis":"derived","depends_on":["frames"]}),
    );
    assess(&mut session, "r1", "B", Fit::Failed);
    assert_eq!(session.fit("r1", "A"), Some(Fit::Met));
    add_one(
        &mut session,
        json!({"op":"revise","node":"frames","text":"cache drops frames on resize"}),
    );
    assert_eq!(session.fit("r1", "A"), Some(Fit::Unknown));
    let refusal = conclude(&mut session, pick("A", "B", true), Instant::now()).unwrap_err();
    assert_eq!(refusal.code, RefusalCode::Unresolved);
}

#[test]
fn every_option_is_assessed_before_a_decision_concludes() {
    let mut session = previews(json!(["reuse previews"]));
    argued(&mut session);
    let unsupported =
        json!([{"op":"assess","requirement":"r1","branch":"A","fit":"met","reason":"trust me"}]);
    assert_eq!(refusal_of(&mut session, unsupported), RefusalCode::Missing);
    assess(&mut session, "reuse previews", "A", Fit::Met);
    let refusal = conclude(&mut session, pick("A", "B", false), Instant::now()).unwrap_err();
    assert_eq!(refusal.code, RefusalCode::NotReady);
    let key = json!([{"op":"requirement","key":"r2","text":"start fast"}]);
    assert_eq!(refusal_of(&mut session, key), RefusalCode::KeyLooksLikeId);
    let unlabeled = json!([{"op":"assess","requirement":"r1","branch":"B","fit":"failed","reason":"slow","refs":["bench"],"basis":"ran"}]);
    let refusal = add(&mut session, unlabeled).unwrap_err();
    assert_eq!(
        (refusal.code, refusal.args[0].as_str()),
        (RefusalCode::Missing, rules::SUBJECT_FIELD)
    );
}

fn three_stores() -> Session {
    open(json!({
        "problem": "pick a store", "kind": "decision", "criteria": ["speed"],
        "requirements": ["survive restart"],
        "alternatives": [
            {"label": "ledger", "hypothesis": "a"},
            {"label": "totals", "hypothesis": "b"},
            {"label": "memory", "hypothesis": "c"}
        ]
    }))
}

#[test]
fn a_key_on_an_item_nobody_refers_to_may_look_like_an_id() {
    let mut session = previews(json!(["reuse previews"]));
    argued(&mut session);
    let keyed = json!([
        {"op":"assess","key":"a1","requirement":"r1","branch":"A","fit":"met","reason":"frames kept","refs":["design.md:31"],"basis":"read"},
        {"op":"score","key":"c1","criterion":"c1","branch":"A","rating":"mixed","reason":"memory"}
    ]);
    add(&mut session, keyed.clone()).unwrap();
    assert_eq!(add(&mut session, keyed).unwrap().replayed, 2);
    assert_eq!(session.find("a1", IdKind::Node).as_deref(), Some("A1"));
    assert_eq!(session.find("c1", IdKind::Criterion).as_deref(), Some("c1"));
    let note = json!([{"op":"node","key":"b1","branch":"A","kind":"note","text":"x"}]);
    assert_eq!(refusal_of(&mut session, note), RefusalCode::KeyLooksLikeId);
}

#[test]
fn a_tie_break_for_an_excluded_option_names_the_requirement_it_failed() {
    let mut session = three_stores();
    let refusal = add(
        &mut session,
        json!([
            {"op":"score","criterion":"c1","branch":"A","rating":"strong","reason":"fast"},
            {"op":"score","criterion":"c1","branch":"C","rating":"strong","reason":"fast"},
            {"op":"assess","requirement":"r1","branch":"C","fit":"failed","reason":"volatile","refs":["design"],"basis":"read"},
            {"op":"versus","criterion":"c1","branch":"A","over":"C","reason":"steadier"}
        ]),
    )
    .unwrap_err();
    assert_eq!(refusal.code, RefusalCode::BadItem);
    assert_eq!(
        refusal.args[0],
        rules::fill(rules::EXCLUDED_VERSUS, &["C", "r1"])
    );
}

#[test]
fn an_excluded_option_is_never_the_subject_of_a_lopsided_question() {
    let mut session = three_stores();
    let mut items: Vec<Value> = (0..6)
        .map(|index| json!({"op":"node","branch":"A","kind":"evidence","text":format!("fast {index}"),"refs":["doc"],"basis":"read"}))
        .collect();
    items.extend([
        json!({"op":"node","branch":"B","kind":"evidence","text":"slower","refs":["doc"],"basis":"read"}),
        json!({"op":"node","branch":"C","kind":"evidence","text":"slower","refs":["doc"],"basis":"read"}),
        json!({"op":"score","criterion":"c1","branch":"A","rating":"strong","reason":"fast"}),
        json!({"op":"score","criterion":"c1","branch":"B","rating":"mixed","reason":"slower"}),
        json!({"op":"score","criterion":"c1","branch":"C","rating":"mixed","reason":"slower"}),
        json!({"op":"assess","requirement":"r1","branch":"A","fit":"failed","reason":"volatile","refs":["design"],"basis":"read"}),
    ]);
    add(&mut session, Value::Array(items)).unwrap();
    assert_eq!(session.leader(), None);
    assert_ne!(compare_nudge(&mut session), Some(NudgeCode::Lopsided));
}

#[test]
fn a_win_over_an_option_excluded_through_its_premise_stops_counting() {
    let mut session = three_stores();
    add(
        &mut session,
        json!([
            {"op":"node","branch":"A","kind":"evidence","text":"fast","refs":["doc"],"basis":"read"},
            {"op":"node","branch":"B","kind":"evidence","text":"slower","refs":["doc"],"basis":"read"},
            {"op":"node","branch":"C","kind":"evidence","text":"fast","refs":["doc"],"basis":"read"},
            {"op":"node","key":"lost","kind":"note","text":"memory is lost on restart"},
            {"op":"score","criterion":"c1","branch":"A","rating":"strong","reason":"fast"},
            {"op":"score","criterion":"c1","branch":"B","rating":"mixed","reason":"slower"},
            {"op":"score","criterion":"c1","branch":"C","rating":"strong","reason":"fast"},
            {"op":"versus","criterion":"c1","branch":"A","over":"C","reason":"steadier"},
            {"op":"assess","requirement":"r1","branch":"C","fit":"failed","reason":"volatile","basis":"derived","depends_on":["lost"]}
        ]),
    )
    .unwrap();
    assert!(session.eligible("C"));
    assert_eq!(session.totals()[0].1, 3);
    add_one(
        &mut session,
        json!({"op":"revise","node":"lost","refs":["restart.log"],"basis":"read"}),
    );
    assert!(!session.eligible("C"));
    assert_eq!(session.totals()[0].1, 2);
    assert!(session.versus.is_empty());
}
