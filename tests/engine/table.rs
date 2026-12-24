use super::*;
use parallel_thinking::engine::{NextRun, progress};
use parallel_thinking::model::CauseStatus::{self, RuledOut, Standing, Supported};
use parallel_thinking::rules::RunStep;

fn suspects(count: usize, items: Value) -> Session {
    let mut session =
        open(json!({"problem": "slow call", "kind": "debug", "alternatives": alternatives(count)}));
    add(&mut session, items).expect("fixture applies");
    session
}

fn statement(key: &str, yes: Value, no: Value) -> Value {
    json!({"op": "node", "key": key, "kind": "assumption", "text": key, "check": "time it",
        "supports": yes, "contradicts": no})
}

fn fact(yes: Value, no: Value) -> Value {
    json!({"op": "node", "kind": "evidence", "text": "seen before", "refs": ["log:4"],
        "basis": "read", "supports": yes, "contradicts": no})
}

fn result(node: &str, result: &str) -> Value {
    json!({"op": "check", "node": node, "result": result, "ref": "run", "basis": "ran"})
}

fn statuses(session: &Session) -> Vec<CauseStatus> {
    let causes = progress(session).table.causes;
    causes.into_iter().map(|cause| cause.status).collect()
}

fn next(session: &Session) -> NextRun {
    progress(session).run.expect("a next run is named")
}

#[test]
fn a_proven_statement_removes_every_cause_that_predicted_the_opposite() {
    let mut session = suspects(
        3,
        json!([
            statement("hooks", json!(["B1"]), json!(["A1", "C1"])),
            statement("direct", json!(["A1", "C1"]), json!(["B1"])),
            result("hooks", "verified")
        ]),
    );
    assert_eq!(statuses(&session), [RuledOut, Supported, RuledOut]);
    let state = progress(&session);
    assert_eq!(state.table.causes[0].by.as_deref(), Some("n1"));
    assert_eq!(state.run, None);
    let slower = json!({"op": "revise", "node": "hooks", "text": "one hook is slow"});
    assert_eq!(try_one(&mut session, slower).unwrap().returned, 2);
    assert_eq!(statuses(&session), [Standing; 3]);
}

#[test]
fn a_false_result_supports_the_cause_that_predicted_it() {
    let direct = statement("direct", json!(["A1"]), json!(["B1"]));
    let mut session = suspects(2, json!([direct, result("direct", "inconclusive")]));
    assert_eq!(statuses(&session), [Standing; 2]);
    assert_eq!(next(&session).checks, ["n1"]);
    add_one(&mut session, result("direct", "falsified"));
    assert_eq!(statuses(&session), [RuledOut, Supported]);
    let other = json!({"op": "revise", "node": "B1", "text": "another cause"});
    add_one(&mut session, other);
    assert_eq!(statuses(&session), [RuledOut, Standing]);
}

#[test]
fn a_result_every_cause_predicted_supports_none() {
    let shared = statement("fails", json!(["A1", "B1"]), json!([]));
    let session = suspects(2, json!([shared, result("fails", "verified")]));
    assert_eq!(statuses(&session), [Standing; 2]);
}

#[test]
fn removing_one_cause_supports_no_other_while_two_remain() {
    let only = statement("only", json!(["A1"]), json!(["B1", "C1"]));
    let mut session = suspects(3, json!([only, result("only", "falsified")]));
    assert_eq!(statuses(&session), [RuledOut, Standing, Standing]);
    assert_eq!(next(&session).step, RunStep::Divide);
    add_one(&mut session, fact(json!([]), json!(["C1"])));
    assert_eq!(statuses(&session), [RuledOut, Supported, RuledOut]);
}

#[test]
fn a_known_fact_rules_out_and_covers_but_never_proves() {
    let bare = json!({"op": "node", "kind": "evidence", "text": "a guess", "contradicts": ["B1"]});
    let mut session = suspects(2, json!([bare]));
    assert!(!progress(&session).ready);
    assert_eq!(statuses(&session), [Standing; 2]);
    add_one(&mut session, fact(json!(["A1"]), json!(["B1"])));
    assert!(progress(&session).ready);
    assert_eq!(statuses(&session), [Standing, RuledOut]);
    let run = next(&session);
    assert_eq!(
        (run.step, run.causes),
        (RunStep::Confirm, vec!["A1".into()])
    );
}

