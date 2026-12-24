use std::slice;

use super::{Change, Events, Nudge, Phase, Refusal};
use crate::input::{Item, OpKind};
use crate::model::{
    AssumptionState, CauseStatus, Challenge, ChallengeState, IdKind, LinkKind, Node, NodeKind,
    Rating, Record, Session, Status, measured,
};
use crate::rules::{self, NudgeCode, RefusalCode, Response, capped, fill};

type Held = (NudgeCode, Vec<String>);

pub fn nudge(
    session: &mut Session,
    phase: Phase,
    events: &Events,
    max_nodes: usize,
) -> Option<Nudge> {
    if session.status == Status::Concluded {
        return None;
    }
    let mut queue: Vec<Held> = std::mem::take(&mut session.nudges.held)
        .into_iter()
        .filter(|(code, args)| holds(session, *code, args, max_nodes).as_ref() == Some(args))
        .collect();
    let mut offer = |code, targets| {
        let candidate = (code, targets);
        if !queue.contains(&candidate) {
            queue.push(candidate);
        }
    };
    for rule in &rules::NUDGES {
        let triggered = match rule.code {
            NudgeCode::FalsifiedDependency => Some(&events.falsified),
            NudgeCode::ConfidenceWithoutEvidence => Some(&events.confidence_without_evidence),
            _ => None,
        };
        if let Some(ids) = triggered {
            for id in ids {
                if let Some(args) = holds(session, rule.code, slice::from_ref(id), max_nodes) {
                    offer(rule.code, args);
                }
            }
        } else if let Some(args) = fires(session, rule.code, phase, events, max_nodes) {
            offer(rule.code, args);
            if rule.code == NudgeCode::CriticalOpen {
                for id in session.unverified(true).into_iter().skip(1) {
                    offer(rule.code, vec![id]);
                }
            }
        }
    }
    let state = &mut session.nudges;
    queue.retain(|(code, targets)| {
        rules::nudge_rule(*code).repeats
            || !state.challenges.iter().any(|q| {
                q.code == *code && q.targets == *targets && q.state == ChallengeState::Open
            })
    });
    if state.nudged_last || queue.is_empty() {
        state.nudged_last = false;
        state.held = queue;
        return None;
    }
    let (code, args) = queue.remove(0);
    state.held = queue;
    state.nudged_last = true;
    let id = match state
        .challenges
        .iter()
        .find(|q| q.code == code && q.targets == args && q.state == ChallengeState::Open)
    {
        Some(q) => q.id.clone(),
        None => {
            let id = format!("{}{}", rules::QUESTION_PREFIX, state.challenges.len() + 1);
            state.challenges.push(Challenge {
                id: id.clone(),
                code,
                targets: args.clone(),
                state: ChallengeState::Open,
                answered_by: None,
            });
            id
        }
    };
    if code == NudgeCode::Budget {
        state.budget_nudged = true;
    }
    let question = match code {
        NudgeCode::FalsifiedDependency => fill(
            rules::nudge_rule(code).question,
            &[args[0].clone(), capped(&args[1..])],
        ),
        NudgeCode::NoCounterEvidence => fill(rules::nudge_rule(code).question, &[capped(&args)]),
        NudgeCode::Lopsided if args.len() == 3 => fill(rules::RIVAL_EDGE, &args),
        _ => fill(rules::nudge_rule(code).question, &args),
    };
    Some(Nudge { id, code, question })
}

fn fires(
    session: &Session,
    code: NudgeCode,
    phase: Phase,
    events: &Events,
    max_nodes: usize,
) -> Option<Vec<String>> {
    let rule = rules::kind_rule(session.kind);
    let comparing = phase == Phase::Compare;
    let triggered = match code {
        NudgeCode::SecondAnswer if !comparing && rule.second_answer => {
            let opened_one_line = events.first_note && declares_one_line(session);
            if opened_one_line || events.contradicted_only_line || events.low_confidence_only_line {
                true
            } else {
                return events.falsified.iter().find_map(|id| {
                    let under_line = session
                        .affected(id)
                        .iter()
                        .any(|node| session.on_only_line(node));
                    under_line
                        .then(|| second_answer(session, Some(id)))
                        .flatten()
                });
            }
        }
        NudgeCode::SecondAnswer
        | NudgeCode::FalsifiedDependency
        | NudgeCode::ConfidenceWithoutEvidence => false,
        NudgeCode::CriticalOpen => {
            comparing || events.became_ready || (events.critical_added && rule.requires.is_empty())
        }
        NudgeCode::Lopsided
        | NudgeCode::NoCounterEvidence
        | NudgeCode::AllStrong
        | NudgeCode::RunTheLeader => (comparing || events.became_ready) && rule.branch_nudges,
        NudgeCode::Budget => !comparing,
    };
    triggered
        .then(|| holds(session, code, &[], max_nodes))
        .flatten()
}

