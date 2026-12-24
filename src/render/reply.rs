use super::{RANGE, SEPARATOR, cause_text, either};
use crate::engine::{Applied, Nudge, Progress, Refusal};
use crate::model::{Session, wire};
use crate::rules::{self, capped, capped_by, fill};

pub fn progress_line(progress: &Progress) -> String {
    status_line(progress, progress.comparison.as_deref())
}

fn status_line(progress: &Progress, comparison: Option<&str>) -> String {
    let mut parts: Vec<String> = progress
        .measures
        .iter()
        .filter(|measure| measure.total > 0)
        .map(|measure| {
            let rule = rules::requirement(measure.requirement);
            if rule.minimum && measure.done >= measure.total {
                format!("{} {}", rule.label, measure.done)
            } else {
                format!("{} {}/{}", rule.label, measure.done, measure.total)
            }
        })
        .collect();
    if !progress.unverified.is_empty() {
        let settled = progress.critical.is_empty();
        let template = either(settled, rules::UNVERIFIED, rules::UNVERIFIED_CRITICAL);
        parts.push(fill(
            template,
            &[
                progress.unverified.len().to_string(),
                progress.critical.len().to_string(),
            ],
        ));
    }
    let causes = &progress.table.causes;
    let mut flagged = progress.flagged.clone();
    flagged.retain(|id| progress.table.cause(id).is_none());
    if !flagged.is_empty() {
        parts.push(format!("{}: {}", rules::label::FLAGGED, capped(&flagged)));
    }
    if !causes.is_empty() {
        parts.push(fill(
            rules::TEST_COUNTS,
            &[
                progress.planned.to_string(),
                progress.attempted.to_string(),
                progress.checked.to_string(),
            ],
        ));
        parts.extend(cause_line(progress));
    }
    parts.extend(comparison.map(str::to_string));
    parts.push(next_step(progress));
    parts.retain(|part| !part.is_empty());
    parts.join(SEPARATOR)
}

fn cause_line(progress: &Progress) -> Option<String> {
    let statuses: Vec<_> = progress
        .table
        .in_play_first()
        .into_iter()
        .map(|cause| format!("{} {}", cause.id, cause_text(cause)))
        .collect();
    (!statuses.is_empty()).then(|| capped(&statuses))
}

fn next_step(progress: &Progress) -> String {
    if progress.concluded {
        rules::CONCLUDED.to_string()
    } else if progress.ready && progress.ruled_out {
        rules::RULED_OUT.to_string()
    } else if progress.ready
        && let Some(run) = &progress.run
    {
        let named = [&run.checks, &run.causes, &run.against];
        fill(rules::run_text(run.step), &named.map(|ids| capped(ids)))
    } else if progress.ready && progress.blocked {
        rules::NO_ELIGIBLE.to_string()
    } else if progress.ready && !progress.unsupported.is_empty() {
        fill(rules::GAP_SUPPORT, &[capped(&progress.unsupported)])
    } else if progress.ready {
        let next = progress
            .conclude
            .clone()
            .unwrap_or_else(|| rules::READY.to_string());
        if progress.critical.is_empty() {
            next
        } else {
            fill(
                rules::READY_WITH_CRITICAL,
                &[capped(&progress.critical), next],
            )
        }
    } else {
        progress
            .measures
            .iter()
            .find_map(|measure| measure.next())
            .map(|next| fill(rules::NEXT, &[next]))
            .unwrap_or_default()
    }
}

fn footer(mut lines: Vec<String>, status: String, nudge: Option<&Nudge>) -> String {
    lines.push(status);
    lines.extend(nudge.map(|nudge| {
        format!(
            "{}{} {}: {}",
            rules::QUESTION_MARK,
            nudge.id,
            rules::challenge_tag(nudge.code),
            nudge.question
        )
    }));
    lines.retain(|line| !line.is_empty());
    lines.join("\n")
}

pub(super) fn with_footer(
    lines: Vec<String>,
    progress: &Progress,
    nudge: Option<&Nudge>,
) -> String {
    footer(lines, progress_line(progress), nudge)
}

pub(super) fn grid_footer(
    lines: Vec<String>,
    progress: &Progress,
    nudge: Option<&Nudge>,
) -> String {
    footer(lines, status_line(progress, None), nudge)
}

