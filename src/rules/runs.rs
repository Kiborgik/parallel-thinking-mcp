use super::{Wording, wording};
use crate::variants::all_variants;

all_variants! {
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum RunStep { Separate, Test, Repeat, Vouch, Divide, Confirm }
}

pub const RULED_OUT_BY: &str = "{0} by {1}";
pub const RESULT_FLIPPED: &str = "{0} changed from {1} to {2}: if the code changed, send the old result again and use a new statement; if not, it is flaky";

pub fn run_text(step: RunStep) -> &'static str {
    wording(Wording::Run(step))
}
