use std::collections::HashSet;
use std::time::Instant;

use super::readiness::progress;
use super::{Applied, Change, Progress, Refusal};
use crate::input::{Item, OpKind, StartInput};
use crate::model::{
    AssumptionState, Basis, Branch, CheckResult, Criterion, IdKind, KeyEntry, Kind, Lens, Link,
    LinkKind, Node, NodeKind, Rating, Revision, Score, Session, Status, Versus, Walk, wire,
};
use crate::rules::{self, RefusalCode, choices, fill};

enum Created {
    Visible(String),
    Hidden(String),
}

impl Created {
    fn id(&self) -> &str {
        match self {
            Created::Visible(id) | Created::Hidden(id) => id,
        }
    }

    fn visible(&self) -> bool {
        matches!(self, Created::Visible(_))
    }
}

fn text_item(op: OpKind, text: String) -> Item {
    Item {
        op,
        text: Some(text),
        ..Item::default()
    }
}

pub fn start(
    id: String,
    input: StartInput,
    client: Option<String>,
    max_nodes: usize,
    now: Instant,
) -> Result<(Session, Applied), Refusal> {
    let problem = present(input.problem.trim().to_string(), "problem")?;
    let mut session = Session::new(id, problem, input.kind, client, now);
    session.project = trimmed(input.project);
    session.milestone = trimmed(input.milestone);
    if input.kind == Kind::Verify && input.alternatives.len() >= 2 {
        session.kind = Kind::Decision;
    }
    let criteria = input
        .criteria
        .into_iter()
        .map(|text| text_item(OpKind::Criterion, text));
    let lenses = input
        .lenses
        .into_iter()
        .map(|text| text_item(OpKind::Lens, text));
    let [criterion_label, lens_label, alternative_label] = rules::START_LABELS;
    let alternatives = input.alternatives.into_iter().map(|alternative| Item {
        op: OpKind::Branch,
        label: Some(alternative.label),
        hypothesis: Some(alternative.hypothesis),
        ..Item::default()
    });
    let items = labelled(criterion_label, criteria)
        .chain(labelled(lens_label, lenses))
        .chain(labelled(alternative_label, alternatives));
    apply_labelled(session, items, max_nodes, now)
}

fn labelled(
    template: &'static str,
    items: impl Iterator<Item = Item>,
) -> impl Iterator<Item = (String, Item)> {
    items
        .enumerate()
        .map(move |(index, item)| (fill(template, &[(index + 1).to_string()]), item))
}

pub fn apply(
    session: &mut Session,
    items: Vec<Item>,
    max_nodes: usize,
    now: Instant,
) -> Result<(Applied, Progress), Refusal> {
    let (draft, mut applied) = prepare_add(session, items, max_nodes, now)?;
    let state = progress(&draft);
    applied.events.became_ready = state.ready && !super::readiness::ready(session);
    *session = draft;
    Ok((applied, state))
}

pub(crate) fn prepare_add(
    session: &Session,
    items: Vec<Item>,
    max_nodes: usize,
    now: Instant,
) -> Result<(Session, Applied), Refusal> {
    if session.status == Status::Concluded {
        return Err(Refusal::new::<&str>(RefusalCode::Concluded, &[]));
    }
    let items = labelled(rules::ITEM_LABEL, items.into_iter());
    apply_labelled(session.clone(), items, max_nodes, now)
}

