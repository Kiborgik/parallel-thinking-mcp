use parallel_thinking::input::View;
use parallel_thinking::model::{
    AssumptionState, Basis, CauseStatus, Fit, Kind, LinkKind, Outcome, Subject, wire,
};
use parallel_thinking::rules;
use parallel_thinking::service::{Answer, Limits, Service};
use parallel_thinking::{engine, render};
use serde_json::{Value, json};
use std::time::Instant;

const MARKER: &str = "zq-distinct-fixture-text-that-must-not-come-back";
const REASON: &str = "zq-score-reason-marker";
const OLD_TEXT: &str = "zq-old-revision-marker";
const CONTINUATION: &str = "zq-continuation-marker";
const LONG_TAIL: &str = "zq-long-problem-tail";
const OPEN_TEXT: &str = "zq-open-marker";
const FIRST_LINE: &str = "zq-first-line-marker";
const RECORD_TEXT: &str = "zq-record-marker";
const BRANCH_LABEL: &str = "zq-branch-label-marker";

fn start(service: &Service, input: Value) -> String {
    service
        .start(serde_json::from_value(input).expect("fixture parses"), None)
        .session
        .expect("session opens")
}

fn add(service: &Service, id: &str, items: Value) -> Answer {
    service.add(id, serde_json::from_value(items).expect("fixture parses"))
}

fn add_node(service: &Service, id: &str, kind: &str, text: &str) -> Answer {
    let node = json!([{"op": "node", "kind": kind, "text": text}]);
    add(service, id, node)
}

fn view(service: &Service, id: &str, view: View) -> String {
    service.show(Some(id), view, None).text
}

fn says(answer: &Answer, template: &str, args: &[&str]) -> bool {
    answer.text.contains(&rules::fill(template, args))
}

fn assert_within_budget(answer: &Answer) {
    let size = answer.text.len();
    assert!(size <= rules::WRITE_REPLY_BUDGET, "{size}");
}

fn three_branch_decision(service: &Service) -> String {
    start(
        service,
        json!({
            "problem": "pick a transport",
            "kind": "decision",
            "criteria": ["latency", "ops", "safety"],
            "alternatives": [
                {"label": "http", "hypothesis": "shared"},
                {"label": "stdio", "hypothesis": "simple"},
                {"label": "socket", "hypothesis": "fast"}
            ]
        }),
    )
}

fn add_three(service: &Service, id: &str) -> Answer {
    let items =
        json!(["A", "B", "C"]
        .iter()
        .map(|branch| json!({"op": "node", "branch": branch, "kind": "evidence", "text": MARKER}))
        .collect::<Vec<_>>());
    add(service, id, items)
}

#[test]
fn write_replies_stay_within_the_byte_budget() {
    let service = Service::new(Limits::default());
    let id = three_branch_decision(&service);
    assert_within_budget(&add_three(&service, &id));
}

#[test]
fn write_replies_never_echo_thought_text() {
    let service = Service::new(Limits::default());
    let id = three_branch_decision(&service);
    let answer = add_three(&service, &id);
    assert!(!answer.text.contains(MARKER));
    assert_eq!(answer.created, ["A1", "B1", "C1"]);
}

#[test]
fn a_worst_case_write_reply_stays_within_the_byte_budget() {
    let service = Service::new(Limits::default());
    let id = three_branch_decision(&service);
    let mut items =
        vec![json!({"op": "node", "key": "base", "kind": "assumption", "text": "base"})];
    items.extend(
        (0..20).map(
            |_| json!({"op": "node", "kind": "note", "text": "rests", "depends_on": ["base"]}),
        ),
    );
    add(&service, &id, Value::Array(items));
    let falsify = json!([{"op": "check", "node": "base", "result": "falsified", "ref": "log:1", "basis": "ran"}]);
    assert_within_budget(&add(&service, &id, falsify));
}

#[test]
fn compare_names_the_open_assumptions_and_what_they_say() {
    let service = Service::new(Limits::default());
    let id = three_branch_decision(&service);
    add_node(&service, &id, "assumption", OPEN_TEXT);
    let compare = service.compare(&id).text;
    assert!(compare.contains("n1") && compare.contains(OPEN_TEXT));
}

#[test]
fn created_ids_follow_item_order() {
    let service = Service::new(Limits::default());
    let id = three_branch_decision(&service);
    let answer = add(
        &service,
        &id,
        json!([
            {"op": "node", "branch": "A", "kind": "note", "text": "a"},
            {"op": "node", "kind": "note", "text": "t"},
            {"op": "node", "branch": "A", "kind": "note", "text": "b"}
        ]),
    );
    let at = |wanted: &str| answer.text.find(wanted).expect("id is listed");
    assert!(at("A1") < at("n1") && at("n1") < at("A2"));
}

#[test]
fn a_count_of_zero_critical_assumptions_is_left_out() {
    let service = Service::new(Limits::default());
    let id = start(&service, json!({"problem": "p", "kind": "verify"}));
    let answer = add(
        &service,
        &id,
        json!([{"op": "node", "kind": "assumption", "text": "x"}]),
    );
    assert!(says(&answer, rules::UNVERIFIED, &["1"]));
    assert!(!says(&answer, rules::UNVERIFIED_CRITICAL, &["1", "0"]));
}

#[test]
fn node_counts_read_as_counts() {
    let service = Service::new(Limits::default());
    let id = three_branch_decision(&service);
    let counted = format!("{} {} 0", rules::label::TRUNK, rules::label::NODES);
    assert!(view(&service, &id, View::Brief).contains(&counted));
}

#[test]
fn the_grid_counts_referenced_nodes_per_branch() {
    let service = Service::new(Limits::default());
    let id = three_branch_decision(&service);
    add(
        &service,
        &id,
        json!([
            {"op": "node", "branch": "A", "kind": "evidence", "text": "measured", "refs": ["bench"], "basis": "ran", "subject": "proposal"},
            {"op": "node", "branch": "A", "kind": "evidence", "text": "worked out", "depends_on": ["A1"], "basis": "derived"},
            {"op": "node", "branch": "B", "kind": "evidence", "text": "looked", "refs": ["a.rs:3"], "basis": "read"}
        ]),
    );
    let row = format!(
        "| {} | 1/0/1 | 0/1/0 | 0/0/0 |",
        rules::label::REFS_BY_BASIS
    );
    assert!(service.compare(&id).text.contains(&row));
}

#[test]
fn the_record_names_the_claims_nothing_ran() {
    let service = Service::new(Limits::default());
    let record = concluded_verify(
        &service,
        json!([
            {"op": "node", "kind": "evidence", "text": "ran it", "refs": ["cargo test"], "basis": "ran"},
            {"op": "node", "kind": "evidence", "text": "read it", "refs": ["a.rs:3"], "basis": "read"}
        ]),
    );
    let line = record_line(&record, rules::label::NOT_RUN).expect("not-run line");
    assert!(line.contains("n2") && !line.contains("n1"));
}

fn concluded_verify(service: &Service, items: Value) -> String {
    let id = start(service, json!({"problem": "p", "kind": "verify"}));
    add(service, &id, items);
    close(service, &id, json!({}))
}

fn record_line<'a>(record: &'a str, label: &str) -> Option<&'a str> {
    record
        .lines()
        .find(|line| line.starts_with(&format!("{label}: ")))
}

#[test]
fn the_record_names_unreferenced_evidence_as_not_run_with_its_text() {
    let service = Service::new(Limits::default());
    let record = concluded_verify(
        &service,
        json!([{"op": "node", "kind": "evidence", "text": MARKER}]),
    );
    let line = record_line(&record, rules::label::NOT_RUN).expect("not-run line");
    assert!(line.contains("n1") && line.contains(MARKER));
}

#[test]
fn the_record_lists_the_rivals_ruled_out() {
    let service = Service::new(Limits::default());
    let record = concluded_verify(
        &service,
        json!([{"op": "node", "kind": "rival", "text": MARKER, "refs": ["log:1"], "basis": "read",
            "claim_type":"fact", "prediction":OLD_TEXT, "observation":CONTINUATION}]),
    );
    let line = record_line(&record, rules::label::RIVALS).expect("rivals line");
    assert!(line.contains("n1"));
    let detail = record.lines().find(|line| line.contains(MARKER)).unwrap();
    for proof in ["n1", OLD_TEXT, CONTINUATION, "log:1"] {
        assert!(detail.contains(proof));
    }
}