fn holds(
    session: &Session,
    code: NudgeCode,
    args: &[String],
    max_nodes: usize,
) -> Option<Vec<String>> {
    match code {
        NudgeCode::SecondAnswer => second_answer(session, args.get(1)),
        NudgeCode::FalsifiedDependency => {
            let id = args.first()?;
            let dependents = dependents(session, id);
            (is_falsified(session, id) && !dependents.is_empty())
                .then(|| std::iter::once(id.clone()).chain(dependents).collect())
        }
        NudgeCode::ConfidenceWithoutEvidence => {
            let id = args.first()?;
            session.branch(id)?.unexplained.then(|| vec![id.clone()])
        }
        NudgeCode::CriticalOpen => {
            let open = session.unverified(true);
            let id = args.first().or(open.first())?;
            open.contains(id).then(|| vec![id.clone()])
        }
        NudgeCode::Lopsided => lopsided(session),
        NudgeCode::AllStrong => comparison(session, all_strong(session)?),
        NudgeCode::RunTheLeader => session
            .leader()
            .filter(|leader| !session.branch_ran(leader))
            .map(|leader| vec![leader]),
        NudgeCode::NoCounterEvidence => {
            if session.branches.len() < 2
                || session
                    .branches
                    .iter()
                    .any(|branch| session.count_on(&branch.id, None) == 0)
            {
                return None;
            }
            let targets = session.standings().leading();
            (!targets.is_empty() && contradiction(session, &targets).is_none()).then_some(targets)
        }
        NudgeCode::Budget => (!session.nudges.budget_nudged
            && session.nodes.len() >= rules::node_budget(max_nodes))
        .then(Vec::new),
    }
}

fn second_answer(session: &Session, anchor: Option<&String>) -> Option<Vec<String>> {
    let next_id = session.next_branch_id();
    let anchored = anchor.is_none_or(|id| is_falsified(session, id));
    (session.only_line()
        && !next_id.is_empty()
        && anchored
        && !session
            .nodes_of(NodeKind::Rival)
            .any(|node| session.rival_valid(node)))
    .then(|| std::iter::once(next_id).chain(anchor.cloned()).collect())
}

fn dependents(session: &Session, id: &str) -> Vec<String> {
    session
        .affected(id)
        .into_iter()
        .filter(|dependent| {
            session
                .node(dependent)
                .is_none_or(|node| node.kind != NodeKind::Hypothesis)
        })
        .collect()
}

fn is_falsified(session: &Session, id: &str) -> bool {
    session
        .node(id)
        .is_some_and(|node| session.check_state(node) == Some(AssumptionState::Falsified))
}

fn declares_one_line(session: &Session) -> bool {
    let trunk = usize::from(rules::kind_rule(session.kind).trunk_is_line);
    session.branches.len() + trunk == 1
}

fn developed_alternative<'a>(session: &'a Session, target: &str) -> Option<&'a Node> {
    let promoted = session
        .nodes_of(NodeKind::Rival)
        .find(|node| session.rival_promoted(node));
    session.nodes.iter().find(|node| {
        let Some(id) = node.branch.as_deref() else {
            return false;
        };
        let relevant = match promoted {
            Some(rival) => session.branch(id).and_then(|b| b.from.as_ref()) == Some(&rival.id),
            None => id == target,
        };
        relevant
            && node.kind != NodeKind::Rival
            && (session.grounded(node)
                || (promoted.is_some()
                    && node.kind == NodeKind::Hypothesis
                    && session.cause_status(node) == CauseStatus::RuledOut))
    })
}

fn all_strong(session: &Session) -> Option<String> {
    if session.branches.len() < 2 || session.criteria.is_empty() {
        return None;
    }
    let leader = session.leader();
    session
        .branches
        .iter()
        .filter(|branch| leader.as_ref().is_none_or(|id| branch.id == *id))
        .filter(|branch| session.eligible(&branch.id))
        .find(|branch| {
            session.criteria.iter().all(|criterion| {
                session
                    .score(&criterion.id, &branch.id)
                    .is_some_and(|score| score.rating == Rating::Strong)
            })
        })
        .map(|branch| branch.id.clone())
}

