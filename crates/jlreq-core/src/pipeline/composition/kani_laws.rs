// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

use super::{LineFit, candidate_fitting_width};

#[kani::proof]
#[kani::unwind(1)]
fn tate_chu_yoko_gives_the_odd_unit_to_the_right() {
    use super::{BlockExtent, WideExtent, WideOffset, WritingMode, construct_block_start};
    let line = kani::any::<i32>();
    let run = kani::any::<i32>();
    kani::assume(line > 0 && run >= 0 && run <= line);
    let width = BlockExtent::from_units(run);
    let edge = construct_block_start(
        WritingMode::VerticalRl,
        BlockExtent::from_units(line),
        width,
    );
    let origin = WideOffset::zero();
    let left = i64::from(line) + origin.extent_to(edge).units();
    let right = edge
        .advanced_by(WideExtent::from_extent(width))
        .extent_to(origin)
        .units();
    let free = i64::from(line) - i64::from(run);
    kani::assert(
        left >= 0 && left + right == free,
        "jlreq-law-assertion:tcy-margins-conserve-free-space",
    );
    kani::assert(
        left <= right && right <= left + 1,
        "jlreq-law-assertion:tcy-margins-balanced",
    );
    kani::assert(
        right - left == free % 2,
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
