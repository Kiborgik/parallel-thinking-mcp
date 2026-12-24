use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::model::{
    Basis, CheckResult, ClaimType, Fit, Kind, LinkKind, NodeKind, Rating, RowFields, Subject,
    VerdictKind,
};
use crate::rules::{self, schema};
use crate::variants::all_variants;

#[derive(Clone, Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(inline)]
pub struct Alternative {
    pub label: String,
    #[schemars(description = schema::HYPOTHESIS)]
    pub hypothesis: String,
}

#[derive(Clone, Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct StartInput {
    pub problem: String,
    pub kind: Kind,
    pub project: Option<String>,
    pub milestone: Option<String>,
    #[serde(default)]
    #[schemars(description = schema::CRITERIA)]
    pub criteria: Vec<String>,
    #[serde(default)]
    #[schemars(description = schema::LENSES)]
    pub lenses: Vec<String>,
    #[serde(default)]
    #[schemars(description = schema::ALTERNATIVES)]
    pub alternatives: Vec<Alternative>,
    #[serde(default)]
    #[schemars(description = schema::REQUIREMENTS)]
    pub requirements: Vec<String>,
}

all_variants! {
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
    #[serde(rename_all = "lowercase")]
    #[schemars(inline)]
    pub enum OpKind {
        Promote,
        Branch,
        #[default]
        Node,
        Link,
        Check,
        Score,
        Walk,
        Revise,
        Criterion,
        Lens,
        Confidence,
        Versus,
        Requirement,
        Assess,
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(inline)]
pub struct Item {
    pub target_kind: Option<Kind>,
    #[schemars(description = schema::ANSWER_TO)]
    pub answer_to: Option<String>,
    #[schemars(description = schema::RIVAL_ONLY)]
    pub claim_type: Option<ClaimType>,
    #[schemars(description = schema::RIVAL_ONLY)]
    pub prediction: Option<String>,
    #[schemars(description = schema::RIVAL_ONLY)]
    pub observation: Option<String>,
    #[schemars(description = schema::KEY)]
    pub key: Option<String>,
    #[schemars(description = rules::op_description())]
    pub op: OpKind,
    pub label: Option<String>,
    #[schemars(description = schema::HYPOTHESIS)]
    pub hypothesis: Option<String>,
    pub from: Option<String>,
    pub to: Option<String>,
    #[schemars(description = schema::RELATION)]
    pub relation: Option<LinkKind>,
    pub branch: Option<String>,
    pub kind: Option<NodeKind>,
    #[schemars(description = schema::TEXT)]
    pub text: Option<String>,
    pub confidence: Option<f64>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[schemars(description = schema::REFS)]
    pub refs: Vec<String>,
    #[schemars(description = schema::BASIS)]
    pub basis: Option<Basis>,
    #[schemars(description = schema::SUBJECT)]
    pub subject: Option<Subject>,
    #[serde(default, alias = "dependsOn", skip_serializing_if = "Vec::is_empty")]
    #[schemars(description = schema::DEPENDS_ON)]
    pub depends_on: Vec<String>,
    #[serde(default)]
    pub critical: bool,
    #[schemars(description = schema::CHECK)]
    pub check: Option<String>,
    #[schemars(description = schema::ROW)]
    pub row: Option<RowFields>,
    #[schemars(description = schema::AFTER)]
    pub after: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[schemars(description = schema::SUPPORTS)]
    pub supports: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[schemars(description = schema::CONTRADICTS)]
    pub contradicts: Vec<String>,
    #[schemars(description = schema::OVER)]
    pub over: Option<String>,
    #[serde(default)]
    #[schemars(description = schema::EVEN)]
    pub even: bool,
    pub node: Option<String>,
    #[schemars(description = schema::RESULT)]
    pub result: Option<CheckResult>,
    pub r#ref: Option<String>,
    pub criterion: Option<String>,
    pub rating: Option<Rating>,
    pub reason: Option<String>,
    pub lens: Option<String>,
    pub note: Option<String>,
    pub requirement: Option<String>,
    #[schemars(description = schema::FIT)]
    pub fit: Option<Fit>,
}

#[derive(Clone, Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(inline)]
pub struct Part {
    pub branch: String,
    pub part: String,
}

#[derive(Clone, Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(inline)]
pub struct Reason {
    pub criterion: String,
    pub reason: String,
}

#[derive(Clone, Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(inline)]
pub struct Trap {
    pub branch: String,
    pub trap: String,
}

macro_rules! brings {
    ($($field:ident),* $(,)?) => {
        #[derive(Clone, Debug, Default, Deserialize, JsonSchema)]
        #[serde(deny_unknown_fields)]
        #[schemars(inline)]
        pub struct Brings {
            $(
                #[serde(default)]
                pub $field: Vec<String>,
            )*
        }

        impl Brings {
            pub fn labelled(self) -> Vec<(&'static str, Vec<String>)> {
                vec![$((stringify!($field), self.$field)),*]
            }
        }
    };
}

brings!(declarations, owners, checks, runs);

#[derive(Clone, Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ConcludeInput {
    #[serde(default)]
    #[schemars(description = schema::REQUIRE_RESOLVED)]
    pub require_resolved: bool,
    #[serde(default)]
    pub inconclusive: bool,
    #[schemars(description = rules::LIVE_HANDLE)]
    pub session: String,
    pub summary: String,
    pub verdict: Option<VerdictKind>,
    pub chosen: Option<String>,
    #[serde(default)]
    pub parts: Vec<Part>,
    pub framing: Option<String>,
    #[serde(default)]
    #[schemars(description = schema::REASONS)]
    pub reasons: Vec<Reason>,
    #[schemars(description = schema::FLIP)]
    pub flip: Option<String>,
    #[serde(default)]
    #[schemars(description = schema::TRAPS)]
    pub traps: Vec<Trap>,
    #[serde(default)]
    pub brings: Brings,
    #[serde(default, alias = "checkItems")]
    #[schemars(description = schema::CHECK_ITEMS)]
    pub check_items: Vec<String>,
    #[serde(default, alias = "ownerQuestions")]
    pub owner_questions: Vec<String>,
    #[serde(default)]
    #[schemars(description = schema::CAUSES)]
    pub causes: Vec<String>,
}

#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema, clap::ValueEnum,
)]
#[serde(rename_all = "lowercase")]
#[schemars(inline)]
pub enum View {
    #[default]
    Brief,
    Full,
    Branch,
    #[schemars(skip)]
    Markdown,
}