fn lopsided(session: &Session) -> Option<Vec<String>> {
    if session.branches.len() < 2 {
        return None;
    }
    let counts: Vec<(&str, usize)> = session
        .branches
        .iter()
        .map(|branch| (branch.id.as_str(), session.count_on(&branch.id, None)))
        .collect();
    let total: usize = counts.iter().map(|(_, count)| count).sum();
    let max = counts.iter().map(|(_, count)| *count).max().unwrap_or(0);
    if total < rules::LOPSIDED_MIN_NODES || (max as f64) < rules::LOPSIDED_SHARE * total as f64 {
        return None;
    }
    let most = counts.iter().find(|(_, count)| *count == max)?.0;
    comparison(session, session.leader().unwrap_or_else(|| most.to_owned()))
}

fn comparison(session: &Session, chosen: String) -> Option<Vec<String>> {
    if !session.eligible(&chosen) {
        return None;
    }
    let (rival, criterion) = session
        .standings()
        .challengers(&chosen, &[])
        .into_iter()
        .find(|(rival, _)| !comparison_answered(session, &chosen, rival))?;
    Some([chosen, rival].into_iter().chain(criterion).collect())
}

fn on_target(session: &Session, id: &str, targets: &[String]) -> bool {
    session
        .node(id)
        .and_then(|node| node.branch.as_ref())
        .is_some_and(|branch| targets.contains(branch))
}

fn contradiction(session: &Session, targets: &[String]) -> Option<String> {
    session
        .links
        .iter()
        .find(|link| {
            link.kind == LinkKind::Contradicts
                && on_target(session, &link.to, targets)
                && session
                    .node(&link.from)
                    .is_some_and(|node| session.grounded(node))
        })
        .map(|link| link.id.clone())
}

fn touches(session: &Session, id: &str, targets: &[String]) -> bool {
    session
        .reached(id)
        .iter()
        .any(|branch| targets.contains(branch))
}

fn addresses_pair(
    targets: &[String],
    branch: Option<&String>,
    over: Option<&String>,
    kind: Option<NodeKind>,
) -> bool {
    let rival = targets.get(1);
    over.is_none_or(|id| Some(id) == rival)
        && ((branch == targets.first()
            && matches!(kind, Some(NodeKind::Note | NodeKind::Evidence)))
            || (branch == rival && kind == Some(NodeKind::Evidence)))
}