#[test]
fn falsified_premise_reopens_exclusion() {
    for (last, excluded) in [("falsified", false), ("verified", true), ("revise", false)] {
        let service = Service::new(Limits::default());
        let id = start(&service, json!({"problem":"p","kind":"verify"}));
        let check = |result: &str| json!({"op":"check","node":"n1","basis":"ran","ref":"log:1","result":result});
        let mut items = vec![
            json!({"op":"assumption","text":OLD_TEXT,"check":"test"}),
            check("verified"),
            json!({"op":"rival","text":MARKER,"prediction":"a","observation":"b",
                "claim_type":"fact","basis":"derived","refs":["log:1"],"depends_on":["n1"]}),
            check("falsified"),
        ];
        if last != "falsified" {
            items.push(check("verified"));
        }
        if last == "revise" {
            items.push(json!({"op":"revise","node":"n1","text":CONTINUATION}));
        }
        assert_eq!(add(&service, &id, Value::Array(items)).refused, None);
        let record = close(&service, &id, json!({}));
        assert_eq!(
            record_line(&record, rules::label::RIVALS).is_some_and(|line| line.contains("n2")),
            excluded
        );
        assert_eq!(
            record_line(&record, rules::VIABLE_RIVALS).is_some_and(|line| line.contains("n2")),
            !excluded
        );
        assert!(record.contains("n1"));
    }
}

fn close(service: &Service, id: &str, mut input: Value) -> String {
    input["session"] = json!(id);
    input["summary"] = json!(RECORD_TEXT);
    let answer = service.conclude(id, serde_json::from_value(input).unwrap());
    assert_eq!(answer.refused, None);
    view(service, id, View::Full)
}

fn close_open(service: &Service, id: &str) -> String {
    let input = json!({"inconclusive":true,"check_items":[OPEN_TEXT]});
    close(service, id, input)
}

#[test]
fn outcome_matches_remaining_evidence() {
    for kind in Kind::ALL {
        let service = Service::new(Limits::default());
        let id = start(
            &service,
            json!({"problem":"p","kind":kind,"alternatives":[
                {"label":"first","hypothesis":"a"},{"label":"second","hypothesis":"b"}
            ]}),
        );
        let record = close_open(&service, &id);
        let gaps = record_line(&record, rules::GAPS).expect("gaps");
        for rendered in [
            &record,
            &view(&service, &id, View::Brief),
            &view(&service, &id, View::Full),
            &view(&service, &id, View::Markdown),
            &service.show(Some(&id), View::Branch, Some("A")).text,
        ] {
            let at = |needle: &str| rendered.find(needle).unwrap();
            assert!(at(&wire(&Outcome::Inconclusive)) < at(RECORD_TEXT));
            assert!(at(gaps) < at(RECORD_TEXT));
        }
    }
}

#[test]
fn archived_views_include_qualified_results_and_their_own_evidence() {
    let now = Instant::now();
    let (mut session, _) = engine::start(
        String::new(),
        serde_json::from_value(json!({"problem":"p","kind":"verify"})).unwrap(),
        None,
        rules::MAX_NODES,
        now,
    )
    .unwrap();
    engine::apply(&mut session,serde_json::from_value(json!([{"op":"node","kind":"rival","text":MARKER,
        "claim_type":"behavior","prediction":OLD_TEXT,"observation":CONTINUATION,"refs":[REASON],"basis":"ran"}])).unwrap(),rules::MAX_NODES,now).unwrap();
    engine::conclude(
        &mut session,
        serde_json::from_value(json!({"session":"archive","summary":RECORD_TEXT})).unwrap(),
        rules::MAX_NODES,
        now,
    )
    .unwrap();
    for markdown in [false, true] {
        let rendered = render::archived(&session, markdown);
        assert!(
            rendered.find(&wire(&Outcome::Resolved)).unwrap() < rendered.find(RECORD_TEXT).unwrap()
        );
        for proof in [MARKER, OLD_TEXT, CONTINUATION, REASON] {
            assert!(rendered.contains(proof));
        }
    }
}

#[test]
fn node_and_revision_lines_show_how_refs_were_established() {
    let service = Service::new(Limits::default());
    let id = start(&service, json!({"problem": "p", "kind": "verify"}));
    add(
        &service,
        &id,
        json!([
            {"op": "node", "kind": "evidence", "text": "seen", "refs": ["a.rs:3"], "basis": "read"},
            {"op": "revise", "node": "n1", "refs": ["cargo test"], "basis": "ran"}
        ]),
    );
    let full = view(&service, &id, View::Full);
    for (basis, reference) in [(Basis::Ran, "cargo test"), (Basis::Read, "a.rs:3")] {
        let shown = format!("{} ({}): {reference}", rules::label::REFS, wire(&basis));
        assert!(full.contains(&shown));
    }
}

#[test]
fn the_markdown_grid_ends_before_the_next_line() {
    let service = Service::new(Limits::default());
    let id = three_branch_decision(&service);
    add(
        &service,
        &id,
        json!([{"op": "score", "criterion": "c1", "branch": "A", "rating": "weak", "reason": REASON}]),
    );
    let markdown = view(&service, &id, View::Markdown);
    let lines: Vec<&str> = markdown.lines().collect();
    let last = lines
        .iter()
        .rposition(|line| line.starts_with('|'))
        .expect("the grid is drawn");
    assert_eq!(lines.get(last + 1).copied(), Some(""));
}

#[test]
fn an_export_draws_the_grid_section_only_with_a_grid() {
    let service = Service::new(Limits::default());
    let heading = format!("## {}", rules::label::GRID);
    let findings = start(&service, json!({"problem": "p", "kind": "findings"}));
    assert!(!view(&service, &findings, View::Markdown).contains(&heading));
    let decision = three_branch_decision(&service);
    assert!(view(&service, &decision, View::Markdown).contains(&heading));
}

#[test]
fn the_markdown_problem_appears_once() {
    let service = Service::new(Limits::default());
    let problem = format!("{FIRST_LINE}\nsecond line");
    let id = start(&service, json!({"problem": problem, "kind": "verify"}));
    let markdown = view(&service, &id, View::Markdown);
    assert_eq!(markdown.matches(FIRST_LINE).count(), 1);
}

#[test]
fn a_concluded_brief_carries_its_summary() {
    let service = Service::new(Limits::default());
    let id = start(&service, json!({"problem": "p", "kind": "verify"}));
    let verdict = serde_json::from_value(json!({"session": id, "summary": RECORD_TEXT}))
        .expect("verdict parses");
    service.conclude(&id, verdict);
    assert!(view(&service, &id, View::Brief).contains(RECORD_TEXT));
    let brief = view(&service, &id, View::Brief);
    assert!(brief.find(&wire(&Outcome::Provisional)).unwrap() < brief.find(RECORD_TEXT).unwrap());
}

#[test]
fn score_lines_follow_the_grid_after_a_rescore() {
    let service = Service::new(Limits::default());
    let id = three_branch_decision(&service);
    let score = |criterion: &str, rating: &str| json!({"op": "score", "criterion": criterion, "branch": "A", "rating": rating, "reason": "r"});
    add(
        &service,
        &id,
        json!([
            score("c2", "weak"),
            score("c1", "weak"),
            score("c1", "strong")
        ]),
    );
    let full = view(&service, &id, View::Full);
    let at = |cell: &str| full.find(cell).expect("cell is listed");
    assert!(at("c1/A") < at("c2/A"));
}

#[test]
fn a_merge_verdict_names_its_branches() {
    let service = Service::new(Limits::default());
    let id = start(
        &service,
        json!({
            "problem": "p", "kind": "decision", "criteria": ["cost"],
            "alternatives": [{"label": BRANCH_LABEL, "hypothesis": "h"}, {"label": "other", "hypothesis": "h"}]
        }),
    );
    add(
        &service,
        &id,
        json!([
            {"op": "node", "branch": "A", "kind": "note", "text": "a"},
            {"op": "node", "branch": "B", "kind": "note", "text": "b"},
            {"op": "score", "criterion": "c1", "branch": "A", "rating": "weak", "reason": "r"},
            {"op": "score", "criterion": "c1", "branch": "B", "rating": "weak", "reason": "r"},
            {"op": "versus", "criterion": "c1", "branch": "A", "over": "B", "even": true, "reason": "r"}
        ]),
    );
    let verdict = serde_json::from_value(json!({
        "session": id, "summary": "both", "verdict": "merge",
        "parts": [{"branch": "A", "part": "x"}, {"branch": "B", "part": "y"}],
        "reasons": [{"criterion": "c1", "reason": "tie"}]
    }))
    .expect("verdict parses");
    assert!(service.conclude(&id, verdict).text.contains(BRANCH_LABEL));
}

