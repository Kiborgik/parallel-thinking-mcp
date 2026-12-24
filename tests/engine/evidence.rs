use super::*;
use parallel_thinking::model::{Fit, Outcome};

#[test]
fn changed_findings_need_renewed_proof_even_with_linked_evidence() {
    let mut original = open(json!({"problem":"review", "kind":"findings"}));
    add(
        &mut original,
        json!([
            {"op":"node","kind":"evidence","text":"trace","refs":["run"],"basis":"ran"},
            {"op":"node","kind":"row","text":"claim","row":{"cause":"copy","ruling":"keep"},
             "refs":["source"],"basis":"read","depends_on":["n1"]},
            {"op":"revise","node":"n2","row":{"cause":" copy "}}
        ]),
    )
    .unwrap();
    assert!(original.grounded(original.node("n2").unwrap()));
    for patch in [json!({"ruling":"reject"}), json!({"cause":"race"})] {
        let mut session = original.clone();
        add_one(&mut session, json!({"op":"revise","node":"n2","row":patch}));
        let row = session.node("n2").unwrap();
        assert!(!session.grounded(row));
        assert!(row.refs.is_empty());
        assert_eq!(row.basis, None);
        let previous = row.history.last().unwrap();
        assert_eq!(previous.refs, ["source"]);
        assert_eq!(previous.basis, Some(Basis::Read));
        let mut renewed = session.clone();
        add_one(
            &mut renewed,
            json!({"op":"revise","node":"n2","refs":["trace"],"basis":"ran"}),
        );
        for (mut work, outcome) in [
            (session, Outcome::Provisional),
            (renewed, Outcome::Resolved),
        ] {
            assert!(engine::progress(&work).ready);
            finish(&mut work, "reviewed");
            assert_eq!(work.record.unwrap().outcome, outcome);
        }
    }
}

#[test]
fn comparison_notes_need_a_different_rival_and_grounded_support() {
    let mut session = decision();
    let note = json!({"op":"node","kind":"note","text":"criterion fixed","branch":"A","over":"memory",
        "refs":["policy"],"basis":"read"});
    for (field, value, code) in [
        ("over", json!("sqlite"), RefusalCode::BadItem),
        ("branch", Value::Null, RefusalCode::BadItem),
        ("kind", json!("rival"), RefusalCode::BadItem),
        ("basis", json!("derived"), RefusalCode::Missing),
    ] {
        let mut invalid = note.clone();
        invalid[field] = value;
        assert_eq!(refusal_of(&mut session, json!([invalid])), code);
    }
    let mut missing = note.clone();
    missing["over"] = json!("absent");
    assert_eq!(
        refusal_of(&mut session, json!([missing])),
        RefusalCode::UnknownRef
    );
    add_one(&mut session, note);
    assert_eq!(session.nodes.len(), 1);
    assert_eq!(session.nodes[0].over.as_deref(), Some("B"));
    let linked = json!({"op":"node","kind":"note","branch":"B","over":"A",
        "text":"other criterion fixed","depends_on":["A1"]});
    let unproven = json!({"op":"node","key":"loop","kind":"note","text":"open claim"});
    let mut cycle = linked.clone();
    cycle["depends_on"] = json!(["loop"]);
    cycle["supports"] = json!(["loop"]);
    assert_eq!(
        refusal_of(&mut session, json!([unproven, cycle])),
        RefusalCode::BadItem
    );
    add_one(&mut session, linked);
    assert!(session.grounded(session.node("B1").unwrap()));
}

fn proven(session: &Session, id: &str) -> bool {
    let node = session.node(id).unwrap();
    let proven = session.grounded(node);
    assert!(!(proven && node.flagged));
    proven
}

