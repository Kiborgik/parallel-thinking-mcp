use super::*;
use parallel_thinking::model::{ChallengeState, Outcome, Record, VerdictKind};

fn commit(session: &mut Session, items: Value) {
    let applied = add(session, items).unwrap();
    engine::answered(session, &applied.changes, None);
}

#[test]
fn a_guarded_refusal_does_not_spend_question_credit() {
    let mut session = decision();
    add(&mut session, argued()).unwrap();
    assert_eq!(
        nudge_after(&mut session, tie_broken()),
        Some(NudgeCode::AllStrong)
    );
    let mut input = verdict();
    input.require_resolved = true;
    let before = session.last_activity;
    let refused = conclude(&mut session, input.clone(), Instant::now()).unwrap_err();
    assert_eq!(refused.code, RefusalCode::Unresolved);
    assert_eq!(session.last_activity, before);
    assert_eq!(session.nudges.challenges[0].state, ChallengeState::Open);
    assert!(session.record.is_none());
    commit(
        &mut session,
        json!([
            {"op":"revise","node":"A1","refs":["read"],"basis":"read"},
            {"op":"revise","node":"B1","refs":["run"],"basis":"ran"}
        ]),
    );
    conclude(&mut session, input, Instant::now()).unwrap();
    assert_eq!(session.record.unwrap().outcome, Outcome::Resolved);
    assert_eq!(session.nudges.challenges[0].state, ChallengeState::Answered);
}

#[test]
fn critical_credit_requires_current_proof() {
    let mut session = quick();
    assert_eq!(
        nudge_after(
            &mut session,
            json!([
                {"op":"node","kind":"rival","text":"off","claim_type":"fact","prediction":"off",
                    "observation":"on","basis":"read","refs":["settings"]},
                {"op":"node","kind":"assumption","text":"ready","critical":true,"check":"run"}
            ])
        ),
        Some(NudgeCode::CriticalOpen)
    );
    commit(
        &mut session,
        json!([{"op":"check","node":"n2","result":"verified",
        "answer_to":"q1","ref":"guess","basis":"derived"}]),
    );
    assert_eq!(session.nudges.challenges[0].state, ChallengeState::Open);
    assert_eq!(engine::progress(&session).critical, ["n2"]);
    commit(
        &mut session,
        json!([{"op":"check","node":"n2","result":"verified",
        "ref":"trace","basis":"ran"}]),
    );
    assert_eq!(session.nudges.challenges[0].state, ChallengeState::Answered);
    commit(
        &mut session,
        json!([{"op":"revise","node":"n2","text":"ready under load"}]),
    );
    assert_eq!(session.nudges.challenges[0].state, ChallengeState::Open);
}

#[test]
fn falsified_promoted_cause_settles_original_question() {
    let mut session = quick();
    assert_eq!(
        nudge_after(
            &mut session,
            json!([{"op":"node","kind":"rival","text":"cache","prediction":"hit","observation":"miss","claim_type":"behavior","refs":["config"],"basis":"read"}])
        ),
        Some(NudgeCode::SecondAnswer)
    );
    commit(
        &mut session,
        json!([
            {"op":"promote","target_kind":"debug"},
            {"op":"branch","from":"n1","label":"cache","hypothesis":"hit"},
            {"op":"branch","label":"disk","hypothesis":"read"},
            {"op":"node","kind":"assumption","text":"warm","supports":["A1"]},
            {"op":"node","kind":"assumption","text":"io","supports":["B1"]},
            {"op":"check","node":"n2","result":"falsified","ref":"cache","basis":"ran"},
            {"op":"check","node":"n3","result":"verified","ref":"trace","basis":"ran"}
        ]),
    );
    conclude(
        &mut session,
        verdict_of(json!({"summary":"disk","causes":["B1"]})),
        Instant::now(),
    )
    .unwrap();
    assert_eq!(session.nudges.challenges[0].state, ChallengeState::Answered);
    assert_eq!(
        session.record.as_ref().unwrap().outcome,
        parallel_thinking::model::Outcome::Resolved
    );
}

