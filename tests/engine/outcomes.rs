use super::*;
use parallel_thinking::model::{CauseStatus, Outcome};

fn close(session: &mut Session, input: Value) -> Outcome {
    conclude(session, verdict_of(input), Instant::now()).unwrap();
    let record = session.record.as_ref().unwrap();
    let state = engine::progress(session);
    assert_eq!(state.outcome, Some(record.outcome));
    assert_eq!(state.gaps.len(), record.gaps.len());
    assert_eq!(record.gaps.is_empty(), record.outcome == Outcome::Resolved);
    record.outcome
}

fn cause(session: &Session, id: &str) -> CauseStatus {
    session.cause_status(session.node(id).unwrap())
}

#[test]
fn tied_challengers_need_the_same_proof_in_either_order() {
    let balanced = json!({"label":"balanced","hypothesis":"stable"});
    let cheap = json!({"label":"cheap","hypothesis":"economical"});
    let fast = json!({"label":"fast","hypothesis":"low latency"});
    for others in [[&fast, &cheap], [&cheap, &fast]] {
        let mut session = open(json!({
            "kind":"decision","problem":"choose","criteria":["quality","reliability","speed"],
            "alternatives":[balanced,others[0],others[1]]
        }));
        for (branch, ratings) in [
            ("balanced", ["strong", "strong", "mixed"]),
            ("cheap", ["mixed", "mixed", "weak"]),
            ("fast", ["weak", "weak", "strong"]),
        ] {
            add_one(
                &mut session,
                json!({"op":"node","kind":"evidence","branch":branch,
                "text":"timing","refs":["trace"],"basis":"ran","subject":"proposal"}),
            );
            for (criterion, rating) in ["c1", "c2", "c3"].into_iter().zip(ratings) {
                add_one(
                    &mut session,
                    json!({"op":"score","criterion":criterion,
                    "branch":branch,"rating":rating,"reason":"measured"}),
                );
            }
        }
        let pick = json!({"summary":"balanced","verdict":"pick","chosen":"balanced",
            "reasons":[{"criterion":"c1","reason":"best"},{"criterion":"c2","reason":"best"},
                {"criterion":"c3","reason":"fast wins"}],
            "traps":[{"branch":"cheap","trap":"no lead"},{"branch":"fast","trap":"quality"}],
            "flip":"speed only"});
        let refusal = conclude(&mut session, verdict_of(pick.clone()), Instant::now()).unwrap_err();
        assert_eq!(refusal.code, RefusalCode::VerdictIncomplete);
        add_one(
            &mut session,
            json!({"op":"node","kind":"note","branch":"balanced",
            "over":"cheap","text":"no rating advantage","refs":["scores"],"basis":"read"}),
        );
        let cheap_id = session.find("cheap", IdKind::Branch).unwrap();
        let summary = engine::progress(&session).comparison.unwrap();
        assert_eq!(
            summary
                .split_whitespace()
                .filter(|word| *word == cheap_id)
                .count(),
            1
        );
        assert!(summary.contains("c3"));
        assert_eq!(close(&mut session, pick), Outcome::Resolved);
    }
}

#[test]
fn a_derived_falsification_needs_current_premises() {
    let mut session =
        open(json!({"kind":"debug","problem":"latency","alternatives":alternatives(2)}));
    add(&mut session, json!([
        {"op":"node","kind":"evidence","text":"queue idle","refs":["disk"],"basis":"ran"},
        {"op":"node","kind":"assumption","text":"CPU busy","supports":["A1"]},
        {"op":"node","kind":"assumption","text":"disk busy","supports":["B1"],"depends_on":["n1"]},
        {"op":"check","node":"n2","result":"verified","ref":"CPU","basis":"ran"},
        {"op":"check","node":"n3","result":"falsified","ref":"empty queue","basis":"derived"}
    ])).unwrap();
    let verdict = json!({"summary":"CPU","causes":["A1"]});
    assert_eq!(
        close(&mut session.clone(), verdict.clone()),
        Outcome::Resolved
    );
    add_one(
        &mut session,
        json!({"op":"revise","node":"n1","text":"unavailable"}),
    );
    assert_eq!(cause(&session, "B1"), CauseStatus::Standing);
    assert_eq!(engine::progress(&session).checked, 1);
    let mut guard = verdict_of(verdict.clone());
    guard.require_resolved = true;
    let refused = conclude(&mut session, guard, Instant::now()).unwrap_err();
    assert_eq!(refused.code, RefusalCode::Unresolved);
    assert!(refused.args[0].contains("B1"));
    assert_eq!(
        close(&mut session.clone(), verdict.clone()),
        Outcome::Provisional
    );
    add_one(
        &mut session,
        json!({"op":"revise","node":"n1","text":"queue idle",
        "refs":["disk again"],"basis":"ran"}),
    );
    assert_eq!(close(&mut session, verdict), Outcome::Resolved);
}