pub fn write(changes: &Applied, progress: &Progress, nudge: Option<&Nudge>) -> String {
    let mut head: Vec<String> = ranges(&changes.created)
        .iter()
        .map(|id| format!("{}{id}", rules::CREATED_MARK))
        .collect();
    if let Some(kind) = changes
        .changes
        .iter()
        .find_map(|change| change.item.target_kind)
    {
        head.push(fill(rules::PROMOTED_KIND, &[wire(&kind)]));
    }
    let counts = [
        (changes.updated, rules::UPDATED),
        (changes.replayed, rules::REPLAYED),
    ];
    head.extend(
        counts
            .iter()
            .filter(|(count, _)| *count > 0)
            .map(|(count, template)| fill(template, &[count.to_string()])),
    );
    let head = head.join(" ");
    let full = with_footer(
        vec![
            head.clone(),
            capped_by(&changes.notes, rules::LIST_SEPARATOR),
        ],
        progress,
        nudge,
    );
    if full.len() <= rules::WRITE_REPLY_BUDGET {
        return full;
    }
    let essential = |causes: Option<String>| {
        let settled = progress.comparison.iter().cloned().chain(causes);
        settled
            .chain([next_step(progress)])
            .collect::<Vec<_>>()
            .join(SEPARATOR)
    };
    let next = essential(cause_line(progress));
    if !changes.notes.is_empty() {
        let noted = |next: String| {
            let head = vec![head.clone(), first_note(&changes.notes)];
            Some(footer(head, next, nudge)).filter(|text| text.len() <= rules::WRITE_REPLY_BUDGET)
        };
        if let Some(text) = noted(next.clone()).or_else(|| noted(essential(None))) {
            return text;
        }
    }
    let judged = footer(vec![head.clone()], next, nudge);
    if judged.len() <= rules::WRITE_REPLY_BUDGET {
        return judged;
    }
    let terse = footer(vec![head.clone()], essential(None), nudge);
    if terse.len() <= rules::WRITE_REPLY_BUDGET
        || !progress.ready
        || progress.ruled_out
        || progress.run.is_some()
    {
        return terse;
    }
    let mut steps: Vec<_> = progress.comparison.iter().cloned().collect();
    if !progress.critical.is_empty() {
        steps.push(format!(
            "{} {}",
            rules::label::CRITICAL,
            capped(&progress.critical)
        ));
    }
    steps.push(if progress.unsupported.is_empty() {
        rules::READY.to_string()
    } else {
        next_step(progress)
    });
    footer(vec![head], steps.join(SEPARATOR), nudge)
}

fn first_note(notes: &[String]) -> String {
    match notes {
        [] => String::new(),
        [only] => only.clone(),
        [first, rest @ ..] => format!("{first} {}", fill(rules::MORE, &[rest.len().to_string()])),
    }
}

fn split_id(id: &str) -> Option<(&str, usize)> {
    let digits = id.find(|c: char| c.is_ascii_digit())?;
    let number = id[digits..].parse().ok()?;
    Some((&id[..digits], number))
}

fn follows(previous: &str, id: &str) -> bool {
    match (split_id(previous), split_id(id)) {
        (Some((prefix, number)), Some((next_prefix, next))) => {
            prefix == next_prefix && next == number + 1
        }
        _ => false,
    }
}

fn ranges(ids: &[String]) -> Vec<String> {
    let ordered = runs(ids);
    if ordered.len() <= rules::LIST_CAP {
        return ordered;
    }
    let mut groups: Vec<(&str, Vec<&String>)> = Vec::new();
    for id in ids {
        let prefix = split_id(id).map_or(id.as_str(), |(prefix, _)| prefix);
        match groups.iter_mut().find(|(group, _)| *group == prefix) {
            Some((_, members)) => members.push(id),
            None => groups.push((prefix, vec![id])),
        }
    }
    runs(groups.into_iter().flat_map(|(_, members)| members))
}

fn runs<'a>(ids: impl IntoIterator<Item = &'a String>) -> Vec<String> {
    let mut runs: Vec<(String, String, usize)> = Vec::new();
    for id in ids {
        match runs.last_mut() {
            Some((_, last, length)) if follows(last, id) => {
                *last = id.clone();
                *length += 1;
            }
            _ => runs.push((id.clone(), id.clone(), 1)),
        }
    }
    runs.into_iter()
        .map(|(first, last, length)| {
            if length == 1 {
                first
            } else {
                format!("{first}{RANGE}{last}")
            }
        })
        .collect()
}

pub fn started(session: &Session, created: &[String], progress: &Progress) -> String {
    [
        super::with_labels(
            session,
            fill(rules::STARTED, &[session.id.clone(), wire(&session.kind)]),
        ),
        rules::kind_rule(session.kind).playbook.to_string(),
        write(
            &Applied {
                created: created.to_vec(),
                ..Applied::default()
            },
            progress,
            None,
        ),
    ]
    .join("\n")
}

pub fn refusal(refusal: &Refusal) -> String {
    let prefix = refusal
        .item
        .as_ref()
        .map(|item| fill(rules::ITEM_PREFIX, &[item]))
        .unwrap_or_default();
    let example = refusal
        .example
        .as_ref()
        .map(|example| fill(rules::EXAMPLE, &[example]))
        .unwrap_or_default();
    format!(
        "{prefix}{}{example}",
        fill(rules::refusal_template(refusal.code), &refusal.args)
    )
}