#[test]
fn generic_rival_evidence_cannot_farm_credit() {
    let mut session = decision();
    assert_eq!(
        nudge_after(&mut session, graded("strong")),
        Some(NudgeCode::AllStrong)
    );
    commit(
        &mut session,
        json!([{"op":"node","branch":"B","kind":"evidence","text":"unrelated","refs":["ref"],"basis":"read"}]),
    );
    assert_eq!(session.nudges.challenges[0].state, ChallengeState::Open);
    for _ in 0..4 {
        compare_nudge(&mut session);
    }
    assert_eq!(
        session
            .nudges
            .challenges
            .iter()
            .filter(|q| q.code == NudgeCode::AllStrong)
            .count(),
        1
    );
}

#[test]
fn answers_require_the_asked_target() {
    let mut session = decision();
    add(&mut session, graded("mixed")).unwrap();
    critical_assumption(&mut session);
    assert_eq!(
        nudge_after(&mut session, led_by_a()),
        Some(NudgeCode::RunTheLeader)
    );
    assert_eq!(compare_nudge(&mut session), None);
    assert_eq!(compare_nudge(&mut session), Some(NudgeCode::CriticalOpen));
    for _ in 0..3 {
        assert_eq!(compare_nudge(&mut session), None);
    }
    let asked = &session.nudges.challenges;
    assert_eq!(asked.len(), 2);
    assert_eq!(asked[0].targets, ["A"]);
    assert_eq!(asked[1].targets, ["n1"]);
    let run = asked[0].id.clone();
    let critical = asked[1].id.clone();
    assert_ne!(run, critical);
    let other = json!([
        {"op":"node","kind":"evidence","branch":"B","text":"bench","basis":"ran","refs":["b"]},
        {"op":"node","kind":"assumption","text":"low writes"},
        {"op":"check","node":"n2","result":"verified","basis":"ran","ref":"measure"},
        {"op":"node","kind":"note","text":"unrelated"},
        {"op":"check","node":"n1","result":"inconclusive","basis":"ran","ref":"missing"}
    ]);
    commit(&mut session, other);
    for invalid in [
        json!([{"op":"check","node":"n1","result":"verified","basis":"ran","ref":"reads"}, {"op":"check","node":"n2","result":"verified","basis":"ran","ref":"reads","answer_to":critical}]),
        json!([{"op":"node","kind":"evidence","branch":"B","text":"bench","basis":"ran","refs":["b"],"answer_to":run}]),
        json!([{"op":"node","kind":"note","text":"x","answer_to":"unknown"}]),
    ] {
        assert_eq!(refusal_of(&mut session, invalid), RefusalCode::BadItem);
    }
    assert_eq!(
        session.node("n1").unwrap().state,
        Some(AssumptionState::Unverified)
    );
    assert!(
        session
            .nudges
            .challenges
            .iter()
            .all(|q| q.state == ChallengeState::Open)
    );
    let answer = json!([{"op":"node","key":"tested","kind":"evidence","branch":"A","text":"bench","basis":"ran","refs":["a"],"answer_to":run}]);
    commit(&mut session, answer.clone());
    commit(&mut session, answer);
    assert_eq!(session.nudges.challenges[0].state, ChallengeState::Answered);
    assert_eq!(session.nudges.challenges[1].state, ChallengeState::Open);
    commit(
        &mut session,
        json!([{"op":"check","node":"n1","result":"verified","basis":"read","ref":"load","answer_to":critical}]),
    );
    conclude(&mut session, verdict(), Instant::now()).unwrap();
    assert_eq!(session.nudges.challenges.len(), 2);
    assert!(
        session
            .nudges
            .challenges
            .iter()
            .all(|q| q.state == ChallengeState::Answered)
    );
}