pub fn validate_answer(session: &Session, item: &Item) -> Result<(), Refusal> {
    let Some(id) = &item.answer_to else {
        return Ok(());
    };
    let q = session
        .nudges
        .challenges
        .iter()
        .find(|q| q.id == *id && q.state == ChallengeState::Open)
        .ok_or_else(|| {
            let open = session
                .nudges
                .challenges
                .iter()
                .filter(|q| q.state == ChallengeState::Open)
                .map(|q| q.id.clone())
                .collect::<Vec<_>>();
            Refusal::new(
                RefusalCode::BadItem,
                &[fill(rules::INVALID_ANSWER, &[rules::capped_or_none(&open)])],
            )
        })?;
    let branch = item
        .branch
        .as_ref()
        .and_then(|branch| session.find(branch, IdKind::Branch));
    let node_id = |raw: &str| session.find(raw, IdKind::Node);
    let node = item.node.as_deref().and_then(node_id);
    let linked = item.to.as_deref().and_then(node_id);
    let targets = &q.targets;
    let subject = targets.first();
    let supported = item.basis.is_some() && (!item.refs.is_empty() || !item.depends_on.is_empty());
    let rule = rules::nudge_rule(q.code);
    let response = rule.response;
    let valid = match response {
        Response::Check => item.op == OpKind::Check && node.as_ref() == subject,
        Response::CorrectPremise => {
            matches!(item.op, OpKind::Check | OpKind::Revise)
                && node.is_some_and(|id| targets.contains(&id))
        }
        Response::DevelopAlternative => match item.op {
            OpKind::Node => item.kind == Some(NodeKind::Rival) || branch.as_ref() == subject,
            OpKind::Revise => node
                .as_deref()
                .and_then(|id| session.node(id))
                .is_some_and(|n| n.kind == NodeKind::Rival),
            OpKind::Check => node.as_ref() == targets.get(1) && node.is_some(),
            OpKind::Branch => subject == Some(&session.next_branch_id()),
            OpKind::Promote => true,
            _ => false,
        },
        Response::Run | Response::SupportConfidence => {
            let matches_basis = response != Response::Run
                || measured(item.basis, item.subject)
                || item
                    .depends_on
                    .iter()
                    .filter_map(|id| node_id(id))
                    .any(|id| {
                        session
                            .node(&id)
                            .is_some_and(|n| n.measured() && session.grounded(n))
                    });
            match item.op {
                OpKind::Node => {
                    matches_basis
                        && (supported || !item.depends_on.is_empty())
                        && (branch.as_ref() == subject
                            || item
                                .supports
                                .iter()
                                .filter_map(|id| node_id(id))
                                .any(|id| touches(session, &id, targets)))
                }
                OpKind::Revise | OpKind::Check => {
                    matches_basis && node.is_some_and(|id| touches(session, &id, targets))
                }
                OpKind::Link => {
                    item.relation == Some(LinkKind::Supports)
                        && linked.is_some_and(|id| touches(session, &id, targets))
                }
                _ => false,
            }
        }
        Response::CompareRival | Response::ArgueRival => match item.op {
            OpKind::Node => {
                let over = item
                    .over
                    .as_ref()
                    .and_then(|id| session.find(id, IdKind::Branch));
                supported && addresses_pair(targets, branch.as_ref(), over.as_ref(), item.kind)
            }
            OpKind::Revise => node
                .as_ref()
                .and_then(|id| session.node(id))
                .is_some_and(|n| {
                    addresses_pair(targets, n.branch.as_ref(), n.over.as_ref(), Some(n.kind))
                }),
            OpKind::Score => branch.as_ref().is_some_and(|id| targets[..2].contains(id)),
            OpKind::Versus => {
                branch.as_ref() == targets.get(1)
                    && item
                        .over
                        .as_ref()
                        .and_then(|raw| session.find(raw, IdKind::Branch))
                        .as_ref()
                        == subject
            }
            _ => false,
        },
        Response::Reversal => match item.op {
            OpKind::Link => {
                item.relation == Some(LinkKind::Contradicts)
                    && linked.is_some_and(|id| on_target(session, &id, targets))
            }
            OpKind::Node => item
                .contradicts
                .iter()
                .filter_map(|id| node_id(id))
                .any(|id| on_target(session, &id, targets)),
            _ => false,
        },
        Response::Close => false,
    };
    if valid {
        return Ok(());
    }
    let example_args: Vec<&str> = std::iter::once(q.id.as_str())
        .chain(targets.iter().map(String::as_str))
        .collect();
    Err(Refusal::new(
        RefusalCode::BadItem,
        &[fill(
            rules::WRONG_ANSWER,
            &[q.id.as_str(), &capped(targets), rule.repair],
        )],
    )
    .or_example(&fill(rule.example, &example_args)))
}

fn comparison_note(node: &Node, chosen: &str, rival: &str) -> bool {
    node.branch.as_deref() == Some(chosen) && node.over.as_deref() == Some(rival)
}

fn comparison_answered(session: &Session, chosen: &str, rival: &str) -> bool {
    session
        .nodes_on(Some(chosen))
        .any(|node| comparison_note(node, chosen, rival) && session.grounded(node))
        || session.nudges.challenges.iter().any(|q| {
            matches!(q.code, NudgeCode::AllStrong | NudgeCode::Lopsided)
                && q.targets[0] == chosen
                && q.targets[1] == rival
                && q.state == ChallengeState::Answered
                && q.answered_by.as_deref().is_some_and(|id| {
                    session.node(id).is_some_and(|node| {
                        node.answer_to.as_ref() == Some(&q.id) && session.grounded(node)
                    }) || session.versus.iter().any(|v| v.id == id)
                        || session.scores.iter().any(|score| {
                            score.id == id
                                && rival_advantage(session, chosen, rival, &score.criterion)
                        })
                })
        })
}

fn rival_advantage(session: &Session, chosen: &str, rival: &str, criterion: &str) -> bool {
    session
        .score(criterion, rival)
        .zip(session.score(criterion, chosen))
        .is_some_and(|(r, c)| rules::points(r.rating) > rules::points(c.rating))
}

