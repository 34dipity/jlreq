// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

use super::{Margins, PageLabels, PagePoint, Size, block_extent, inline_extent};

#[kani::proof]
fn outer_edges_use_exact_checked_coordinates() {
    let w: i32 = kani::any();
    let h: i32 = kani::any();
    let margin: i32 = kani::any();
    let inset: i32 = kani::any();
    let advance: i32 = kani::any();
    let depth: i32 = kani::any();
    let top: bool = kani::any();
    let left: bool = kani::any();
    kani::assume(w > 0 && h > 0 && margin > 0 && inset >= 0 && advance > 0 && depth > 0);
    let margins = Margins {
        inline: inline_extent(w),
        block: block_extent(h),
        gap: block_extent(margin),
        inset: inline_extent(inset),
        left,
    };
    let size = Size::new(inline_extent(advance), block_extent(depth)).expect("positive size");
    let placed = margins.horizontal(size, top).map(PagePoint::coordinates);
    let other = i64::from(w) - i64::from(inset) - i64::from(advance);
    let across = if left { i64::from(inset) } else { other };
    let down = if top {
        -i64::from(margin) - i64::from(depth)
    } else {
        i64::from(h) + i64::from(margin)
    };
    let fits =
        other >= 0 && down >= i64::from(i32::MIN) && down + i64::from(depth) <= i64::from(i32::MAX);
    kani::assert(
        placed.is_some() == fits,
        "jlreq-law-assertion:both-label-edges-representable",
    );
    kani::assert(
        placed.is_none_or(|(a, b)| i64::from(a) == across && i64::from(b) == down),
        "jlreq-law-assertion:physical-outer-edge",
    );
    kani::cover!(fits && top && left, "jlreq-law-branch:left-head");
    kani::cover!(fits && !top && !left, "jlreq-law-branch:right-number");
    kani::cover!(
        fits && down == i64::from(i32::MIN),
        "jlreq-law-branch:negative-bound"
    );
    kani::cover!(other < 0, "jlreq-law-branch:too-wide");
    kani::cover!(
        other >= 0 && down + i64::from(depth) > i64::from(i32::MAX),
        "jlreq-law-branch:bottom-overflow"
    );
    kani::cover!(true, "jlreq-law-reached");
}

#[kani::proof]
fn label_overlap_needs_positive_area_even_on_the_fore_edge() {
    use crate::axis::{Block, Inline, WideExtent, WideOffset};
    let label: (i32, i32) = kani::any();
    let (w, h): (i32, i32) = kani::any();
    let (u, v, m, n): (i32, i32, i32, i32) = kani::any();
    let fore: bool = kani::any();
    kani::assume(w > 0 && h > 0 && m > 0 && n > 0);
    let right = i64::from(label.0) + i64::from(w);
    let bottom = i64::from(label.1) + i64::from(h);
    let edge = super::NumberEdge {
        start: WideOffset::from_wide(i64::from(label.0)),
        end: WideOffset::from_wide(right),
        limit: WideOffset::zero(),
        leading: false,
        fore,
    };
    let (origin, physical) = if fore {
        ((v, u), (n, m))
    } else {
        ((u, v), (m, n))
    };
    let band = (
        WideOffset::from_wide(i64::from(label.1)),
        WideOffset::from_wide(bottom),
    );
    let actual = edge.overlaps(origin, physical, band);
    let far = i64::from(u) + i64::from(m);
    let low = i64::from(v) + i64::from(n);
    let shared_inline = WideExtent::<Inline>::from_wide(far.min(right) - i64::from(label.0.max(u)));
    let shared_block = WideExtent::<Block>::from_wide(low.min(bottom) - i64::from(label.1.max(v)));
    kani::assert(
        actual == (shared_inline > WideExtent::zero() && shared_block > WideExtent::zero()),
        "jlreq-law-assertion:shared-positive-rectangle",
    );
    kani::cover!(
        fore && actual
            && shared_inline == WideExtent::from_wide(1)
            && shared_block == WideExtent::from_wide(1),
        "jlreq-law-branch:one-unit-square"
    );
    kani::cover!(
        !fore
            && !actual
            && shared_inline > WideExtent::zero()
            && shared_block == WideExtent::zero(),
        "jlreq-law-branch:touch-only"
    );
    kani::cover!(
        actual && far > i64::from(i32::MAX),
        "jlreq-law-branch:wide-edge"
    );
    kani::cover!(true, "jlreq-law-reached");
}

#[kani::proof]
fn number_adjacency_requires_a_shared_strip_of_the_facing_edge() {
    let along: i32 = kani::any();
    let across: i32 = kani::any();
    let span: i32 = kani::any();
    let depth: i32 = kani::any();
    let limit: i32 = kani::any();
    let start: i32 = kani::any();
    let end: i32 = kani::any();
    let leading: bool = kani::any();
    let fore: bool = kani::any();
    kani::assume(span > 0 && depth > 0 && limit > 0 && start >= 0 && start < end);
    let edge = super::NumberEdge {
        start: crate::axis::WideOffset::from_wide(i64::from(start)),
        end: crate::axis::WideOffset::from_wide(i64::from(end)),
        limit: crate::axis::WideOffset::from_wide(i64::from(limit)),
        leading,
        fore,
    };
    let (origin, dimensions) = if fore {
        ((across, along), (depth, span))
    } else {
        ((along, across), (span, depth))
    };
    let actual = edge.adjacent(origin, dimensions);
    let far = i64::from(along) + i64::from(span);
    let facing = if leading { 0 } else { limit - 1 };
    let intersects = i64::from(start.max(along)) < i64::from(end).min(far);
    let reaches = across <= facing && i64::from(facing) < i64::from(across) + i64::from(depth);
    kani::assert(
        actual == (intersects && reaches),
        "jlreq-law-assertion:face-and-interval-both-matter",
    );
    kani::cover!(fore && leading && actual, "jlreq-law-branch:left-margin");
    kani::cover!(fore && !leading && actual, "jlreq-law-branch:right-margin");
    kani::cover!(!fore && leading && actual, "jlreq-law-branch:top-margin");
    kani::cover!(
        !fore && !leading && actual,
        "jlreq-law-branch:bottom-margin"
    );
    kani::cover!(
        far == i64::from(start) && reaches && !actual,
        "jlreq-law-branch:corner"
    );
    kani::cover!(intersects && !reaches && !actual, "jlreq-law-branch:inside");
    kani::cover!(true, "jlreq-law-reached");
}