fn apply_labelled(
    mut draft: Session,
    items: impl Iterator<Item = (String, Item)>,
    max_nodes: usize,
    now: Instant,
) -> Result<(Session, Applied), Refusal> {
    let mut applied = Applied::default();
    let had_nodes = !draft.nodes.is_empty();
    let mut seen: HashSet<String> = HashSet::new();
    let mut promotion = None;
    for (label, mut item) in items {
        let key = item
            .key
            .take()
            .map(|key| key.trim().to_string())
            .filter(|key| !key.is_empty())
            .map(|key| {
                (
                    key,
                    serde_json::to_string(&item).expect("serializable item"),
                )
            });
        unused_field(&item).map_err(|refusal| refusal.at(&label))?;
        if let Some((key, print)) = &key {
            check_key(&draft, &mut seen, key, print).map_err(|refusal| refusal.at(&label))?;
            if let Some(existing) = draft.keys.get(key) {
                if existing.visible {
                    applied.created.push(existing.id.clone());
                }
                applied.replayed += 1;
                continue;
            }
            if let Some(kind) = rules::named_target(item.op) {
                name_free(&draft, key, kind, None).map_err(|refusal| refusal.at(&label))?;
            }
        }
        super::nudge::validate_answer(&draft, &item).map_err(|refusal| refusal.at(&label))?;
        let created = apply_item(&mut draft, item.clone(), max_nodes, &mut applied)
            .map_err(|refusal| refusal.at(&label))?;
        let op = item.op;
        applied.changes.push(Change {
            item,
            id: created.id().to_string(),
        });
        if let Some((key, print)) = key {
            draft.keys.insert(
                key,
                KeyEntry {
                    id: created.id().to_string(),
                    visible: created.visible(),
                    fingerprint: print,
                },
            );
        }
        match created {
            Created::Visible(id) => applied.created.push(id),
            Created::Hidden(_) => applied.updated += 1,
        }
        if matches!(op, OpKind::Promote | OpKind::Branch)
            && rules::kind_rule(draft.kind).seed_hypotheses
        {
            seed_hypotheses(&mut draft, max_nodes, &mut applied)
                .map_err(|refusal| refusal.at(&label))?;
        }
        if op == OpKind::Promote {
            promotion = Some(label);
        }
    }
    if let Some(label) = promotion
        && draft.branches.len() < 2
    {
        return Err(bad_item(rules::INVALID_PROMOTION, &[]).at(&label));
    }
    reflag(&mut draft);
    applied.events.first_note = !had_nodes && !draft.nodes.is_empty();
    draft.last_activity = now;
    Ok((draft, applied))
}

fn seed_hypotheses(
    session: &mut Session,
    max_nodes: usize,
    applied: &mut Applied,
) -> Result<(), Refusal> {
    for index in 0..session.branches.len() {
        let branch = &session.branches[index];
        if session.count_on(&branch.id, Some(NodeKind::Hypothesis)) == 0 {
            let item = Item {
                op: OpKind::Node,
                kind: Some(NodeKind::Hypothesis),
                branch: Some(branch.id.clone()),
                text: Some(branch.hypothesis.clone()),
                ..Item::default()
            };
            let created = node_op(session, item, max_nodes, applied)?;
            applied.created.push(created.id().to_string());
        }
    }
    Ok(())
}

fn unused_field(item: &Item) -> Result<(), Refusal> {
    let fields = rules::op_fields(item.op);
    let Ok(serde_json::Value::Object(sent)) = serde_json::to_value(item) else {
        return Ok(());
    };
    let names = sent
        .iter()
        .filter(|(_, value)| {
            !matches!(
                value,
                serde_json::Value::Null | serde_json::Value::Bool(false)
            )
        })
        .map(|(name, _)| name.as_str());
    for name in names {
        let used = rules::ITEM_FIELDS
            .iter()
            .copied()
            .chain(fields.takes())
            .any(|field| field == name);
        if !used {
            return Err(bad_item(
                rules::FIELD_UNUSED,
                &[name.to_string(), wire(&item.op)],
            ));
        }
        if let Some(kind) = item.kind {
            kind_field(name, kind)?;
        }
    }
    Ok(())
}

fn kind_field(field: &str, kind: NodeKind) -> Result<(), Refusal> {
    if let Some(owner) = rules::field_owner(field)
        && owner != kind
    {
        return Err(bad_item(
            rules::FIELD_KIND,
            &[field.to_string(), wire(&owner)],
        ));
    }
    Ok(())
}

fn bad_item(template: &str, args: &[String]) -> Refusal {
    Refusal::new(RefusalCode::BadItem, &[fill(template, args)])
}

