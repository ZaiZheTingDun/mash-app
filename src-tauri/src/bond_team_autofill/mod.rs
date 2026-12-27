//! Pure formation planning. No Tauri handles, catalog I/O or project persistence.
pub(crate) mod rules;
mod solver;

use crate::{EmptyGrandMode, GrandClass};
use rules::{Effect, Equipment, Member};

#[derive(Clone, Debug)]
pub(crate) struct Copy {
    pub instance: u64,
    pub equipment: Equipment,
}

#[derive(Clone, Default, Debug)]
pub(crate) struct Slot {
    pub id: String,
    pub member: Option<Member>,
    pub equipment: Option<Copy>,
    pub empty_mode: EmptyGrandMode,
    pub reward_open: bool,
    pub reward: Option<Copy>,
}

#[derive(Clone)]
pub(crate) struct SolveInput {
    pub slots: Vec<Slot>,
    pub support: usize,
    /// Indices of existing owned members whose combined earnings take priority.
    pub priority: std::collections::BTreeSet<usize>,
    pub borrowed: Vec<Effect>,
    pub members: Vec<Member>,
    pub crowned: std::collections::BTreeSet<u32>,
    pub copies: Vec<Copy>,
    pub grand: Option<GrandClass>,
    pub cap: u32,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct Change {
    pub slot: String,
    pub member: Option<Member>,
    pub equipment: Option<Copy>,
    pub reward: Option<Copy>,
    pub added_grand: bool,
    pub before: u64,
    pub after: u64,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct SolveResult {
    pub changes: Vec<Change>,
    pub before_cost: u32,
    pub after_cost: u32,
    pub conflicts: Vec<String>,
    pub branches: usize,
    pub visited: u64,
    pub pruned: u64,
}

fn allowed(grand: Option<GrandClass>, member: &Member) -> bool {
    use GrandClass::*;
    match grand {
        None => true,
        Some(Extra1Fire | Extra1Earth) => matches!(
            member.class.as_str(),
            "Shielder" | "Ruler" | "Moon Cancer" | "Avenger"
        ),
        Some(Extra2Wind | Extra2Water) => matches!(
            member.class.as_str(),
            "Alterego" | "Pretender" | "Foreigner" | "Beast"
        ),
        Some(class) => member.class == format!("{class:?}"),
    }
}

pub(crate) fn solve(input: &SolveInput) -> SolveResult {
    solver::search(input)
}

#[cfg(test)]
mod tests;
