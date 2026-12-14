// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

use super::{LineFit, candidate_fitting_width};

#[kani::proof]
#[kani::unwind(1)]
fn tate_chu_yoko_gives_the_odd_unit_to_the_right() {
    use super::{WideExtent, WideOffset, WritingMode, construct_block_start};
    use crate::axis::block_extent;
    let line = kani::any::<i32>();
    let run = kani::any::<i32>();
    kani::assume(line > 0 && run >= 0 && run <= line);
    let line_extent = block_extent(line);
    let run_extent = block_extent(run);
    let edge = construct_block_start(WritingMode::VerticalRl, line_extent, run_extent);
    let origin = WideOffset::zero();
    let left = origin
        .retreated_by(WideExtent::from_extent(line_extent))
        .extent_to(edge);
    let right = edge
        .advanced_by(WideExtent::from_extent(run_extent))
        .extent_to(origin);
    let free = i64::from(line) - i64::from(run);
    kani::assert(
        left >= WideExtent::zero() && left.checked_add(right) == Some(WideExtent::from_wide(free)),
        "jlreq-law-assertion:tcy-margins-conserve-free-space",
    );
    kani::assert(
        left <= right
            && left
                .checked_add(WideExtent::from_wide(1))
                .is_some_and(|limit| right <= limit),
        "jlreq-law-assertion:tcy-margins-balanced",
    );
    kani::assert(
        left.checked_add(WideExtent::from_wide(free % 2)) == Some(right),
        "jlreq-law-assertion:tcy-right-gains-odd-unit",
    );
    kani::cover!(free == 0, "jlreq-law-branch:tcy-exact-fit");
    kani::cover!(free > 0 && free % 2 == 0, "jlreq-law-branch:tcy-even");
    kani::cover!(line == 1_000 && run == 733, "jlreq-law-branch:tcy-odd");
    kani::cover!(
        line == i32::MAX && run == 0,
        "jlreq-law-branch:tcy-largest-margin"
    );
    kani::cover!(true, "jlreq-law-reached");
}

#[kani::proof]
fn placed_line_ranges_match_the_selected_cluster_boundaries() {
    use super::LineContext;
    use crate::axis::InlineExtent;
    use crate::model::Cluster;
    let start = kani::any::<usize>();
    let end = kani::any::<usize>();
    let a = kani::any::<usize>();
    let b = kani::any::<usize>();
    let c = kani::any::<usize>();
    kani::assume(a < b && b < c);
    let clusters = [
        Cluster::new(a..b, InlineExtent::zero()),
        Cluster::new(b..c, InlineExtent::zero()),
    ];
    let actual = LineContext {
        start,
        end,
        index: kani::any(),
    }
    .source_range(&clusters);
    let expected = match (start, end) {
        (0, 1) => Ok(a..b),
        (1, 2) => Ok(b..c),
        (0, 2) => Ok(a..c),
        (0, 0) | (1, 1) | (2, 2) => Ok(0..0),
        _ => Err(super::ComposeError::Invariant(
            super::InvariantId::ClusterSourceInvalid,
        )),
    };
    kani::assert(
        actual == expected,
        "jlreq-law-assertion:line-source-covers-only-selected-clusters",
    );
    kani::cover!(start > end && end <= 2, "jlreq-law-branch:reversed-source");
    kani::cover!(
        start == 0 && end == usize::MAX,
        "jlreq-law-branch:stale-source"
    );
    kani::cover!(start == 0 && end == 2, "jlreq-law-branch:both-clusters");
    kani::cover!(
        start == 1 && end == 2,
        "jlreq-law-branch:only-second-cluster"
    );
    kani::cover!(start == 2 && end == 2, "jlreq-law-branch:empty-suffix");
    kani::cover!(true, "jlreq-law-reached");
}