#[test]
fn own_proof_stands_beside_unproven_support_and_falls_with_a_false_one() {
    for support in [
        json!([{"op":"node","key":"writes-rare","kind":"assumption","text":"load is real","supports":["A1"]}]),
        json!([
            {"op":"node","key":"writes-rare","kind":"assumption","text":"load is real"},
            {"op":"node","kind":"note","text":"users notice","depends_on":["writes-rare"],"supports":["A1"]}
        ]),
    ] {
        let mut session = decision();
        add(
            &mut session,
            json!([
                {"op":"node","branch":"A","kind":"evidence","text":"bench","refs":["bench:1"],"basis":"read"},
                {"op":"requirement","text":"survive restart"},
                {"op":"assess","requirement":"r1","branch":"A","fit":"met","reason":"on disk","basis":"derived","depends_on":["A1"]}
            ]),
        )
        .unwrap();
        add(&mut session, support).unwrap();
        assert!(proven(&session, "A1"));
        assert!(session.branch_supported("A"));
        assert!(!session.branch_ran("A"));
        assert_eq!(session.fit("r1", "A"), Some(Fit::Met));
        add_one(
            &mut session,
            json!({"op":"node","kind":"evidence","text":"load run","refs":["run:1"],"basis":"ran","supports":["A1"]}),
        );
        assert!(session.branch_ran("A"));
        add(&mut session, falsify()).unwrap();
        assert!(!proven(&session, "A1"));
        assert!(!session.branch_supported("A"));
        assert_eq!(session.fit("r1", "A"), Some(Fit::Unknown));
    }
}

#[test]
fn a_derived_claim_is_refused_until_it_names_its_premises() {
    let mut session = decision();
    add(
        &mut session,
        json!([
            {"op":"node","branch":"A","kind":"evidence","text":"bench","refs":["bench:1"],"basis":"read"},
            {"op":"requirement","text":"survive restart"}
        ]),
    )
    .unwrap();
    let node = json!({"op":"node","branch":"B","kind":"evidence","text":"so it fits","refs":["map.json:4"],"basis":"derived"});
    let assess = json!({"op":"assess","requirement":"r1","branch":"A","fit":"met","reason":"on disk","refs":["map.json:4"],"basis":"derived"});
    let revise = json!({"op":"revise","node":"A1","basis":"derived"});
    for item in [&node, &assess, &revise] {
        let refusal = add(&mut session, json!([item])).unwrap_err();
        assert_eq!(
            (refusal.code, refusal.args[0].as_str()),
            (RefusalCode::Missing, "depends_on")
        );
    }
    for mut item in [node, assess] {
        item["depends_on"] = json!(["A1"]);
        add_one(&mut session, item);
    }
    assert!(proven(&session, "B1"));
    assert_eq!(session.fit("r1", "A"), Some(Fit::Met));
    add_one(
        &mut session,
        json!({"op":"revise","node":"B1","text":"so it still fits","basis":"derived"}),
    );
    assert!(proven(&session, "B1"));
}

#[test]
fn a_checked_assumption_keeps_its_result_beside_unproven_support() {
    let mut session = quick();
    add(
        &mut session,
        json!([
            {"op":"node","key":"writes-rare","kind":"assumption","text":"load is low"},
            {"op":"node","kind":"note","text":"nobody complained","supports":["writes-rare"]}
        ]),
    )
    .unwrap();
    add(&mut session, falsify()).unwrap();
    assert_eq!(
        session.check_state(session.node("n1").unwrap()),
        Some(AssumptionState::Falsified)
    );
}

fn rating(branch: &str, value: &str) -> Value {
    json!({"op":"score","criterion":"c1","branch":branch,"rating":value,"reason":"measurement"})
}

fn rival(claim: &str, basis: &str) -> Value {
    json!({"op":"node","kind":"rival","text":"stale cache","prediction":"returns old value",
        "observation":"uses current value","claim_type":claim,"refs":["cache:4"],"basis":basis})
}

fn excluded(session: &Session, id: &str) -> bool {
    let node = session.node(id).unwrap();
    let valid = session.rival_valid(node);
    assert!(!(valid && node.flagged));
    valid
}

#[test]
fn incomplete_exclusions_remain_open() {
    let mut session = quick();
    for field in ["prediction", "observation", "claim_type"] {
        let mut partial = rival("fact", "read");
        partial.as_object_mut().unwrap().remove(field);
        let added = add(&mut session, json!([partial])).unwrap();
        assert!(!excluded(&session, &added.created[0]));
    }
}