#[test]
fn the_check_that_removes_most_either_way_comes_first() {
    let mut session = suspects(
        4,
        json!([
            statement("narrow", json!(["A1"]), json!(["B1"])),
            statement("wide", json!(["A1", "B1"]), json!(["C1", "D1"])),
            statement("single", json!(["D1"]), json!([]))
        ]),
    );
    let run = next(&session);
    assert_eq!(
        (run.step, run.checks),
        (RunStep::Separate, vec!["n2".into()])
    );
    assert_eq!(
        (run.causes.len(), run.against),
        (2, vec!["C1".into(), "D1".into()])
    );
    add_one(&mut session, result("wide", "verified"));
    assert_eq!(statuses(&session), [Standing, Standing, RuledOut, RuledOut]);
    let run = next(&session);
    assert_eq!(
        (run.step, run.checks),
        (RunStep::Separate, vec!["n1".into()])
    );
    add_one(&mut session, result("narrow", "verified"));
    assert_eq!(statuses(&session)[..2], [Supported, RuledOut]);
    assert_eq!(progress(&session).run, None);
}

#[test]
fn an_open_separating_check_is_named_even_when_every_cause_has_support() {
    let own = |text: &str| json!({"op": "node", "kind": "hypothesis", "text": text, "refs": ["log"], "basis": "read"});
    let mut session = open(json!({"problem": "slow call", "kind": "debug"}));
    add(
        &mut session,
        json!([
            own("disk"),
            own("clock"),
            own("cache"),
            statement("first", json!(["n1"]), json!(["n3"])),
            statement("second", json!(["n2"]), json!(["n3"])),
            statement("split", json!(["n1"]), json!(["n2"])),
            result("first", "verified"),
            result("second", "verified")
        ]),
    )
    .unwrap();
    assert_eq!(statuses(&session), [Supported, Supported, RuledOut]);
    assert_eq!(next(&session).checks, ["n6"]);
}

#[test]
fn a_statement_linked_both_ways_removes_the_cause_whatever_it_shows() {
    for outcome in ["verified", "falsified"] {
        let both = statement("both", json!(["A1"]), json!(["A1"]));
        let session = suspects(2, json!([both, result("both", outcome)]));
        assert_eq!(statuses(&session), [RuledOut, Standing]);
    }
}

#[test]
fn checks_of_single_causes_are_listed_together() {
    let disk = statement("disk", json!(["A1"]), json!([]));
    let clock = statement("clock", json!(["B1"]), json!([]));
    let run = next(&suspects(2, json!([disk, clock])));
    assert_eq!(run.step, RunStep::Test);
    assert_eq!(run.checks, ["n1", "n2"]);
}

#[test]
fn open_causes_without_a_check_are_named() {
    let run = next(&suspects(2, json!([fact(json!(["A1", "B1"]), json!([]))])));
    assert_eq!(run.step, RunStep::Divide);
    assert_eq!(run.causes, ["A1", "B1"]);
}

#[test]
fn a_cause_outside_every_branch_is_judged_like_the_others() {
    let session = suspects(
        1,
        json!([
            {"op": "node", "key": "cache", "kind": "hypothesis", "text": "stale cache"},
            statement("fresh", json!(["A1"]), json!(["cache"])),
            result("fresh", "verified")
        ]),
    );
    assert_eq!(statuses(&session), [Supported, RuledOut]);
}

type Claim = ([Option<bool>; 3], Option<bool>);

fn judged(claims: &[Claim]) -> Vec<CauseStatus> {
    let causes = ["A1", "B1", "C1"];
    let mut items = Vec::new();
    for (index, (said, seen)) in claims.iter().enumerate() {
        let who = |wanted: bool| {
            let told = causes.iter().zip(said);
            json!(
                told.filter(|(_, says)| **says == Some(wanted))
                    .map(|(id, _)| *id)
                    .collect::<Vec<_>>()
            )
        };
        let key = format!("claim-{index}");
        items.push(statement(&key, who(true), who(false)));
        if let Some(seen) = seen {
            items.push(result(&key, if *seen { "verified" } else { "falsified" }));
        }
    }
    statuses(&suspects(3, json!(items)))
}