#[test]
fn finding_fields_and_provenance_appear_once_per_detailed_view() {
    let service = Service::new(Limits::default());
    let id = start(&service, json!({"problem":"check","kind":"findings"}));
    let reply = add(
        &service,
        &id,
        json!([
            {"op":"node","kind":"row","text":MARKER,"row":{"ruling":"keep","cause":REASON},
                "refs":[FIRST_LINE],"basis":"read"},
            {"op":"node","kind":"row","text":OPEN_TEXT,"row":{"ruling":"reject","cause":LONG_TAIL}}
        ]),
    );
    assert_eq!(reply.refused, None);
    let input = serde_json::from_value(json!({"session":id,"summary":"done"})).unwrap();
    assert_eq!(service.conclude(&id, input).refused, None);
    for text in [
        view(&service, &id, View::Full),
        view(&service, &id, View::Markdown),
    ] {
        for field in [MARKER, REASON, FIRST_LINE, OPEN_TEXT, LONG_TAIL] {
            assert_eq!(text.matches(field).count(), 1);
        }
    }
}

#[test]
fn records_carry_rows_walks_and_hypotheses() {
    let row = json!({"cause": "c", "red": "r", "measures": "m", "interfaces": "i", "lane": "l", "order": "o"});
    let cases = [
        (
            json!({"problem": "p", "kind": "findings"}),
            json!([{"op": "node", "kind": "row", "text": RECORD_TEXT, "row": row}]),
        ),
        (
            json!({"problem": "p", "kind": "review", "lenses": ["spec"]}),
            json!([{"op": "walk", "lens": "l1", "note": RECORD_TEXT}]),
        ),
        (
            json!({"problem": "p", "kind": "debug"}),
            json!([
                {"op": "node", "key": "fixed", "kind": "assumption", "text": "a", "check": "c"},
                {"op": "node", "kind": "hypothesis", "text": RECORD_TEXT, "depends_on": ["fixed"]}
            ]),
        ),
    ];
    for (opening, items) in cases {
        let service = Service::new(Limits::default());
        let mut input = json!({"summary":"done"});
        if opening["kind"] == wire(&Kind::Debug) {
            input["causes"] = json!(["n2"]);
        }
        let id = start(&service, opening);
        assert_eq!(add(&service, &id, items).refused, None);
        input["session"] = json!(id);
        let causes = input["causes"].is_array();
        let verdict = service.conclude(&id, serde_json::from_value(input).expect("verdict parses"));
        assert_eq!(verdict.refused, None);
        assert!(record_line(&verdict.text, rules::OUTCOME_LABEL).is_some());
        assert!(record_line(&verdict.text, rules::GAPS).is_some());
        assert_eq!(
            record_line(&verdict.text, rules::label::CAUSE).is_some(),
            causes
        );
        assert!(view(&service, &id, View::Full).contains(RECORD_TEXT));
    }
}

#[test]
fn the_full_view_shows_reasons_history_and_links() {
    let service = Service::new(Limits::default());
    let id = three_branch_decision(&service);
    add(
        &service,
        &id,
        json!([
            {"op": "node", "branch": "A", "kind": "evidence", "text": OLD_TEXT},
            {"op": "node", "branch": "B", "kind": "evidence", "text": "fast"},
            {"op": "score", "criterion": "c1", "branch": "A", "rating": "weak", "reason": REASON},
            {"op": "revise", "node": "A1", "text": "new text"},
            {"op": "link", "from": "B1", "to": "A1", "relation": "contradicts"}
        ]),
    );
    let full = view(&service, &id, View::Full);
    assert!(full.contains(REASON));
    assert!(full.contains(OLD_TEXT));
    let relation = wire(&LinkKind::Contradicts);
    assert!(
        full.lines()
            .any(|line| line.contains("B1") && line.contains("A1") && line.contains(&relation))
    );
}

#[test]
fn the_markdown_view_opens_with_a_heading() {
    let service = Service::new(Limits::default());
    let id = three_branch_decision(&service);
    assert!(view(&service, &id, View::Markdown).starts_with("# "));
}

#[test]
fn revision_history_shows_the_state_the_old_claim_had() {
    let service = Service::new(Limits::default());
    let id = three_branch_decision(&service);
    add(
        &service,
        &id,
        json!([
            {"op": "node", "key": "warm", "kind": "assumption", "text": OLD_TEXT},
            {"op": "check", "node": "warm", "result": "verified", "ref": "log:1", "basis": "ran"},
            {"op": "revise", "node": "warm", "text": "cache is warm after deploy"}
        ]),
    );
    let verified = wire(&AssumptionState::Verified);
    let full = view(&service, &id, View::Full);
    assert!(
        full.lines()
            .any(|line| line.contains(OLD_TEXT) && line.contains(&verified))
    );
}

#[test]
fn a_large_add_reply_stays_within_the_byte_budget() {
    let service = Service::new(Limits::default());
    let id = three_branch_decision(&service);
    let items: Vec<Value> = (0..40)
        .map(|index| json!({"op": "node", "branch": "A", "kind": "note", "text": format!("p{index}")}))
        .collect();
    assert_within_budget(&add(&service, &id, Value::Array(items)));
}

#[test]
fn multi_line_text_stays_on_its_node_line() {
    let service = Service::new(Limits::default());
    let id = three_branch_decision(&service);
    let text = format!("first line\n{CONTINUATION}");
    add_node(&service, &id, "note", &text);
    let full = view(&service, &id, View::Full);
    assert!(
        full.lines()
            .any(|line| line.contains(CONTINUATION) && line.contains("n1"))
    );
}

#[test]
fn an_interleaved_batch_reply_stays_within_the_byte_budget() {
    let service = Service::new(Limits::default());
    let id = three_branch_decision(&service);
    let items: Vec<Value> = ["A", "B", "C"]
        .iter()
        .cycle()
        .take(120)
        .map(|branch| json!({"op": "node", "branch": branch, "kind": "note", "text": "p"}))
        .collect();
    assert_within_budget(&add(&service, &id, Value::Array(items)));
}

#[test]
fn a_combined_worst_case_write_reply_stays_within_the_byte_budget() {
    let service = Service::new(Limits::default());
    let id = three_branch_decision(&service);
    let mut items = vec![
        json!({"op": "node", "key": "base", "kind": "assumption", "text": "base", "critical": true}),
    ];
    items.extend(["A", "B", "C"].iter().cycle().take(30).map(|branch| {
        json!({"op": "node", "branch": branch, "kind": "note", "text": "rests",
               "depends_on": ["base"], "after": "base"})
    }));
    items.push(json!({"op": "check", "node": "base", "result": "falsified", "ref": "log:1", "basis": "ran"}));
    let answer = add(&service, &id, Value::Array(items));
    assert_within_budget(&answer);
    let first_note = rules::fill(rules::ORDER_NOTE, &["A2", "A1", "n1"]);
    assert!(answer.text.contains(&first_note));
}

#[test]
fn every_created_id_can_be_read_from_the_reply() {
    let service = Service::new(Limits::default());
    let alternatives: Vec<Value> = ["w", "x", "y", "z"]
        .iter()
        .map(|label| json!({"label": label, "hypothesis": "h"}))
        .collect();
    let id = start(
        &service,
        json!({"problem": "p", "kind": "decision", "alternatives": alternatives}),
    );
    let items: Vec<Value> = ["A", "A", "B", "B", "C", "C", "C", "D", "D"]
        .iter()
        .map(|branch| json!({"op": "node", "branch": branch, "kind": "note", "text": "n"}))
        .collect();
    let answer = add(&service, &id, Value::Array(items));
    for last in ["A2", "B2", "C3", "D2"] {
        assert!(answer.text.contains(last), "{last}");
    }
}