#[kani::proof]
fn rendered_units_consume_a_nonempty_interval_inside_the_line() {
    let start = kani::any::<usize>();
    let local = kani::any::<usize>();
    let after = kani::any::<usize>();
    let length = kani::any::<usize>();
    let result = super::consumed_members(start, local, after, length);
    let positions = [start, local, length, after].map(u128::try_from);
    kani::assert(
        positions.iter().all(Result::is_ok),
        "jlreq-law-assertion:member-positions-fit",
    );
    let [Ok(base), Ok(offset), Ok(cluster_count), Ok(stop)] = positions else {
        return;
    };
    let lower = base + offset;
    let upper = base + cluster_count;
    kani::assert(
        result.is_ok() == (lower < stop && stop <= upper),
        "jlreq-law-assertion:strict-progress",
    );
    match &result {
        Ok(run) => kani::assert(
            run.start == local
                && run.end > local
                && run.end <= length
                && u128::try_from(run.end) == Ok(stop.abs_diff(base)),
            "jlreq-law-assertion:local-extent",
        ),
        Err(failure) => kani::assert(
            matches!(
                failure,
                crate::ComposeError::Invariant(crate::InvariantId::ClusterSourceInvalid)
            ),
            "jlreq-law-assertion:invalid-extent",
        ),
    }
    kani::cover!(
        lower == stop && local < length,
        "jlreq-law-branch:empty-run"
    );
    kani::cover!(lower > stop, "jlreq-law-branch:reversed");
    kani::cover!(stop > upper, "jlreq-law-branch:beyond-line");
    kani::cover!(
        stop == upper && result.is_ok(),
        "jlreq-law-branch:final-unit"
    );
    kani::cover!(
        stop < upper && result.is_ok(),
        "jlreq-law-branch:inner-unit"
    );
    kani::cover!(true, "jlreq-law-reached");
}

#[kani::proof]
#[kani::unwind(5)]
fn three_search_nodes_recover_exactly_the_reachable_paths() {
    use super::{Composer, NOTHING, Node, UNREACHED};
    let linked = kani::any::<usize>();
    let first = kani::any::<usize>();
    let reached = kani::any::<bool>();
    let origin = Node {
        cost: NOTHING,
        edge: NOTHING,
        previous: 0,
        line_count: 0,
    };
    let mut work = Composer::new();
    work.nodes = alloc::vec![
        origin,
        Node {
            previous: first,
            ..origin
        },
        Node {
            previous: linked,
            cost: if reached { NOTHING } else { UNREACHED },
            ..origin
        },
    ];
    let found = work.backtrack().is_ok();
    let direct = reached && linked == 0;
    let through = reached && linked == 1 && first == 0;
    kani::assert(
        found == (direct || through),
        "jlreq-law-assertion:reachable",
    );
    kani::assert(
        matches!(work.chosen.as_slice(), [0, 2]) == direct,
        "jlreq-law-assertion:direct",
    );
    kani::assert(
        matches!(work.chosen.as_slice(), [0, 1, 2]) == through,
        "jlreq-law-assertion:through",
    );
    kani::assert(
        work.chosen.is_empty() == !found,
        "jlreq-law-assertion:no-partial-path",
    );
    kani::cover!(direct, "jlreq-law-branch:direct");
    kani::cover!(through, "jlreq-law-branch:through");
    kani::cover!(!reached && linked == 0, "jlreq-law-branch:unreached");
    kani::cover!(
        reached && linked == 1 && first == 1,
        "jlreq-law-branch:cycle"
    );
    kani::cover!(reached && linked == usize::MAX, "jlreq-law-branch:past-end");
    kani::cover!(true, "jlreq-law-reached");
}

