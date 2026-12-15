// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

use super::{BodyFold, PageSlot};

#[kani::proof]
fn the_fold_before_a_heading_covers_each_source_line_once() {
    let count = usize::from(kani::any::<u8>());
    let index = usize::from(kani::any::<u8>());
    let fold = BodyFold {
        first: PageSlot {
            ordinal: 2,
            used: 3,
        },
        through: 5,
        count,
        rows: count.div_ceil(3),
    };
    let at = fold.line(index);
    kani::assert(
        at.is_some() == (index < count),
        "jlreq-law-assertion:fold-retains-exactly-the-prefix",
    );
    let heading = fold.heading().expect("at most 85 lines");
    kani::assert(
        heading.ordinal == 2 && usize::try_from(heading.used) == Ok(3 + (count + 2) / 3),
        "jlreq-law-assertion:heading-follows-the-longest-column",
    );
    if let Some(p) = at {
        let row = usize::try_from(p.used - 3).expect("nonnegative row");
        kani::assert(
            p.ordinal >= 2 && p.ordinal < 5 && p.used < heading.used,
            "jlreq-law-assertion:fold-stays-before-the-heading",
        );
        kani::assert(
            (p.ordinal - 2) * fold.rows + row == index,
            "jlreq-law-assertion:fold-recovers-source-order",
        );
        kani::cover!(
            count == 7 && index == 6 && p.ordinal == 4 && p.used == 3,
            "jlreq-law-branch:short-last-column"
        );
        kani::cover!(
            count == 255 && index == 254 && p.used == 87,
            "jlreq-law-branch:full-last-column"
        );
    }
    kani::cover!(count == 0 && at.is_none(), "jlreq-law-branch:empty-prefix");
    kani::cover!(true, "jlreq-law-reached");
}

#[kani::proof]
#[kani::unwind(3)]
fn a_span_counts_only_pictures_in_its_covered_columns() {
    use super::{SpanColumns, SpanningHeading};
    use crate::region::BlockHeading;
    let heading = BlockHeading::new(2).expect("two slots");
    let title = SpanningHeading::new(heading, 3).expect("three columns");
    let mut spans = SpanColumns::default();
    spans.reserved.push((1, 3, 2));
    let column = usize::from(kani::any::<u8>());
    let depth = i32::from(kani::any::<u8>());
    kani::assume(depth > 0 && depth <= 6);
    let picture = PageSlot {
        ordinal: column,
        used: depth,
    };
    let fold = spans.over(title, 1, (6, Some(picture)));
    let covers = (1..=3).contains(&column);
    let top = if covers { depth.max(2) } else { 2 };
    kani::assert(
        fold.is_some() == (top + 2 < 6),
        "jlreq-law-assertion:picture-leaves-room-for-body",
    );
    if let Some(turn) = fold {
        kani::assert(
            turn.heading().expect("zero prefix").used == top
                && turn.precedes(picture) == (column > 3),
            "jlreq-law-assertion:only-later-pictures-remain-pending",
        );
        kani::cover!(
            column == 3 && top == 3,
            "jlreq-law-branch:last-covered-column"
        );
        kani::cover!(
            column == 4 && depth == 6,
            "jlreq-law-branch:first-uncovered-column"
        );
    }
    kani::cover!(
        covers && depth == 4 && fold.is_none(),
        "jlreq-law-branch:one-more-row"
    );
    kani::cover!(true, "jlreq-law-reached");
}