#[test]
fn a_bare_deduction_cannot_rule_out_a_cause() {
    let mut session = open(json!({"kind":"debug","problem":"load","alternatives":alternatives(2)}));
    add(
        &mut session,
        json!([
            {"op":"node","kind":"assumption","text":"busy","supports":["A1"]},
            {"op":"node","kind":"assumption","text":"slow","supports":["B1"]},
            {"op":"check","node":"n1","result":"verified","basis":"ran","ref":"trace"},
            {"op":"check","node":"n2","result":"falsified","basis":"derived","ref":"guess"}
        ]),
    )
    .unwrap();
    assert_eq!(
        close(&mut session, json!({"summary":"busy","causes":["A1"]})),
        Outcome::Provisional
    );
}

#[test]
fn matching_observations_leave_the_rival_open() {
    let mut session = quick();
    let mut rival = exclusion();
    rival["observation"] = json!("  TTL 60  ");
    add_one(&mut session, rival);
    assert_eq!(
        close(&mut session, json!({"summary":"cached"})),
        Outcome::Provisional
    );
}

#[test]
fn review_needs_support_for_each_reported_row() {
    let mut session = open(json!({"kind":"review","problem":"risk","lenses":["load"]}));
    add_one(
        &mut session,
        json!({"op":"walk","lens":"l1","note":"ok","refs":["trace"]}),
    );
    let summary = json!({"summary":"walked"});
    assert_eq!(
        close(&mut session.clone(), summary.clone()),
        Outcome::Resolved
    );
    add_one(
        &mut session,
        json!({"op":"node","kind":"row","text":"defect",
        "row":{"cause":"cache","ruling":"keep"}}),
    );
    assert_eq!(
        close(&mut session.clone(), summary.clone()),
        Outcome::Provisional
    );
    add_one(
        &mut session,
        json!({"op":"revise","node":"n1","refs":["trace"],"basis":"ran"}),
    );
    assert_eq!(close(&mut session, summary), Outcome::Resolved);
}

#[test]
fn promoted_rival_is_assessed_as_a_cause_without_requiring_false_exclusion() {
    let mut session = quick();
    add(&mut session,json!([
        {"op":"node","kind":"rival","text":"queue lag","prediction":"lag","observation":"small batch","claim_type":"behavior","basis":"read","refs":["queue.rs:1"]},
        {"op":"promote","target_kind":"debug"},
        {"op":"branch","label":"lag","hypothesis":"queue","from":"n1"},
        {"op":"branch","label":"load","hypothesis":"cpu"},
        {"op":"node","kind":"assumption","text":"long wait","supports":["A1"]},
        {"op":"node","kind":"assumption","text":"busy","supports":["B1"]},
        {"op":"check","node":"n2","result":"verified","basis":"ran","ref":"wait"},
        {"op":"check","node":"n3","result":"verified","basis":"ran","ref":"load"}
    ])).unwrap();
    assert_eq!(
        close(&mut session, json!({"summary":"both","causes":["A1","B1"]})),
        Outcome::Resolved
    );
    assert!(!session.rival_valid(session.node("n1").unwrap()));
    assert_eq!(cause(&session, "A1"), CauseStatus::Confirmed);
}

#[test]
fn planned_checks_do_not_confirm_causes() {
    let mut session = debug_ready();
    let plans = engine::progress(&session);
    assert!(plans.ready);
    assert_eq!(plans.outcome, None);
    assert_eq!((plans.planned, plans.attempted, plans.checked), (2, 0, 0));
    assert_eq!(cause(&session, "n1"), CauseStatus::Standing);
    let diagnosis = json!({"summary":"port conflict","causes":["race"]});
    let mut early = session.clone();
    assert_eq!(close(&mut early, diagnosis.clone()), Outcome::Provisional);
    assert_eq!(cause(&early, "n1"), CauseStatus::Tentative);
    add_one(
        &mut session,
        json!({"op":"check","node":"alone","result":"inconclusive","ref":"run:1","basis":"ran"}),
    );
    let attempted = engine::progress(&session);
    assert_eq!(
        (attempted.planned, attempted.attempted, attempted.checked),
        (2, 1, 0)
    );
    assert_eq!(cause(&session, "n1"), CauseStatus::Standing);
    add_one(
        &mut session,
        json!({"op":"check","node":"alone","result":"verified","ref":"run:2","basis":"ran"}),
    );
    assert_eq!(cause(&session, "n1"), CauseStatus::Supported);
    let mut competing = session.clone();
    assert_eq!(
        close(&mut competing, diagnosis.clone()),
        Outcome::Provisional
    );
    assert_eq!(cause(&competing, "n1"), CauseStatus::Supported);
    add_one(
        &mut session,
        json!({"op":"check","node":"synced","result":"falsified","ref":"run:3","basis":"ran"}),
    );
    let results = engine::progress(&session);
    assert_eq!(
        (results.planned, results.attempted, results.checked),
        (2, 2, 2)
    );
    assert_eq!(cause(&session, "n3"), CauseStatus::RuledOut);
    let mut settled = session.clone();
    assert_eq!(close(&mut settled, diagnosis), Outcome::Resolved);
    assert_eq!(cause(&settled, "n1"), CauseStatus::Confirmed);
    add_one(
        &mut session,
        json!({"op":"check","node":"alone","result":"falsified","ref":"run:4","basis":"ran"}),
    );
    assert_eq!(
        close(&mut session, json!({"summary":"unknown"})),
        Outcome::Inconclusive
    );
    assert!(session.record.unwrap().causes.is_empty());
}