fn check_key(
    session: &Session,
    seen: &mut HashSet<String>,
    key: &str,
    print: &str,
) -> Result<(), Refusal> {
    if rules::looks_like_id(key) {
        return Err(Refusal::new(RefusalCode::KeyLooksLikeId, &[key]));
    }
    if !seen.insert(key.to_string()) {
        return Err(Refusal::new(
            RefusalCode::KeyReused,
            &[key, rules::KEY_IN_LIST],
        ));
    }
    match session.keys.get(key) {
        Some(existing) if existing.fingerprint != print => Err(Refusal::new(
            RefusalCode::KeyReused,
            &[key, existing.id.as_str()],
        )),
        _ => Ok(()),
    }
}

fn push_hidden<T>(items: &mut Vec<T>, id: String, build: impl FnOnce(String) -> T) -> Created {
    items.push(build(id.clone()));
    Created::Hidden(id)
}

fn apply_item(
    session: &mut Session,
    item: Item,
    max_nodes: usize,
    applied: &mut Applied,
) -> Result<Created, Refusal> {
    match item.op {
        OpKind::Promote => {
            let target = need(item.target_kind, "target_kind", rules::INVALID_PROMOTION)?;
            if session.kind != Kind::Verify || !matches!(target, Kind::Decision | Kind::Debug) {
                return Err(bad_item(rules::INVALID_PROMOTION, &[]));
            }
            session.kind = target;
            Ok(Created::Hidden(wire(&target)))
        }
        OpKind::Branch => branch_op(session, item),
        OpKind::Node => node_op(session, item, max_nodes, applied),
        OpKind::Link => link_op(session, item, applied),
        OpKind::Check => check_op(session, item, applied),
        OpKind::Score => score_op(session, item, applied),
        OpKind::Walk => walk_op(session, item),
        OpKind::Revise => revise_op(session, item),
        OpKind::Criterion => criterion_op(session, item),
        OpKind::Lens => lens_op(session, item),
        OpKind::Confidence => confidence_op(session, item, applied),
        OpKind::Versus => versus_op(session, item, applied),
    }
}

fn versus_op(session: &mut Session, item: Item, applied: &mut Applied) -> Result<Created, Refusal> {
    let criterion = target(session, item.criterion, "criterion", IdKind::Criterion)?;
    let winner = target(session, item.branch, "branch", IdKind::Branch)?;
    let loser = target(session, item.over, "over", IdKind::Branch)?;
    let reason = text(item.reason, "reason")?;
    if winner == loser {
        return Err(bad_item(rules::VERSUS_SAME, &[winner]));
    }
    let pairs = session.tie_pairs();
    if !pairs.iter().any(|(id, one, other)| {
        *id == criterion
            && ((*one == winner && *other == loser) || (*one == loser && *other == winner))
    }) {
        let eligible = pairs
            .iter()
            .map(|(id, one, other)| fill(rules::PAIR, &[id, one, other]))
            .collect::<Vec<_>>();
        return Err(bad_item(
            rules::INVALID_VERSUS,
            &[criterion, winner, loser, rules::capped_or_none(&eligible)],
        ));
    }
    session
        .versus
        .retain(|entry| !entry.settles(&criterion, &winner, &loser));
    applied.events.versus.push(item.even);
    let id = session.next_serial(rules::VERSUS_PREFIX);
    Ok(push_hidden(&mut session.versus, id, |id| Versus {
        id,
        criterion,
        winner,
        loser,
        even: item.even,
        reason,
    }))
}

fn add_link(
    session: &mut Session,
    from: String,
    to: String,
    kind: LinkKind,
    applied: &mut Applied,
) -> String {
    if kind == LinkKind::Contradicts && session.on_only_line(&to) {
        applied.events.contradicted_only_line = true;
    }
    let id = session.next_serial(rules::LINK_PREFIX);
    session.links.push(Link {
        id: id.clone(),
        from,
        to,
        kind,
    });
    id
}

fn link_targets(
    session: &Session,
    raw: &[String],
    kind: LinkKind,
) -> Result<Vec<(String, LinkKind)>, Refusal> {
    raw.iter()
        .map(|reference_text| reference(session, reference_text, IdKind::Node).map(|id| (id, kind)))
        .collect()
}

