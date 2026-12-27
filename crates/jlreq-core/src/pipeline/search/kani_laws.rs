// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

use crate::pipeline::composition::Node;
use crate::pipeline::cost::{COST_CEILING, NOTHING, cost_sum, line_overrun};
use crate::trace::SearchCost;

use super::{search_candidate_precedes, search_lower_bound_exceeds};

type Rank = (SearchCost, usize);

const fn node((cost, previous): Rank) -> Node {
    Node {
        cost,
        edge: NOTHING,
        previous,
        line_count: 0,
    }
}

fn precedes(first: Rank, second: Rank) -> bool {
    search_candidate_precedes(first.0, first.1, node(second))
}

fn arbitrary_rank() -> Rank {
    (
        SearchCost {
            overrun: kani::any(),
            rest: kani::any(),
        },
        kani::any(),
    )
}

/// Clamp an independently computed wide difference to the signed machine range.
fn machine_difference(first: i64, second: i64) -> i64 {
    let difference = i128::from(first) - i128::from(second);
    match i64::try_from(difference) {
        Ok(value) => value,
        Err(_) if difference.is_negative() => i64::MIN,
        Err(_) => i64::MAX,
    }
}

#[kani::proof]
fn search_candidate_order_is_strict_total_and_overrun_first() {
    let first = arbitrary_rank();
    let second = arbitrary_rank();
    let third = arbitrary_rank();

    kani::assert(
        !precedes(first, first),
        "jlreq-law-assertion:search-order-is-irreflexive",
    );
    kani::assert(
        first == second || precedes(first, second) != precedes(second, first),
        "jlreq-law-assertion:distinct-search-ranks-have-one-order",
    );
    kani::assert(
        !(precedes(first, second) && precedes(second, first)),
        "jlreq-law-assertion:search-order-is-asymmetric",
    );
    kani::assert(
        !(precedes(first, second) && precedes(second, third)) || precedes(first, third),
        "jlreq-law-assertion:search-order-is-transitive",
    );

    let positive_overrun = u64::from(kani::any::<u32>()) + 1;
    let fitting = (
        SearchCost {
            overrun: 0,
            rest: COST_CEILING,
        },
        usize::MAX,
    );
    let overrunning = (
        SearchCost {
            overrun: positive_overrun,
            rest: 0,
        },
        0,
    );
    kani::assert(
        precedes(fitting, overrunning) && !precedes(overrunning, fitting),
        "jlreq-law-assertion:any-positive-overrun-loses-before-rest",
    );

    kani::cover!(
        first.0 == second.0 && first.1 < second.1,
        "jlreq-law-branch:start-breaks-equal-cost"
    );
    kani::cover!(
        first.0.overrun < second.0.overrun,
        "jlreq-law-branch:overrun-breaks-rank"
    );
    kani::cover!(
        first.0.overrun == second.0.overrun && first.0.rest < second.0.rest,
        "jlreq-law-branch:rest-breaks-equal-overrun"
    );
    kani::cover!(
        precedes(first, second) && precedes(second, third),
        "jlreq-law-branch:strict-search-chain"
    );
    kani::cover!(true, "jlreq-law-reached");
}