#[test]
fn a_new_leader_retires_the_previous_run_question() {
    let mut session = decision();
    add(&mut session, graded("mixed")).unwrap();
    assert_eq!(
        nudge_after(&mut session, led_by_a()),
        Some(NudgeCode::RunTheLeader)
    );
    commit(
        &mut session,
        json!([
            {"op":"score","criterion":"c1","branch":"B","rating":"strong","reason":"quick"},
            {"op":"score","criterion":"c1","branch":"A","rating":"weak","reason":"slow"}
        ]),
    );
    assert_eq!(
        session.nudges.challenges[0].state,
        ChallengeState::Superseded
    );
    assert_eq!(compare_nudge(&mut session), None);
    assert_eq!(compare_nudge(&mut session), Some(NudgeCode::RunTheLeader));
    assert_eq!(session.nudges.challenges[1].targets, ["B"]);
}

#[test]
fn a_flip_answers_only_the_selected_hypothetical() {
    let mut session = decision();
    let mut items = graded("mixed");
    items.as_array_mut().unwrap().remove(2);
    add(&mut session, items).unwrap();
    add(&mut session, led_by_a()).unwrap();
    add(&mut session, json!([{"op":"node","kind":"evidence","branch":"A","text":"bench","refs":["r"],"basis":"ran"}])).unwrap();
    assert_eq!(
        compare_nudge(&mut session),
        Some(NudgeCode::NoCounterEvidence)
    );
    commit(
        &mut session,
        json!([{"op":"link","from":"A1","to":"B1","relation":"contradicts"}]),
    );
    assert_eq!(session.nudges.challenges[0].state, ChallengeState::Open);
    let mut switched = session.clone();
    conclude(&mut switched, verdict(), Instant::now()).unwrap();
    assert_eq!(
        switched.nudges.challenges[0].state,
        ChallengeState::Superseded
    );
    let mut linked = session.clone();
    commit(
        &mut linked,
        json!([
            {"op":"node","branch":"B","kind":"evidence","text":"second bench","basis":"ran","refs":["bench2"]},
            {"op":"link","from":"B2","to":"A1","relation":"contradicts"}
        ]),
    );
    assert_eq!(linked.nudges.challenges[0].state, ChallengeState::Answered);
    assert_eq!(
        linked.nudges.challenges[0].answered_by.as_ref(),
        Some(&linked.links[1].id)
    );
    let mut pick = verdict();
    pick.chosen = Some("A".into());
    pick.traps[0].branch = "B".into();
    conclude(&mut session, pick, Instant::now()).unwrap();
    assert_eq!(session.nudges.challenges[0].state, ChallengeState::Answered);
    assert_eq!(session.nudges.challenges[0].answered_by, None);
    assert_eq!(session.links.len(), 1);
}

fn narrow_decision() -> Session {
    open(
        json!({"problem":"storage","kind":"decision","criteria":["cost"],"alternatives":alternatives(2)}),
    )
}

fn pick_a(session: &mut Session) -> Outcome {
    let input = verdict_of(json!({
        "summary":"pick disk","verdict":"pick","chosen":"A",
        "reasons":[{"criterion":"c1","reason":"storage"}],
        "traps":[{"branch":"B","trap":"volatile"}],"flip":"durable memory"
    }));
    conclude(session, input, Instant::now()).unwrap();
    session.record.as_ref().unwrap().outcome
}