fn branch_op(session: &mut Session, item: Item) -> Result<Created, Refusal> {
    let label = text(item.label, "label")?;
    let id = session.next_branch_id();
    name_free(session, &label, IdKind::Branch, Some(&id))?;
    let hypothesis = text(item.hypothesis, "hypothesis")?;
    let from = item
        .from
        .map(|raw| reference(session, &raw, IdKind::Node))
        .transpose()?;
    if id.is_empty() {
        return Err(Refusal::new(
            RefusalCode::BranchLimit,
            &[rules::MAX_BRANCHES.to_string()],
        ));
    }
    session.branches.push(Branch {
        id: id.clone(),
        label,
        hypothesis,
        confidence: None,
        evidence_at_confidence: 0,
        unexplained: false,
        from,
        next_node: 1,
    });
    Ok(Created::Visible(id))
}

fn node_op(
    session: &mut Session,
    item: Item,
    max_nodes: usize,
    applied: &mut Applied,
) -> Result<Created, Refusal> {
    let kind = need(item.kind, "kind", &choices(NodeKind::ALL))?;
    let body = text(item.text, "text")?;
    if session.nodes.len() >= max_nodes {
        return Err(Refusal::new(
            RefusalCode::NodeLimit,
            &[max_nodes.to_string()],
        ));
    }
    let branch = item
        .branch
        .map(|raw| reference(session, &raw, IdKind::Branch))
        .transpose()?;
    let over = item
        .over
        .map(|raw| reference(session, &raw, IdKind::Branch))
        .transpose()?;
    let comparison = over.is_some();
    if comparison && (branch.is_none() || branch == over) {
        return Err(bad_item(rules::COMPARISON_BRANCH, &[]));
    }
    let confidence = item.confidence.map(valid_confidence).transpose()?;
    let refs = clean(item.refs);
    if kind == NodeKind::Rival && refs.is_empty() {
        return Err(Refusal::new(
            RefusalCode::Missing,
            &[rules::REFS_FIELD, rules::HINT_RIVAL_REFS],
        ));
    }
    let depends_on = item
        .depends_on
        .iter()
        .map(|raw| reference(session, raw, IdKind::Node))
        .collect::<Result<Vec<_>, _>>()?;
    if kind == NodeKind::Assumption && (!refs.is_empty() || item.basis.is_some()) {
        return Err(Refusal::new(RefusalCode::AssumptionRefs, &[wire(&kind)]));
    }
    let basis = proof_basis(&refs, item.basis, !depends_on.is_empty())?;
    let mut links = link_targets(session, &item.supports, LinkKind::Supports)?;
    links.extend(link_targets(
        session,
        &item.contradicts,
        LinkKind::Contradicts,
    )?);
    let after = item
        .after
        .map(|raw| reference(session, &raw, IdKind::Node))
        .transpose()?;
    let tip = session.tip(branch.as_deref());
    let id = session.next_node_id(branch.as_deref());
    if let (Some(expected), Some(actual)) = (&after, &tip)
        && expected != actual
    {
        applied.notes.push(fill(
            rules::ORDER_NOTE,
            &[id.as_str(), actual.as_str(), expected.as_str()],
        ));
    }
    if kind == NodeKind::Evidence
        && let Some(line_of) = branch.as_deref().and_then(|id| session.branch_mut(id))
    {
        line_of.unexplained = false;
    }
    let state = (kind == NodeKind::Assumption).then_some(AssumptionState::Unverified);
    session.nodes.push(Node {
        id: id.clone(),
        branch,
        over,
        kind,
        text: body,
        prediction: trimmed(item.prediction),
        observation: trimmed(item.observation),
        claim_type: item.claim_type,
        answer_to: trimmed(item.answer_to),
        confidence,
        refs,
        basis,
        depends_on,
        critical: item.critical,
        state,
        check: trimmed(item.check),
        row: item.row.map(|row| row.map(line)),
        history: Vec::new(),
        flagged: false,
    });
    for (to, kind) in links {
        add_link(session, id.clone(), to, kind, applied);
    }
    if comparison {
        reflag(session);
        if !session.node(&id).is_some_and(|node| session.grounded(node)) {
            return Err(bad_item(rules::COMPARISON_PROOF, &[]));
        }
    }
    node_events(session, &id, applied);
    Ok(Created::Visible(id))
}