/// Ordered cumulative widths include the omitted final cluster and any earlier prefix.
#[kani::proof]
#[kani::unwind(6)]
fn ordered_prefixes_price_every_start_before_the_terminal_cluster() {
    let first = kani::any::<i64>().max(0);
    let next = kani::any::<i64>().max(first);
    let last = kani::any::<i64>().max(next);
    let end = kani::any::<i64>().max(last);
    let paragraph = super::PreparedParagraph {
        minimum_prefix: alloc::vec![0_i64, first, next, last, end],
        ..super::PreparedParagraph::new()
    };
    let earlier = super::fast_minimum_width(&paragraph, 1, 4);
    let later = super::fast_minimum_width(&paragraph, 2, 4);
    kani::assert(
        i128::from(earlier) == i128::from(last) - i128::from(first)
            && i128::from(later) == i128::from(last) - i128::from(next),
        "jlreq-law-assertion:minimum-width-excludes-the-terminal-advance",
    );
    kani::assert(
        0 <= later && later <= earlier && earlier <= last,
        "jlreq-law-assertion:moving-the-start-forward-cannot-increase-the-width-floor",
    );
    kani::assert(
        super::fast_minimum_width(&paragraph, 0, 0) == 0
            && super::fast_minimum_width(&paragraph, 2, 2) == 0
            && super::fast_minimum_width(&paragraph, 3, 4) == 0,
        "jlreq-law-assertion:empty-and-singleton-width-floors-are-zero",
    );
    kani::cover!(
        first == next && later > 0 && earlier == later,
        "jlreq-law-branch:an-empty-internal-advance-preserves-the-bound"
    );
    kani::cover!(
        first > 0 && later > 0 && earlier > later,
        "jlreq-law-branch:an-earlier-start-can-increase-the-bound"
    );
    kani::cover!(
        last == 0 && end == i64::MAX && earlier == 0,
        "jlreq-law-branch:an-excluded-terminal-can-reach-the-signed-limit"
    );
    kani::cover!(
        first == 0 && earlier == i64::MAX && later == 0,
        "jlreq-law-branch:a-zero-origin-can-retain-the-largest-interior-bound"
    );
    kani::cover!(true, "jlreq-law-reached");
}

#[kani::proof]
fn search_pruning_threshold_matches_exact_wide_difference() {
    let minimum_width: i64 = kani::any();
    let available: i64 = kani::any();
    let best_cost = arbitrary_rank().0;
    let deficit = i128::from(minimum_width) - i128::from(available);
    let expected = deficit > i128::from(best_cost.overrun) && best_cost.overrun < COST_CEILING;
    let pruned = search_lower_bound_exceeds(minimum_width, available, best_cost);
    let minimum_overrun = line_overrun(machine_difference(available, minimum_width));

    kani::assert(
        pruned == expected,
        "jlreq-law-assertion:search-pruning-matches-exact-wide-threshold",
    );
    kani::assert(
        minimum_overrun != best_cost.overrun || !pruned,
        "jlreq-law-assertion:equal-overrun-remains-searchable",
    );
    kani::assert(
        minimum_width > available || !pruned,
        "jlreq-law-assertion:fitting-lower-bound-remains-searchable",
    );

    kani::cover!(pruned, "jlreq-law-branch:strictly-worse-lower-bound");
    kani::cover!(!pruned, "jlreq-law-branch:searchable-lower-bound");
    kani::cover!(
        minimum_width == available && !pruned,
        "jlreq-law-branch:exactly-fitting-lower-bound"
    );
    kani::cover!(
        minimum_width > available && minimum_overrun == best_cost.overrun && !pruned,
        "jlreq-law-branch:equal-overrun-lower-bound"
    );
    kani::cover!(
        -deficit < i128::from(i64::MIN) && pruned,
        "jlreq-law-branch:pruning-difference-underflows-i64"
    );
    kani::cover!(
        deficit > i128::from(COST_CEILING) && pruned,
        "jlreq-law-branch:pruning-overrun-reaches-cost-ceiling"
    );
    kani::cover!(
        best_cost.overrun == u64::MAX && !pruned,
        "jlreq-law-branch:unreached-cost-remains-searchable"
    );
    kani::cover!(true, "jlreq-law-reached");
}

#[kani::proof]
fn width_steps_charge_only_the_unspent_measurement() {
    let own: i64 = kani::any();
    let natural: i64 = kani::any();
    let capacity: i64 = kani::any();
    let through: i64 = kani::any();
    let bound = super::WidthStep {
        own,
        natural,
        capacity,
    }
    .minimum(through);
    let net = i128::from(natural) - i128::from(capacity);
    let room = i128::from(through) + 3 * i128::from(i32::MAX) <= i128::from(i64::MAX);
    let paid = own >= 0 && capacity >= 0 && net >= 0 && through >= natural;
    kani::assert(
        bound.map(i128::from) == (paid && room).then_some(i128::from(own).min(net)),
        "jlreq-law-assertion:width-step-matches-the-exact-net-advance",
    );
    kani::cover!(
        natural == i64::from(i32::MAX) && bound.is_some_and(|low| low < own),
        "jlreq-law-branch:saturated-step-prices-less-than-the-original-body"
    );
    kani::cover!(
        0 <= natural && natural < capacity && bound.is_none(),
        "jlreq-law-branch:overdrawn-step-disables-pruning"
    );
    kani::cover!(
        paid && !room && bound.is_none(),
        "jlreq-law-branch:the-terminal-reserve-rejects-an-unsafe-prefix"
    );
    kani::cover!(true, "jlreq-law-reached");
}