#[test]
fn linked_trunk_checks_support_distinct_coexisting_causes() {
    let mut session =
        open(json!({"kind":"debug","problem":"timeout","alternatives":alternatives(2)}));
    add(
        &mut session,
        json!([
            {"op":"node","kind":"assumption","text":"queue blocks","supports":["A1"]},
            {"op":"node","kind":"assumption","text":"port busy","supports":["B1"]},
            {"op":"check","node":"n1","result":"verified","ref":"trace:1","basis":"ran"},
            {"op":"check","node":"n2","result":"verified","ref":"trace:2","basis":"ran"}
        ]),
    )
    .unwrap();
    assert!(engine::progress(&session).ready);
    assert_eq!(
        close(&mut session, json!({"summary":"both","causes":["A1","B1"]})),
        Outcome::Resolved
    );
    assert_eq!(cause(&session, "A1"), CauseStatus::Confirmed);
    assert_eq!(cause(&session, "B1"), CauseStatus::Confirmed);
}

#[test]
fn diagnosis_needs_a_current_discriminating_run() {
    let mut session = open(json!({"kind":"debug","problem":"timeout"}));
    add(
        &mut session,
        json!([
            {"op":"node","kind":"assumption","text":"queue blocks"},
            {"op":"node","kind":"hypothesis","text":"queue contention","depends_on":["n1"]},
            {"op":"check","node":"n1","result":"verified","ref":"config:1","basis":"read"}
        ]),
    )
    .unwrap();
    let diagnosis = json!({"summary":"queue contention","causes":["n2"]});
    assert_eq!(
        close(&mut session.clone(), diagnosis.clone()),
        Outcome::Provisional
    );
    add_one(
        &mut session,
        json!({"op":"check","node":"n1","result":"verified","ref":"trace:1","basis":"ran"}),
    );
    assert_eq!(
        close(&mut session.clone(), diagnosis.clone()),
        Outcome::Resolved
    );
    add_one(
        &mut session,
        json!({"op":"revise","node":"n2","text":"queue entirely idle"}),
    );
    assert_eq!(close(&mut session, diagnosis), Outcome::Provisional);
}

#[test]
fn a_ruled_out_cause_with_its_own_evidence_does_not_block_the_diagnosis() {
    let mut session =
        open(json!({"kind":"debug","problem":"timeout","alternatives":alternatives(2)}));
    add(
        &mut session,
        json!([
            {"op":"node","kind":"assumption","text":"queue blocks","supports":["A1"]},
            {"op":"node","key":"writes-rare","kind":"assumption","text":"port busy","supports":["B1"]},
            {"op":"node","branch":"B","kind":"evidence","text":"port log","depends_on":["writes-rare"]},
            {"op":"check","node":"n1","result":"verified","ref":"trace:1","basis":"ran"}
        ]),
    )
    .unwrap();
    assert_eq!(
        nudge_after(&mut session, falsify()),
        Some(NudgeCode::FalsifiedDependency)
    );
    assert_eq!(
        close(&mut session, json!({"summary":"queue","causes":["A1"]})),
        Outcome::Resolved
    );
    assert_eq!(cause(&session, "A1"), CauseStatus::Confirmed);
    assert_eq!(cause(&session, "B1"), CauseStatus::RuledOut);
}

fn exclusion() -> Value {
    json!({"op":"node","kind":"rival","text":"cache stale","prediction":"TTL 60","observation":"TTL 0","refs":["settings:1"],"basis":"read","claim_type":"fact"})
}