#[test]
fn the_branch_view_shows_links_touching_the_branch() {
    let service = Service::new(Limits::default());
    let id = three_branch_decision(&service);
    add(
        &service,
        &id,
        json!([
            {"op": "node", "branch": "A", "kind": "note", "text": "a"},
            {"op": "node", "branch": "B", "kind": "note", "text": "b"},
            {"op": "link", "from": "B1", "to": "A1", "relation": "contradicts"}
        ]),
    );
    let branch = service.show(Some(&id), View::Branch, Some("A")).text;
    assert!(branch.contains("B1"));
}

const BRANCH_IDS: [&str; 4] = ["A", "B", "C", "D"];
const CROWDED_CRITERIA: usize = 8;
const CROWDED_LENSES: usize = 4;
const CROWDED_REQUIREMENTS: usize = 2;

fn names(count: usize, text: &str) -> Vec<String> {
    (0..count).map(|index| format!("{index}{text}")).collect()
}

fn crowded_decision(service: &Service, text: &str) -> String {
    let alternatives: Vec<Value> = names(BRANCH_IDS.len(), text)
        .into_iter()
        .map(|label| json!({"label": label, "hypothesis": text}))
        .collect();
    let id = start(
        service,
        json!({
            "problem": text, "kind": "decision", "alternatives": alternatives,
            "criteria": names(CROWDED_CRITERIA, text), "lenses": names(CROWDED_LENSES, text),
            "requirements": names(CROWDED_REQUIREMENTS, text)
        }),
    );
    let mut items: Vec<Value> = BRANCH_IDS
        .iter()
        .flat_map(|branch| {
            [
                json!({"op": "node", "branch": branch, "kind": "evidence", "text": text, "refs": [text], "basis": "ran", "subject": "proposal"}),
                json!({"op": "confidence", "branch": branch, "confidence": 0.55}),
            ]
        })
        .collect();
    items.extend((0..6).map(|_| {
        json!({"op": "node", "kind": "assumption", "text": text, "critical": true, "check": text, "depends_on": ["A1"]})
    }));
    items.extend(BRANCH_IDS.iter().enumerate().flat_map(|(index, from)| {
        [1, 2].map(|step| {
            let to = BRANCH_IDS[(index + step) % BRANCH_IDS.len()];
            json!({"op": "link", "from": format!("{from}1"), "to": format!("{to}1"), "relation": "contradicts"})
        })
    }));
    items.extend((1..=CROWDED_CRITERIA).flat_map(|criterion| {
        BRANCH_IDS.map(|branch| {
            json!({"op": "score", "criterion": format!("c{criterion}"), "branch": branch, "rating": "strong", "reason": text})
        })
    }));
    items.extend((1..=CROWDED_REQUIREMENTS).flat_map(|requirement| {
        BRANCH_IDS.map(|branch| {
            json!({"op": "assess", "requirement": format!("r{requirement}"), "branch": branch, "fit": "met", "reason": text, "refs": [text], "basis": "read"})
        })
    }));
    assert_eq!(add(service, &id, Value::Array(items)).refused, None);
    id
}

#[test]
fn compare_stays_within_its_budget() {
    let service = Service::new(Limits::default());
    let id = crowded_decision(&service, &"x".repeat(40));
    let size = service.compare(&id).text.len();
    let budget = rules::COMPARE_BUDGET_BASE
        + rules::COMPARE_BUDGET_PER_CRITERION * (CROWDED_CRITERIA + CROWDED_REQUIREMENTS);
    assert!(size <= budget, "{size} > {budget}");
}

#[test]
fn incomplete_findings_brief_groups_gaps_and_keeps_row_ids() {
    let service = Service::new(Limits::default());
    let id = start(&service, json!({"problem":"p","kind":"findings"}));
    let reply = add(
        &service,
        &id,
        Value::Array((0..6).map(|_| json!({"op":"row","text":"x"})).collect()),
    );
    assert_eq!(reply.refused, None);
    let record = close(
        &service,
        &id,
        json!({"inconclusive":true,"check_items":["source"]}),
    );
    let brief = view(&service, &id, View::Brief);
    assert!(brief.len() <= rules::BRIEF_BUDGET_BASE, "{}", brief.len());
    for id in reply.created {
        assert!(brief.contains(&id));
        assert!(record.contains(&id));
    }
}

#[test]
fn the_brief_view_stays_within_its_budget() {
    let service = Service::new(Limits::default());
    let id = crowded_decision(&service, "x");
    let size = view(&service, &id, View::Brief).len();
    let budget = rules::BRIEF_BUDGET_BASE
        + rules::BRIEF_BUDGET_PER_BRANCH * BRANCH_IDS.len()
        + rules::BRIEF_BUDGET_PER_NAME * (CROWDED_CRITERIA + CROWDED_LENSES + CROWDED_REQUIREMENTS);
    assert!(size <= budget, "{size} > {budget}");
}

#[test]
fn promoted_rival_and_targeted_explanation_retain_evidence() {
    let service = Service::new(Limits::default());
    let id = start(&service, json!({"problem":"p","kind":"verify"}));
    let result = add(
        &service,
        &id,
        json!([
            {"op":"rival","text":OLD_TEXT,"prediction":"a","observation":"b","claim_type":"fact","refs":[REASON],"basis":"read"},
            {"op":"promote","target_kind":"decision"},
            {"op":"branch","label":"first","hypothesis":"a"},
            {"op":"branch","label":"second","hypothesis":"b","from":"n1"},
            {"op":"note","branch":"A","over":"second","text":CONTINUATION,"basis":"read","refs":["source"]}
        ]),
    );
    assert_eq!(result.refused, None);
    let record = close_open(&service, &id);
    for rendered in [
        &record,
        &view(&service, &id, View::Brief),
        &view(&service, &id, View::Full),
    ] {
        for label in [rules::label::RIVALS, rules::VIABLE_RIVALS] {
            assert!(record_line(rendered, label).is_none());
        }
    }
    let promoted = record.lines().find(|line| line.contains(OLD_TEXT)).unwrap();
    assert!(promoted.contains("n1") && promoted.contains(REASON));
    let developed = record_line(&record, rules::DEVELOPED_RIVALS).unwrap();
    assert!(developed.contains("n1") && developed.contains("B"));
    let branch = service.show(Some(&id), View::Branch, Some("A")).text;
    let explanation = branch
        .lines()
        .find(|line| line.contains(CONTINUATION))
        .unwrap();
    assert!(explanation.contains("B"));
}

#[test]
fn concluded_brief_groups_open_pairs_and_keeps_record_detail() {
    let service = Service::new(Limits::default());
    let criteria = names(5, "speed");
    let alternatives: Vec<_> = names(4, "option")
        .into_iter()
        .map(|label| json!({"label":label,"hypothesis":"h"}))
        .collect();
    let id = start(
        &service,
        json!({"problem":"p","kind":"decision","criteria":criteria,"alternatives":alternatives}),
    );
    let mut items: Vec<_> = BRANCH_IDS
        .iter()
        .map(|branch| json!({"op":"note","branch":branch,"text":"n"}))
        .collect();
    for criterion in 1..=criteria.len() {
        for branch in BRANCH_IDS {
            items.push(json!({"op":"score","branch":branch,"criterion":format!("c{criterion}"),"rating":"mixed","reason":"r"}));
        }
    }
    assert_eq!(add(&service, &id, Value::Array(items)).refused, None);
    let record = close_open(&service, &id);
    let brief = view(&service, &id, View::Brief);
    let budget = rules::BRIEF_BUDGET_BASE
        + BRANCH_IDS.len() * rules::BRIEF_BUDGET_PER_BRANCH
        + criteria.len() * rules::BRIEF_BUDGET_PER_NAME;
    assert!(brief.len() <= budget, "{} > {budget}", brief.len());
    assert!(brief.find(&wire(&Outcome::Inconclusive)).unwrap() < brief.find(RECORD_TEXT).unwrap());
    let compact = record_line(&brief, rules::GAPS).unwrap();
    for marker in ["30", "c1", "c5", "A", "D"] {
        assert!(compact.contains(marker));
    }
    let ties = record_line(&record, rules::label::TIES).unwrap();
    assert_eq!(ties.split(rules::LIST_SEPARATOR).count(), 30);
    for view_kind in [View::Full, View::Markdown] {
        let detailed = view(&service, &id, view_kind);
        assert!(detailed.contains(ties));
        assert!(detailed.contains(OPEN_TEXT));
    }
}

