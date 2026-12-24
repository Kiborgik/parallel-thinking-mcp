use super::NudgeCode;
use crate::variants::all_variants;

all_variants! {
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum Response {
        CorrectPremise,
        DevelopAlternative,
        SupportConfidence,
        CompareRival,
        Run,
        ArgueRival,
        Reversal,
        Check,
        Close,
    }
}

pub struct NudgeRule {
    pub code: NudgeCode,
    pub repeats: bool,
    pub material: bool,
    pub response: Response,
    pub question: &'static str,
    pub repair: &'static str,
    pub example: &'static str,
}

pub const CHALLENGE_TAGS: [(bool, &str); 2] = [(true, "required"), (false, "optional")];

pub const QUESTION_PREFIX: &str = "q";
pub const RIVAL_EDGE: &str = "How does {0} beat {1}'s advantage on {2}?";
pub const MISSING_EDGE: &str = "add a grounded note on {0}, over={1}: why {1} wins nothing";
pub const TIED_RIVALS: &str = "Challenge {0} against {1}";
pub const EDGE: &str = "{0} on {1}";
pub const NO_EDGE: &str = "{0} (note with over={0})";
pub const RIVAL_GAP: &str = "Cite a counterexample or explain why no criterion favors {1} in a grounded note on {0} with over={1}";
pub const RIVAL_NOTE: &str = r#"{"op":"node","kind":"note","branch":"{0}","over":"{1}","text":"…","refs":["…"],"basis":"read"}"#;
pub const CRITERION_GAP: &str = "{0} vs {1} needs a comparison on {2}";
pub const NUDGES: [NudgeRule; 9] = [
    NudgeRule {
        code: NudgeCode::FalsifiedDependency,
        repeats: true,
        material: true,
        response: Response::CorrectPremise,
        repair: "Check the premise, revise an affected node or reject the branch resting on it.",
        question: "{0} is false. What changes for {1}?",
        example: r#"{"op":"check","node":"{1}","result":"verified","ref":"…","basis":"read","answer_to":"{0}"}"#,
    },
    NudgeRule {
        code: NudgeCode::SecondAnswer,
        repeats: true,
        material: true,
        response: Response::DevelopAlternative,
        repair: "Supply a grounded rival or develop the named alternative.",
        question: "What second answer survives? Develop {0} or rule it out with a prediction, observation, claim_type, ref and basis.",
        example: r#"{"op":"node","kind":"rival","text":"the second answer","prediction":"what it predicts","observation":"what you observed instead","claim_type":"fact","refs":["…"],"basis":"read","answer_to":"{0}"}"#,
    },
    NudgeRule {
        code: NudgeCode::ConfidenceWithoutEvidence,
        repeats: true,
        material: false,
        response: Response::SupportConfidence,
        repair: "Link current evidence to the named branch.",
        question: "What observation raised confidence in {0}?",
        example: r#"{"op":"node","kind":"evidence","branch":"{1}","text":"…","refs":["…"],"basis":"read","answer_to":"{0}"}"#,
    },
    NudgeRule {
        code: NudgeCode::AllStrong,
        repeats: false,
        material: true,
        response: Response::CompareRival,
        repair: "Give a criterion the rival wins or cite a grounded note on the first branch with over naming the second.",
        question: "{0} is strong throughout. Where could {1} win? Cite why none applies in a note on {0} with over={1}.",
        example: r#"{"op":"node","kind":"note","branch":"{1}","over":"{2}","text":"…","refs":["…"],"basis":"read","answer_to":"{0}"}"#,
    },
    NudgeRule {
        code: NudgeCode::RunTheLeader,
        repeats: false,
        material: false,
        response: Response::Run,
        repair: "Optional: attach or link a measured run on the named branch when one can run. It does not block a close.",
        question: "Can a run measure {0}? Attach its result, or leave this open.",
        example: r#"{"op":"node","kind":"evidence","branch":"{1}","text":"…","refs":["…"],"basis":"ran","subject":"proposal","answer_to":"{0}"}"#,
    },
    NudgeRule {
        code: NudgeCode::Lopsided,
        repeats: false,
        material: true,
        response: Response::ArgueRival,
        repair: "Ground the second branch or compare the named pair.",
        question: "What is the strongest case for {1} against {0}?",
        example: r#"{"op":"node","kind":"evidence","branch":"{2}","text":"…","refs":["…"],"basis":"read","answer_to":"{0}"}"#,
    },
    NudgeRule {
        code: NudgeCode::NoCounterEvidence,
        repeats: false,
        material: true,
        response: Response::Reversal,
        repair: "Link counter-evidence to a selected node or use flip at conclusion for a hypothetical reversal.",
        question: "What speaks against {0}? Link contradicts now or send flip to conclude.",
        example: r#"{"op":"node","kind":"evidence","text":"…","refs":["…"],"basis":"read","contradicts":["{1}1"],"answer_to":"{0}"}"#,
    },
    NudgeRule {
        code: NudgeCode::CriticalOpen,
        repeats: false,
        material: true,
        response: Response::Check,
        repair: "Use check on the named assumption with result, ref and basis.",
        question: "Which read or run settles {0}?",
        example: r#"{"op":"check","node":"{1}","result":"verified","ref":"…","basis":"read","answer_to":"{0}"}"#,
    },
    NudgeRule {
        code: NudgeCode::Budget,
        repeats: true,
        material: false,
        response: Response::Close,
        repair: "Concluding answers the budget reminder. Omit answer_to.",
        question: "Is it ready to conclude?",
        example: r#"{"session":"<handle>","summary":"…"}"#,
    },
];
