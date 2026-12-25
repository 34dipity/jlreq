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
    let first: i64 = kani::any();
    let next: i64 = kani::any();
    let last: i64 = kani::any();
    let end: i64 = kani::any();
    kani::assume(0 <= first && first <= next && next <= last && last <= end);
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

/// The width lower bound is the sole assumption.
/// `pipeline::tests::search::no_line_is_narrower_than_the_floor_the_search_prunes_on` checks the bound that the search constructs on a finite set of lines.
#[kani::proof]
fn pruned_width_lower_bound_cannot_improve_accumulated_search_cost() {
    let minimum_width: i64 = kani::any();
    let available: i64 = kani::any();
    let actual_width: i64 = kani::any();
    kani::assume(actual_width >= minimum_width);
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