#[test]
fn every_small_table_follows_the_same_logic() {
    let answers = [None, Some(true), Some(false)];
    let pairs = answers.iter().flat_map(|a| answers.map(|b| (*a, b)));
    let rest: Vec<_> = pairs
        .clone()
        .flat_map(|ab| pairs.clone().map(move |cd| (ab, cd)))
        .collect();
    let claims: Vec<Claim> = rest
        .iter()
        .map(|((a, b), (c, seen))| ([*a, *b, *c], *seen))
        .collect();
    let negated = |(said, seen): Claim| -> Claim {
        (said.map(|says| says.map(|yes| !yes)), seen.map(|yes| !yes))
    };
    let mut broken = Vec::new();
    for (first, second) in claims
        .iter()
        .flat_map(|a| claims.iter().map(move |b| (*a, *b)))
    {
        let found = judged(&[first, second]);
        let settled: Vec<Claim> = [first, second]
            .into_iter()
            .filter(|(_, seen)| seen.is_some())
            .collect();
        let refuted = |cause: usize| {
            settled
                .iter()
                .any(|(said, seen)| said[cause].is_some() && said[cause] != *seen)
        };
        let alike = |a: usize, b: usize| settled.iter().all(|(said, _)| said[a] == said[b]);
        let removed_right = (0..3).all(|cause| refuted(cause) == (found[cause] == RuledOut));
        let told_apart = (0..3)
            .filter(|cause| found[*cause] == Supported)
            .all(|cause| {
                (0..3).all(|other| other == cause || refuted(other) || !alike(cause, other))
            });
        let holds = [
            ("removed", removed_right),
            ("told apart", told_apart),
            ("negation", judged(&[negated(first), second]) == found),
            ("order", judged(&[second, first]) == found),
        ];
        broken.extend(
            holds
                .iter()
                .filter(|(_, ok)| !ok)
                .map(|(rule, _)| (*rule, first, second)),
        );
    }
    assert!(broken.is_empty(), "{} {:?}", broken.len(), broken.first());
}

#[test]
fn a_cause_that_rests_on_a_removed_cause_is_removed_too() {
    let session = suspects(
        1,
        json!([
            {"op": "node", "key": "deeper", "kind": "hypothesis", "text": "only if A1", "depends_on": ["A1"]},
            fact(json!([]), json!(["A1"]))
        ]),
    );
    assert_eq!(statuses(&session), [RuledOut, RuledOut]);
}

#[test]
fn only_a_critical_open_check_holds_back_a_proven_cause() {
    for critical in [false, true] {
        let mut later = statement("later", json!(["A1"]), json!([]));
        later["critical"] = json!(critical);
        let split = statement("split", json!(["A1"]), json!(["B1"]));
        let mut session = suspects(2, json!([split, later, result("split", "verified")]));
        assert_eq!(statuses(&session), [Supported, RuledOut]);
        let close = json!({"summary": "a", "causes": ["A1"], "require_resolved": true});
        let closed = engine::conclude(&mut session, verdict_of(close), 256, Instant::now());
        assert_eq!(closed.is_err(), critical);
    }
}

#[test]
fn a_reworded_cause_can_earn_support_again() {
    let first = statement("first", json!(["A1"]), json!(["B1"]));
    let mut session = suspects(2, json!([first, result("first", "verified")]));
    add_one(
        &mut session,
        json!({"op": "revise", "node": "A1", "text": "a narrower cause"}),
    );
    assert_eq!(statuses(&session), [Standing, RuledOut]);
    add(
        &mut session,
        json!([
            statement("second", json!(["A1"]), json!(["B1"])),
            result("second", "verified")
        ]),
    )
    .unwrap();
    assert_eq!(statuses(&session), [Supported, RuledOut]);
}

#[test]
fn only_a_run_after_the_present_wording_supports_a_cause() {
    let done = statement("done", json!(["A1"]), json!(["B1"]));
    let open_one = statement("open-one", json!(["A1"]), json!([]));
    let mut session = suspects(2, json!([done, open_one, result("done", "verified")]));
    let reworded = json!({"op": "revise", "node": "A1", "text": "a narrower cause"});
    add_one(&mut session, reworded);
    assert_eq!(statuses(&session), [Standing, RuledOut]);
    assert_eq!(next(&session).checks, ["n2"]);
    add_one(&mut session, result("open-one", "verified"));
    assert_eq!(statuses(&session), [Supported, RuledOut]);
}