fn node_events(session: &Session, id: &str, applied: &mut Applied) {
    let Some(node) = session.node(id) else {
        return;
    };
    if node
        .confidence
        .is_some_and(|value| value < rules::SECOND_ANSWER_CONFIDENCE)
        && session.on_only_line(id)
    {
        applied.events.low_confidence_only_line = true;
    }
    if node.kind == NodeKind::Assumption && node.critical {
        applied.events.critical_added = true;
    }
    if node.kind == NodeKind::Rival {
        applied.events.rival_added = true;
    }
}

fn link_op(session: &mut Session, item: Item, applied: &mut Applied) -> Result<Created, Refusal> {
    let from = target(session, item.from, "from", IdKind::Node)?;
    let to = target(session, item.to, "to", IdKind::Node)?;
    let kind = need(item.relation, "relation", &choices(LinkKind::ALL))?;
    Ok(Created::Hidden(add_link(session, from, to, kind, applied)))
}

fn check_op(session: &mut Session, item: Item, applied: &mut Applied) -> Result<Created, Refusal> {
    let id = target(session, item.node, "node", IdKind::Node)?;
    let result = need(item.result, "result", &choices(CheckResult::ALL))?;
    let evidence = text(item.r#ref, "ref")?;
    let basis = needed_basis(item.basis)?;
    let node = session
        .node_mut(&id)
        .filter(|node| node.kind == NodeKind::Assumption)
        .ok_or_else(|| Refusal::new(RefusalCode::NotAssumption, &[id.as_str()]))?;
    if !node.refs.is_empty() {
        node.history.push(snapshot(node));
    }
    node.state = Some(match result {
        CheckResult::Verified => AssumptionState::Verified,
        CheckResult::Falsified => AssumptionState::Falsified,
        CheckResult::Inconclusive => AssumptionState::Unverified,
    });
    node.refs = vec![evidence];
    node.basis = Some(basis);
    if result == CheckResult::Falsified {
        applied.events.falsified.push(id.clone());
    }
    Ok(Created::Hidden(id))
}

fn score_op(session: &mut Session, item: Item, applied: &mut Applied) -> Result<Created, Refusal> {
    let criterion = target(session, item.criterion, "criterion", IdKind::Criterion)?;
    let branch = target(session, item.branch, "branch", IdKind::Branch)?;
    let rating = need(item.rating, "rating", &choices(Rating::ALL))?;
    let reason = text(item.reason, "reason")?;
    if session
        .score(&criterion, &branch)
        .is_some_and(|old| old.rating != rating)
    {
        applied.rating_changes += 1;
    }
    session
        .scores
        .retain(|score| !(score.criterion == criterion && score.branch == branch));
    let id = session.next_serial(rules::SCORE_PREFIX);
    let created = push_hidden(&mut session.scores, id, |id| Score {
        id,
        criterion,
        branch,
        rating,
        reason,
    });
    if !session.versus.is_empty() {
        let pairs = session.tie_pairs();
        session.versus.retain(|entry| {
            pairs
                .iter()
                .any(|(id, one, other)| entry.settles(id, one, other))
        });
    }
    Ok(created)
}

fn walk_op(session: &mut Session, item: Item) -> Result<Created, Refusal> {
    let lens = target(session, item.lens, "lens", IdKind::Lens)?;
    let on = item
        .branch
        .map(|raw| reference(session, &raw, IdKind::Branch))
        .transpose()?;
    let note = text(item.note, "note")?;
    session
        .walks
        .retain(|walk| !(walk.lens == lens && walk.target == on));
    let id = session.next_serial(rules::WALK_PREFIX);
    Ok(push_hidden(&mut session.walks, id, |id| Walk {
        id,
        lens,
        target: on,
        note,
        refs: clean(item.refs),
    }))
}

fn revise_op(session: &mut Session, item: Item) -> Result<Created, Refusal> {
    let id = target(session, item.node, "node", IdKind::Node)?;
    let refs = clean(item.refs);
    let prediction = item
        .prediction
        .map(|value| required(&value, "prediction"))
        .transpose()?;
    let observation = item
        .observation
        .map(|value| required(&value, "observation"))
        .transpose()?;
    let rival_fields = prediction.is_some() || observation.is_some() || item.claim_type.is_some();
    if !rival_fields
        && item.text.is_none()
        && item.row.is_none()
        && refs.is_empty()
        && item.basis.is_none()
    {
        return Err(Refusal::new(
            RefusalCode::Missing,
            &[rules::REVISE_FIELDS, rules::HINT_REVISION],
        ));
    }
    let replacement = item
        .text
        .map(|value| required(&value, "text"))
        .transpose()?;
    if let Some(node) = session.node_mut(&id) {
        let mut row = node.row.clone();
        if let Some(update) = item.row {
            kind_field(rules::ROW_FIELD, node.kind)?;
            row.get_or_insert_with(Default::default)
                .merge(update.map(line));
        }
        if rival_fields && node.kind != NodeKind::Rival {
            return Err(bad_item(rules::INVALID_CLAIM, &[]));
        }
        if node.kind == NodeKind::Assumption && (!refs.is_empty() || item.basis.is_some()) {
            return Err(Refusal::new(RefusalCode::AssumptionRefs, &[id.as_str()]));
        }
        let changed = replacement.as_ref().is_some_and(|text| *text != node.text)
            || row != node.row
            || (prediction.is_some() && prediction != node.prediction)
            || (observation.is_some() && observation != node.observation)
            || (item.claim_type.is_some() && item.claim_type != node.claim_type);
        let basis = if !changed && refs.is_empty() && !node.refs.is_empty() {
            item.basis
        } else {
            proof_basis(&refs, item.basis, false)?
        };
        node.history.push(snapshot(node));
        if changed {
            node.refs.clear();
            node.basis = None;
            if node.state.is_some() {
                node.state = Some(AssumptionState::Unverified);
            }
        }
        if let Some(replacement) = replacement {
            node.text = replacement;
        }
        node.prediction = prediction.or(node.prediction.take());
        node.observation = observation.or(node.observation.take());
        node.claim_type = item.claim_type.or(node.claim_type);
        if item.answer_to.is_some() {
            node.answer_to = trimmed(item.answer_to);
        }
        if !refs.is_empty() {
            node.refs = refs;
        }
        if basis.is_some() {
            node.basis = basis;
        }
        node.row = row;
    }
    Ok(Created::Hidden(id))
}

fn criterion_op(session: &mut Session, item: Item) -> Result<Created, Refusal> {
    let body = text(item.text, "text")?;
    let after_arguing = session.nodes.iter().any(|node| node.branch.is_some());
    let id = format!("{}{}", rules::CRITERION_PREFIX, session.criteria.len() + 1);
    name_free(session, &body, IdKind::Criterion, Some(&id))?;
    session.criteria.push(Criterion {
        id: id.clone(),
        text: body,
        after_arguing,
    });
    Ok(Created::Visible(id))
}

fn lens_op(session: &mut Session, item: Item) -> Result<Created, Refusal> {
    let body = text(item.text, "text")?;
    let id = format!("{}{}", rules::LENS_PREFIX, session.lenses.len() + 1);
    name_free(session, &body, IdKind::Lens, Some(&id))?;
    session.lenses.push(Lens {
        id: id.clone(),
        text: body,
    });
    Ok(Created::Visible(id))
}

fn confidence_op(
    session: &mut Session,
    item: Item,
    applied: &mut Applied,
) -> Result<Created, Refusal> {
    let id = target(session, item.branch, "branch", IdKind::Branch)?;
    let value = valid_confidence(need(item.confidence, "confidence", rules::HINT_CONFIDENCE)?)?;
    let evidence = session.count_on(&id, Some(NodeKind::Evidence));
    let only_line = session.only_line();
    if let Some(target) = session.branch_mut(&id) {
        target.unexplained = target.confidence.is_some_and(|old| value > old)
            && evidence == target.evidence_at_confidence;
        if target.unexplained {
            applied.events.confidence_without_evidence.push(id.clone());
        }
        target.confidence = Some(value);
        target.evidence_at_confidence = evidence;
    }
    if only_line && value < rules::SECOND_ANSWER_CONFIDENCE {
        applied.events.low_confidence_only_line = true;
    }
    Ok(Created::Hidden(id))
}

pub(super) fn line(text: &str) -> String {
    text.lines()
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join(rules::LINE_JOIN)
}

fn present(value: String, field: &str) -> Result<String, Refusal> {
    if value.is_empty() {
        Err(Refusal::new(RefusalCode::Empty, &[field]))
    } else {
        Ok(value)
    }
}

fn required(value: &str, field: &str) -> Result<String, Refusal> {
    present(line(value), field)
}

fn text(value: Option<String>, field: &str) -> Result<String, Refusal> {
    required(&need(value, field, rules::HINT_TEXT)?, field)
}

fn need<T>(value: Option<T>, field: &str, hint: &str) -> Result<T, Refusal> {
    value.ok_or_else(|| Refusal::new(RefusalCode::Missing, &[field, hint]))
}

fn snapshot(node: &Node) -> Revision {
    Revision {
        text: node.text.clone(),
        prediction: node.prediction.clone(),
        observation: node.observation.clone(),
        claim_type: node.claim_type,
        refs: node.refs.clone(),
        basis: node.basis,
        state: node.state,
        row: node.row.clone(),
    }
}

fn needed_basis(basis: Option<Basis>) -> Result<Basis, Refusal> {
    need(basis, rules::BASIS_FIELD, &choices(Basis::ALL))
}

fn proof_basis(
    refs: &[String],
    basis: Option<Basis>,
    rests_on_nodes: bool,
) -> Result<Option<Basis>, Refusal> {
    match (refs.is_empty(), basis) {
        (false, _) => needed_basis(basis).map(Some),
        (true, Some(Basis::Derived)) if rests_on_nodes => Ok(Some(Basis::Derived)),
        (true, Some(_)) => Err(Refusal::new(
            RefusalCode::Missing,
            &[rules::REFS_FIELD, rules::HINT_BASIS_REFS],
        )),
        (true, None) => Ok(None),
    }
}

fn target(
    session: &Session,
    value: Option<String>,
    field: &str,
    kind: IdKind,
) -> Result<String, Refusal> {
    reference(session, &need(value, field, rules::HINT_REFERENCE)?, kind)
}

pub(super) fn clean(values: Vec<String>) -> Vec<String> {
    values
        .iter()
        .map(|value| line(value))
        .filter(|value| !value.is_empty())
        .collect()
}

pub(super) fn trimmed(value: Option<String>) -> Option<String> {
    value
        .map(|text| line(&text))
        .filter(|text| !text.is_empty())
}

fn valid_confidence(value: f64) -> Result<f64, Refusal> {
    if (0.0..=1.0).contains(&value) {
        Ok(value)
    } else {
        Err(Refusal::new(
            RefusalCode::BadConfidence,
            &[value.to_string()],
        ))
    }
}

fn reference(session: &Session, raw: &str, kind: IdKind) -> Result<String, Refusal> {
    session
        .find(raw, kind)
        .ok_or_else(|| Refusal::unknown(raw, kind))
}

fn name_free(
    session: &Session,
    name: &str,
    kind: IdKind,
    assigned: Option<&str>,
) -> Result<(), Refusal> {
    if rules::reserved_name(name, kind) && !assigned.is_some_and(|id| name.eq_ignore_ascii_case(id))
    {
        return Err(Refusal::new(
            RefusalCode::NameTaken,
            &[name, rules::RESERVED_ID],
        ));
    }
    let taken = session.find_exact(name, kind).or_else(|| {
        session
            .keys
            .keys()
            .filter(|key| key.eq_ignore_ascii_case(name))
            .find_map(|key| session.find_exact(key, kind))
    });
    match taken {
        Some(taken) => Err(Refusal::new(
            RefusalCode::NameTaken,
            &[name.to_string(), format!("{} {taken}", wire(&kind))],
        )),
        None => Ok(()),
    }
}

fn reflag(session: &mut Session) {
    let flagged: HashSet<String> = session
        .nodes
        .iter()
        .filter(|node| session.check_state(node) == Some(AssumptionState::Falsified))
        .flat_map(|node| session.downstream(&node.id))
        .collect();
    for node in &mut session.nodes {
        node.flagged = flagged.contains(&node.id);
    }
}
