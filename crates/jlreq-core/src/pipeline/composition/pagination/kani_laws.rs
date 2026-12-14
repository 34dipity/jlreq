// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

use super::{Ceilings, Path, SearchCost, cost_sum};
use crate::pipeline::cost::COST_CEILING;

fn cost() -> SearchCost {
    let overrun: u64 = kani::any();
    let rest: u64 = kani::any();
    kani::assume(overrun <= COST_CEILING && rest <= COST_CEILING);
    SearchCost { overrun, rest }
}

#[kani::proof]
#[kani::unwind(2)]
fn a_retained_order_stays_optimal_for_a_common_suffix() {
    let suffix = cost();
    let mut left = Path {
        cost: cost(),
        space: u128::from(kani::any::<u64>()),
        ..Path::default()
    };
    let mut right = Path {
        cost: cost(),
        space: u128::from(kani::any::<u64>()),
        ..Path::default()
    };
    let goal = cost_sum(right.cost, suffix);
    let capped = Ceilings {
        overrun: goal.overrun == COST_CEILING,
        rest: goal.rest == COST_CEILING,
    };
    let retained = left.compare(&right, capped).is_le();
    let changed = left.compare(&right, Ceilings::default()).is_gt();
    left.cost = cost_sum(left.cost, suffix);
    right.cost = goal;
    let optimal = left.compare(&right, Ceilings::default()).is_le();
    kani::assert(
        !retained || optimal,
        "jlreq-law-assertion:preserve-the-optimum-at-the-cost-ceiling",
    );
    kani::cover!(
        retained && !capped.overrun && !capped.rest,
        "jlreq-law-branch:uncapped"
    );
    kani::cover!(
        retained && changed && capped.overrun && !capped.rest,
        "jlreq-law-branch:overrun"
    );
    kani::cover!(
        retained && changed && !capped.overrun && capped.rest,
        "jlreq-law-branch:texture"
    );
    kani::cover!(
        retained && changed && capped.overrun && capped.rest && left.space < right.space,
        "jlreq-law-branch:slack"
    );
    kani::cover!(true, "jlreq-law-reached");
}

#[kani::proof]
fn extending_a_prefix_strictly_increases_queue_priority() {
    let prefix = cost();
    let added = cost();
    let start: usize = kani::any();
    let end: usize = kani::any();
    kani::assume(start < end);
    let prior = u128::from(kani::any::<u64>());
    let extra = u128::from(kani::any::<u64>());
    let next = cost_sum(prefix, added);
    kani::assert(
        (prefix, prior, start) < (next, prior + extra, end),
        "jlreq-law-assertion:strict-priority-of-a-prefix",
    );
    kani::cover!(next == prefix && extra == 0, "jlreq-law-branch:equal-cost");
    kani::cover!(
        prefix.overrun < COST_CEILING && next.overrun == COST_CEILING,
        "jlreq-law-branch:capped"
    );
    kani::cover!(next == prefix && extra > 0, "jlreq-law-branch:column");
    kani::cover!(true, "jlreq-law-reached");
}