#[test]
fn live_stats_show_challenge_dispositions() {
    let service = Service::new(Limits::default());
    let score = |branch: &str, rating: &str| json!({"op":"score","criterion":"c1","branch":branch,"rating":rating,"reason":"r"});
    let code = rules::NudgeCode::RunTheLeader;
    for index in 0..3 {
        let id = three_branch_decision(&service);
        assert_eq!(
            add(
                &service,
                &id,
                json!([score("A", "mixed"), score("B", "weak"), score("C", "weak")])
            )
            .refused,
            None
        );
        assert_eq!(service.compare(&id).nudge, Some(code));
        if index == 0 {
            assert_eq!(
                add(&service, &id, json!([score("B", "strong")])).refused,
                None
            );
        }
    }
    let stats = service.stats().text;
    let questions = record_line(&stats, rules::label::QUESTIONS).unwrap();
    let row = questions
        .split(rules::LIST_SEPARATOR)
        .find(|part| part.contains(&wire(&code)))
        .unwrap();
    let counts: Vec<_> = row
        .split(|c: char| !c.is_ascii_digit())
        .filter_map(|number| number.parse::<usize>().ok())
        .collect();
    assert_eq!(counts, [3, 0, 1, 2]);
}

#[test]
fn full_view_node_lines_stay_within_their_budget() {
    let service = Service::new(Limits::default());
    let id = crowded_decision(&service, "x");
    let full = view(&service, &id, View::Full);
    let node_ids: Vec<String> = BRANCH_IDS
        .iter()
        .map(|branch| format!("{branch}1 "))
        .chain((1..=6).map(|index| format!("n{index} ")))
        .collect();
    let node_lines: Vec<&str> = full
        .lines()
        .filter(|line| {
            node_ids
                .iter()
                .any(|id| line.trim_start().starts_with(id.as_str()))
        })
        .collect();
    assert_eq!(node_lines.len(), node_ids.len());
    for line in node_lines {
        assert!(line.len() <= rules::NODE_LINE_BUDGET, "{line}");
    }
}

fn table_pipes(line: &str) -> usize {
    line.char_indices()
        .filter(|(index, c)| *c == '|' && !line[..*index].ends_with('\\'))
        .count()
}

#[test]
fn a_criterion_with_a_break_and_a_pipe_keeps_the_grid_shape() {
    let service = Service::new(Limits::default());
    let id = start(
        &service,
        json!({
            "problem": "p", "kind": "decision", "criteria": ["fast\nb | c"],
            "alternatives": [{"label": "x", "hypothesis": "y"}, {"label": "z", "hypothesis": "w"}]
        }),
    );
    let compare = service.compare(&id).text;
    let rows: Vec<&str> = compare
        .lines()
        .filter(|line| line.starts_with('|'))
        .collect();
    assert_eq!(rows.len(), 6);
    assert!(
        rows.iter()
            .all(|row| table_pipes(row) == table_pipes(rows[0]))
    );
}

#[test]
fn the_markdown_view_carries_the_full_problem() {
    let service = Service::new(Limits::default());
    let problem = format!("{} {LONG_TAIL}", "a long problem statement ".repeat(4));
    let id = start(&service, json!({"problem": problem, "kind": "verify"}));
    assert!(view(&service, &id, View::Markdown).contains(LONG_TAIL));
}

#[test]
fn challenge_tracks_the_actual_choice() {
    for verdict in ["pick", "merge", "reframe"] {
        let service = Service::new(Limits::default());
        let id = three_branch_decision(&service);
        let mut items:Vec<_>=["A","B","C"].iter().map(|branch|json!({"op":"evidence","branch":branch,"text":"t","basis":"read","refs":[REASON]})).collect();
        for criterion in ["c1", "c2", "c3"] {
            for (branch, rating) in [("A", "strong"), ("B", "mixed"), ("C", "weak")] {
                items.push(json!({"op":"score","branch":branch,"criterion":criterion,"rating":rating,"reason":REASON}));
            }
        }
        let write = add(&service, &id, Value::Array(items));
        assert_within_budget(&write);
        assert_eq!(write.nudge, Some(rules::NudgeCode::AllStrong));
        for marker in ["q1", "A 6", "B 3", "C 0"] {
            assert!(write.text.contains(marker));
        }
        assert!(view(&service, &id, View::Brief).contains("q1"));
        let mut input = json!({"verdict":verdict,"flip":CONTINUATION,
            "reasons":[{"criterion":"c1","reason":"a"},{"criterion":"c2","reason":"b"},{"criterion":"c3","reason":"c"}],
            "traps":[{"branch":"A","trap":"t"}]});
        if verdict != "merge" {
            input["traps"]
                .as_array_mut()
                .unwrap()
                .push(json!({"branch":"C","trap":"t"}));
        }
        match verdict {
            "pick" => input["chosen"] = json!("B"),
            "merge" => {
                input["parts"] = json!([{"branch":"B","part":"b"},{"branch":"C","part":"c"}])
            }
            _ => {
                input["traps"]
                    .as_array_mut()
                    .unwrap()
                    .push(json!({"branch":"B","trap":"t"}));
                input["framing"] = json!(OLD_TEXT);
            }
        }
        let record = close(&service, &id, input);
        let challenges = record_line(&record, rules::CHALLENGES_LABEL).unwrap();
        assert!(challenges.contains("q1"));
        assert!(challenges.contains(&wire(&rules::NudgeCode::AllStrong)));
        for (chosen, expected) in [("B", verdict != "reframe"), ("C", verdict == "merge")] {
            let edge = rules::fill(rules::CHALLENGER_ADVANTAGE, &[chosen, "A", "c1"]);
            assert_eq!(record.contains(&edge), expected);
        }
    }
}

#[test]
fn rescoring_reopens_only_affected_pairs() {
    let service = Service::new(Limits::default());
    let id = three_branch_decision(&service);
    let score = |branch: &str, rating: &str| json!({"op":"score","criterion":"c1","branch":branch,"rating":rating,"reason":"r"});
    let answer = add(
        &service,
        &id,
        json!([
            score("A","mixed"),score("B","mixed"),score("C","mixed"),
            {"op":"versus","criterion":"c1","branch":"A","over":"B","reason":OLD_TEXT},
            {"op":"versus","criterion":"c1","branch":"B","over":"C","even":true,"reason":CONTINUATION},
            score("A","weak"),score("A","mixed")
        ]),
    );
    assert_eq!(answer.refused, None);
    let grid = service.compare(&id).text;
    for other in ["B", "C"] {
        let pair = ["A", other].join(rules::ID_SEPARATOR);
        assert!(grid.contains(&rules::fill(rules::TIE_ENTRY, &["c1", pair.as_str()])));
    }
    let record = close_open(&service, &id);
    assert!(!record.contains(OLD_TEXT));
    assert!(record.contains(CONTINUATION));
}

#[test]
fn planned_checks_do_not_confirm_causes() {
    let service = Service::new(Limits::default());
    let id = start(
        &service,
        json!({"problem":"p","kind":"debug","alternatives":[
            {"label":"first","hypothesis":"a"},{"label":"second","hypothesis":"b"}
        ]}),
    );
    let answer = add(
        &service,
        &id,
        json!([
            {"op":"assumption","text":"a","check":"run a"},
            {"op":"assumption","text":"b","check":"run b"},
            {"op":"link","from":"n1","to":"A1","relation":"supports"},
            {"op":"link","from":"n2","to":"B1","relation":"supports"},
            {"op":"check","node":"n1","result":"inconclusive","basis":"ran","ref":MARKER},
            {"op":"check","node":"n2","result":"verified","basis":"ran","ref":REASON}
        ]),
    );
    assert_eq!(answer.refused, None);
    let grid = service.compare(&id).text;
    let record = close(&service, &id, json!({"causes":["A1"]}));
    for text in [&grid, &record] {
        assert!(text.contains(&wire(&CauseStatus::Supported)));
        assert!(!text.contains(&wire(&CauseStatus::Confirmed)));
    }
    for marker in [MARKER, REASON, "n1", &wire(&CauseStatus::Tentative)] {
        assert!(record.contains(marker));
    }
}