#[test]
fn verification_requires_a_decisive_fact() {
    let fresh = open(json!({"kind":"verify","problem":"TTL"}));
    let summary = json!({"summary":"uncached"});
    assert_eq!(
        close(&mut fresh.clone(), summary.clone()),
        Outcome::Provisional
    );
    for (claim, basis, expected) in [
        ("fact", "read", Outcome::Resolved),
        ("behavior", "read", Outcome::Provisional),
        ("behavior", "ran", Outcome::Resolved),
    ] {
        let mut session = fresh.clone();
        let mut item = exclusion();
        item["claim_type"] = json!(claim);
        item["basis"] = json!(basis);
        add(&mut session, json!([item])).unwrap();
        assert_eq!(close(&mut session, summary.clone()), expected);
    }
    let mut session = fresh;
    let mut item = exclusion();
    item["basis"] = json!("derived");
    item["depends_on"] = json!(["n1"]);
    add(
        &mut session,
        json!([
            {"op":"node","kind":"evidence","text":"TTL off","refs":["settings:1"],"basis":"read"},
            item
        ]),
    )
    .unwrap();
    assert_eq!(
        close(&mut session.clone(), summary.clone()),
        Outcome::Resolved
    );
    add_one(
        &mut session,
        json!({"op":"branch","label":"stale","hypothesis":"proxy cached"}),
    );
    assert_eq!(close(&mut session, summary), Outcome::Provisional);
}

#[test]
fn outcome_matches_remaining_evidence() {
    let summary = json!({"summary":"done"});
    for critical in [false, true] {
        let mut session = open(json!({"kind":"verify","problem":"TTL"}));
        add(&mut session, json!([exclusion(), {"op":"node","kind":"assumption","text":"brief gap","critical":critical}])).unwrap();
        let closed = close(&mut session, summary.clone());
        assert_eq!(closed, rules::outcome(false, critical));
        assert_eq!(session.record.unwrap().open_assumptions, ["n2"]);
    }
    for refs in [false, true] {
        let mut findings = open(json!({"kind":"findings","problem":"returns"}));
        let mut row =
            json!({"op":"node","kind":"row","text":"claim","row":{"cause":"copy","ruling":"keep"}});
        let mut review = open(json!({"kind":"review","problem":"flow","lenses":["use"]}));
        let mut walk = json!({"op":"walk","lens":"l1","note":"visible"});
        if refs {
            row["refs"] = json!(["repo:1"]);
            row["basis"] = json!("read");
            walk["refs"] = json!(["ui:1"]);
        }
        add(&mut findings, json!([row])).unwrap();
        add(&mut review, json!([walk])).unwrap();
        for mut session in [findings, review] {
            let closed = close(&mut session, summary.clone());
            assert_eq!(closed, rules::outcome(false, !refs));
        }
    }
    let mut supported = decision();
    add(&mut supported, settled()).unwrap();
    conclude(&mut supported, verdict(), Instant::now()).unwrap();
    assert_eq!(supported.record.unwrap().outcome, Outcome::Resolved);
    let mut unsupported = decision();
    argue_and_score(&mut unsupported);
    conclude(&mut unsupported, verdict(), Instant::now()).unwrap();
    assert_eq!(unsupported.record.unwrap().outcome, Outcome::Provisional);
    let mut capped = decision();
    apply_with(&mut capped, notes(Some("A"), 2), 2).unwrap();
    engine::conclude(&mut capped, verdict(), 2, Instant::now()).unwrap();
    assert_eq!(capped.record.unwrap().outcome, Outcome::Provisional);
}

#[test]
fn inconclusive_requires_an_open_item_without_a_winner() {
    let mut session = decision();
    for input in [
        json!({"inconclusive":true,"summary":"unsure","owner_questions":[" "]}),
        json!({"inconclusive":true,"summary":"unsure","check_items":["run"],"chosen":"A"}),
        json!({"inconclusive":true,"summary":"unsure","check_items":["run"],"causes":["unknown"]}),
        json!({"inconclusive":true,"summary":"unsure","check_items":["run"],"traps":[{"branch":"X","trap":"slow"}]}),
    ] {
        assert_eq!(
            conclude(&mut session, verdict_of(input), Instant::now())
                .unwrap_err()
                .code,
            RefusalCode::VerdictIncomplete
        );
        assert!(session.record.is_none());
    }
    let mut capped = session.clone();
    apply_with(&mut capped, notes(Some("A"), 1), 1).unwrap();
    let input =
        verdict_of(json!({"inconclusive":true,"summary":"blocked","check_items":["compare B"]}));
    engine::conclude(&mut capped, input, 1, Instant::now()).unwrap();
    assert_eq!(capped.record.unwrap().outcome, Outcome::Inconclusive);
    assert_eq!(
        close(
            &mut session,
            json!({"inconclusive":true,"summary":"unsure","owner_questions":["budget?"]})
        ),
        Outcome::Inconclusive
    );
    assert_eq!(session.record.unwrap().chosen, None);
}