fn comparison_change(session: &Session, q: &Challenge, changes: &[Change]) -> Option<String> {
    let chosen = &q.targets[0];
    let rival = &q.targets[1];
    changes
        .iter()
        .find(|change| match change.item.op {
            OpKind::Node | OpKind::Revise => session.node(&change.id).is_some_and(|node| {
                (node.answer_to.as_ref() == Some(&q.id) || comparison_note(node, chosen, rival))
                    && session.grounded(node)
            }),
            OpKind::Score => session.scores.iter().any(|score| {
                score.id == change.id
                    && (score.branch == *chosen || score.branch == *rival)
                    && rival_advantage(session, chosen, rival, &score.criterion)
            }),
            OpKind::Versus => session
                .versus
                .iter()
                .any(|v| v.id == change.id && v.settles(&v.criterion, chosen, rival)),
            _ => false,
        })
        .map(|change| change.id.clone())
}

pub fn answered(session: &mut Session, changes: &[Change], record: Option<&Record>) {
    if changes.is_empty() && record.is_none() {
        return;
    }
    let kept = record.map(Record::selected);
    for index in 0..session.nudges.challenges.len() {
        let q = &session.nudges.challenges[index];
        if q.state == ChallengeState::Open || rules::nudge_rule(q.code).response == Response::Check
        {
            let mut answered_by = None;
            let state = disposition(
                session,
                q,
                changes,
                record,
                kept.as_deref(),
                &mut answered_by,
            );
            let q = &mut session.nudges.challenges[index];
            q.state = state;
            q.answered_by = answered_by;
        }
    }
}

fn observed_change(session: &Session, change: &Change, targets: &[String]) -> bool {
    let (source, target) = match change.item.op {
        OpKind::Node | OpKind::Revise | OpKind::Check => (&change.id, &change.id),
        OpKind::Link => {
            let Some(link) = session
                .links
                .iter()
                .find(|link| link.id == change.id && link.kind == LinkKind::Supports)
            else {
                return false;
            };
            (&link.from, &link.to)
        }
        _ => return false,
    };
    touches(session, target, targets)
        && session
            .node(source)
            .is_some_and(|node| session.grounded(node))
}

fn disposition(
    session: &Session,
    q: &Challenge,
    changes: &[Change],
    record: Option<&Record>,
    kept: Option<&[String]>,
    answered_by: &mut Option<String>,
) -> ChallengeState {
    use ChallengeState::{Answered, Open, Superseded};
    let targets = &q.targets;
    let named = |index: usize| session.node(&targets[index]);
    let accepted = match rules::nudge_rule(q.code).response {
        Response::Check => {
            *answered_by = named(0)
                .filter(|node| {
                    matches!(
                        session.check_state(node),
                        Some(AssumptionState::Falsified | AssumptionState::Verified)
                    )
                })
                .map(|n| n.id.clone());
            answered_by.is_some()
        }
        Response::CorrectPremise => {
            *answered_by = named(0)
                .filter(|node| session.check_state(node) == Some(AssumptionState::Verified))
                .map(|n| n.id.clone())
                .or_else(|| {
                    changes
                        .iter()
                        .find(|change| {
                            change.item.op == OpKind::Revise
                                && targets.contains(&change.id)
                                && change.item.text.is_some()
                                && session.node(&change.id).is_some_and(|node| {
                                    node.history.last().is_some_and(|old| old.text != node.text)
                                })
                        })
                        .map(|change| change.id.clone())
                });
            if answered_by.is_none()
                && record.is_some_and(|record| {
                    let rejected = session.rejected(record);
                    dependents(session, &targets[0])
                        .iter()
                        .all(|id| session.confined(id, &rejected))
                })
            {
                return Superseded;
            }
            answered_by.is_some()
        }
        Response::DevelopAlternative => {
            *answered_by = session
                .nodes_of(NodeKind::Rival)
                .find(|node| session.rival_valid(node))
                .or_else(|| developed_alternative(session, &targets[0]))
                .or_else(|| {
                    targets
                        .get(1)
                        .and_then(|id| session.node(id))
                        .filter(|node| session.check_state(node) == Some(AssumptionState::Verified))
                })
                .map(|node| node.id.clone());
            answered_by.is_some()
        }
        response @ (Response::SupportConfidence | Response::Run) => {
            let run = response == Response::Run;
            if run
                && kept.map_or_else(
                    || session.leader().as_ref() != targets.first(),
                    |ids| !ids.contains(&targets[0]),
                )
            {
                return Superseded;
            }
            let observation = changes
                .iter()
                .find(|change| observed_change(session, change, targets));
            if !run
                && observation.is_none()
                && changes
                    .iter()
                    .any(|change| change.item.op == OpKind::Confidence && change.id == targets[0])
                && session
                    .branch(&targets[0])
                    .is_none_or(|branch| !branch.unexplained)
            {
                return Superseded;
            }
            let backed = if run {
                session.branch_ran(&targets[0])
            } else {
                session.branch_supported(&targets[0])
            };
            if backed {
                *answered_by = observation.map(|change| change.id.clone());
            }
            backed && (run || answered_by.is_some())
        }
        Response::CompareRival | Response::ArgueRival => {
            let chosen = &targets[0];
            let rival = &targets[1];
            if kept.is_some_and(|ids| !ids.contains(chosen)) {
                return Superseded;
            }
            let standings = session.standings();
            let Some((_, edge)) = standings
                .challengers(chosen, kept.unwrap_or_default())
                .into_iter()
                .find(|(id, _)| id == rival)
            else {
                return Superseded;
            };
            if let Some(record) = record {
                compared(session, chosen, rival, edge.as_ref(), record)
            } else {
                *answered_by = comparison_change(session, q, changes);
                let addressed = answered_by.is_some();
                if !addressed
                    && standings
                        .leader()
                        .as_ref()
                        .is_some_and(|leader| leader != chosen)
                {
                    return Superseded;
                }
                addressed
            }
        }
        Response::Reversal => {
            if let (Some(record), Some(kept)) = (record, kept) {
                if !targets.iter().any(|id| kept.contains(id)) || session.others(kept).is_empty() {
                    return Superseded;
                }
                *answered_by = contradiction(session, kept);
                record.flip.is_some() || answered_by.is_some()
            } else {
                if *targets != session.standings().leading() {
                    return Superseded;
                }
                *answered_by = contradiction(session, targets);
                answered_by.is_some()
            }
        }
        Response::Close => record.is_some(),
    };
    if accepted { Answered } else { Open }
}