#[test]
fn compare_lists_head_to_heads_and_open_ties() {
    let service = Service::new(Limits::default());
    let id = three_branch_decision(&service);
    let score = |criterion: &str, branch: &str, rating: &str| json!({"op": "score", "criterion": criterion, "branch": branch, "rating": rating, "reason": "r"});
    add(
        &service,
        &id,
        json!([
            score("c1", "A", "strong"),
            score("c1", "B", "strong"),
            score("c1", "C", "weak"),
            score("c3", "A", "mixed"),
            score("c3", "B", "mixed"),
            score("c3", "C", "weak"),
            {"op": "versus", "criterion": "c1", "branch": "A", "over": "B", "reason": "fewer hops"}
        ]),
    );
    let compare = service.compare(&id).text;
    let tied = ["A", "B"].join(rules::ID_SEPARATOR);
    assert!(compare.contains(&rules::fill(rules::VERSUS_WON, &["c1", "A", "B"])));
    assert!(compare.contains(&rules::fill(rules::TIE_ENTRY, &["c3", tied.as_str()])));
}

#[test]
fn a_debug_record_names_its_cause_and_what_contradicts_it() {
    let service = Service::new(Limits::default());
    let id = start(&service, json!({"problem": "p", "kind": "debug"}));
    add(
        &service,
        &id,
        json!([
            {"op": "node", "key": "race", "kind": "hypothesis", "text": RECORD_TEXT},
            {"op": "node", "key": "alone", "kind": "assumption", "text": "passes alone", "check": "run alone"},
            {"op": "link", "from": "alone", "to": "race", "relation": "supports"},
            {"op": "node", "kind": "evidence", "text": "fails alone too"},
            {"op": "link", "from": "n3", "to": "race", "relation": "contradicts"}
        ]),
    );
    let verdict =
        serde_json::from_value(json!({"session": id, "summary": "s", "causes": ["race"]}))
            .expect("verdict parses");
    service.conclude(&id, verdict);
    let record = view(&service, &id, View::Full);
    let cause = record_line(&record, rules::label::CAUSE).expect("cause line");
    assert!(cause.contains("n1") && cause.contains(RECORD_TEXT));
    let contradicted = rules::fill(rules::CONTRADICTED_BY, &["n3"]);
    assert!(
        record
            .lines()
            .any(|line| line.contains("n1") && line.contains(&contradicted))
    );
}

#[test]
fn tied_runners_up_keep_all_identifiers_inside_the_write_budget() {
    let service = Service::new(Limits::default());
    let id = start(
        &service,
        json!({
            "problem":"choose","kind":"decision","criteria":["latency"],
            "alternatives": BRANCH_IDS.map(|id| json!({"label":id,"hypothesis":"fast"}))
        }),
    );
    let mut items = Vec::new();
    for branch in BRANCH_IDS {
        let rating = if branch == "A" { "strong" } else { "mixed" };
        items.push(json!({"op":"node","kind":"evidence","branch":branch,"text":MARKER}));
        items.push(
            json!({"op":"score","criterion":"c1","branch":branch,"rating":rating,"reason":REASON}),
        );
    }
    items.push(json!({"op":"node","kind":"assumption","text":"load","critical":true}));
    let write = add(&service, &id, Value::Array(items));
    assert_eq!(write.refused, None);
    assert_within_budget(&write);
    for marker in [
        "A1", "B1", "C1", "D1", "n1", "q1", "A 2", "B 1", "C 1", "D 1",
    ] {
        assert!(write.text.contains(marker), "{marker}");
    }
}

#[test]
fn the_reply_that_makes_a_decision_ready_stays_within_the_byte_budget() {
    let service = Service::new(Limits::default());
    let id = three_branch_decision(&service);
    add(
        &service,
        &id,
        json!([{"op": "node", "kind": "assumption", "text": "x", "critical": true}]),
    );
    let mut items: Vec<Value> = ["A", "B", "C"]
        .iter()
        .map(|branch| json!({"op": "node", "branch": branch, "kind": "evidence", "text": "e"}))
        .collect();
    items.extend(["c1", "c2", "c3"].iter().flat_map(|criterion| {
        [("A", "strong"), ("B", "mixed"), ("C", "weak")].map(|(branch, rating)| {
            json!({"op": "score", "criterion": criterion, "branch": branch, "rating": rating, "reason": "r"})
        })
    }));
    let answer = add(&service, &id, Value::Array(items));
    assert_within_budget(&answer);
    assert!(answer.nudge.is_some());
}

#[test]
fn a_ready_reply_names_the_critical_assumption_still_open() {
    let service = Service::new(Limits::default());
    let id = start(&service, json!({"problem": "p", "kind": "verify"}));
    let answer = add(
        &service,
        &id,
        json!([{"op": "node", "kind": "assumption", "text": "x", "critical": true}]),
    );
    let next = rules::fill(
        rules::READY_WITH_CRITICAL,
        &["n1", rules::kind_rule(Kind::Verify).conclude],
    );
    assert!(answer.text.contains(&next));
}

#[test]
fn a_debug_reply_asks_for_the_open_checks_before_it_offers_a_conclusion() {
    let service = Service::new(Limits::default());
    let id = start(
        &service,
        json!({"problem": "p", "kind": "debug", "alternatives": [
            {"label": "disk", "hypothesis": "busy"}, {"label": "clock", "hypothesis": "drifts"}
        ]}),
    );
    let offer = rules::kind_rule(Kind::Debug).conclude;
    let planned = add(
        &service,
        &id,
        json!([
            {"op": "node", "kind": "assumption", "text": "disk is slow", "critical": true, "check": "time it", "supports": ["A1"]},
            {"op": "node", "kind": "assumption", "text": "clock is off", "critical": true, "check": "read it", "supports": ["B1"]}
        ]),
    );
    assert_within_budget(&planned);
    let run = rules::run_text(rules::RunStep::Test);
    assert!(says(&planned, run, &["n1, n2", "A1, B1"]));
    assert!(!says(&planned, offer, &[]));
    let settled = add(
        &service,
        &id,
        json!([
            {"op": "check", "node": "n1", "result": "verified", "ref": "run:1", "basis": "ran"},
            {"op": "check", "node": "n2", "result": "falsified", "ref": "run:2", "basis": "ran"}
        ]),
    );
    assert!(says(&settled, offer, &[]));
    let status = wire(&CauseStatus::RuledOut);
    assert!(says(&settled, rules::RULED_OUT_BY, &[&status, "n2"]));
}

#[test]
fn a_long_list_of_causes_shows_the_ones_still_in_play_first() {
    let service = Service::new(Limits::default());
    let id = start(&service, json!({"problem": "p", "kind": "debug"}));
    let count = rules::LIST_CAP + 2;
    let causes = (1..=count)
        .map(|n| json!({"op": "node", "kind": "hypothesis", "text": format!("cause {n}")}))
        .collect();
    add(&service, &id, Value::Array(causes));
    let last = format!("n{count}");
    let others: Vec<String> = (1..count).map(|n| format!("n{n}")).collect();
    let settled = add(
        &service,
        &id,
        json!([
            {"op": "node", "key": "only", "kind": "assumption", "text": "the last one shows it",
                "check": "run it", "supports": [last], "contradicts": others},
            {"op": "check", "node": "only", "result": "verified", "ref": "run:1", "basis": "ran"}
        ]),
    );
    assert_within_budget(&settled);
    let status = wire(&CauseStatus::Supported);
    assert!(settled.text.contains(&format!("{last} {status}")));
    let table = service.compare(&id).text;
    let header = table.lines().find(|line| line.starts_with('|')).unwrap();
    assert!(header.contains(&format!(" {last} ")));
}

fn scored_pair(service: &Service, ratings: [&str; 4], extra: Value) -> (String, Answer) {
    let id = start(
        service,
        json!({"problem":"pick a store","kind":"decision","criteria":["fixes","cost"],
            "alternatives":[{"label":"ledger","hypothesis":"replays"},{"label":"totals","hypothesis":"simpler"}]}),
    );
    let mut items: Vec<Value> = ["A", "B"]
        .iter()
        .map(|branch| json!({"op":"node","branch":branch,"kind":"evidence","text":"profiled","refs":["profile.csv"],"basis":"read"}))
        .collect();
    let cells = [("c1", "A"), ("c1", "B"), ("c2", "A"), ("c2", "B")];
    for ((criterion, branch), rating) in cells.into_iter().zip(ratings) {
        items.push(json!({"op":"score","criterion":criterion,"branch":branch,"rating":rating,"reason":REASON}));
    }
    items.extend(extra.as_array().cloned().unwrap_or_default());
    let answer = add(service, &id, Value::Array(items));
    (id, answer)
}

