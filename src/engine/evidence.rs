use std::collections::HashMap;

use crate::model::{AssumptionState, Basis, ClaimType, Fit, LinkKind, Node, NodeKind, Session};

#[derive(Clone, Copy)]
struct Proof {
    ran: bool,
}

impl Session {
    pub fn rival_valid(&self, node: &Node) -> bool {
        node.kind == NodeKind::Rival && self.grounded(node)
    }

    pub fn grounded(&self, node: &Node) -> bool {
        self.standing(node, &mut HashMap::new()).is_some()
    }

    pub(crate) fn foretold(&self, statement: &Node, claim: &Node) -> bool {
        let before = |step: usize| step <= statement.checked_at;
        let mut links = self
            .links
            .iter()
            .filter(|link| link.from == statement.id && link.to == claim.id)
            .peekable();
        let worded = claim.stated_at > 0
            || claim
                .history
                .iter()
                .all(|revision| revision.text == claim.text);
        worded
            && before(claim.stated_at)
            && (links.peek().is_none() || links.any(|link| before(link.stated_at)))
    }

    pub(crate) fn holds_up(&self, node: &Node) -> bool {
        if node.basis.is_some() {
            self.grounded(node)
        } else {
            self.rests_on_proof(&node.depends_on)
        }
    }

    fn rests_on_proof(&self, premises: &[String]) -> bool {
        premises
            .iter()
            .all(|id| self.node(id).is_some_and(|node| self.grounded(node)))
    }

    pub fn check_state(&self, node: &Node) -> Option<AssumptionState> {
        let state = node.state?;
        if state == AssumptionState::Unverified
            || self.evidence(node, &mut HashMap::new()).is_none()
        {
            Some(AssumptionState::Unverified)
        } else {
            Some(state)
        }
    }

    pub fn fit(&self, requirement: &str, branch: &str) -> Option<Fit> {
        let entry = self.assessment(requirement, branch)?;
        let grounded = based(entry.basis, &entry.refs, &entry.depends_on)
            && self.rests_on_proof(&entry.depends_on);
        Some(if grounded { entry.fit } else { Fit::Unknown })
    }

    pub fn failed_requirements<'a>(&'a self, branch: &'a str) -> impl Iterator<Item = &'a str> {
        self.requirements
            .iter()
            .map(|requirement| requirement.id.as_str())
            .filter(move |id| self.fit(id, branch) == Some(Fit::Failed))
    }

    pub fn eligible(&self, branch: &str) -> bool {
        self.failed_requirements(branch).next().is_none()
    }

    pub fn branch_ran(&self, branch: &str) -> bool {
        self.branch_proof(branch, |proof| proof.ran)
    }

    pub fn branch_supported(&self, branch: &str) -> bool {
        self.branch_proof(branch, |_| true)
    }

    fn branch_proof(&self, branch: &str, accepts: impl Fn(Proof) -> bool) -> bool {
        let mut proofs = HashMap::new();
        self.nodes_on(Some(branch))
            .any(|node| self.standing(node, &mut proofs).is_some_and(&accepts))
    }

    fn standing<'a>(
        &'a self,
        node: &'a Node,
        proofs: &mut HashMap<&'a str, Option<Proof>>,
    ) -> Option<Proof> {
        if node.flagged {
            return None;
        }
        self.proof(node, proofs)
    }

    fn proof<'a>(
        &'a self,
        node: &'a Node,
        proofs: &mut HashMap<&'a str, Option<Proof>>,
    ) -> Option<Proof> {
        if node
            .state
            .is_some_and(|state| state != AssumptionState::Verified)
        {
            return None;
        }
        self.evidence(node, proofs)
    }

    fn evidence<'a>(
        &'a self,
        node: &'a Node,
        proofs: &mut HashMap<&'a str, Option<Proof>>,
    ) -> Option<Proof> {
        if let Some(proof) = proofs.get(node.id.as_str()) {
            return *proof;
        }
        if node.kind == NodeKind::Rival && !complete_exclusion(node) {
            return None;
        }
        let mut supports: Vec<&String> = self
            .links
            .iter()
            .filter(|link| link.kind == LinkKind::Supports && link.to == node.id)
            .map(|link| &link.from)
            .collect();
        let mut premises: Vec<&String> = node.depends_on.iter().collect();
        if node.basis.is_none() {
            premises.append(&mut supports);
        }
        let grounded = match node.basis {
            None => {
                !premises.is_empty()
                    && node
                        .history
                        .iter()
                        .all(|revision| revision.text == node.text && revision.row == node.row)
            }
            basis => based(basis, &node.refs, &node.depends_on),
        };
        if !grounded {
            return None;
        }
        proofs.insert(&node.id, None);
        let proof = self.premised(node.measured(), &premises, &supports, proofs);
        proofs.insert(&node.id, proof);
        proof
    }

    fn premised<'a>(
        &'a self,
        ran: bool,
        premises: &[&'a String],
        supports: &[&'a String],
        proofs: &mut HashMap<&'a str, Option<Proof>>,
    ) -> Option<Proof> {
        let mut proof = Proof { ran };
        for id in premises {
            proof.ran |= self.proof(self.node(id)?, proofs)?.ran;
        }
        for node in supports.iter().filter_map(|id| self.node(id)) {
            proof.ran |= self.proof(node, proofs).is_some_and(|proof| proof.ran);
        }
        Some(proof)
    }
}

pub(super) fn based(basis: Option<Basis>, refs: &[String], depends_on: &[String]) -> bool {
    match basis {
        Some(Basis::Ran | Basis::Read) => !refs.is_empty(),
        Some(Basis::Derived) => !depends_on.is_empty(),
        None => false,
    }
}

fn complete_exclusion(node: &Node) -> bool {
    let (Some(prediction), Some(observation)) = (&node.prediction, &node.observation) else {
        return false;
    };
    !prediction
        .split_whitespace()
        .eq(observation.split_whitespace())
        && !node.refs.is_empty()
        && matches!(
            (node.claim_type, node.basis),
            (Some(ClaimType::Fact), Some(_)) | (Some(ClaimType::Behavior), Some(Basis::Ran))
        )
}