#[test]
fn failed_dependency_is_material_with_or_without_compare() {
    for compare in [false, true] {
        let mut session = narrow_decision();
        commit(
            &mut session,
            json!([
                {"op":"node","branch":"A","kind":"evidence","text":"bench","basis":"ran","refs":["a"]},
                {"op":"node","kind":"assumption","text":"low load"},
                {"op":"node","branch":"B","kind":"evidence","text":"fast","depends_on":["n1"]}
            ]),
        );
        if compare {
            assert_eq!(
                compare_nudge(&mut session),
                Some(NudgeCode::NoCounterEvidence)
            );
        }
        let writes = add(
            &mut session,
            json!([
                {"op":"check","node":"n1","result":"falsified","basis":"ran","ref":"stress"},
                {"op":"score","criterion":"c1","branch":"A","rating":"mixed","reason":"slow"},
                {"op":"score","criterion":"c1","branch":"B","rating":"strong","reason":"fast"}
            ]),
        )
        .unwrap();
        engine::answered(&mut session, &writes.changes, None);
        let asked = engine::nudge(&mut session, Phase::Add, &writes.events, NODE_CAP);
        assert_eq!(
            asked.map(|q| q.code),
            (!compare).then_some(NudgeCode::FalsifiedDependency)
        );
        assert_eq!(pick_a(&mut session), Outcome::Provisional);
    }
}

#[test]
fn a_grounded_comparison_note_can_precede_the_question() {
    for rating in ["mixed", "strong"] {
        for compare in [false, true] {
            let mut session = narrow_decision();
            commit(
                &mut session,
                json!([
                    {"op":"node","branch":"A","kind":"evidence","text":"bench","basis":"ran","refs":["a"]},
                    {"op":"node","branch":"B","kind":"note","text":"fast","basis":"read","refs":["b"]},
                    {"op":"score","criterion":"c1","branch":"A","rating":rating,"reason":"slow"},
                    {"op":"score","criterion":"c1","branch":"B","rating":"weak","reason":"volatile"}
                ]),
            );
            if compare {
                assert_eq!(
                    compare_nudge(&mut session),
                    Some(if rating == "strong" {
                        NudgeCode::AllStrong
                    } else {
                        NudgeCode::NoCounterEvidence
                    })
                );
            }
            assert_eq!(pick_a(&mut session.clone()), Outcome::Provisional);
            let mut generic = session.clone();
            commit(
                &mut generic,
                json!([{"op":"node","branch":"B","kind":"evidence","text":"fast","refs":["bench"],"basis":"ran"}]),
            );
            assert_eq!(pick_a(&mut generic), Outcome::Provisional);
            let mut reversed = session.clone();
            commit(
                &mut reversed,
                json!([{"op":"node","branch":"B","kind":"note","over":"A","text":"other","basis":"read","refs":["rule"]}]),
            );
            assert_eq!(pick_a(&mut reversed), Outcome::Provisional);
            commit(
                &mut session,
                json!([{"op":"node","branch":"A","kind":"note","over":"B","text":"only cost counts","basis":"read","refs":["rule"]}]),
            );
            if compare && rating == "strong" {
                assert_eq!(session.nudges.challenges[0].state, ChallengeState::Answered);
                assert_eq!(
                    session.nudges.challenges[0].answered_by.as_deref(),
                    Some("A2")
                );
            }
            let mut changed = session.clone();
            commit(
                &mut changed,
                json!([{"op":"revise","node":"A2","text":"criteria changed"}]),
            );
            assert_eq!(pick_a(&mut changed), Outcome::Provisional);
            assert_eq!(pick_a(&mut session), Outcome::Resolved);
        }
    }
}

#[test]
fn a_revision_cannot_answer_for_a_different_rival() {
    let mut session = decision();
    add(&mut session, graded("strong")).unwrap();
    commit(
        &mut session,
        json!([
            {"op":"branch","label":"third","hypothesis":"cache"},
            {"op":"node","kind":"note","branch":"A","over":"C","text":"cost","basis":"read","refs":["rule"]}
        ]),
    );
    assert_eq!(compare_nudge(&mut session), Some(NudgeCode::AllStrong));
    let q = &session.nudges.challenges[0];
    assert_eq!(q.targets, ["A", "B"]);
    let revision =
        json!([{"op":"revise","node":"A2","refs":["rule2"],"basis":"read","answer_to":q.id}]);
    assert_eq!(refusal_of(&mut session, revision), RefusalCode::BadItem);
}