#[test]
fn falsified_premise_reopens_exclusion() {
    let mut session = quick();
    let mut derived = rival("fact", "derived");
    derived["depends_on"] = json!(["n1"]);
    add(
        &mut session,
        json!([
            {"op":"node","kind":"assumption","key":"writes-rare","text":"reads the latest revision"},
            derived,
            {"op":"node","kind":"evidence","text":"different issue","refs":["other:1"],"basis":"ran"}
        ]),
    )
    .unwrap();
    assert!(!excluded(&session, "n2"));
    let verified =
        json!([{"op":"check","node":"n1","result":"verified","basis":"read","ref":"cache:5"}]);
    add(&mut session, verified.clone()).unwrap();
    assert!(excluded(&session, "n2"));
    let mut missing = session.clone();
    missing.nodes.remove(0);
    assert!(!excluded(&missing, "n2"));
    add(&mut session, falsify()).unwrap();
    assert_eq!(session.flagged_nodes(), ["n2"]);
    assert!(!excluded(&session, "n2"));
    add(&mut session, verified).unwrap();
    assert!(excluded(&session, "n2"));
    add_one(
        &mut session,
        json!({"op":"revise","node":"n1","text":"also reads an index"}),
    );
    assert!(!excluded(&session, "n2"));
    assert_eq!(
        session.nodes[0].history.last().unwrap().state,
        Some(AssumptionState::Verified)
    );
}

#[test]
fn linked_checks_ground_their_branch_and_cycles_do_not_prove_claims() {
    let mut session = decision();
    let mut derived = rival("fact", "derived");
    derived["depends_on"] = json!(["A1"]);
    add(
        &mut session,
        json!([
            {"op":"node","kind":"hypothesis","branch":"A","text":"fresh"},
            {"op":"node","kind":"assumption","key":"writes-rare","text":"lookup","supports":["A1"]},
            {"op":"check","node":"n1","result":"verified","basis":"ran","ref":"run:1"},
            derived
        ]),
    )
    .unwrap();
    assert!(session.branch_ran("A"));
    assert!(!session.branch_supported("B"));
    assert!(excluded(&session, "n2"));
    add(&mut session, falsify()).unwrap();
    assert_eq!(session.flagged_branches(), ["A"]);
    assert!(!session.branch_supported("A"));
    add_one(
        &mut session,
        json!({"op":"check","node":"n1","result":"verified","basis":"ran","ref":"run:2"}),
    );
    assert!(session.flagged_branches().is_empty());
    assert!(session.branch_ran("A"));
    add_one(
        &mut session,
        json!({"op":"link","from":"n2","to":"A1","relation":"supports"}),
    );
    assert!(!excluded(&session, "n2"));
}

#[test]
fn replacement_claims_need_renewed_proof() {
    let mut session = quick();
    add(
        &mut session,
        json!([rival("behavior","read"),{"op":"revise","node":"n1","basis":"ran"}]),
    )
    .unwrap();
    assert!(excluded(&session, "n1"));
    assert_eq!(
        refusal_of(
            &mut session,
            json!([{"op":"revise","node":"n1","text":"other","basis":"ran"}])
        ),
        RefusalCode::Missing
    );
    add_one(
        &mut session,
        json!({"op":"revise","node":"n1","text":"another cause"}),
    );
    let node = session.node("n1").unwrap();
    assert_eq!(node.history[1].refs, ["cache:4"]);
    assert_eq!(node.history[1].basis, Some(Basis::Ran));
    assert!(node.refs.is_empty());
    assert_eq!(node.basis, None);
    assert!(!excluded(&session, "n1"));
    add_one(
        &mut session,
        json!({"op":"revise","node":"n1","observation":"run passed","refs":["test"],"basis":"ran"}),
    );
    assert!(excluded(&session, "n1"));
    add_one(
        &mut session,
        json!({"op":"revise","node":"n1","prediction":"test fails"}),
    );
    assert!(!excluded(&session, "n1"));
    assert_eq!(
        session.nodes[0].history[3].observation.as_deref(),
        Some("run passed")
    );
}