#[kani::proof]
#[kani::unwind(4)]
fn a_moved_heading_clears_the_existing_span() {
    use super::{HeadingStart, PagePlan, SpanColumns, WritingMode};
    use crate::axis::block_extent;
    use crate::region::{BlockHeading, PageGrid};
    let plan = PagePlan::new(PageGrid::new(8, 4, 6, 4).expect("four columns"));
    let mut spans = SpanColumns::default();
    spans.reserved.push((0, 3, 3));
    let forced: bool = kani::any();
    let boundary = if forced {
        HeadingStart::Column
    } else {
        HeadingStart::Auto
    };
    let size = i32::from(kani::any::<u8>());
    kani::assume(size > 0 && size < 6);
    let head = BlockHeading::new(size)
        .expect("positive")
        .with_start(boundary);
    let mode = if kani::any::<bool>() {
        WritingMode::VerticalRl
    } else {
        WritingMode::HorizontalTb
    };
    let start = PageSlot {
        ordinal: 0,
        used: 5,
    };
    let (strip, _) = spans
        .ordinary_heading(&plan, (head, mode), (start, &[block_extent(8)]))
        .expect("free column");
    let retained = !forced && size < 3;
    let (column, row) = if retained { (1, 3) } else { (3, 0) };
    kani::assert(
        strip.at.ordinal == column && strip.at.used == row && strip.after.used == row + size,
        "jlreq-law-assertion:heading-uses-first-legal-row",
    );
    kani::cover!(size == 2 && retained, "jlreq-law-branch:one-line-left");
    kani::cover!(size == 3 && !forced, "jlreq-law-branch:move-from-foot");
    kani::cover!(size == 2 && forced, "jlreq-law-branch:require-new-column");
    kani::cover!(true, "jlreq-law-reached");
}

#[kani::proof]
fn a_shift_preserves_the_offset_below_the_next_heading() {
    let first: i32 = kani::any();
    let slot: i32 = kani::any();
    let floor: i32 = kani::any();
    let ordinal: usize = kani::any();
    kani::assume(first >= 0 && slot >= first && floor >= 0);
    let at = PageSlot {
        ordinal,
        used: slot,
    };
    let moved = at.shifted(first, floor);
    let target = i64::from(floor) + i64::from(slot) - i64::from(first);
    let fits = ordinal < usize::MAX && target <= i64::from(i32::MAX);
    kani::assert(
        moved.is_some() == fits,
        "jlreq-law-assertion:shift-rejects-exactly-unrepresentable-destinations",
    );
    if let Some(row) = moved {
        kani::assert(
            row.ordinal == ordinal + 1 && i64::from(row.used) == target,
            "jlreq-law-assertion:shift-preserves-offset-below-reservation",
        );
        kani::cover!(
            floor > 0 && slot == first && row.used == floor,
            "jlreq-law-branch:first-displaced-row"
        );
        kani::cover!(
            floor > 0 && row.used > floor,
            "jlreq-law-branch:later-displaced-row"
        );
    }
    kani::cover!(
        target > i64::from(i32::MAX) && moved.is_none(),
        "jlreq-law-branch:no-row-wrap"
    );
    kani::cover!(
        ordinal == usize::MAX && moved.is_none(),
        "jlreq-law-branch:no-column-wrap"
    );
    kani::cover!(true, "jlreq-law-reached");
}

#[kani::proof]
#[kani::unwind(4)]
fn a_picture_uses_the_first_column_with_enough_free_rows() {
    use super::{PagePlan, SpanColumns};
    use crate::region::PageGrid;
    let plan = PagePlan::new(PageGrid::new(8, 4, 6, 8).expect("eight columns"));
    let mut spans = SpanColumns::default();
    spans.reserved.push((0, 7, 2));
    spans.reserved.push((1, 4, 3));
    let at = PageSlot {
        ordinal: 0,
        used: 5,
    };
    let depth = i32::from(kani::any::<u8>());
    kani::assume(depth > 0 && depth <= 48);
    let destination = spans
        .next_fit(at, |slot| {
            plan.relative_room(slot, None).1 >= crate::axis::block_extent(depth)
        })
        .expect("last column is free");
    let (target, row) = if depth <= 24 {
        (1, 3)
    } else if depth <= 32 {
        (4, 2)
    } else {
        (7, 0)
    };
    kani::assert(
        destination.ordinal == target && destination.used == row,
        "jlreq-law-assertion:picture-uses-first-free-run",
    );
    kani::cover!(
        depth == 24 && destination.ordinal == 1,
        "jlreq-law-branch:beside"
    );
    kani::cover!(
        depth == 25 && destination.ordinal == 4,
        "jlreq-law-branch:lower-wall"
    );
    kani::cover!(
        depth == 48 && destination.ordinal == 7,
        "jlreq-law-branch:clear-column"
    );
    kani::cover!(true, "jlreq-law-reached");
}

impl super::SpanColumns {
    pub(in crate::region::page_plan) fn under_two_column_heading() -> Self {
        let mut spans = Self::default();
        spans.reserved.push((0, 2, 3));
        spans
    }
}

