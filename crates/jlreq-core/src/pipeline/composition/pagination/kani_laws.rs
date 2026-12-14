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
#[kani::unwind(4)]
fn the_last_address_identifies_the_deepest_paragraph() {
    let one: (usize, usize) = kani::any();
    let two: (usize, usize) = kani::any();
    let mut composer = super::Composer::new();
    let last = one.max(two);
    composer.unplaced = Some(last.0);
    kani::assert(
        composer.unplaced_paragraph() == Some(one.0.max(two.0)),
        "jlreq-law-assertion:largest-reachable-paragraph",
    );
    composer.reset_for_call();
    kani::assert(
        composer.unplaced_paragraph().is_none(),
        "jlreq-law-assertion:no-stale-diagnostic",
    );
    kani::cover!(one == two, "jlreq-law-branch:same-candidate");
    kani::cover!(
        one.0 > two.0 && one.1 < two.1,
        "jlreq-law-branch:earlier-offset"
    );
    kani::cover!(one.0 < two.0, "jlreq-law-branch:later-paragraph");
    kani::cover!(true, "jlreq-law-reached");
}

#[kani::proof]
#[kani::unwind(4)]
fn a_failed_table_only_blocks_the_last_reachable_source() {
    let start: usize = kani::any();
    let a: (usize, usize, usize) = kani::any();
    let b: (usize, usize, usize) = kani::any();
    kani::assume(a.0 <= start && b.0 <= start);
    let mut composer = super::Composer::new();
    composer.unplaced_table = super::Composer::failed_table(Some(a).max(Some(b)), start);
    let expected = if a.0 < start && b.0 < start {
        None
    } else if b.0 < start || (a.0 == start && (a.1 > b.1 || (a.1 == b.1 && a.2 >= b.2))) {
        Some(a.2)
    } else {
        Some(b.2)
    };
    kani::assert(
        composer.unplaced_table() == expected,
        "jlreq-law-assertion:only-the-last-released-table",
    );
    composer.reset_for_call();
    kani::assert(
        composer.unplaced_table().is_none(),
        "jlreq-law-assertion:no-table-from-a-previous-search",
    );
    kani::cover!(expected.is_none(), "jlreq-law-branch:earlier-attempt");
    kani::cover!(
        a.0 == start && b.0 == start && a.1 == b.1 && a.2 < b.2,
        "jlreq-law-branch:later-registration"
    );
    kani::cover!(
        a.0 == start && b.0 == start && a.1 > b.1 && a.2 < b.2,
        "jlreq-law-branch:later-mark"
    );
    kani::cover!(
        a.0 == start && b.0 < start && b.1 > a.1,
        "jlreq-law-branch:later-body-position"
    );
    kani::cover!(true, "jlreq-law-reached");
}

#[kani::proof]
fn only_retained_empty_paragraphs_begin_a_line() {
    use super::PagePlan;
    use crate::region::PageGrid;
    let keep: bool = kani::any();
    let empty: bool = kani::any();
    let current: usize = kani::any();
    let last: usize = kani::any();
    kani::assume(current <= last);
    let plan = PagePlan::new(PageGrid::new(8, 4, 2, 1).expect("valid grid"));
    let pages = if keep { plan.with_blank_lines() } else { plan };
    let next = pages.ends_paragraph(current, last, empty);
    kani::assert(
        !next == (current < last && (keep || !empty)),
        "jlreq-law-assertion:line-iff-a-pending-break-survives-blank-suppression",
    );
    kani::cover!(
        empty && keep && !next,
        "jlreq-law-branch:reserve-empty-line"
    );
    kani::cover!(
        empty && !keep && current < last && next,
        "jlreq-law-branch:skip-empty-source"
    );
    kani::cover!(
        empty && keep && current == last && next,
        "jlreq-law-branch:already-placed"
    );
    kani::cover!(!empty && !keep && !next, "jlreq-law-branch:ordinary-line");
    kani::cover!(true, "jlreq-law-reached");
}

#[kani::proof]
#[kani::unwind(2)]
fn a_body_split_after_carry_prices_the_existing_prefix_once() {
    use super::{PagePlan, PageSlot, State};
    use crate::axis::block_extent;
    use crate::region::PageGrid;

    let grid = PageGrid::new(1_000, 4, 4, 1).expect("grid");
    let lines: usize = kani::any();
    let minimum: u16 = kani::any();
    let plan = PagePlan::new(grid).with_minima(minimum, 1);
    let used: i32 = kani::any();
    kani::assume((0..=3).contains(&used));
    let state = State {
        at: PageSlot { ordinal: 1, used },
        lines,
        remaining: Some(block_extent(3_000)),
        ..State::default()
    };
    let cost = if state.carried() {
        plan.orphan_cost(lines)
    } else {
        0
    };
    let orphan = used == 0 && lines > 0 && lines < usize::from(minimum);
    kani::assert(
        cost == if orphan { 1_000_000_000 } else { 0 },
        "jlreq-law-assertion:carry-charges-one-paragraph-boundary",
    );
    kani::cover!(orphan, "jlreq-law-branch:orphan-after-carry");
    kani::cover!(
        used == 0 && lines == usize::from(minimum) && minimum > 0,
        "jlreq-law-branch:exact-paragraph-minimum"
    );
    kani::cover!(
        used == 0 && lines == 0 && minimum > 0,
        "jlreq-law-branch:paragraph-already-ended"
    );
    kani::cover!(
        used > 0 && lines == 1 && minimum > 1,
        "jlreq-law-branch:next-body-line-still-fits"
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