#[test]
fn promotion_preserves_existing_work() {
    let routed = open(json!({"kind":"verify","problem":"p","alternatives":alternatives(2)}));
    assert_eq!(
        (routed.initial_kind, routed.kind),
        (Kind::Verify, Kind::Decision)
    );
    for kind in [Kind::Decision, Kind::Debug] {
        let mut session =
            open(json!({"kind":"verify","problem":"p","alternatives":alternatives(1)}));
        let premise = json!({"op":"node","key":"seen","kind":"evidence","text":"first","refs":["run"],"basis":"ran"});
        add(
            &mut session,
            json!([premise,{"op":"revise","node":"seen","basis":"read"}]),
        )
        .unwrap();
        let promote = json!({"op":"promote","target_kind":kind,"key":"upgrade"});
        let branch = json!({"op":"branch","label":"second","hypothesis":"competing","key":"rival"});
        assert_eq!(
            refusal_of(&mut session, json!([promote])),
            RefusalCode::BadItem
        );
        assert_eq!(
            refusal_of(
                &mut session,
                json!([
                    promote,branch,
                    {"op":"node","kind":"evidence","branch":"C","text":"absent"}
                ])
            ),
            RefusalCode::UnknownRef
        );
        assert_eq!(session.kind, Kind::Verify);
        assert_eq!(session.branches.len(), 1);
        assert_eq!(session.nodes.len(), 1);
        let batch = json!([
            promote,branch,{"op":"criterion","key":"cost","text":"cost"},
            {"op":"node","branch":"A","kind":"evidence","text":"original","depends_on":["seen"],"key":"original"}
        ]);
        add(&mut session, batch.clone()).unwrap();
        assert_eq!(session.kind, kind);
        assert_eq!(session.node("n1").unwrap().history.len(), 1);
        assert_eq!(session.node("n1").unwrap().basis, Some(Basis::Read));
        assert!(session.branch_supported("A"));
        assert!(!session.branch_supported("B"));
        let replay = add(&mut session, batch).unwrap();
        assert_eq!(replay.replayed, 4);
        assert!(replay.changes.is_empty());
        assert_eq!(add(&mut session, json!([premise])).unwrap().created, ["n1"]);
        assert_eq!(
            session.nodes_of(NodeKind::Hypothesis).count(),
            if kind == Kind::Debug { 2 } else { 0 }
        );
        assert_eq!(
            refusal_of(
                &mut session,
                json!([{"op":"promote","target_kind":"verify"}])
            ),
            RefusalCode::BadItem
        );
    }
}

#[test]
fn rescoring_reopens_only_affected_pairs() {
    let mut session = decision();
    let mut scored = rating("A", "mixed");
    scored["key"] = json!("initial-score");
    let mut won = json!({"op":"versus","criterion":"c1","branch":"A","over":"B","key":"win","reason":"faster"});
    add(
        &mut session,
        json!([
            scored, rating("B", "mixed"), won,
            {"op":"score","criterion":"c2","branch":"A","rating":"strong","reason":"free"},
            {"op":"score","criterion":"c2","branch":"B","rating":"strong","reason":"free"}
        ]),
    )
    .unwrap();
    add(&mut session, tie_broken()).unwrap();
    assert_eq!(session.leader().as_deref(), Some("A"));
    let unchanged = add(&mut session, json!([rating("A", "mixed")])).unwrap();
    assert_eq!(unchanged.rating_changes, 0);
    assert_eq!(session.versus.len(), 2);
    let changed = add(&mut session, json!([rating("A", "weak")])).unwrap();
    assert_eq!(changed.rating_changes, 1);
    assert_eq!(session.leader().as_deref(), Some("B"));
    assert_eq!(session.versus.len(), 1);
    assert!(session.versus[0].even);
    assert_eq!(
        refusal_of(
            &mut session,
            json!([{"op":"versus","criterion":"c1","branch":"A","over":"B","reason":"late"}])
        ),
        RefusalCode::BadItem
    );
    let replay = add(&mut session, json!([scored, won])).unwrap();
    assert_eq!(replay.replayed, 2);
    assert_eq!(replay.rating_changes, 0);
    assert_eq!(session.leader().as_deref(), Some("B"));
    let open = [("c1".to_string(), "A".to_string(), "B".to_string())];
    add(&mut session, json!([rating("A", "mixed")])).unwrap();
    assert_eq!(session.open_tie_pairs(), open);
    assert_eq!(session.leader(), None);
    won.as_object_mut().unwrap().remove("key");
    add(
        &mut session,
        json!([
            won,
            {"op":"branch","label":"third","hypothesis":"balanced"},
            rating("C","strong"),rating("C","weak")
        ]),
    )
    .unwrap();
    assert_eq!(session.open_tie_pairs(), open);
    assert_eq!(session.versus.len(), 1);
    assert!(session.versus[0].even);
}