#[kani::proof]
#[kani::unwind(4)]
fn the_first_changed_column_caps_a_heading_reservation() {
    use super::{PagePlan, SpanColumns};
    use crate::region::PageGrid;
    let grid = PageGrid::new(8, 4, 6, 8).expect("eight columns");
    let plan = PagePlan::new(grid);
    let ordinal = usize::from(kani::any::<u8>());
    let used = i32::from(kani::any::<u8>());
    kani::assume(ordinal < 8 && used <= 6);
    let mut spans = SpanColumns::default();
    spans.reserved.push((0, 7, 2));
    spans.reserved.push((1, 4, 3));
    let floor = |n: usize| {
        if (1..4).contains(&n) {
            3
        } else if n < 7 {
            2
        } else {
            0
        }
    };
    kani::assume(used >= floor(ordinal));
    let at = PageSlot { ordinal, used };
    let (next, fee) = spans.carry(&plan, at, None).expect("next available column");
    let target = if used > floor(ordinal) || ordinal == 0 || ordinal == 7 {
        ordinal + 1
    } else if ordinal < 4 {
        4
    } else {
        7
    };
    kani::assert(
        next.ordinal == target && next.used == floor(target),
        "jlreq-law-assertion:carry-stops-at-the-first-change",
    );
    let free = u128::try_from((6 - used) * 8).expect("nonnegative");
    kani::assert(
        fee == free * free * u128::try_from(target - ordinal).expect("distance"),
        "jlreq-law-assertion:charge-each-skipped-column",
    );
    kani::cover!(
        ordinal == 1 && next.ordinal == 4 && next.used == 2,
        "jlreq-law-branch:overlapping-spans"
    );
    kani::cover!(
        ordinal == 4 && next.ordinal == 7 && next.used == 0,
        "jlreq-law-branch:first-free-column"
    );
    kani::cover!(
        ordinal == 1 && next.ordinal == 2 && next.used == 3,
        "jlreq-law-branch:advance-with-body"
    );
    kani::cover!(true, "jlreq-law-reached");
}

#[kani::proof]
fn the_remaining_column_window_preserves_every_later_heading() {
    use super::SpanColumns;
    use crate::region::{BlockHeading, PageGrid, SpanningHeading};
    let grid = PageGrid::new(8, 4, 8, 5).expect("five columns");
    let heading = BlockHeading::new(2).expect("two slots");
    let span_columns = i32::from(kani::any::<u8>());
    let requested = i32::from(kani::any::<u8>());
    let col = i32::from(kani::any::<u8>());
    let line = i32::from(kani::any::<u8>());
    let later = i32::from(kani::any::<u8>());
    let row = i32::from(kani::any::<u8>());
    kani::assume(
        (2..=5).contains(&span_columns)
            && requested + span_columns <= 5
            && col < 5
            && line > 0
            && line <= 8,
    );
    kani::assume(later < 5 && row < 8 && (later > col || later == col && row >= line));
    let title = SpanningHeading::new(heading, span_columns).expect("columns");
    let span = if kani::any::<bool>() {
        title.with_first_column(requested).expect("inside")
    } else {
        title
    };
    let at = PageSlot {
        ordinal: usize::try_from(col + 5).expect("second page"),
        used: line,
    };
    let (first, last) = SpanColumns::window(grid, span, at).expect("future starts");
    let actual = span.first_column(grid, later, row).expect("valid location");
    let dest = usize::try_from(actual + 5).expect("column");
    kani::assert(
        first <= dest && dest <= last,
        "jlreq-law-assertion:later-turn-within-window",
    );
    let previous = usize::from(kani::any::<u8>());
    kani::assume(previous >= 5 && previous <= at.ordinal);
    let carried = previous >= first && previous.min(last) >= dest;
    kani::assert(
        carried == (previous >= dest),
        "jlreq-law-assertion:column-compression-preserves-the-prefix",
    );
    kani::cover!(previous < first, "jlreq-law-branch:discarded-column");
    kani::cover!(previous > last, "jlreq-law-branch:grouped-column");
    kani::cover!(
        first == dest && dest == last && previous == dest,
        "jlreq-law-branch:only-start"
    );
    kani::cover!(true, "jlreq-law-reached");
}