#[kani::proof]
fn joined_labels_keep_the_number_closest_to_the_edge() {
    use super::LabelPosition::TopOuter;
    let narrow: bool = kani::any();
    let em: i32 = kani::any();
    let advance: i32 = kani::any();
    kani::assume(em > 0 && advance > 0);
    let head = Size::new(inline_extent(10), block_extent(em)).expect("positive");
    let number = Size::new(inline_extent(advance), block_extent(8)).expect("positive");
    let labels = PageLabels::new(Some(head), Some(number)).with_positions(TopOuter, TopOuter);
    let labels = if narrow {
        labels.with_narrow_pair()
    } else {
        labels
    };
    let margins = Margins {
        inline: inline_extent(298),
        block: block_extent(468),
        inset: inline_extent(9),
        gap: block_extent(9),
        left: true,
    };
    let moved = margins.separate(labels, head, number);
    let space = if narrow {
        (3 * i64::from(em) + 1) / 2
    } else {
        2 * i64::from(em)
    };
    let required = 9 + i64::from(advance) + space;
    let expected = i32::try_from(required);
    kani::assert(
        matches!((moved, expected), (None, Err(_)))
            || matches!((moved,expected),(Some(a),Ok(b)) if a==inline_extent(b)),
        "jlreq-law-assertion:number-then-exact-space",
    );
    kani::cover!(moved.is_none(), "jlreq-law-branch:join-overflow");
    kani::cover!(
        moved.is_some() && narrow && em % 2 == 1,
        "jlreq-law-branch:narrow-half"
    );
    kani::cover!(moved.is_some() && !narrow, "jlreq-law-branch:normal-space");
    kani::cover!(true, "jlreq-law-reached");
}

#[kani::proof]
fn the_fore_edge_reserves_four_and_five_characters() {
    use super::{LabelPosition::ForeEdge, PageGrid};
    let a: i32 = kani::any();
    let b: i32 = kani::any();
    let left: bool = kani::any();
    kani::assume(a > 0 && b > 0);
    let grid = PageGrid::new(9, 52, 18, 1)
        .expect("grid")
        .with_gaps(block_extent(8), inline_extent(0))
        .expect("gap");
    let head = Size::new(inline_extent(a), block_extent(7)).expect("head");
    let number = Size::new(inline_extent(b), block_extent(6)).expect("number");
    let labels = PageLabels::new(Some(head), Some(number)).with_positions(ForeEdge, ForeEdge);
    let placed = grid.fore_edge(labels, left);
    let occupied = 36 + i64::from(a) + i64::from(b) + 45;
    kani::assert(
        placed.is_some() == (occupied <= 468),
        "jlreq-law-assertion:two-labels-fit-exactly",
    );
    kani::assert(
        placed.is_none_or(|pair| {
            pair.running_head().map(PagePoint::coordinates)
                == Some((if left { -15 } else { 306 }, 36))
                && pair.page_number().is_some_and(|p| {
                    p.coordinates().0 == if left { -14 } else { 306 }
                        && i64::from(p.coordinates().1) + i64::from(b) == 423
                })
        }),
        "jlreq-law-assertion:fore-edge-origins",
    );
    kani::cover!(occupied == 468, "jlreq-law-branch:touch");
    kani::cover!(occupied == 469, "jlreq-law-branch:overlap");
    kani::cover!(occupied < 468 && left, "jlreq-law-branch:left-margin");
    kani::cover!(occupied < 468 && !left, "jlreq-law-branch:right-margin");
    kani::cover!(true, "jlreq-law-reached");
}

#[kani::proof]
fn clearance_meets_the_writing_mode_minimum() {
    let em: i32 = kani::any();
    kani::assume(em > 0);
    let vertical: bool = kani::any();
    let gap: i32 = kani::any();
    let labels = PageLabels::new(None, None);
    let default = labels.clearance(vertical, block_extent(em));
    let amount = if vertical {
        i64::from(em)
    } else {
        (3 * i64::from(em) + 1) / 2
    };
    let expected = i32::try_from(amount).map(block_extent);
    kani::assert(
        matches!((default, expected), (None, Err(_)))
            || matches!((default,expected),(Some(a),Ok(b)) if a==b),
        "jlreq-law-assertion:default-clearance-rounds-up",
    );
    let custom = labels
        .with_gap(block_extent(gap))
        .clearance(vertical, block_extent(em));
    kani::assert(
        custom == (if vertical { gap >= em } else { gap > em }).then_some(block_extent(gap)),
        "jlreq-law-assertion:minimum-clearance",
    );
    kani::cover!(vertical && gap == em, "jlreq-law-branch:one-em");
    kani::cover!(!vertical && gap == em, "jlreq-law-branch:parallel-modes");
    kani::cover!(
        !vertical && gap > em && em % 2 == 1,
        "jlreq-law-branch:odd-em"
    );
    kani::cover!(default.is_none(), "jlreq-law-branch:large-em");
    kani::cover!(true, "jlreq-law-reached");
}