#[test]
fn a_cause_named_after_the_results_needs_a_run_of_its_own() {
    let known = statement("known", json!([]), json!(["A1", "B1"]));
    let mut session = suspects(2, json!([known, result("known", "verified")]));
    assert!(progress(&session).ruled_out);
    add(
        &mut session,
        json!([
            {"op": "node", "key": "late", "kind": "hypothesis", "text": "fits what is known"},
            {"op": "link", "from": "known", "to": "late", "relation": "supports"}
        ]),
    )
    .unwrap();
    assert_eq!(statuses(&session)[2], Standing);
    assert_eq!(next(&session).step, RunStep::Repeat);
    let close = json!({"summary": "late", "causes": ["late"], "require_resolved": true});
    let closed = engine::conclude(&mut session, verdict_of(close), 256, Instant::now());
    assert!(closed.is_err());
    add_one(&mut session, result("known", "verified"));
    assert_eq!(statuses(&session)[2], Supported);
}

#[test]
fn a_result_that_was_only_read_names_what_support_needs() {
    let mut read = result("solo", "verified");
    read["basis"] = json!("read");
    let solo = statement("solo", json!(["A1"]), json!(["B1"]));
    let mut session = suspects(2, json!([solo, read]));
    assert_eq!(statuses(&session), [Standing, RuledOut]);
    let run = next(&session);
    assert_eq!((run.step, run.checks), (RunStep::Vouch, vec!["n1".into()]));
    assert_eq!(run.causes, ["A1"]);
    add_one(&mut session, result("solo", "verified"));
    assert_eq!(statuses(&session), [Supported, RuledOut]);
}

#[test]
fn a_link_drawn_after_the_result_removes_but_never_supports() {
    let bare =
        json!({"op": "node", "key": "bare", "kind": "assumption", "text": "seen", "check": "run"});
    let link = |to: &str, relation: &str| json!({"op": "link", "from": "bare", "to": to, "relation": relation});
    let mut session = suspects(2, json!([bare, result("bare", "verified")]));
    add(
        &mut session,
        json!([link("A1", "supports"), link("B1", "contradicts")]),
    )
    .unwrap();
    assert_eq!(statuses(&session), [Standing, RuledOut]);
    let run = next(&session);
    assert_eq!((run.step, run.checks), (RunStep::Repeat, vec!["n1".into()]));
    assert_eq!(run.causes, ["A1"]);
    add_one(&mut session, result("bare", "verified"));
    assert_eq!(statuses(&session), [Supported, RuledOut]);
}

#[test]
fn a_result_that_flips_is_pointed_out() {
    let mut session = suspects(2, json!([statement("fails", json!(["A1"]), json!(["B1"]))]));
    let mut notes = |outcome: &str| {
        try_one(&mut session, result("fails", outcome))
            .unwrap()
            .notes
    };
    assert!(notes("verified").is_empty() && notes("verified").is_empty());
    let flipped = rules::fill(rules::RESULT_FLIPPED, &["n1", "verified", "falsified"]);
    assert_eq!(notes("falsified"), [flipped]);
    add_one(
        &mut session,
        json!({"op": "revise", "node": "fails", "text": "fails after the fix"}),
    );
    let fresh = try_one(&mut session, result("fails", "verified")).unwrap();
    assert!(fresh.notes.is_empty());
}

#[test]
fn a_premise_a_cause_depends_on_must_be_proven() {
    let mut session = suspects(
        1,
        json!([
            statement("premise", json!([]), json!([])),
            {"op": "node", "key": "deeper", "kind": "hypothesis", "text": "needs it", "depends_on": ["premise"]},
            statement("split", json!(["deeper"]), json!(["A1"])),
            result("split", "verified")
        ]),
    );
    assert_eq!(statuses(&session), [RuledOut, Standing]);
    assert_eq!(next(&session).checks, ["n1"]);
    add_one(&mut session, result("premise", "verified"));
    assert_eq!(statuses(&session), [RuledOut, Supported]);
}

#[test]
fn a_chain_of_parts_is_searched_from_the_middle() {
    let mut session = suspects(
        4,
        json!([
            statement("first", json!(["B1", "C1", "D1"]), json!(["A1"])),
            statement("second", json!(["C1", "D1"]), json!(["A1", "B1"])),
            statement("third", json!(["D1"]), json!(["A1", "B1", "C1"]))
        ]),
    );
    assert_eq!(next(&session).checks, ["n2"]);
    add_one(&mut session, result("second", "falsified"));
    assert_eq!(statuses(&session)[2..], [RuledOut, RuledOut]);
    assert_eq!(next(&session).checks, ["n1"]);
    add_one(&mut session, result("first", "verified"));
    assert_eq!(statuses(&session)[..2], [RuledOut, Supported]);
}

