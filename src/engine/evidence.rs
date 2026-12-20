use std::collections::HashMap;

use crate::model::{AssumptionState, Basis, ClaimType, LinkKind, Node, NodeKind, Session};

#[derive(Clone, Copy)]
struct Proof {
    ran: bool,
}

impl Session {
    pub fn rival_valid(&self, node: &Node) -> bool {
        node.kind == NodeKind::Rival && self.grounded(node)
    }

    pub fn grounded(&self, node: &Node) -> bool {
        self.proof(node, &mut HashMap::new()).is_some()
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

    pub fn branch_ran(&self, branch: &str) -> bool {
        self.branch_proof(branch, |proof| proof.ran)
    }

    pub fn branch_supported(&self, branch: &str) -> bool {
        self.branch_proof(branch, |_| true)
    }

    fn branch_proof(&self, branch: &str, accepts: impl Fn(Proof) -> bool) -> bool {
        let mut proofs = HashMap::new();
        self.nodes_on(Some(branch))
            .any(|node| self.proof(node, &mut proofs).is_some_and(&accepts))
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
        let supports = self
            .links
            .iter()
            .filter(|link| link.kind == LinkKind::Supports && link.to == node.id)
            .map(|link| &link.from);
        let mut premises = node.depends_on.iter().chain(supports).peekable();
        let linked = premises.peek().is_some();
        let grounded = match node.basis {
            Some(Basis::Ran | Basis::Read) => !node.refs.is_empty(),
            Some(Basis::Derived) => !node.depends_on.is_empty(),
            None => {
                linked
                    && node
                        .history
                        .iter()
                        .all(|revision| revision.text == node.text && revision.row == node.row)
            }
        };
        if !grounded {
            return None;
        }
        let mut proof = Proof {
            ran: node.basis == Some(Basis::Ran),
        };
        if linked {
            proofs.insert(&node.id, None);
            for id in premises {
                proof.ran |= self.proof(self.node(id)?, proofs)?.ran;
            }
            proofs.insert(&node.id, Some(proof));
        }
        Some(proof)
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
