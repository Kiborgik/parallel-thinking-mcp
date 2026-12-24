use std::collections::HashSet;

use super::{VERDICT_CHOSEN, VERDICT_FRAMING, VERDICT_PARTS, row};
use crate::model::{Record, VerdictKind};

pub struct VerdictRule {
    pub verdict: VerdictKind,
    pub named: fn(&Record) -> usize,
    pub minimum: usize,
    pub gap: &'static str,
    pub needs_flip: bool,
}

pub const VERDICTS: [VerdictRule; 3] = [
    VerdictRule {
        verdict: VerdictKind::Pick,
        named: |record| usize::from(record.chosen.is_some()),
        minimum: 1,
        gap: VERDICT_CHOSEN,
        needs_flip: true,
    },
    VerdictRule {
        verdict: VerdictKind::Merge,
        named: |record| {
            let branches: HashSet<&String> = record.parts.iter().map(|(id, _)| id).collect();
            branches.len()
        },
        minimum: 2,
        gap: VERDICT_PARTS,
        needs_flip: true,
    },
    VerdictRule {
        verdict: VerdictKind::Reframe,
        named: |record| usize::from(record.framing.is_some()),
        minimum: 1,
        gap: VERDICT_FRAMING,
        needs_flip: false,
    },
];

pub fn verdict_rule(verdict: VerdictKind) -> &'static VerdictRule {
    row(&VERDICTS, verdict, |rule| rule.verdict)
}
