use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::bank::{Kind, is_right, multi_marks};

/// How one paper is marked. `num_max` is how many numericals count in each subject.
#[derive(Serialize, Deserialize, Clone)]
pub struct Rules {
    pub right: i32,
    pub wrong: i32,
    pub num_wrong: i32,
    pub num_max: Option<usize>,
}

/// How the current exam is marked, used for custom papers and practice.
pub const CURRENT: Rules = Rules { right: 4, wrong: -1, num_wrong: -1, num_max: None };

pub struct Given<'a> {
    pub subject: &'a str,
    pub kind: Kind,
    pub answer: Option<&'a str>,
    pub value: &'a str,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    Right,
    Wrong,
    Blank,
    NotMarked,
}

/// Marks a paper whose items are in paper order. Gives each item's outcome and marks, the score, and
/// the most the paper could score. A question without a verified answer counts nowhere.
pub fn mark(rules: &Rules, items: &[Given]) -> (Vec<(Outcome, i32)>, i32, i32) {
    let limit = rules.num_max.unwrap_or(usize::MAX);
    let mut answered: HashMap<&str, usize> = HashMap::new();
    let mut offered: HashMap<&str, usize> = HashMap::new();
    let mut max = 0;
    let outcomes: Vec<_> = items
        .iter()
        .map(|item| {
            let Some(answer) = item.answer else {
                return (Outcome::NotMarked, 0);
            };
            let numerical = item.kind == Kind::Num;
            if !numerical || takes_place(&mut offered, item.subject, limit) {
                max += rules.right;
            }
            if item.value.is_empty() {
                (Outcome::Blank, 0)
            } else if numerical && !takes_place(&mut answered, item.subject, limit) {
                (Outcome::NotMarked, 0)
            } else if is_right(item.kind, answer, item.value) {
                (Outcome::Right, rules.right)
            } else if item.kind == Kind::Multi {
                (Outcome::Wrong, multi_marks(answer, item.value) as i32)
            } else {
                (Outcome::Wrong, if numerical { rules.num_wrong } else { rules.wrong })
            }
        })
        .collect();
    let score = outcomes.iter().map(|(_, marks)| marks).sum();
    (outcomes, score, max)
}

fn takes_place<'a>(used: &mut HashMap<&'a str, usize>, subject: &'a str, limit: usize) -> bool {
    let used = used.entry(subject).or_default();
    *used += 1;
    *used <= limit
}