fn compared(
    session: &Session,
    chosen: &str,
    rival: &str,
    edge: Option<&String>,
    record: &Record,
) -> bool {
    let named = record.traps.iter().any(|(branch, _)| branch == rival);
    if !named {
        return false;
    }
    if let Some(id) = edge {
        return record.reasons.iter().any(|(criterion, _)| criterion == id);
    }
    comparison_evidence(session, chosen, rival)
}

pub(super) fn comparison_evidence(session: &Session, chosen: &str, rival: &str) -> bool {
    session.links.iter().any(|link| {
        link.kind == LinkKind::Contradicts
            && session
                .node(&link.to)
                .is_some_and(|node| node.branch.as_deref() == Some(chosen))
            && session
                .node(&link.from)
                .is_some_and(|node| node.branch.as_deref() == Some(rival) && session.grounded(node))
    }) || session
        .versus
        .iter()
        .any(|v| v.settles(&v.criterion, chosen, rival))
        || comparison_answered(session, chosen, rival)
}

pub(super) fn unexplained_rivals(session: &Session, record: &Record) -> Vec<(String, String)> {
    let kept = record.selected();
    let standings = session.standings();
    let mut pairs = Vec::new();
    for chosen in kept.iter().filter(|id| session.eligible(id)) {
        for (rival, edge) in standings.challengers(chosen, &kept) {
            if edge.is_none() && !comparison_evidence(session, chosen, &rival) {
                pairs.push((chosen.clone(), rival));
            }
        }
    }
    pairs
}

pub fn material_gaps(session: &Session, record: &Record) -> Vec<String> {
    let kept = record.selected();
    let mut gaps = Vec::new();
    let standings = session.standings();
    for chosen in &kept {
        for (rival, edge) in standings.challengers(chosen, &kept) {
            if compared(session, chosen, &rival, edge.as_ref(), record) {
                continue;
            }
            gaps.push(match edge {
                Some(id) => fill(rules::CRITERION_GAP, &[chosen, &rival, &id]),
                None => fill(rules::RIVAL_GAP, &[chosen, &rival]),
            });
        }
    }
    for q in &session.nudges.challenges {
        if q.state == ChallengeState::Open && rules::nudge_rule(q.code).material {
            gaps.push(fill(rules::GAP_UNANSWERED, &[&q.id]));
        }
    }
    gaps
}