#[test]
fn a_ready_reply_names_the_comparison_a_close_will_need() {
    let service = Service::new(Limits::default());
    let ratings = ["strong", "mixed", "mixed", "weak"];
    let (id, answer) = scored_pair(&service, ratings, json!([]));
    assert_within_budget(&answer);
    assert!(answer.nudge.is_some());
    let asked = rules::fill(rules::MISSING_EDGE, &["A", "B"]);
    assert!(answer.text.contains(&asked));
    let shape = rules::fill(rules::kind_rule(Kind::Decision).conclude, &["c1, c2"]);
    assert!(answer.text.contains(&shape));
    let settled = json!([{"op":"node","branch":"A","over":"B","kind":"note","text":MARKER,"refs":["plan"],"basis":"read"}]);
    assert!(!add(&service, &id, settled).text.contains(&asked));
}

#[test]
fn a_ready_reply_keeps_the_close_shape_for_three_options_and_criteria() {
    let service = Service::new(Limits::default());
    let id = three_branch_decision(&service);
    let mut items: Vec<Value> = ["A", "B", "C"]
        .iter()
        .map(|branch| json!({"op":"node","branch":branch,"kind":"evidence","text":"e","refs":["r"],"basis":"ran","subject":"proposal"}))
        .collect();
    let ratings = [
        ("c1", ["strong", "mixed", "weak"]),
        ("c2", ["strong", "mixed", "weak"]),
        ("c3", ["mixed", "weak", "weak"]),
    ];
    for (criterion, row) in ratings {
        for (branch, rating) in ["A", "B", "C"].into_iter().zip(row) {
            items.push(json!({"op":"score","criterion":criterion,"branch":branch,"rating":rating,"reason":"r"}));
        }
    }
    let answer = add(&service, &id, Value::Array(items));
    assert_within_budget(&answer);
    assert_eq!(answer.nudge, Some(rules::NudgeCode::NoCounterEvidence));
    let shape = rules::fill(rules::kind_rule(Kind::Decision).conclude, &["c1, c2, c3"]);
    for wanted in [rules::fill(rules::MISSING_EDGE, &["A", "B"]), shape] {
        assert!(answer.text.contains(&wanted), "{wanted}");
    }
}

#[test]
fn a_close_reply_is_short_and_the_full_view_keeps_the_record() {
    let service = Service::new(Limits::default());
    let open = json!([{"op":"node","kind":"assumption","text":OPEN_TEXT,"check":"time it"}]);
    let (id, _) = scored_pair(&service, ["strong", "mixed", "mixed", "strong"], open);
    let mut input = picked_a();
    input["session"] = json!(id);
    input["summary"] = json!(RECORD_TEXT);
    let reply = service.conclude(&id, serde_json::from_value(input).unwrap());
    assert_eq!(reply.refused, None);
    for label in [
        rules::OUTCOME_LABEL,
        rules::label::VERDICT,
        rules::label::CHECK_ITEMS,
    ] {
        assert!(record_line(&reply.text, label).is_some(), "{label}");
    }
    let full = view(&service, &id, View::Full);
    for text in [RECORD_TEXT, REASON, CONTINUATION] {
        assert!(!reply.text.contains(text) && full.contains(text));
    }
}

#[test]
fn compare_in_debug_shows_statements_by_causes() {
    let service = Service::new(Limits::default());
    let id = start(
        &service,
        json!({"problem":"p","kind":"debug","alternatives":[
            {"label":"disk","hypothesis":"busy"},{"label":"clock","hypothesis":"drifts"}
        ]}),
    );
    let mut items = vec![
        json!({"op":"hypothesis","text":"outside every branch"}),
        json!({"op":"evidence","text":"seen","refs":["log"],"basis":"read","supports":["A1"],"contradicts":["B1"]}),
    ];
    items.extend((0..12).map(|index| {
        json!({"op":"assumption","text":format!("statement {index} with a long tail"),
            "check":"run","supports":["n1"],"contradicts":["A1"]})
    }));
    add(&service, &id, Value::Array(items));
    let table = service.compare(&id).text;
    let cells = |id: &str| -> Vec<&str> {
        let line = table
            .lines()
            .find(|line| line.starts_with(&format!("| {id} ")));
        let cells = line.expect("row is shown").split('|').map(str::trim);
        cells.skip(2).take(4).collect()
    };
    let (yes, no) = (rules::label::YES, rules::label::NO);
    let (unknown, unseen) = (rules::label::UNKNOWN, rules::label::UNSEEN);
    assert_eq!(cells("n2"), [yes, no, unknown, yes]);
    assert_eq!(cells("n3"), [no, unknown, yes, unseen]);
    let rows = table.lines().filter(|line| line.starts_with('|')).count();
    assert_eq!(rows, rules::LIST_CAP + 3);
    for repeated in [rules::label::LINKS, rules::label::OPEN] {
        assert_eq!(record_line(&table, repeated), None);
    }
    assert!(table.len() <= rules::COMPARE_BUDGET_BASE);
}

fn four_suspects(service: &Service, extra: Value) -> String {
    let suspects = BRANCH_IDS.map(|id| json!({"label": format!("suspect {id}"), "hypothesis": id}));
    let mut opening = json!({"problem": "p", "kind": "debug", "alternatives": suspects});
    for (name, value) in extra.as_object().expect("fixture is an object") {
        opening[name] = value.clone();
    }
    start(service, opening)
}

#[test]
fn a_crowded_debug_reply_names_what_removed_each_cause() {
    let service = Service::new(Limits::default());
    let id = four_suspects(&service, json!({}));
    let mut items: Vec<Value> = (0..8)
        .map(|_| {
            json!({"op":"assumption","text":"splits","check":"run","critical":true,
                "supports":["A1","B1"],"contradicts":["C1","D1"]})
        })
        .collect();
    items.push(json!({"op":"check","node":"n1","result":"verified","ref":"log","basis":"ran"}));
    let answer = add(&service, &id, Value::Array(items));
    assert_eq!(answer.refused, None);
    assert_within_budget(&answer);
    let status = wire(&CauseStatus::RuledOut);
    for cause in ["C1", "D1"] {
        let removed = rules::fill(rules::RULED_OUT_BY, &[&status, "n1"]);
        assert!(answer.text.contains(&format!("{cause} {removed}")));
    }
}

#[test]
fn one_run_that_leaves_one_cause_is_enough_to_resolve() {
    let service = Service::new(Limits::default());
    let id = four_suspects(&service, json!({}));
    let seen =
        json!({"op":"check","node":"hooks","result":"verified","ref":"timing","basis":"ran"});
    let first = add(
        &service,
        &id,
        json!([
            {"op":"assumption","key":"hooks","text":"a bare hook is slow","check":"time it",
                "supports":["B1"],"contradicts":["A1","C1","D1"]},
            seen
        ]),
    );
    assert_eq!(first.refused, None);
    let offer = rules::kind_rule(Kind::Debug).conclude;
    assert!(says(&first, offer, &[]));
    let reworded = json!({"op":"revise","node":"hooks","text":"a hook run alone is slow"});
    let reopened = add(&service, &id, json!([reworded]));
    assert!(!says(&reopened, offer, &[]));
    let again = add(&service, &id, json!([seen]));
    assert!(says(&again, offer, &[]));
    let input = json!({"session":id,"summary":RECORD_TEXT,"causes":["B1"],"require_resolved":true});
    let reply = service.conclude(&id, serde_json::from_value(input).unwrap());
    assert_eq!(reply.refused, None);
    let outcome = record_line(&reply.text, rules::OUTCOME_LABEL).unwrap();
    assert!(outcome.contains(&wire(&Outcome::Resolved)));
    assert_eq!(record_line(&reply.text, rules::GAPS), None);
    let cause = record_line(&reply.text, rules::label::CAUSE).unwrap();
    assert!(cause.contains("B1") && cause.contains(&wire(&CauseStatus::Confirmed)));
    let counts = service.stats_data().metrics.counts;
    for (counter, wanted) in [
        ("causes_contradicted", 3),
        ("causes_returned", 3),
        ("checks_two_sided", 1),
        ("checks_one_sided", 0),
    ] {
        assert_eq!(counts.get(counter), Some(&wanted), "{counter}");
    }
}