#[test]
fn unsupported_contradictions_leave_the_question_open() {
    for kind in ["evidence", "assumption"] {
        let mut session = narrow_decision();
        commit(
            &mut session,
            json!([
                {"op":"node","branch":"A","kind":"evidence","text":"bench","basis":"ran","refs":["a"]},
                {"op":"node","branch":"B","kind":kind,"text":"rival"},
                {"op":"score","criterion":"c1","branch":"A","rating":"mixed","reason":"slow"},
                {"op":"score","criterion":"c1","branch":"B","rating":"weak","reason":"volatile"}
            ]),
        );
        let link = json!([{"op":"link","from":"B1","to":"A1","relation":"contradicts"}]);
        let mut prior = session.clone();
        commit(&mut prior, link.clone());
        assert_eq!(
            compare_nudge(&mut prior),
            Some(NudgeCode::NoCounterEvidence)
        );
        assert_eq!(
            compare_nudge(&mut session),
            Some(NudgeCode::NoCounterEvidence)
        );
        commit(&mut session, link);
        assert_eq!(session.nudges.challenges[0].state, ChallengeState::Open);
        let mut flipped = session.clone();
        assert_eq!(pick_a(&mut flipped), Outcome::Provisional);
        assert_eq!(flipped.nudges.challenges[0].state, ChallengeState::Answered);
        assert_eq!(flipped.nudges.challenges[0].answered_by, None);
        let proof = if kind == "assumption" {
            json!([{"op":"check","node":"B1","result":"verified","basis":"read","ref":"rule"}])
        } else {
            json!([{"op":"revise","node":"B1","basis":"read","refs":["rule"]}])
        };
        commit(&mut session, proof);
        assert_eq!(session.nudges.challenges[0].state, ChallengeState::Answered);
        assert_eq!(
            session.nudges.challenges[0].answered_by.as_ref(),
            Some(&session.links[0].id)
        );
    }
}

#[test]
fn an_incomplete_exclusion_still_invites_an_alternative() {
    let mut session = open(json!({"problem":"cache","kind":"verify"}));
    let rival = json!([{"op":"node","kind":"rival","text":"stale","refs":["log"],"basis":"read"}]);
    assert_eq!(
        nudge_after(&mut session, rival),
        Some(NudgeCode::SecondAnswer)
    );
    commit(
        &mut session,
        json!([
            {"op":"promote","target_kind":"decision"},
            {"op":"branch","label":"first","hypothesis":"current"},
            {"op":"branch","label":"second","hypothesis":"stale","from":"n1"},
            {"op":"node","kind":"evidence","branch":"A","text":"new","basis":"read","refs":["time"]}
        ]),
    );
    assert_eq!(session.nudges.challenges[0].state, ChallengeState::Open);
    commit(
        &mut session,
        json!([{"op":"node","kind":"evidence","branch":"B","text":"old","basis":"read","refs":["cache"]}]),
    );
    assert_eq!(session.nudges.challenges[0].state, ChallengeState::Answered);
    assert_eq!(
        session.nudges.challenges[0].answered_by.as_deref(),
        Some("B1")
    );
}

#[test]
fn challenge_tracks_the_actual_choice() {
    let mut session = decision();
    add(&mut session, settled()).unwrap();
    assert_eq!(session.leader(), None);
    assert_eq!(
        session.standings().challengers("B", &[]),
        [("A".to_string(), Some("c1".to_string()))]
    );
    assert_eq!(compare_nudge(&mut session), None);
    commit(
        &mut session,
        json!([
            {"op":"branch","label":"cache","hypothesis":"fast"},
            {"op":"node","branch":"C","kind":"evidence","text":"available","refs":["c"],"basis":"read"},
            {"op":"score","criterion":"c1","branch":"C","rating":"weak","reason":"slow"},
            {"op":"score","criterion":"c2","branch":"C","rating":"weak","reason":"expensive"}
        ]),
    );
    let mut merge = Record {
        verdict: Some(VerdictKind::Merge),
        parts: vec![("A".into(), "disk".into()), ("B".into(), "ram".into())],
        traps: vec![("C".into(), "slow".into())],
        flip: Some("cache speeds up".into()),
        ..Default::default()
    };
    assert!(!engine::material_gaps(&session, &merge).is_empty());
    merge.verdict = Some(VerdictKind::Reframe);
    merge.parts.clear();
    merge.framing = Some("service already available".into());
    assert!(engine::material_gaps(&session, &merge).is_empty());
}