#[test]
fn two_faults_at_once_are_found_after_every_single_one_is_ruled_out() {
    let mut session = suspects(
        3,
        json!([
            statement("z-is-6", json!(["A1", "B1", "C1"]), json!([])),
            statement("g-is-12", json!(["A1", "B1"]), json!(["C1"])),
            statement("x-is-6", json!(["A1", "C1"]), json!(["B1"])),
            statement("y-is-6", json!(["A1", "B1"]), json!(["C1"]))
        ]),
    );
    for (check, node) in [("n2", "g-is-12"), ("n3", "x-is-6")] {
        assert_eq!(next(&session).checks, [check]);
        add_one(&mut session, result(node, "verified"));
    }
    assert_eq!(statuses(&session), [Supported, RuledOut, RuledOut]);
    add_one(&mut session, result("y-is-6", "falsified"));
    assert!(progress(&session).ruled_out);
    add(
        &mut session,
        json!([
            {"op": "node", "key": "with-adder", "kind": "hypothesis", "text": "second multiplier and second adder"},
            {"op": "node", "key": "with-third", "kind": "hypothesis", "text": "second and third multiplier"},
            {"op": "link", "from": "y-is-6", "to": "with-adder", "relation": "contradicts"},
            {"op": "link", "from": "y-is-6", "to": "with-third", "relation": "contradicts"},
            {"op": "link", "from": "z-is-6", "to": "with-adder", "relation": "supports"},
            {"op": "link", "from": "z-is-6", "to": "with-third", "relation": "contradicts"}
        ]),
    )
    .unwrap();
    assert_eq!(statuses(&session)[3..], [Standing, Standing]);
    let run = next(&session);
    assert_eq!(
        (run.step, run.checks),
        (RunStep::Separate, vec!["n1".into()])
    );
    add_one(&mut session, result("z-is-6", "verified"));
    assert_eq!(statuses(&session)[3..], [Supported, RuledOut]);
}

fn expected_uncertainty(yes: usize, no: usize, causes: usize) -> f64 {
    let silent = causes - yes - no;
    [yes, no]
        .map(|agreeing| {
            let mut weights = vec![1.0; agreeing];
            weights.extend(vec![0.5; silent]);
            let total: f64 = weights.iter().sum();
            let left: f64 = weights
                .iter()
                .map(|weight| -(weight / total) * (weight / total).log2())
                .sum();
            left * total / causes as f64
        })
        .iter()
        .sum()
}

#[test]
fn the_next_check_leaves_the_least_uncertainty() {
    let causes: Vec<String> = (1..=6).map(|index| format!("n{index}")).collect();
    let splits: Vec<(usize, usize)> = (1..6)
        .flat_map(|yes| (1..=6 - yes).map(move |no| (yes, no)))
        .collect();
    for (first, second) in splits
        .iter()
        .flat_map(|a| splits.iter().map(move |b| (*a, *b)))
    {
        let mut items: Vec<Value> = causes
            .iter()
            .map(|id| json!({"op": "node", "kind": "hypothesis", "text": id}))
            .collect();
        for (key, (yes, no)) in [("first", first), ("second", second)] {
            items.push(statement(
                key,
                json!(causes[..yes]),
                json!(causes[yes..yes + no]),
            ));
        }
        let mut session = open(json!({"problem": "p", "kind": "debug"}));
        add(&mut session, Value::Array(items)).unwrap();
        let cost = |(yes, no)| expected_uncertainty(yes, no, causes.len());
        let wanted = if cost(second) < cost(first) - 1e-9 {
            "n8"
        } else {
            "n7"
        };
        assert_eq!(next(&session).checks, [wanted], "{first:?} {second:?}");
    }
}

#[test]
fn a_decision_keeps_no_table_of_causes() {
    let mut session = decision();
    add(&mut session, settled()).unwrap();
    let state = progress(&session);
    assert!(state.table.causes.is_empty() && state.table.rows.is_empty());
    assert_eq!(state.run, None);
}
