use super::*;
use parallel_thinking::model::Outcome;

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
            conclude(
                &mut work,
                verdict_of(json!({"summary":"reviewed"})),
                Instant::now(),
            )
            .unwrap();
            assert_eq!(work.record.unwrap().outcome, outcome);
        }
    }
}

#[test]
fn comparison_notes_need_a_different_rival_and_grounded_support() {
    let mut session = decision();
    let note = json!({"op":"node","kind":"note","text":"criterion fixed","branch":"A","over":"memory",
        "refs":["policy"],"basis":"read"});
    for (field, value) in [
        ("over", json!("sqlite")),
        ("branch", Value::Null),
        ("kind", json!("rival")),
        ("basis", json!("derived")),
    ] {
        let mut invalid = note.clone();
        invalid[field] = value;
        assert_eq!(
            refusal_of(&mut session, json!([invalid])),
            RefusalCode::BadItem
        );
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
    let mut cycle = linked.clone();
    cycle["supports"] = json!(["A1"]);
    assert_eq!(
        refusal_of(&mut session, json!([cycle])),
        RefusalCode::BadItem
    );
    add_one(&mut session, linked);
    assert!(session.grounded(session.node("B1").unwrap()));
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
    add(
        &mut session,
        json!([{"op":"revise","node":"n1","text":"also reads an index"}]),
    )
    .unwrap();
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
    add(
        &mut session,
        json!([{"op":"check","node":"n1","result":"verified","basis":"ran","ref":"run:2"}]),
    )
    .unwrap();
    assert!(session.flagged_branches().is_empty());
    assert!(session.branch_ran("A"));
    add(
        &mut session,
        json!([{"op":"link","from":"n2","to":"A1","relation":"supports"}]),
    )
    .unwrap();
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
    add(
        &mut session,
        json!([{"op":"revise","node":"n1","text":"another cause"}]),
    )
    .unwrap();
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
    add(
        &mut session,
        json!([{"op":"revise","node":"n1","prediction":"test fails"}]),
    )
    .unwrap();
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