#[test]
fn suppressed_selection_requires_a_targeted_response() {
    let mut session = decision();
    let mut items = graded("strong");
    items.as_array_mut().unwrap().remove(2);
    add(&mut session, items).unwrap();
    let record = Record {
        verdict: Some(VerdictKind::Pick),
        chosen: Some("A".into()),
        traps: vec![("B".into(), "disk".into())],
        flip: Some("change target".into()),
        ..Default::default()
    };
    assert!(!engine::material_gaps(&session, &record).is_empty());
    assert_eq!(compare_nudge(&mut session), Some(NudgeCode::AllStrong));
    let id = session.nudges.challenges[0].id.clone();
    assert_eq!(session.nudges.challenges[0].targets, ["A", "B"]);
    for wrong in [
        json!([{"op":"node","kind":"note","branch":"A","text":"x","answer_to":id}]),
        json!([{"op":"node","kind":"note","branch":"B","text":"x","answer_to":id,"refs":["rule"],"basis":"read"}]),
    ] {
        assert_eq!(refusal_of(&mut session, wrong), RefusalCode::BadItem);
    }
    commit(&mut session, notes(Some("A"), 1));
    assert_eq!(session.nudges.challenges[0].state, ChallengeState::Open);
    commit(
        &mut session,
        json!([{"op":"node","kind":"note","branch":"A","text":"rule fixes criteria","answer_to":id,"refs":["rule"],"basis":"read"}]),
    );
    assert_eq!(session.nudges.challenges[0].state, ChallengeState::Answered);
    assert_eq!(
        session.nudges.challenges[0].answered_by.as_deref(),
        Some("A3")
    );
    assert!(engine::material_gaps(&session, &record).is_empty());
    for _ in 0..6 {
        assert_ne!(compare_nudge(&mut session), Some(NudgeCode::AllStrong));
    }
    commit(
        &mut session,
        json!([{"op":"revise","node":"A3","text":"changed premise"}]),
    );
    assert!(!engine::material_gaps(&session, &record).is_empty());
    assert_eq!(compare_nudge(&mut session), Some(NudgeCode::AllStrong));
    assert_ne!(session.nudges.challenges.last().unwrap().id, id);
}

#[test]
fn two_critical_subjects_get_independent_dispositions() {
    let mut session = decision();
    critical_assumption(&mut session);
    critical_assumption(&mut session);
    assert_eq!(compare_nudge(&mut session), Some(NudgeCode::CriticalOpen));
    assert_eq!(compare_nudge(&mut session), None);
    assert_eq!(compare_nudge(&mut session), Some(NudgeCode::CriticalOpen));
    assert_eq!(session.nudges.challenges[0].targets, ["n1"]);
    assert_eq!(session.nudges.challenges[1].targets, ["n2"]);
    commit(
        &mut session,
        json!([{"op":"check","node":"n2","result":"falsified","basis":"read","ref":"log"}]),
    );
    assert_eq!(session.nudges.challenges[0].state, ChallengeState::Open);
    assert_eq!(session.nudges.challenges[1].state, ChallengeState::Answered);
}