fn metric() -> i64 {
    i64::from(kani::any::<i32>().max(0))
}

#[kani::proof]
fn terminal_space_and_body_fit_the_prefix_reserve() {
    let through = kani::any();
    let step = super::WidthStep {
        own: 0,
        natural: 0,
        capacity: 0,
    };
    if step.minimum(through).is_none() {
        return;
    }
    let body = metric();
    let gap = metric();
    let extra = metric();
    let occupied = through + body + gap + extra;
    let trailing = (gap - metric()).max(0);
    kani::assert(
        occupied >= through && trailing <= gap,
        "jlreq-law-assertion:the-terminal-gap-pays-for-its-reduction",
    );
    kani::cover!(
        trailing > 0 && body > 0 && through > 0,
        "jlreq-law-branch:a-terminal-gap-and-body-beside-an-interior"
    );
    kani::cover!(
        occupied == i64::MAX,
        "jlreq-law-branch:the-line-spends-the-entire-terminal-reserve"
    );
    kani::cover!(true, "jlreq-law-reached");
}

/// Price an admitted step after spending its full capacity.
/// Lean handles the line end and arbitrary sequences of steps.
#[kani::proof]
fn pruned_width_lower_bound_cannot_improve_accumulated_search_cost() {
    let natural = kani::any();
    let capacity = kani::any();
    let step = super::WidthStep {
        own: kani::any(),
        natural,
        capacity,
    };
    let Some(minimum_width) = step.minimum(natural) else {
        return;
    };
    let available = kani::any();
    let actual_width = natural - capacity;
    kani::assert(
        actual_width >= minimum_width,
        "jlreq-law-assertion:the-cost-uses-at-least-the-constructed-minimum",
    );
    let best = arbitrary_rank();
    let prefix = arbitrary_rank().0;
    let edge = SearchCost {
        overrun: line_overrun(machine_difference(available, actual_width)),
        rest: kani::any(),
    };
    let total = cost_sum(prefix, edge);
    let start: usize = kani::any();
    let pruned = search_lower_bound_exceeds(minimum_width, available, best.0);

    kani::assert(
        !pruned || total.overrun > best.0.overrun,
        "jlreq-law-assertion:pruned-width-has-strictly-worse-accumulated-overrun",
    );
    kani::assert(
        !pruned || !precedes((total, start), best),
        "jlreq-law-assertion:pruned-width-cannot-improve-search-rank",
    );

    kani::cover!(pruned, "jlreq-law-branch:pruned-actual-width");
    kani::cover!(!pruned, "jlreq-law-branch:retained-actual-width");
    kani::cover!(
        actual_width == minimum_width && pruned,
        "jlreq-law-branch:pruned-width-attains-lower-bound"
    );
    kani::cover!(
        actual_width > minimum_width && pruned,
        "jlreq-law-branch:pruned-width-exceeds-lower-bound"
    );
    kani::cover!(
        prefix.overrun == 0 && pruned,
        "jlreq-law-branch:pruned-width-with-zero-prefix-overrun"
    );
    kani::cover!(
        prefix.overrun == u64::MAX && total.overrun == COST_CEILING && pruned,
        "jlreq-law-branch:pruned-width-with-saturated-prefix-overrun"
    );
    kani::cover!(
        i128::from(available) - i128::from(actual_width) < i128::from(i64::MIN) && pruned,
        "jlreq-law-branch:pruned-actual-difference-underflows-i64"
    );
    kani::cover!(true, "jlreq-law-reached");
}