#[test]
fn a_flipped_result_is_named_even_when_every_cause_is_out() {
    let service = Service::new(Limits::default());
    let id = four_suspects(&service, json!({}));
    let check = |node: &str, result: &str| json!({"op":"check","node":node,"result":result,"ref":"run","basis":"ran"});
    let mut items: Vec<Value> = ["B1", "C1", "D1"]
        .iter()
        .map(|cause| json!({"op":"assumption","text":"no trace","check":"look","contradicts":[cause]}))
        .collect();
    items.push(
        json!({"op":"assumption","text":"the test fails","check":"run it","supports":["A1"]}),
    );
    items.extend(["n1", "n2", "n3", "n4"].map(|node| check(node, "verified")));
    assert_eq!(add(&service, &id, Value::Array(items)).refused, None);
    let answer = add(&service, &id, json!([check("n4", "falsified")]));
    assert_within_budget(&answer);
    let flipped = ["n4", "verified", "falsified"];
    assert!(says(&answer, rules::RESULT_FLIPPED, &flipped));
    assert!(says(&answer, rules::RULED_OUT, &[]));
}

#[test]
fn a_disproved_statement_is_not_listed_against_a_cause() {
    let service = Service::new(Limits::default());
    let id = four_suspects(&service, json!({}));
    let answer = add(
        &service,
        &id,
        json!([
            {"op":"assumption","text":"slow alone","check":"time it","supports":["A1"],"contradicts":["B1"]},
            {"op":"check","node":"n1","result":"falsified","ref":"timing","basis":"ran"},
            {"op":"evidence","text":"seen","refs":["log"],"basis":"read","contradicts":["C1","D1"]}
        ]),
    );
    assert_eq!(answer.refused, None);
    let record = close(&service, &id, json!({"causes":["B1"]}));
    let listed = |node: &str| record.contains(&rules::fill(rules::CONTRADICTED_BY, &[node]));
    assert!(!listed("n1") && listed("n2"));
}

#[test]
fn compare_in_debug_keeps_ratings_and_requirements() {
    let service = Service::new(Limits::default());
    let named = json!({"criteria": ["cost to test"], "requirements": ["explains the log"]});
    let id = four_suspects(&service, named);
    let answer = add(
        &service,
        &id,
        json!([
            {"op":"score","criterion":"c1","branch":"A","rating":"strong","reason":"cheap"},
            {"op":"assess","requirement":"r1","branch":"A","fit":"failed","reason":"r","refs":["x"],"basis":"read"}
        ]),
    );
    assert_eq!(answer.refused, None);
    let table = service.compare(&id).text;
    for shown in [
        wire(&parallel_thinking::model::Rating::Strong),
        wire(&Fit::Failed),
    ] {
        assert!(table.contains(&shown), "{shown}");
    }
}

fn tagged(text: &str, id: &str, code: rules::NudgeCode) -> bool {
    text.lines()
        .filter(|line| line.contains(id))
        .any(|line| line.contains(rules::challenge_tag(code)))
}

fn picked_a() -> Value {
    json!({"verdict":"pick","chosen":"A","require_resolved":true,"flip":CONTINUATION,
        "reasons":[{"criterion":"c1","reason":"a"},{"criterion":"c2","reason":"b"}],
        "traps":[{"branch":"B","trap":"t"}]})
}

#[test]
fn every_view_tags_an_open_challenge_and_an_optional_one_still_resolves() {
    let service = Service::new(Limits::default());
    let (id, write) = scored_pair(&service, ["strong", "weak", "mixed", "strong"], json!([]));
    let code = rules::NudgeCode::RunTheLeader;
    assert_eq!(write.nudge, Some(code));
    for text in [
        write.text,
        service.compare(&id).text,
        view(&service, &id, View::Brief),
        view(&service, &id, View::Full),
    ] {
        assert!(tagged(&text, "q1", code), "{text}");
    }
    let record = close(&service, &id, picked_a());
    assert!(record.contains(&wire(&Outcome::Resolved)));
    let challenges = record_line(&record, rules::CHALLENGES_LABEL).unwrap();
    assert!(challenges.contains(rules::challenge_tag(code)));
    assert!(challenges.contains(rules::nudge_rule(code).repair));
}

#[test]
fn a_required_challenge_is_tagged_and_keeps_a_guarded_close_editable() {
    let service = Service::new(Limits::default());
    let (id, write) = scored_pair(&service, ["strong", "weak", "strong", "mixed"], json!([]));
    let code = rules::NudgeCode::AllStrong;
    assert_eq!(write.nudge, Some(code));
    assert!(tagged(&service.compare(&id).text, "q1", code));
    let mut input = picked_a();
    input["session"] = json!(id);
    input["summary"] = json!(RECORD_TEXT);
    let refused = service.conclude(&id, serde_json::from_value(input).unwrap());
    assert_eq!(refused.refused, Some(rules::RefusalCode::VerdictIncomplete));
    let more = json!([{"op":"node","branch":"B","kind":"note","text":"still open"}]);
    assert_eq!(add(&service, &id, more).refused, None);
}

#[test]
fn the_record_lists_original_program_runs_apart_from_measured_ones() {
    let service = Service::new(Limits::default());
    let id = start(
        &service,
        json!({"problem":"p","kind":"decision","alternatives":[{"label":"ledger","hypothesis":"a"},{"label":"totals","hypothesis":"b"}]}),
    );
    add(
        &service,
        &id,
        json!([
            {"op":"node","branch":"A","kind":"evidence","text":"starter double-pays","refs":["pytest"],"basis":"ran","subject":"original"},
            {"op":"node","branch":"B","kind":"evidence","text":"built and replayed","refs":["pytest"],"basis":"ran","subject":"proposal"}
        ]),
    );
    assert!(service.compare(&id).text.contains(rules::ORIGINAL_RUNS_ROW));
    let full = view(&service, &id, View::Full);
    let line_of = |node: &str| {
        full.lines()
            .find(|line| line.trim_start().starts_with(&format!("{node} ")))
            .expect("node line")
            .to_string()
    };
    let original = wire(&Subject::Original);
    assert!(line_of("A1").contains(&original) && !line_of("B1").contains(&original));
    let record = close_open(&service, &id);
    let original = record_line(&record, rules::ORIGINAL_RUNS).expect("original runs line");
    assert!(original.contains("A1") && !original.contains("B1"));
}

#[test]
fn the_grid_and_record_show_requirements_and_the_excluded_option() {
    let service = Service::new(Limits::default());
    let id = start(
        &service,
        json!({"problem":"p","kind":"decision","criteria":["cost"],"requirements":["reuse previews"],
            "alternatives":[{"label":"cache","hypothesis":"a"},{"label":"replay","hypothesis":"b"}]}),
    );
    let write = add(
        &service,
        &id,
        json!([
            {"op":"node","branch":"A","kind":"evidence","text":"keeps frames","refs":["design"],"basis":"read"},
            {"op":"node","branch":"B","kind":"evidence","text":"recomputes","refs":["bench"],"basis":"ran","subject":"proposal"},
            {"op":"score","criterion":"c1","branch":"A","rating":"weak","reason":REASON},
            {"op":"score","criterion":"c1","branch":"B","rating":"strong","reason":REASON},
            {"op":"assess","requirement":"r1","branch":"A","fit":"met","reason":REASON,"refs":["design"],"basis":"read"},
            {"op":"assess","requirement":"r1","branch":"B","fit":"failed","reason":REASON,"refs":["bench"],"basis":"ran","subject":"proposal"}
        ]),
    );
    assert!(
        write
            .text
            .contains(&rules::fill(rules::COMPARISON_EXCLUDED, &["B", "2"]))
    );
    let compare = service.compare(&id).text;
    let row = compare
        .lines()
        .find(|line| line.starts_with("| r1"))
        .expect("requirement row");
    assert!(row.contains(&wire(&Fit::Met)) && row.contains(&wire(&Fit::Failed)));
    let record = close(
        &service,
        &id,
        json!({"verdict":"pick","chosen":"A","flip":CONTINUATION,"reasons":[{"criterion":"c1","reason":"a"}],"traps":[{"branch":"B","trap":"t"}]}),
    );
    assert!(
        record_line(&record, rules::REQUIREMENTS_LABEL)
            .expect("requirements line")
            .contains("r1")
    );
}