#[kani::proof]
#[kani::unwind(4)]
fn body_pressure_requires_one_wide_nonnegative_consumed_head() {
    use crate::axis::{Inline, WideExtent};
    const PRESSURE_MEMBERS: usize = 3;
    let values = kani::any::<[i64; PRESSURE_MEMBERS]>();
    let charges: [WideExtent<Inline>; PRESSURE_MEMBERS] = values.map(WideExtent::from_wide);
    let consumed = kani::any::<usize>()..kani::any::<usize>();
    let empty = kani::any::<bool>();
    let selected: &[WideExtent<Inline>] = if empty { &[] } else { &charges };
    let bounded = consumed.start < consumed.end && consumed.end <= PRESSURE_MEMBERS;
    let tail_zero = values.iter().enumerate().all(|(ordinal, value)| {
        ordinal <= consumed.start || ordinal >= consumed.end || *value == 0
    });
    let expected = if empty {
        Some(0)
    } else {
        values
            .get(consumed.start)
            .copied()
            .filter(|head| bounded && *head >= 0 && tail_zero)
    };
    match super::body_pressure_at(selected, &consumed) {
        Ok(actual) => {
            kani::assert(
                expected.is_some(),
                "jlreq-law-assertion:body-pressure-rejects-invalid-consumed-slots",
            );
            kani::assert(
                Some(actual.units()) == expected,
                "jlreq-law-assertion:body-pressure-retains-the-exact-wide-head",
            );
        },
        Err(error) => {
            kani::assert(
                expected.is_none(),
                "jlreq-law-assertion:body-pressure-admits-every-valid-consumed-head",
            );
            kani::assert(
                error == crate::ComposeError::invariant(crate::InvariantId::ClusterSourceInvalid),
                "jlreq-law-assertion:body-pressure-retains-the-invariant-refusal",
            );
        },
    }
    kani::cover!(empty, "jlreq-law-branch:body-pressure-empty-adapter");
    kani::cover!(
        !empty && expected.is_some(),
        "jlreq-law-branch:body-pressure-valid-head"
    );
    kani::cover!(
        expected.is_some_and(|head| head > i64::from(i32::MAX)),
        "jlreq-law-branch:body-pressure-exceeds-narrow-domain"
    );
    kani::cover!(
        !empty && bounded && !tail_zero,
        "jlreq-law-branch:body-pressure-nonhead-nonzero"
    );
    kani::cover!(
        !empty && bounded && values.get(consumed.start).is_some_and(|head| *head < 0),
        "jlreq-law-branch:body-pressure-negative-head"
    );
    kani::cover!(
        !empty && consumed.start == consumed.end,
        "jlreq-law-branch:body-pressure-empty-selection"
    );
    kani::cover!(
        !empty && consumed.end > PRESSURE_MEMBERS,
        "jlreq-law-branch:body-pressure-out-of-range"
    );
    kani::cover!(
        !empty && consumed.start == usize::MAX,
        "jlreq-law-branch:body-pressure-maximum-index"
    );
    kani::cover!(true, "jlreq-law-reached");
}

#[kani::proof]
fn candidate_width_keeps_incomplete_and_physical_overflow_unfitting() {
    let fit = LineFit {
        content_width: kani::any(),
        sentence_space: crate::axis::inline_extent(kani::any()),
        available: kani::any(),
        remaining: kani::any(),
        alignment_offset: kani::any(),
        justify: kani::any(),
        need: kani::any(),
    };
    let actual_width = kani::any::<i64>();
    let complete = kani::any::<bool>();
    let actual = candidate_fitting_width(&fit, actual_width, complete);
    let expected = match (complete, fit.need < 0, actual_width > fit.available) {
        (false, _, _) => i64::MAX,
        (true, true, _) | (true, false, true) => actual_width,
        (true, false, false) => fit.content_width,
    };
    if actual_width > fit.available {
        kani::assert(
            actual > fit.available,
            "jlreq-law-assertion:physical-overflow-never-fits",
        );
    }
    kani::assert(
        actual == expected,
        "jlreq-law-assertion:candidate-width-exact-branch-contract",
    );
    kani::cover!(!complete, "jlreq-law-branch:incomplete");
    kani::cover!(complete && fit.need < 0, "jlreq-law-branch:reducing");
    kani::cover!(
        complete && fit.need >= 0 && actual_width > fit.available,
        "jlreq-law-branch:physical-overflow"
    );
    kani::cover!(
        complete && fit.need >= 0 && actual_width <= fit.available && actual != actual_width,
        "jlreq-law-branch:natural-shortfall"
    );
    kani::cover!(
        complete && actual_width == i64::MIN,
        "jlreq-law-branch:minimum-width"
    );
    kani::cover!(
        complete && actual_width == i64::MAX,
        "jlreq-law-branch:maximum-width"
    );
    kani::cover!(true, "jlreq-law-reached");
}