fn led_by_an_original_run() -> Session {
    let mut session = decision();
    add(
        &mut session,
        json!([
            {"op":"node","branch":"A","kind":"evidence","key":"starter","text":"starter double-pays","refs":["pytest on starter"],"basis":"ran","subject":"original"},
            {"op":"node","branch":"B","kind":"evidence","text":"design read","refs":["design.md"],"basis":"read"},
            {"op":"score","criterion":"c1","branch":"A","rating":"strong","reason":"replays"},
            {"op":"score","criterion":"c1","branch":"B","rating":"weak","reason":"double-pays"},
            {"op":"score","criterion":"c2","branch":"A","rating":"mixed","reason":"table"},
            {"op":"score","criterion":"c2","branch":"B","rating":"mixed","reason":"column"}
        ]),
    )
    .expect("fixture applies");
    session
}

#[test]
fn a_run_on_the_original_program_never_measures_a_proposal() {
    let mut session = led_by_an_original_run();
    assert!(session.branch_supported("A"));
    assert!(!session.branch_ran("A"));
    assert_eq!(compare_nudge(&mut session), Some(NudgeCode::RunTheLeader));
    add_one(
        &mut session,
        json!({"op":"node","branch":"A","kind":"evidence","key":"built","text":"ledger replays receipt","refs":["pytest on ledger"],"basis":"ran","subject":"proposal"}),
    );
    assert!(session.branch_ran("A"));
    add_one(
        &mut session,
        json!({"op":"revise","node":"built","text":"ledger replays twice"}),
    );
    assert!(!session.branch_ran("A"));
}

#[test]
fn a_claim_resting_on_an_original_run_is_supported_but_not_measured() {
    let mut session = decision();
    add(
        &mut session,
        json!([
            {"op":"node","key":"seen","kind":"evidence","text":"starter trace","refs":["trace"],"basis":"ran","subject":"original"},
            {"op":"node","branch":"A","kind":"evidence","text":"same path in proposal","basis":"derived","depends_on":["seen"]}
        ]),
    )
    .unwrap();
    assert!(session.branch_supported("A"));
    assert!(!session.branch_ran("A"));
    let relabel = json!([{"op":"revise","node":"seen","subject":"proposal"}]);
    assert_eq!(refusal_of(&mut session, relabel), RefusalCode::Missing);
    let bare =
        json!([{"op":"node","branch":"B","kind":"evidence","text":"x","subject":"proposal"}]);
    assert_eq!(refusal_of(&mut session, bare), RefusalCode::Missing);
}

#[test]
fn older_records_without_a_subject_keep_their_runs() {
    let mut session = decision();
    add_one(
        &mut session,
        json!({"op":"node","branch":"A","kind":"evidence","text":"bench","refs":["bench"],"basis":"ran","subject":"proposal"}),
    );
    let mut saved = serde_json::to_value(&session).unwrap();
    for node in saved["nodes"].as_array_mut().unwrap() {
        node.as_object_mut().unwrap().remove("subject");
    }
    saved.as_object_mut().unwrap().remove("requirements");
    saved.as_object_mut().unwrap().remove("assessments");
    let restored: Session = serde_json::from_value(saved).expect("older snapshot loads");
    assert!(restored.branch_ran("A"));
}

#[test]
fn a_run_on_a_decision_branch_must_say_what_it_ran() {
    let mut session = decision();
    let unlabeled = json!({"op":"node","branch":"A","kind":"evidence","text":"bench","refs":["bench"],"basis":"ran"});
    let refusal = add(&mut session, json!([unlabeled.clone()])).unwrap_err();
    assert_eq!(refusal.code, RefusalCode::Missing);
    assert_eq!(refusal.args[0], rules::SUBJECT_FIELD);
    let trunk = json!([{"op":"node","kind":"evidence","text":"starter bench","refs":["bench"],"basis":"ran"}]);
    assert!(add(&mut session, trunk).is_ok());
    let mut debug = open(
        json!({"problem":"slow","kind":"debug","alternatives":[{"label":"disk","hypothesis":"busy"}]}),
    );
    assert!(add(&mut debug, json!([unlabeled])).is_ok());
}