#[test]
fn linked_run_answers_both_leader_and_confidence() {
    let mut session = decision();
    add(&mut session, graded("mixed")).unwrap();
    add(&mut session, confidence(0.4)).unwrap();
    assert_eq!(
        nudge_after(&mut session, confidence(0.8)),
        Some(NudgeCode::ConfidenceWithoutEvidence)
    );
    assert_eq!(nudge_after(&mut session, led_by_a()), None);
    assert_eq!(compare_nudge(&mut session), Some(NudgeCode::RunTheLeader));
    commit(
        &mut session,
        json!([{"op":"node","kind":"evidence","text":"bench","refs":["r"],"basis":"ran"}]),
    );
    assert!(
        session
            .nudges
            .challenges
            .iter()
            .all(|q| q.state == ChallengeState::Open)
    );
    commit(
        &mut session,
        json!([{"op":"link","from":"n1","to":"A1","relation":"supports"}]),
    );
    assert!(
        session
            .nudges
            .challenges
            .iter()
            .all(|q| q.state == ChallengeState::Answered)
    );
}

#[test]
fn confidence_changes_in_one_batch_keep_both_targets() {
    let mut session = decision();
    let both = |value| {
        json!([
            {"op":"confidence","branch":"A","confidence":value},
            {"op":"confidence","branch":"B","confidence":value}
        ])
    };
    add(&mut session, both(0.4)).unwrap();
    assert_eq!(
        nudge_after(&mut session, both(0.9)),
        Some(NudgeCode::ConfidenceWithoutEvidence)
    );
    assert_eq!(compare_nudge(&mut session), None);
    assert_eq!(
        compare_nudge(&mut session),
        Some(NudgeCode::ConfidenceWithoutEvidence)
    );
    assert_eq!(session.nudges.challenges[0].targets, ["A"]);
    assert_eq!(session.nudges.challenges[1].targets, ["B"]);
    commit(
        &mut session,
        json!([{"op":"node","branch":"B","kind":"evidence","text":"claim"}]),
    );
    assert_eq!(session.nudges.challenges[1].state, ChallengeState::Open);
    commit(
        &mut session,
        json!([{"op":"revise","node":"B1","basis":"read","refs":["r"]}]),
    );
    assert_eq!(session.nudges.challenges[0].state, ChallengeState::Open);
    assert_eq!(session.nudges.challenges[1].state, ChallengeState::Answered);
}

#[test]
fn only_a_developed_second_answer_counts() {
    let mut session =
        open(json!({"problem":"cache","kind":"decision","alternatives":alternatives(1)}));
    assert_eq!(
        nudge_after(&mut session, notes(Some("A"), 1)),
        Some(NudgeCode::SecondAnswer)
    );
    commit(
        &mut session,
        json!([{"op":"branch","label":"other","hypothesis":"clock"}]),
    );
    commit(&mut session, notes(Some("A"), 1));
    assert_eq!(session.nudges.challenges[0].state, ChallengeState::Open);
    commit(&mut session, notes(Some("B"), 1));
    assert_eq!(session.nudges.challenges[0].state, ChallengeState::Open);
    commit(
        &mut session,
        json!([{"op":"node","kind":"evidence","branch":"B","text":"verified","refs":["log"],"basis":"read"}]),
    );
    assert_eq!(session.nudges.challenges[0].state, ChallengeState::Answered);
}

#[test]
fn failed_dependency_needs_its_own_correction() {
    let mut session = decision();
    falsifiable(&mut session, Some("A"));
    assert_eq!(
        nudge_after(&mut session, falsify()),
        Some(NudgeCode::FalsifiedDependency)
    );
    assert_eq!(session.nudges.challenges[0].targets, ["n1", "A1"]);
    commit(&mut session, notes(Some("B"), 1));
    commit(
        &mut session,
        json!([{"op":"revise","node":"B1","text":"other"}]),
    );
    assert_eq!(session.nudges.challenges[0].state, ChallengeState::Open);
    commit(
        &mut session,
        json!([{"op":"check","node":"n1","result":"verified","basis":"ran","ref":"new"}]),
    );
    assert_eq!(session.nudges.challenges[0].state, ChallengeState::Answered);
}
