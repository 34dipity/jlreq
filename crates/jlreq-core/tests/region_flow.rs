// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The block axis is a search, not a scan.
//!
//! Filling a region until the next line does not fit is five lines of consumer code, and [ADR 0027](../../docs/adr/0027-the-layout-is-the-editor-surface.md) said as much when it excluded pagination.
//! What a scan cannot do is *choose* where to break: an orphan left at the foot of one region and a widow stranded at the head of the next are both avoidable,
//! and avoiding them means paying for slack somewhere earlier.
//! That is break selection,
//! which [ADR 0015](../../docs/adr/0015-the-crate-graph-and-the-inline-line-seam.md) places here.

mod flow_support;

use flow_support::{FixtureError, ensure, ensure_eq, refused};

use jlreq_core::{
    BlockExtent, CompositionLimits, CompositionResource, FlowLine, InlineExtent, InputErrorCode,
    PageGrid, PagePoint, RegionPlan, WritingMode, flow,
};

const fn block(units: i32) -> BlockExtent {
    BlockExtent::from_units(units)
}

fn parallel_line(
    page: usize,
    at: Option<i32>,
    depth: i32,
    gap: i32,
) -> Result<jlreq_core::ParallelNoteLine, jlreq_core::InputError> {
    jlreq_core::ParallelNoteLine::new(
        page,
        at.map(jlreq_core::BlockOffset::from_units),
        block(depth),
        block(gap),
    )
}

#[test]
fn parallel_notes_share_the_body_depth_but_keep_their_own_measure() -> Result<(), FixtureError> {
    use jlreq_core::{
        BlockOffset, ParallelNoteArea,
        ParallelNoteEdge::{Foot, Head},
    };
    let at = BlockOffset::from_units;
    let grid = PageGrid::new(8, 3, 2, 2)?;
    let gap = InlineExtent::from_units(16);
    let vertical = WritingMode::VerticalRl;
    for (edge, body, note) in [(Head, 31, 0), (Foot, 0, 80)] {
        let area = ParallelNoteArea::new(edge, 5, 3)?;
        let with_notes = grid.with_parallel_area(area)?.with_gaps(block(4), gap)?;
        ensure_eq!(
            with_notes,
            grid.with_gaps(block(4), gap)?.with_parallel_area(area)?
        );
        ensure_eq!(with_notes.parallel_area(), Some(area));
        ensure_eq!(with_notes.dimensions(vertical), (20, 95));
        ensure_eq!(with_notes.line_extent().units(), 24);
        ensure_eq!(with_notes.position(WritingMode::HorizontalTb, 0, 0), None);
        ensure_eq!(
            with_notes
                .line_origin(vertical, 0, 0)
                .map(PagePoint::coordinates),
            Some((12, body))
        );
        for (ordinal, page, extra) in [(0, 1, 0), (1, 1, 40), (2, 2, 0), (3, 2, 40)] {
            for (line, x, offset) in [(0, 12, 0), (1, 0, 12)] {
                let mark = with_notes
                    .position(vertical, ordinal, line)
                    .ok_or(FixtureError::Missing("body line"))?;
                ensure_eq!(mark.origin().coordinates(), (x, body + extra));
                ensure_eq!(with_notes.parallel_target(mark), Some(at(offset)));
                let row = with_notes
                    .parallel_position(page, at(offset), block(5))
                    .ok_or(FixtureError::Missing("note line"))?;
                ensure_eq!(row.origin().coordinates(), (x + 3, note));
                ensure_eq!(
                    (row.page(), row.is_left(), row.line_depth()),
                    (page, page == 1, block(5))
                );
                ensure_eq!(with_notes.parallel_target(row), Some(at(offset)));
            }
        }
    }
    Ok(())
}

#[test]
fn parallel_notes_at_the_fore_edge_move_only_the_even_body() -> Result<(), FixtureError> {
    use jlreq_core::{
        BlockOffset, ParallelNoteArea,
        ParallelNoteEdge::{ForeEdge, Right},
    };
    let at = BlockOffset::from_units;
    let grid = PageGrid::new(8, 3, 2, 2)?.with_gaps(block(4), InlineExtent::from_units(16))?;
    let mode = WritingMode::HorizontalTb;
    for (edge, even_body, even_note) in [(ForeEdge, 31, 0), (Right, 0, 80)] {
        let page = grid.with_parallel_area(ParallelNoteArea::new(edge, 5, 3)?)?;
        ensure_eq!(page.dimensions(mode), (95, 20));
        ensure_eq!(page.position(WritingMode::VerticalRl, 0, 0), None);
        for (leaf, body, note) in [(1, 0, 80), (2, even_body, even_note), (3, 0, 80)] {
            let pos = page
                .position(mode, (leaf - 1) * 2 + 1, 1)
                .ok_or(FixtureError::Missing("body"))?;
            ensure_eq!(pos.origin().coordinates(), (body + 40, 12));
            ensure_eq!(page.parallel_target(pos), Some(at(12)));
            let row = page
                .parallel_position(leaf, at(12), block(5))
                .ok_or(FixtureError::Missing("sidenote"))?;
            ensure_eq!(row.origin().coordinates(), (note, 12));
            ensure_eq!((row.page(), row.is_left()), (leaf, leaf == 2));
            ensure_eq!(page.parallel_target(row), Some(at(12)));
        }
    }
    Ok(())
}

#[test]
fn parallel_notes_check_both_edges_and_replace_a_previous_reservation() -> Result<(), FixtureError>
{
    use jlreq_core::{
        BlockOffset, ParallelNoteArea,
        ParallelNoteEdge::{Foot, Head},
    };
    let at = BlockOffset::from_units;
    let grid = PageGrid::new(8, 3, 2, 1)?;
    let top = ParallelNoteArea::new(Head, 6, 4)?;
    let bottom = ParallelNoteArea::new(Foot, 5, 5)?.with_clearance(InlineExtent::zero())?;
    ensure_eq!(grid.parallel_area(), None);
    ensure_eq!(grid.parallel_position(1, at(0), block(5)), None);
    let page = grid.with_parallel_area(top)?.with_parallel_area(bottom)?;
    ensure_eq!(page.dimensions(WritingMode::VerticalRl), (16, 49));
    ensure_eq!(
        page.parallel_position(2, at(11), block(5))
            .map(|p| p.origin().coordinates()),
        Some((0, 24))
    );
    for (leaf, offset, depth) in [
        (0, 0, 5),
        (1, -1, 5),
        (1, 12, 5),
        (1, 0, 0),
        (2, i32::MAX, i32::MAX),
    ] {
        ensure_eq!(page.parallel_position(leaf, at(offset), block(depth)), None);
    }
    ensure!(
        grid.with_parallel_area(ParallelNoteArea::new(Head, 8, 1)?)
            .is_err()
    );
    ensure!(
        PageGrid::new(i32::MAX, 1, 1, 1)?
            .with_parallel_area(bottom)
            .is_err()
    );
    let full = PageGrid::new(8, 1, 1, 2)?.with_parallel_area(bottom)?;
    ensure!(
        full.with_gaps(block(0), InlineExtent::from_units(i32::MAX - 16))
            .is_err()
    );
    Ok(())
}

#[test]
fn parallel_notes_move_headings_tables_and_pictures_with_the_body() -> Result<(), FixtureError> {
    use jlreq_core::{
        BlockHeading, DividableTable, Illustration, PageCursor, ParallelNoteArea,
        ParallelNoteEdge::Head, Size,
    };

    let grid = PageGrid::new(8, 4, 10, 1)?
        .with_gaps(block(4), InlineExtent::zero())?
        .with_parallel_area(ParallelNoteArea::new(Head, 5, 3)?)?;
    let mode = WritingMode::VerticalRl;
    let mut cursor = PageCursor::new(grid, mode);
    let group = cursor
        .heading(BlockHeading::new(1)?, &blocks([8]))
        .ok_or(FixtureError::Missing("heading"))?;
    ensure_eq!(
        group.first().map(|p| p.origin().coordinates()),
        Some((108, 31))
    );
    let table = cursor
        .table(DividableTable::new(grid.line_extent(), &blocks([8])))
        .ok_or(FixtureError::Missing("table"))?;
    ensure_eq!(
        table.first().map(|p| p.position().origin().coordinates()),
        Some((96, 31))
    );
    let rows = (0..12)
        .map(|n| FlowLine::new(0..3, block(8), n))
        .collect::<Result<Vec<_>, _>>()?;
    let picture = Illustration::new(Size::new(InlineExtent::from_units(16), block(66))?);
    let placed = grid.place_illustrations(mode, &rows, &[(5, picture)])?;
    ensure_eq!(
        placed.get(4).map(|p| p.position().origin().coordinates()),
        Some((0, 39))
    );
    Ok(())
}

#[test]
fn parallel_notes_leave_a_carried_footnote_and_its_rule_in_the_shifted_body()
-> Result<(), FixtureError> {
    use jlreq_core::{
        FootnoteLine, FootnotePlacement, ParallelNoteArea, ParallelNoteEdge::ForeEdge,
    };
    let page =
        PageGrid::new(8, 4, 2, 1)?.with_parallel_area(ParallelNoteArea::new(ForeEdge, 5, 3)?)?;
    let mark = FlowLine::new(0..3, block(8), 0)?;
    let note = FootnoteLine::new(0, InlineExtent::from_units(6), block(6))?;
    let placed = page.place_footnotes(&[mark], &[note])?;
    let Some(FootnotePlacement::Note {
        position,
        rule: Some(rule),
        ..
    }) = placed.last()
    else {
        return Err(FixtureError::Missing("carried footnote and rule"));
    };
    ensure_eq!(position.page(), 2);
    ensure_eq!(position.origin().coordinates(), (33, 10));
    ensure_eq!(rule.coordinates(), (31, 5));
    Ok(())
}

#[test]
fn parallel_notes_keep_their_own_cell_measure_and_gaps() -> Result<(), FixtureError> {
    use jlreq_core::{ParallelNoteArea, ParallelNoteEdge};

    let inline = InlineExtent::from_units;
    let head = ParallelNoteArea::new(ParallelNoteEdge::Head, 7, 15)?;
    ensure_eq!(head.edge(), ParallelNoteEdge::Head);
    ensure_eq!(head.writing_mode(), WritingMode::VerticalRl);
    ensure_eq!(head.cell(), 7);
    ensure_eq!(head.line_extent(), inline(105));
    ensure_eq!(head.line_gap(), block(4));
    ensure_eq!(head.note_gap(), block(4));
    ensure_eq!(head.reservation(9), Some(inline(123)));
    ensure!(!head.uses_spread());
    ensure!(head.by_spread()?.uses_spread());
    let compact = head.with_clearance(inline(3))?.with_gaps(block(2), None)?;
    ensure_eq!(compact.reservation(9), Some(inline(108)));
    ensure_eq!(compact.line_gap(), block(2));
    ensure_eq!(compact.note_gap(), block(2));
    let spaced = compact.with_gaps(block(1), Some(block(5)))?;
    ensure_eq!(spaced.line_gap(), block(1));
    ensure_eq!(spaced.note_gap(), block(5));
    let foot = ParallelNoteArea::new(ParallelNoteEdge::Foot, 8, 25)?;
    ensure_eq!(foot.line_gap(), block(4));
    ensure!(foot.by_spread()?.uses_spread());
    for edge in [ParallelNoteEdge::Right, ParallelNoteEdge::ForeEdge] {
        let side = ParallelNoteArea::new(edge, 6, 20)?;
        ensure_eq!(side.writing_mode(), WritingMode::HorizontalTb);
        ensure!(side.by_spread().is_err());
    }
    Ok(())
}

#[test]
fn parallel_notes_reject_impossible_sizes_without_limiting_short_measures()
-> Result<(), FixtureError> {
    use jlreq_core::{ParallelNoteArea, ParallelNoteEdge::Right};

    let inline = InlineExtent::from_units;
    let one = ParallelNoteArea::new(Right, 2, 1)?;
    ensure_eq!(one.reservation(1), None);
    ensure_eq!(one.reservation(2), None);
    ensure_eq!(one.reservation(3), Some(inline(8)));
    ensure_eq!(one.reservation(i32::MAX), None);
    ensure_eq!(
        one.with_clearance(inline(0))?.reservation(i32::MAX),
        Some(inline(2))
    );
    let full = ParallelNoteArea::new(Right, 1, i32::MAX)?;
    ensure_eq!(full.reservation(2), None);
    ensure_eq!(
        full.with_clearance(inline(0))?.reservation(2),
        Some(inline(i32::MAX))
    );
    for invalid in [
        ParallelNoteArea::new(Right, 0, 5),
        ParallelNoteArea::new(Right, 2, 0),
        ParallelNoteArea::new(Right, 2, i32::MAX),
        one.with_clearance(inline(-1)),
        one.with_gaps(block(-1), None),
        one.with_gaps(block(1), Some(block(-1))),
    ] {
        ensure_eq!(
            refused(invalid, "parallel note area")?.code(),
            InputErrorCode::InvalidSize
        );
    }
    Ok(())
}

#[test]
fn parallel_notes_can_move_to_the_preceding_leaf_of_a_vertical_spread() -> Result<(), FixtureError>
{
    let at = jlreq_core::BlockOffset::from_units;
    let grid = PageGrid::new(2, 5, 5, 1)?;
    let notes = [
        parallel_line(3, Some(7), 6, 3)?,
        parallel_line(3, Some(9), 5, 1)?,
    ];
    ensure_eq!(grid.place_parallel_notes(&notes)?, [(3, at(0)), (4, at(0))]);
    ensure_eq!(
        grid.place_vertical_parallel_notes_by_spread(&notes)?,
        [(2, at(4)), (3, at(5))]
    );
    let on_leaf = [
        parallel_line(2, Some(7), 5, 0)?,
        parallel_line(3, Some(4), 3, 1)?,
    ];
    ensure_eq!(
        grid.place_vertical_parallel_notes_by_spread(&on_leaf)?,
        [(2, at(5)), (3, at(4))]
    );
    Ok(())
}

#[test]
fn parallel_notes_preserve_the_opening_and_pack_across_both_leaves() -> Result<(), FixtureError> {
    let at = jlreq_core::BlockOffset::from_units;
    let grid = PageGrid::new(2, 5, 5, 1)?;
    let notes = [
        parallel_line(1, Some(6), 6, 0)?,
        parallel_line(1, None, 5, 2)?,
        parallel_line(2, Some(3), 4, 1)?,
        parallel_line(2, Some(8), 6, 2)?,
        parallel_line(3, Some(7), 5, 0)?,
        parallel_line(4, Some(2), 2, 2)?,
    ];
    ensure_eq!(
        grid.place_vertical_parallel_notes_by_spread(&notes)?,
        [
            (1, at(0)),
            (2, at(0)),
            (2, at(6)),
            (3, at(0)),
            (4, at(0)),
            (4, at(7))
        ]
    );
    let split = [
        parallel_line(6, Some(3), 6, 0)?,
        parallel_line(6, None, 6, 1)?,
        parallel_line(7, Some(1), 3, 1)?,
    ];
    ensure_eq!(
        grid.place_vertical_parallel_notes_by_spread(&split)?,
        [(6, at(3)), (7, at(0)), (7, at(7))]
    );
    Ok(())
}

#[test]
fn parallel_notes_refuse_an_impossible_spread_instead_of_wrapping_the_page_number()
-> Result<(), FixtureError> {
    let at = jlreq_core::BlockOffset::from_units;
    let grid = PageGrid::new(2, 5, 5, 1)?;
    let first = parallel_line(usize::MAX, Some(4), 10, 0)?;
    let next = parallel_line(usize::MAX, None, 10, i32::MAX)?;
    ensure_eq!(
        grid.place_vertical_parallel_notes_by_spread(&[first, next])?,
        [(usize::MAX - 1, at(0)), (usize::MAX, at(0))]
    );
    ensure!(
        grid.place_vertical_parallel_notes_by_spread(&[first, next, next])
            .is_err()
    );
    ensure!(
        grid.place_vertical_parallel_notes_by_spread(&[next])
            .is_err()
    );
    ensure!(
        grid.place_vertical_parallel_notes_by_spread(&[])?
            .is_empty()
    );
    Ok(())
}

#[test]
fn parallel_notes_keep_each_reference_until_the_next_line_needs_space() -> Result<(), FixtureError>
{
    let at = jlreq_core::BlockOffset::from_units;
    let grid = PageGrid::new(2, 5, 5, 1)?;
    for (first, second, expected) in [
        (1, 6, [1, 6]),
        (1, 2, [1, 4]),
        (3, 9, [3, 7]),
        (7, 9, [4, 7]),
        (4, 7, [4, 7]),
    ] {
        let lines = [
            parallel_line(2, Some(first), 2, i32::MAX)?,
            parallel_line(2, Some(second), 3, 1)?,
        ];
        ensure_eq!(
            grid.place_parallel_notes(&lines)?,
            expected.map(|offset| (2, at(offset)))
        );
    }
    Ok(())
}

#[test]
fn parallel_notes_pack_from_the_start_and_carry_before_local_references() -> Result<(), FixtureError>
{
    let at = jlreq_core::BlockOffset::from_units;
    let grid = PageGrid::new(2, 5, 5, 1)?;
    let lines = [
        parallel_line(1, Some(2), 2, 0)?,
        parallel_line(1, Some(6), 3, 1)?,
        parallel_line(1, None, 4, 2)?,
        parallel_line(2, Some(0), 5, 1)?,
        parallel_line(2, None, 10, 0)?,
        parallel_line(8, Some(9), 1, 0)?,
    ];
    ensure_eq!(
        grid.place_parallel_notes(&lines)?,
        [
            (1, at(0)),
            (1, at(3)),
            (2, at(0)),
            (2, at(5)),
            (3, at(0)),
            (8, at(9))
        ]
    );
    ensure!(grid.place_parallel_notes(&[])?.is_empty());
    Ok(())
}

#[test]
fn parallel_notes_require_a_target_and_room_for_each_line() -> Result<(), FixtureError> {
    let grid = PageGrid::new(2, 5, 5, 1)?;
    for invalid in [
        parallel_line(0, Some(0), 1, 0),
        parallel_line(1, Some(-1), 1, 0),
        parallel_line(1, Some(0), 0, 0),
        parallel_line(1, Some(0), -1, 0),
        parallel_line(1, Some(0), 1, -1),
    ] {
        ensure!(invalid.is_err());
    }
    let row = parallel_line(2, Some(0), 1, 1)?;
    for rows in [
        vec![parallel_line(1, None, 1, 0)?],
        vec![parallel_line(1, Some(10), 1, 0)?],
        vec![parallel_line(1, Some(0), 11, 0)?],
        vec![row, parallel_line(3, None, 1, 0)?],
        vec![row, parallel_line(1, Some(0), 1, 0)?],
        vec![
            parallel_line(usize::MAX, Some(0), 10, 0)?,
            parallel_line(usize::MAX, None, 1, 0)?,
        ],
    ] {
        ensure!(grid.place_parallel_notes(&rows).is_err());
    }
    let last = parallel_line(usize::MAX, Some(0), 10, 0)?;
    ensure_eq!(
        grid.place_parallel_notes(&[last])?,
        [(usize::MAX, jlreq_core::BlockOffset::zero())]
    );
    Ok(())
}

#[test]
fn parallel_notes_compare_gaps_without_clamping_the_last_edge() -> Result<(), FixtureError> {
    let at = jlreq_core::BlockOffset::from_units;
    let grid = PageGrid::new(i32::MAX, 1, 1, 1)?;
    let first = parallel_line(1, Some(i32::MAX - 2), 1, 0)?;
    let last = parallel_line(1, Some(i32::MAX - 1), 1, i32::MAX - 2)?;
    let outside = parallel_line(1, Some(i32::MAX - 1), 1, i32::MAX - 1)?;
    ensure_eq!(
        grid.place_parallel_notes(&[first, last])?,
        [(1, at(0)), (1, at(i32::MAX - 1))]
    );
    ensure_eq!(
        grid.place_parallel_notes(&[first, outside])?,
        [(1, at(0)), (2, at(0))]
    );
    Ok(())
}

#[test]
fn page_grid_collects_sidenotes_in_the_lowest_column_on_the_odd_page() -> Result<(), FixtureError> {
    let grid = PageGrid::new(9, 25, 21, 2)?;
    for (source, target) in [
        (0, 1),
        (1, 1),
        (2, 5),
        (3, 5),
        (4, 5),
        (5, 5),
        (6, 9),
        (7, 9),
        (8, 9),
        (9, 9),
        (usize::MAX - 2, usize::MAX - 2),
    ] {
        ensure_eq!(grid.sidenote_column(source), Some(target));
    }
    ensure_eq!(grid.sidenote_column(usize::MAX), None);
    let single = PageGrid::new(9, 43, 21, 1)?;
    for (source, target) in [(0, 0), (1, 2), (2, 2), (185, 186), (186, 186)] {
        ensure_eq!(single.sidenote_column(source), Some(target));
    }
    ensure_eq!(single.sidenote_column(usize::MAX - 1), Some(usize::MAX - 1));
    ensure_eq!(single.sidenote_column(usize::MAX), None);
    Ok(())
}

/// All four numerical examples in JLReq §2.4.2 use points as the caller unit.
#[test]
fn page_grid_uses_only_the_intervening_gaps_on_each_axis() -> Result<(), FixtureError> {
    use WritingMode::{HorizontalTb, VerticalRl};
    for (mode, em, chars, lines, columns, leading, gutter, expected) in [
        (VerticalRl, 9, 52, 18, 1, 8, 0, (298, 468)),
        (VerticalRl, 9, 25, 21, 2, 6, 18, (309, 468)),
        (HorizontalTb, 9, 35, 28, 1, 8, 0, (315, 468)),
        (HorizontalTb, 8, 19, 40, 2, 4, 16, (320, 476)),
    ] {
        let grid = PageGrid::new(em, chars, lines, columns)?
            .with_gaps(block(leading), InlineExtent::from_units(gutter))?;
        ensure_eq!(grid.dimensions(mode), expected);
        ensure_eq!(grid.columns(), columns);
        ensure_eq!(grid.lines_per_column(), lines);
        ensure_eq!(grid.characters_per_line(), chars);
        ensure_eq!(grid.em(), em);
        ensure_eq!(grid.line_gap(), block(leading));
        ensure_eq!(grid.column_gap(), InlineExtent::from_units(gutter));
    }
    Ok(())
}

#[test]
fn an_endnote_rounds_up_only_when_the_longer_row_fits() -> Result<(), FixtureError> {
    let note = jlreq_core::Endnote::new();
    let units = InlineExtent::from_units;
    for (width, first, inset) in [(13, 7, 6), (14, 14, 0), (15, 14, 1)] {
        let grid = PageGrid::new(1, width, 1, 1)?;
        ensure_eq!(
            note.measure(grid, units(7), false),
            Some((units(first), units(inset)))
        );
    }
    Ok(())
}

#[test]
fn endnote_lengths_keep_whole_cells_and_align_both_rows() -> Result<(), FixtureError> {
    use jlreq_core::Endnote;
    let em = InlineExtent::from_units;
    let grid = PageGrid::new(9, 43, 20, 1)?.with_gaps(block(8), em(0))?;
    let note = Endnote::new();
    ensure_eq!(note.line_gap(grid), block(4));
    let shorter = note
        .with_first_line_characters(52)?
        .with_single_cell_indent()
        .with_line_gap(block(3))?;
    ensure_eq!(shorter.measure(grid, em(7), false), Some((em(364), em(23))));
    ensure_eq!(shorter.measure(grid, em(7), true), Some((em(357), em(30))));
    ensure_eq!(shorter.line_gap(grid), block(3));
    let tie = PageGrid::new(5, 5, 1, 1)?;
    ensure_eq!(note.measure(tie, em(6), false), Some((em(12), em(13))));
    check_endnote_rows(grid)?;
    for count in [-1, 0] {
        ensure!(note.with_first_line_characters(count).is_err());
    }
    ensure!(note.with_line_gap(block(-1)).is_err());
    ensure_eq!(
        note.with_first_line_characters(56)?
            .measure(grid, em(7), false),
        None
    );
    ensure_eq!(
        note.with_first_line_characters(i32::MAX)?
            .measure(grid, em(7), false),
        None
    );
    let narrow = PageGrid::new(i32::MAX, 1, 1, 1)?;
    ensure_eq!(
        note.measure(narrow, em(i32::MAX), false),
        Some((em(i32::MAX), em(0)))
    );
    ensure_eq!(note.measure(narrow, em(i32::MAX), true), None);
    Ok(())
}

fn check_endnote_rows(grid: PageGrid) -> Result<(), FixtureError> {
    let note = jlreq_core::Endnote::new();
    let em = InlineExtent::from_units;
    let mut checked = std::collections::BTreeSet::new();
    for page in [grid, PageGrid::new(9, 1, 1, 1)?] {
        for continuation in [false, true] {
            for cell in [-1, 0, 7, 388] {
                let key = (page.line_extent().units(), cell, continuation);
                let expected = match key {
                    (9, 7, false) => Some((em(7), em(2))),
                    (387, 7, false) => Some((em(371), em(16))),
                    (387, 7, true) => Some((em(357), em(30))),
                    _ => None,
                };
                ensure_eq!(
                    note.measure(page, em(cell), continuation),
                    expected,
                    "endnote {key:?}"
                );
                ensure!(checked.insert(key), "repeated endnote {key:?}");
            }
        }
    }
    for width in [9, 387] {
        for cell in [-1, 0, 7, 388] {
            for continuation in [false, true] {
                let key = (width, cell, continuation);
                ensure!(checked.remove(&key), "unchecked endnote {key:?}");
            }
        }
    }
    ensure!(checked.is_empty());
    Ok(())
}

#[test]
fn page_grid_allows_a_number_beside_a_figure_until_their_boxes_overlap() -> Result<(), FixtureError>
{
    use jlreq_core::{PageLabels, Size};
    let grid = PageGrid::new(8, 4, 6, 1)?;
    let side = Size::square(8)?;
    let normally = PageLabels::new(None, Some(side));
    for (x, y, show) in [
        (24, 40, true),
        (24, 52, true),
        (24, 53, false),
        (16, 60, true),
        (17, 60, false),
        (24, 67, false),
        (24, 68, true),
    ] {
        let origins = grid
            .place_labels_around(
                (WritingMode::HorizontalTb, 1),
                normally.allow_adjacent_numbers(),
                &[((x, y), side)],
            )
            .map_err(|e| FixtureError::Mismatch(e.to_string()))?;
        ensure_eq!(origins.page_number().is_some(), show);
    }
    let overlap = grid
        .place_labels_around(
            (WritingMode::HorizontalTb, 1),
            normally,
            &[((24, 60), side)],
        )
        .map_err(|e| FixtureError::Mismatch(e.to_string()))?;
    ensure_eq!(overlap.page_number(), None);
    Ok(())
}

#[test]
fn page_grid_omits_a_number_only_beside_an_object_on_its_edge() -> Result<(), FixtureError> {
    use jlreq_core::{LabelPosition, PageLabels, Size};
    let grid = PageGrid::new(8, 4, 6, 1)?;
    let size = Size::new(InlineExtent::from_units(8), block(6))?;
    let labels = PageLabels::new(Some(size), Some(size))
        .with_positions(LabelPosition::BottomOuter, LabelPosition::BottomOuter);
    for (page, x, y, number, head) in [
        (1, 24, 40, None, 24),
        (1, 17, 40, None, 24),
        (1, 16, 40, Some(24), 4),
        (1, 24, 39, Some(24), 4),
        (2, 7, 40, None, 0),
        (2, 8, 40, Some(0), 20),
    ] {
        let origins = grid
            .place_labels_around(
                (WritingMode::HorizontalTb, page),
                labels,
                &[((x, y), Size::square(8)?)],
            )
            .map_err(|e| FixtureError::Mismatch(e.to_string()))?;
        ensure_eq!(origins.page_number().map(|p| p.coordinates().0), number);
        ensure_eq!(
            origins.running_head().map(|p| p.coordinates().0),
            Some(head)
        );
    }
    Ok(())
}

#[test]
fn page_grid_checks_the_physical_edge_in_vertical_books() -> Result<(), FixtureError> {
    use jlreq_core::{LabelPosition, PageLabels, Size};
    let grid = PageGrid::new(8, 12, 6, 1)?;
    let size = Size::square(8)?;
    let object = Size::new(InlineExtent::from_units(12), block(4))?;
    for (position, page, x, y, show) in [
        (LabelPosition::TopOuter, 1, 8, 0, false),
        (LabelPosition::BottomOuter, 1, 8, 84, false),
        (LabelPosition::BottomOuter, 1, 8, 83, true),
        (LabelPosition::ForeEdge, 1, 0, 37, false),
        (LabelPosition::ForeEdge, 1, 0, 36, true),
        (LabelPosition::ForeEdge, 2, 44, 48, false),
        (LabelPosition::ForeEdge, 2, 43, 48, true),
    ] {
        let labels = PageLabels::new(None, Some(size)).with_positions(position, position);
        let origins = grid
            .place_labels_around((WritingMode::VerticalRl, page), labels, &[((x, y), object)])
            .map_err(|e| FixtureError::Mismatch(e.to_string()))?;
        ensure_eq!(origins.page_number().is_some(), show);
    }
    Ok(())
}

#[test]
fn page_grid_preserves_a_single_cell_and_rejects_invalid_geometry() -> Result<(), FixtureError> {
    let maximum = PageGrid::new(i32::MAX, 1, 1, 1)?
        .with_gaps(block(i32::MAX), InlineExtent::from_units(i32::MAX))?;
    ensure_eq!(
        maximum.dimensions(WritingMode::HorizontalTb),
        (i32::MAX, i32::MAX)
    );
    let grid = PageGrid::new(8, 19, 40, 2)?;
    ensure_eq!(grid.line_extent().units(), 152);
    ensure_eq!(grid.size().inline().units(), 304);
    ensure_eq!(grid.size().block().units(), 320);
    for invalid in [
        PageGrid::new(0, 1, 1, 1),
        PageGrid::new(1, 0, 1, 1),
        PageGrid::new(1, 1, 0, 1),
        PageGrid::new(1, 1, 1, 0),
        PageGrid::new(i32::MAX, 2, 1, 1),
        PageGrid::new(2, 1, i32::MAX, 1),
        PageGrid::new(2, 1, 1, i32::MAX),
        grid.with_gaps(block(-1), InlineExtent::zero()),
        grid.with_gaps(block(0), InlineExtent::from_units(-1)),
        grid.with_gaps(block(i32::MAX), InlineExtent::zero()),
        grid.with_gaps(block(0), InlineExtent::from_units(i32::MAX)),
    ] {
        ensure_eq!(
            refused(invalid, "page grid")?.code(),
            InputErrorCode::InvalidSize
        );
    }
    Ok(())
}

/// Figures 20 and 22 start each column at the leading edge of the block axis.
#[test]
fn page_grid_locates_the_first_cell_of_each_line() -> Result<(), FixtureError> {
    use WritingMode::{HorizontalTb, VerticalRl};
    let grid = PageGrid::new(8, 3, 2, 2)?.with_gaps(block(4), InlineExtent::from_units(16))?;
    for (column, line, horizontal, vertical) in [
        (0, 0, (0, 0), (12, 0)),
        (0, 1, (0, 12), (0, 0)),
        (1, 0, (40, 0), (12, 40)),
        (1, 1, (40, 12), (0, 40)),
    ] {
        ensure_eq!(
            grid.line_origin(HorizontalTb, column, line)
                .map(PagePoint::coordinates),
            Some(horizontal)
        );
        ensure_eq!(
            grid.line_origin(VerticalRl, column, line)
                .map(PagePoint::coordinates),
            Some(vertical)
        );
    }
    for (column, line) in [(-1, 0), (0, -1), (2, 0), (0, 2), (i32::MAX, i32::MAX)] {
        ensure_eq!(
            grid.line_origin(VerticalRl, column, line)
                .map(PagePoint::coordinates),
            None
        );
    }
    let single = PageGrid::new(i32::MAX, 1, 1, 1)?
        .with_gaps(block(i32::MAX), InlineExtent::from_units(i32::MAX))?;
    ensure_eq!(
        single
            .line_origin(VerticalRl, 0, 0)
            .map(PagePoint::coordinates),
        Some((0, 0))
    );
    Ok(())
}

/// A spread starts at the verso and page one has no preceding verso in the document.
#[test]
fn grid_positions_cover_the_recto_and_the_next_spread() -> Result<(), FixtureError> {
    use WritingMode::{HorizontalTb, VerticalRl};
    let grid = PageGrid::new(8, 3, 2, 2)?.with_gaps(block(4), InlineExtent::from_units(16))?;
    for (ordinal, page, spread, column, vertical_left) in [
        (0, 1, 0, 0, true),
        (1, 1, 0, 1, true),
        (2, 2, 1, 0, false),
        (3, 2, 1, 1, false),
        (4, 3, 1, 0, true),
        (6, 4, 2, 0, false),
    ] {
        for (mode, left) in [(VerticalRl, vertical_left), (HorizontalTb, !vertical_left)] {
            let placed = grid.position(mode, ordinal, 1);
            ensure_eq!(
                placed.map(|p| (p.page(), p.spread(), p.column(), p.is_left())),
                Some((page, spread, column, left))
            );
            ensure_eq!(
                placed.map(jlreq_core::PagePosition::origin),
                grid.line_origin(mode, column, 1)
            );
        }
    }
    ensure_eq!(grid.position(VerticalRl, 3, 2), None);
    ensure_eq!(
        PageGrid::new(1, 1, 1, 1)?.position(HorizontalTb, usize::MAX, 0),
        None
    );
    Ok(())
}

#[test]
fn an_unsuitable_heading_reservation_leaves_the_cursor_unchanged() -> Result<(), FixtureError> {
    let grid = PageGrid::new(8, 4, 5, 1)?.with_gaps(block(4), InlineExtent::zero())?;
    let mut cursor = jlreq_core::PageCursor::new(grid, WritingMode::VerticalRl);
    let before = cursor;
    let heading = jlreq_core::BlockHeading::new(3)?;
    ensure_eq!(cursor.heading(heading, &blocks([20, 20])), None);
    ensure_eq!(cursor, before);
    ensure_eq!(cursor.heading(heading, &[]), None);
    ensure_eq!(cursor, before);
    let group = cursor.heading(heading, &blocks([8, 10]));
    let points = group
        .iter()
        .flatten()
        .map(|p| p.origin().coordinates())
        .collect::<Vec<_>>();
    ensure_eq!(points, [(43, 0), (29, 0)]);
    ensure_eq!(
        cursor.body_line().map(|p| p.origin().coordinates()),
        Some((12, 0))
    );
    Ok(())
}

#[test]
fn a_recto_start_skips_exactly_the_unoccupied_verso() -> Result<(), FixtureError> {
    use jlreq_core::{BlockHeading, HeadingStart, PageCursor};
    let grid = PageGrid::new(8, 3, 4, 1)?;
    let mut cursor = PageCursor::new(grid, WritingMode::VerticalRl);
    let heading = BlockHeading::new(2)?.with_start(HeadingStart::Recto);
    for page in [1, 3, 5] {
        let rows = cursor.heading(heading, &blocks([8]));
        let first = rows.as_deref().and_then(|v| v.first());
        ensure_eq!(first.map(|row| row.page()), Some(page));
        ensure_eq!(
            cursor.body_line().map(jlreq_core::PagePosition::page),
            Some(page)
        );
    }
    Ok(())
}

#[test]
fn figure_199_leaves_any_shortfall_in_the_last_column() -> Result<(), FixtureError> {
    use jlreq_core::PageCursor;
    let grid = PageGrid::new(8, 3, 30, 3)?;
    let cursor = PageCursor::new(grid, WritingMode::HorizontalTb);
    for (index, expected) in [
        (0, (0, 0)),
        (16, (0, 128)),
        (17, (24, 0)),
        (33, (24, 128)),
        (34, (48, 0)),
        (49, (48, 120)),
    ] {
        ensure_eq!(
            cursor
                .closing_line(index, 50)
                .map(|p| p.origin().coordinates()),
            Some(expected)
        );
    }
    ensure_eq!(cursor.closing_line(50, 50), None);
    ensure_eq!(cursor.closing_line(0, 0), None);
    let mut heading = cursor;
    ensure!(
        heading
            .heading(jlreq_core::BlockHeading::new(3)?, &blocks([8]))
            .is_some()
    );
    ensure_eq!(
        heading
            .closing_line(0, 2)
            .map(jlreq_core::PagePosition::column),
        Some(0)
    );
    ensure_eq!(
        heading
            .closing_line(1, 2)
            .map(jlreq_core::PagePosition::column),
        Some(1)
    );
    Ok(())
}

#[test]
fn footnotes_fit_whole_characters_and_keep_the_right_edge() -> Result<(), FixtureError> {
    let em = InlineExtent::from_units;
    for (characters, length, indent) in [(34, 301, 5), (35, 315, 0)] {
        let grid = PageGrid::new(9, characters, 20, 1)?;
        ensure_eq!(grid.footnote_measure(em(7)), Some((em(length), em(indent))));
        for invalid in [-1, 0, 316] {
            ensure_eq!(grid.footnote_measure(em(invalid)), None);
        }
    }
    let maximum = PageGrid::new(i32::MAX, 1, 1, 1)?;
    ensure_eq!(
        maximum.footnote_measure(em(i32::MAX - 1)),
        Some((em(i32::MAX - 1), em(1)))
    );
    Ok(())
}

#[test]
fn footnote_carry_runs_before_new_marks_and_never_loses_a_line() -> Result<(), FixtureError> {
    use jlreq_core::{FootnoteLine, FootnotePlacement};
    let grid = PageGrid::new(8, 4, 4, 2)?.with_gaps(block(4), InlineExtent::from_units(8))?;
    let note = |anchor| FootnoteLine::new(anchor, InlineExtent::from_units(6), block(6));
    let lines = [note(0)?, note(0)?, note(0)?, note(0)?, note(1)?];
    let body = [
        FlowLine::new(0..3, block(8), 0)?,
        FlowLine::new(0..3, block(8), 1)?,
    ];
    let placed = grid.place_footnotes(&body, &lines)?;
    let notes = placed
        .iter()
        .filter_map(|row| {
            if let FootnotePlacement::Note {
                index, position, ..
            } = row
            {
                Some((*index, position.origin().coordinates()))
            } else {
                None
            }
        })
        .collect::<Vec<_>>();
    ensure_eq!(
        notes,
        [
            (0, (2, 20)),
            (1, (2, 29)),
            (2, (2, 38)),
            (3, (42, 29)),
            (4, (42, 38))
        ]
    );
    ensure_eq!(placed.len(), 7);
    ensure!(grid.place_footnotes(&[], &lines).is_err());
    ensure!(grid.place_footnotes(&body, &[note(1)?, note(0)?]).is_err());
    Ok(())
}

#[test]
fn an_empty_column_still_needs_room_for_the_first_note_separator() -> Result<(), FixtureError> {
    use jlreq_core::FootnoteLine;
    let line = FootnoteLine::new(0, InlineExtent::from_units(6), block(6))?;
    let grid = PageGrid::new(11, 1, 1, 1)?;
    ensure!(line.fits_column(grid));
    ensure!(!line.fits_column(PageGrid::new(10, 1, 1, 1)?));
    ensure!(!FootnoteLine::new(0, InlineExtent::from_units(12), block(6))?.fits_column(grid));
    let body = [FlowLine::new(0..3, block(8), 0)?];
    let output = grid.place_footnotes(&body, &[line])?;
    ensure_eq!(output.len(), 2);
    ensure_eq!(output.last().map(|row| row.position().page()), Some(2));
    Ok(())
}

#[test]
fn relative_illustrations_keep_the_original_column_at_twice_the_overflow()
-> Result<(), FixtureError> {
    use jlreq_core::{
        Illustration,
        IllustrationPosition::{AfterReference, ColumnFoot, NextColumn},
        Size,
    };
    let cell = InlineExtent::from_units(16);
    let grid = PageGrid::new(8, 4, 10, 1)?.with_gaps(block(4), InlineExtent::zero())?;
    let figure = |depth| Size::new(cell, block(depth)).map(Illustration::new);
    for (depth, expected) in [
        (44, AfterReference),
        (45, ColumnFoot),
        (65, ColumnFoot),
        (66, ColumnFoot),
        (67, NextColumn),
        (116, NextColumn),
    ] {
        ensure_eq!(figure(depth)?.position(grid, block(44)), Some(expected));
    }
    ensure_eq!(figure(66)?.position(grid, block(43)), Some(NextColumn));
    ensure_eq!(figure(66)?.position(grid, block(45)), Some(ColumnFoot));
    ensure_eq!(
        figure(67)?.with_weight(1, 1)?.position(grid, block(44)),
        Some(ColumnFoot)
    );
    ensure_eq!(
        figure(66)?.with_weight(3, 1)?.position(grid, block(44)),
        Some(NextColumn)
    );
    ensure!(figure(66)?.with_weight(0, 1).is_err());
    ensure!(figure(66)?.with_weight(1, -1).is_err());
    ensure_eq!(figure(117)?.position(grid, block(44)), None);
    ensure_eq!(figure(66)?.position(grid, block(-1)), None);
    ensure_eq!(figure(66)?.position(grid, block(117)), None);
    let wide = Illustration::new(Size::new(InlineExtent::from_units(33), block(6))?);
    ensure_eq!(wide.position(grid, block(44)), None);
    let largest = PageGrid::new(i32::MAX, 1, 1, 1)?;
    let equal = figure(i32::MAX)?.with_weight(i32::MAX, i32::MAX)?;
    ensure_eq!(
        equal.position(largest, block(1_073_741_823)),
        Some(NextColumn)
    );
    ensure_eq!(
        equal.position(largest, block(1_073_741_824)),
        Some(ColumnFoot)
    );
    Ok(())
}

#[test]
fn illustrations_displace_overlapping_text_or_fill_the_vacated_space() -> Result<(), FixtureError> {
    use jlreq_core::{
        IllustratedRow, Illustration,
        IllustrationPosition::{AfterReference, ColumnFoot, NextColumn},
        Size,
    };
    let grid = PageGrid::new(8, 4, 10, 1)?.with_gaps(block(4), InlineExtent::zero())?;
    let rows = (0..12)
        .map(|n| FlowLine::new(0..3, block(8), n))
        .collect::<Result<Vec<_>, _>>()?;
    let shape =
        |depth| Size::new(InlineExtent::from_units(16), block(depth)).map(Illustration::new);
    for (depth, at, kind, page, origin, anchor_page) in [
        (20, 6, AfterReference, 1, (8, 72), 1),
        (65, 4, ColumnFoot, 1, (8, 51), 2),
        (66, 4, ColumnFoot, 1, (8, 50), 2),
        (67, 10, NextColumn, 2, (8, 0), 1),
    ] {
        let result =
            grid.place_illustrations(WritingMode::HorizontalTb, &rows, &[(5, shape(depth)?)])?;
        ensure_eq!(result.len(), 13);
        let mut text = Vec::new();
        let mut figures = Vec::new();
        for (n, row) in result.iter().enumerate() {
            match *row {
                IllustratedRow::Text { line, position } => {
                    text.push((line, position.page(), position.origin().coordinates()));
                },
                IllustratedRow::Figure {
                    index,
                    position,
                    placement,
                } => figures.push((
                    n,
                    index,
                    placement,
                    position.page(),
                    position.origin().coordinates(),
                )),
                _ => {
                    ensure!(false);
                },
            }
        }
        ensure_eq!(figures, [(at, 0, kind, page, origin)]);
        ensure_eq!(
            text.iter().map(|p| p.0).collect::<Vec<_>>(),
            (0..12).collect::<Vec<_>>()
        );
        ensure_eq!(text.get(5).map(|p| p.1), Some(anchor_page));
        if kind == NextColumn {
            ensure_eq!(text.get(10), Some(&(10, 2, (0, 72))));
        }
    }
    Ok(())
}

#[test]
fn illustrations_keep_distinct_indices_and_require_valid_anchors() -> Result<(), FixtureError> {
    use jlreq_core::{Illustration, Size};
    let grid = PageGrid::new(8, 4, 10, 1)?.with_gaps(block(4), InlineExtent::zero())?;
    let rows = (0..12)
        .map(|n| FlowLine::new(0..3, block(8), n))
        .collect::<Result<Vec<_>, _>>()?;
    let shape =
        |depth| Size::new(InlineExtent::from_units(16), block(depth)).map(Illustration::new);
    let picture = shape(66)?;
    let vertical = grid.place_illustrations(WritingMode::VerticalRl, &rows, &[(5, picture)])?;
    ensure_eq!(
        vertical
            .get(4)
            .map(|item| item.position().origin().coordinates()),
        Some((0, 8))
    );
    let several = grid.place_illustrations(
        WritingMode::HorizontalTb,
        &rows,
        &[(5, picture), (5, picture)],
    )?;
    ensure_eq!(several.len(), 14);
    ensure!(
        grid.place_illustrations(WritingMode::HorizontalTb, &rows, &[(12, picture)])
            .is_err()
    );
    ensure!(
        grid.place_illustrations(
            WritingMode::HorizontalTb,
            &rows,
            &[(5, picture), (2, picture)]
        )
        .is_err()
    );
    ensure!(
        grid.place_illustrations(WritingMode::HorizontalTb, &rows, &[(5, shape(117)?)])
            .is_err()
    );
    Ok(())
}

/// Figure 300 repeats the header on page 14 and the caption only on page 12.
#[test]
fn dividable_table_headers_follow_physical_page_parity() -> Result<(), FixtureError> {
    use jlreq_core::{DividableTable, PageCursor};
    let grid = PageGrid::new(8, 4, 4, 1)?;
    let mut cursor = PageCursor::new(grid, WritingMode::VerticalRl);
    for _ in 0..44 {
        ensure!(cursor.body_line().is_some());
    }
    let caption = blocks([4, 4]);
    let header = blocks([4, 4]);
    let body = blocks([8; 12]);
    let table = DividableTable::new(grid.line_extent(), &body)
        .with_caption(&caption)
        .with_header(&header);
    let placed = cursor
        .table(table)
        .ok_or(FixtureError::Missing("four fragments"))?;
    let layout = placed
        .iter()
        .map(|p| {
            (
                p.position().page(),
                p.rows(),
                p.has_caption(),
                p.has_header(),
                p.position().origin().coordinates(),
            )
        })
        .collect::<Vec<_>>();
    ensure_eq!(
        layout,
        [
            (12, 0..2, true, true, (0, 0)),
            (13, 2..6, false, false, (0, 0)),
            (14, 6..9, false, true, (0, 0)),
            (15, 9..12, false, false, (8, 0)),
        ]
    );
    for fragment in &placed {
        ensure!(fragment.leading_rule());
        ensure_eq!(fragment.trailing_rule(), fragment.rows().end == 12);
    }
    ensure_eq!(
        cursor
            .body_line()
            .map(|p| (p.page(), p.origin().coordinates())),
        Some((15, (0, 0)))
    );
    let mut starts = placed
        .iter()
        .filter(|part| part.rows().start == 0 && part.has_header())
        .map(|part| part.position().page() % 2)
        .collect::<std::collections::BTreeSet<_>>();
    for count in 1..=7 {
        for columns in 1..=4 {
            let mut measured = std::collections::BTreeSet::new();
            for mode in [WritingMode::HorizontalTb, WritingMode::VerticalRl] {
                for prefix in 0..=1 {
                    for repeat in [false, true] {
                        let first = one_row_columns((count, columns), mode, prefix, repeat)?;
                        starts.insert(first % 2);
                        let key = (mode == WritingMode::VerticalRl, prefix, repeat);
                        ensure!(measured.insert(key), "duplicate table {key:?}");
                    }
                }
            }
            let expected =
                (0..8).map(|bits| (bits & 4 != 0, usize::from(bits & 2 != 0), bits & 1 != 0));
            ensure_eq!(
                measured,
                expected.collect(),
                "rows={count} columns={columns}"
            );
        }
    }
    ensure_eq!(
        starts,
        std::collections::BTreeSet::from([0, 1]),
        "JLReq 4.4.6 needs first fragments with headers on both odd and even pages"
    );
    Ok(())
}

fn one_row_columns(
    (count, columns): (usize, i32),
    mode: WritingMode,
    prefix: usize,
    repeat: bool,
) -> Result<usize, FixtureError> {
    use jlreq_core::{DividableTable, PageElement};
    let grid = PageGrid::new(8, 4, 1, columns)?;
    let body = vec![block(7); count];
    let header = [block(1)];
    let table = DividableTable::new(grid.line_extent(), &body).with_header(&header);
    let mut items = vec![PageElement::Line(block(8)); prefix];
    items.push(PageElement::Table(if repeat {
        table.repeat_every_header()
    } else {
        table
    }));
    let case = format!(
        "JLReq 4.4.6 rows={count} {mode:?} columns={columns} prefix={prefix} repeat={repeat}, rerun cargo test -p jlreq-core --test region_flow dividable_table"
    );
    let placed = grid.place_elements(mode, &items).map_err(|error| {
        FixtureError::Mismatch(format!("{case}, refused element {}", error.index()))
    })?;
    let fragments = placed.get(prefix..).ok_or(FixtureError::Missing("table"))?;
    ensure_eq!(fragments.len(), count, "{case}");
    let mut slots = (1..=8_usize)
        .flat_map(|page| (0..columns).map(move |column| (page, column)))
        .skip(prefix);
    for (row, item) in fragments.iter().enumerate() {
        let (page, column) = slots.next().ok_or(FixtureError::Missing("column"))?;
        let carries_header =
            row == 0 || repeat || mode == WritingMode::HorizontalTb || page % 2 == 0;
        ensure_eq!(item.index(), prefix, "{case}");
        ensure_eq!(
            (item.position().page(), item.position().column()),
            (page, column),
            "{case}"
        );
        check_table_row(item, (row, count), carries_header, &case)?;
    }
    Ok(fragments
        .first()
        .ok_or(FixtureError::Missing("first fragment"))?
        .position()
        .page())
}

fn check_table_row(
    item: &jlreq_core::PlacedElement,
    (row, count): (usize, usize),
    carries_header: bool,
    case: &str,
) -> Result<(), FixtureError> {
    use jlreq_core::PageElementKind;
    let PageElementKind::Table(part) = item.kind() else {
        return Err(FixtureError::Mismatch(format!(
            "{case}, missing fragment {row}"
        )));
    };
    let end = row.checked_add(1).ok_or(FixtureError::Missing("row end"))?;
    ensure_eq!(item.position(), part.position(), "{case}");
    ensure_eq!(part.rows(), row..end, "{case}");
    ensure_eq!(part.has_header(), carries_header, "{case}");
    ensure_eq!(
        part.depth(),
        block(if carries_header { 8 } else { 7 }),
        "{case}"
    );
    ensure!(part.leading_rule(), "{case}");
    ensure_eq!(part.trailing_rule(), end == count, "{case}");
    Ok(())
}

#[test]
fn a_table_never_breaks_between_caption_header_and_first_row() -> Result<(), FixtureError> {
    use jlreq_core::{DividableTable, PageCursor};
    let grid = PageGrid::new(8, 4, 3, 2)?.with_gaps(block(4), InlineExtent::from_units(8))?;
    let rows = blocks([10, 10, 9, 16, 7]);
    let header = blocks([4, 4]);
    let caption = blocks([4, 3]);
    let table = DividableTable::new(grid.line_extent(), &rows)
        .with_header(&header)
        .with_caption(&caption)
        .with_gap(block(1));
    for mode in [WritingMode::HorizontalTb, WritingMode::VerticalRl] {
        let mut cursor = PageCursor::new(grid, mode);
        ensure!(cursor.body_line().is_some());
        let placed = cursor
            .table(table.repeat_every_header().show_both_rules())
            .ok_or(FixtureError::Missing("caption and header stay together"))?;
        let layout = placed
            .iter()
            .map(|p| {
                (
                    p.position().page(),
                    p.position().column(),
                    p.rows(),
                    p.depth().units(),
                )
            })
            .collect::<Vec<_>>();
        ensure_eq!(
            layout,
            [(1, 1, 0..1, 25), (2, 0, 1..3, 27), (2, 1, 3..5, 31)]
        );
        for part in &placed {
            ensure!(part.has_header() && part.leading_rule() && part.trailing_rule());
        }
    }
    let mut cursor = PageCursor::new(grid, WritingMode::HorizontalTb);
    ensure!(cursor.body_line().is_some());
    let original = cursor;
    for item in [
        DividableTable::new(grid.line_extent(), &[block(33)]),
        DividableTable::new(grid.line_extent(), &[block(8), block(25)]).with_header(&header),
        DividableTable::new(grid.line_extent(), &[block(0)]),
        DividableTable::new(InlineExtent::from_units(33), &rows),
        DividableTable::new(grid.line_extent(), &[]),
        table.with_gap(block(-1)),
    ] {
        ensure_eq!(cursor.table(item), None);
        ensure_eq!(cursor, original);
    }
    let small = blocks([8]);
    let fitted = DividableTable::new(grid.line_extent(), &small).with_gap(block(1));
    let placed = cursor
        .table(fitted)
        .ok_or(FixtureError::Missing("one row"))?;
    ensure_eq!(
        placed.first().map(|p| p.position().origin().coordinates()),
        Some((0, 9))
    );
    ensure_eq!(
        cursor.body_line().map(|p| p.origin().coordinates()),
        Some((0, 24))
    );
    Ok(())
}

#[test]
fn simultaneous_marks_share_the_column_instead_of_overlapping() -> Result<(), FixtureError> {
    use jlreq_core::{
        DividableTable, FootnoteLine, Illustration, PageElement, PageElementKind, Size,
    };
    let grid = PageGrid::new(8, 4, 6, 1)?.with_gaps(block(4), InlineExtent::zero())?;
    let data = blocks([12, 12, 12]);
    let header = blocks([4]);
    let table = DividableTable::new(grid.line_extent(), &data).with_header(&header);
    let note = FootnoteLine::new(0, InlineExtent::from_units(6), block(6))?;
    let item = Illustration::new(Size::new(InlineExtent::from_units(16), block(20))?);
    let input = [
        PageElement::Line(block(8)),
        PageElement::Footnote(note),
        PageElement::Illustration(item),
        PageElement::Table(table),
        PageElement::Line(block(8)),
    ];
    let placed = grid
        .place_elements(WritingMode::HorizontalTb, &input)
        .map_err(|failure| {
            FixtureError::Mismatch(format!("simultaneous marks failed at {}", failure.index()))
        })?;
    let actual = placed
        .iter()
        .map(|p| {
            (
                p.index(),
                p.position().page(),
                p.position().origin().coordinates(),
            )
        })
        .collect::<Vec<_>>();
    ensure_eq!(
        actual,
        [
            (0, 1, (0, 0)),
            (2, 1, (8, 12)),
            (3, 1, (0, 36)),
            (1, 1, (2, 62)),
            (3, 2, (0, 0)),
            (4, 2, (0, 36))
        ]
    );
    let ranges = placed
        .iter()
        .filter_map(|p| {
            if let PageElementKind::Table(t) = p.kind() {
                Some(t.rows())
            } else {
                None
            }
        })
        .collect::<Vec<_>>();
    ensure_eq!(ranges, [0..1, 1..3]);
    let mut invalid = input;
    let bad = blocks([12, 68]);
    if let Some(row) = invalid.get_mut(3) {
        *row =
            PageElement::Table(DividableTable::new(grid.line_extent(), &bad).with_header(&header));
    }
    let Err(failure) = grid.place_elements(WritingMode::HorizontalTb, &invalid) else {
        return Err(FixtureError::Missing("a refusal for the second row"));
    };
    ensure_eq!(failure.index(), 3);
    Ok(())
}

#[test]
fn a_heading_precedes_a_complete_split_note_and_inline_picture() -> Result<(), FixtureError> {
    use jlreq_core::{BlockHeading, FootnoteLine, Illustration, PageElement, Size};
    let grid = PageGrid::new(8, 4, 6, 1)?.with_gaps(block(4), InlineExtent::zero())?;
    let note = FootnoteLine::new(1, InlineExtent::from_units(6), block(6))?;
    let sizes = blocks([8]);
    let group = PageElement::Heading(BlockHeading::new(2)?, &sizes);
    let item = Illustration::new(Size::new(InlineExtent::from_units(16), block(20))?);
    let input = [
        group,
        PageElement::Line(block(8)),
        PageElement::Footnote(note),
        PageElement::Footnote(note),
        PageElement::Footnote(note),
        PageElement::Footnote(note),
        PageElement::Line(block(8)),
        PageElement::Illustration(item),
    ];
    let placed = grid
        .place_elements(WritingMode::HorizontalTb, &input)
        .map_err(|failure| {
            FixtureError::Mismatch(format!("complete split note failed at {}", failure.index()))
        })?;
    let rows = placed
        .iter()
        .map(|p| {
            (
                p.index(),
                p.position().page(),
                p.position().origin().coordinates(),
            )
        })
        .collect::<Vec<_>>();
    ensure_eq!(
        rows,
        [
            (0, 1, (0, 6)),
            (1, 1, (0, 24)),
            (2, 1, (2, 44)),
            (3, 1, (2, 53)),
            (4, 1, (2, 62)),
            (6, 2, (0, 0)),
            (7, 2, (8, 12)),
            (5, 2, (2, 62))
        ]
    );
    Ok(())
}

#[test]
fn a_weighted_illustration_can_displace_body_lines_after_a_heading() -> Result<(), FixtureError> {
    use jlreq_core::{
        BlockHeading, Illustration, IllustrationPosition, PageElement, PageElementKind, Size,
    };
    let grid = PageGrid::new(8, 4, 10, 1)?.with_gaps(block(4), InlineExtent::zero())?;
    let depths = blocks([8]);
    let group = PageElement::Heading(BlockHeading::new(2)?, &depths);
    let row = PageElement::Line(block(8));
    for (depth, count, expected) in [(66, 2, 50), (65, 2, 51), (45, 1, 71)] {
        let pic = Illustration::new(Size::new(InlineExtent::from_units(16), block(depth))?);
        let input = [group, row, row, row, row, PageElement::Illustration(pic)];
        let placed = grid
            .place_elements(WritingMode::HorizontalTb, &input)
            .map_err(|failure| {
                FixtureError::Mismatch(format!("alignment failed at {}", failure.index()))
            })?;
        let Some(plate) = placed.iter().find(|p| p.index() == 5) else {
            return Err(FixtureError::Mismatch("missing picture".into()));
        };
        ensure_eq!(
            plate.kind(),
            &PageElementKind::Illustration(IllustrationPosition::ColumnFoot)
        );
        ensure_eq!(plate.position().origin().coordinates(), (8, expected));
        let moved = placed
            .iter()
            .filter(|p| p.position().page() == 2)
            .map(jlreq_core::PlacedElement::index)
            .collect::<Vec<_>>();
        ensure_eq!(moved, (5 - count..5).collect::<Vec<_>>());
    }
    Ok(())
}

#[test]
fn figure_268_excludes_a_quarter_line_but_accepts_nine_cells_on_a_shorter_grid()
-> Result<(), FixtureError> {
    use jlreq_core::{Illustration, Size};
    let cell = InlineExtent::from_units;
    let shape = |width| Size::new(cell(width), block(36)).map(Illustration::new);
    let grid = PageGrid::new(9, 32, 20, 1)?;
    let long = PageGrid::new(9, 36, 20, 1)?;
    let quarter = PageGrid::new(9, 40, 20, 1)?;
    ensure_eq!(shape(199)?.wrap_measure(grid), None);
    ensure_eq!(shape(198)?.wrap_measure(grid), Some((cell(81), cell(9))));
    ensure_eq!(shape(190)?.wrap_measure(grid), Some((cell(81), cell(17))));
    ensure_eq!(shape(189)?.wrap_measure(grid), Some((cell(90), cell(9))));
    ensure_eq!(shape(234)?.wrap_measure(long), None);
    ensure_eq!(shape(261)?.wrap_measure(quarter), None);
    ensure_eq!(shape(252)?.wrap_measure(quarter), Some((cell(99), cell(9))));
    ensure_eq!(shape(198)?.wrap_with(grid, cell(9), 10), None);
    ensure_eq!(
        shape(199)?.wrap_with(grid, cell(8), 9),
        Some((cell(81), cell(8)))
    );
    ensure_eq!(shape(198)?.wrap_with(grid, cell(-1), 9), None);
    ensure_eq!(shape(198)?.wrap_with(grid, cell(9), 0), None);
    ensure_eq!(shape(i32::MAX)?.wrap_with(grid, cell(i32::MAX), 9), None);
    let large = PageGrid::new(1, i32::MAX, 1, 1)?;
    ensure_eq!(
        shape(1)?.wrap_measure(large),
        Some((cell(i32::MAX - 2), cell(1)))
    );
    Ok(())
}

#[test]
fn page_grid_places_running_heads_and_numbers_at_the_outer_edge() -> Result<(), FixtureError> {
    use WritingMode::{HorizontalTb, VerticalRl};
    use jlreq_core::{PageLabels, Size};
    let inline = InlineExtent::from_units;
    let head = Size::new(inline(36), block(8))?;
    let number = Size::new(inline(14), block(7))?;
    let labels = PageLabels::new(Some(head), Some(number));
    let vertical = PageGrid::new(9, 52, 18, 1)?.with_gaps(block(8), inline(0))?;
    let horizontal = PageGrid::new(9, 35, 28, 1)?.with_gaps(block(8), inline(0))?;
    for (grid, mode, page, top, bottom) in [
        (vertical, VerticalRl, 1, (9, -17), (9, 477)),
        (vertical, VerticalRl, 2, (253, -17), (275, 477)),
        (horizontal, HorizontalTb, 1, (279, -22), (301, 482)),
        (horizontal, HorizontalTb, 2, (0, -22), (0, 482)),
    ] {
        let placed = grid
            .place_labels(mode, page, labels)
            .map_err(|e| FixtureError::Mismatch(e.to_string()))?;
        ensure_eq!(placed.running_head().map(PagePoint::coordinates), Some(top));
        ensure_eq!(
            placed.page_number().map(PagePoint::coordinates),
            Some(bottom)
        );
    }
    let flush = PageLabels::new(Some(head), None)
        .with_inset(false)
        .with_gap(block(12));
    let placed = vertical
        .place_labels(VerticalRl, 2, flush)
        .map_err(|e| FixtureError::Mismatch(e.to_string()))?;
    ensure_eq!(
        placed.running_head().map(PagePoint::coordinates),
        Some((262, -20))
    );
    ensure_eq!(placed.page_number(), None);
    let inset = PageLabels::new(None, Some(number))
        .with_inset(true)
        .with_gap(block(10));
    let folio = horizontal
        .place_labels(HorizontalTb, 1, inset)
        .map_err(|e| FixtureError::Mismatch(e.to_string()))?;
    ensure_eq!(folio.running_head(), None);
    ensure_eq!(
        folio.page_number().map(PagePoint::coordinates),
        Some((292, 478))
    );
    Ok(())
}

#[test]
fn page_grid_rejects_clipped_or_overflowing_margin_labels() -> Result<(), FixtureError> {
    use WritingMode::{HorizontalTb, VerticalRl};
    use jlreq_core::{PageLabels, Size};
    let grid = PageGrid::new(9, 35, 28, 1)?;
    let labels = PageLabels::new(Some(Size::square(9)?), Some(Size::square(8)?));
    ensure!(grid.place_labels(VerticalRl, 0, labels).is_err());
    ensure!(
        grid.place_labels(VerticalRl, 1, labels.with_gap(block(8)))
            .is_err()
    );
    ensure!(
        grid.place_labels(HorizontalTb, 2, labels.with_gap(block(9)))
            .is_err()
    );
    ensure!(
        grid.place_labels(VerticalRl, 1, labels.with_gap(block(i32::MAX)))
            .is_err()
    );
    let full = PageLabels::new(
        Some(Size::new(InlineExtent::from_units(252), block(5))?),
        None,
    );
    ensure!(grid.place_labels(VerticalRl, 2, full).is_err());
    ensure!(
        grid.place_labels(VerticalRl, 2, full.with_inset(false))
            .is_ok()
    );
    let huge = PageGrid::new(1, 80, i32::MAX, 1)?;
    ensure!(huge.place_labels(HorizontalTb, 1, labels).is_err());
    ensure!(
        huge.place_labels(HorizontalTb, 1, PageLabels::new(None, None))
            .is_ok()
    );
    Ok(())
}

#[test]
fn page_grid_pairs_a_number_with_a_head_on_either_margin() -> Result<(), FixtureError> {
    use WritingMode::{HorizontalTb, VerticalRl};
    use jlreq_core::{
        LabelPosition::{BottomCenter, BottomOuter, TopCenter, TopOuter},
        PageLabels, Size,
    };
    let grid = PageGrid::new(9, 40, 20, 1)?;
    let inline = InlineExtent::from_units;
    let text = Size::new(inline(36), block(7))?;
    let folio = Size::new(inline(12), block(6))?;
    let labels = PageLabels::new(Some(text), Some(folio));
    let top = (TopOuter, TopOuter);
    let bottom = (BottomOuter, BottomOuter);
    let center = (TopCenter, BottomCenter);
    for (mode, page, (head, number), compact, h, n) in [
        (VerticalRl, 1, top, false, (35, -16), (9, -15)),
        (VerticalRl, 2, bottom, false, (109, 369), (159, 369)),
        (VerticalRl, 1, bottom, true, (32, 369), (9, 369)),
        (HorizontalTb, 1, top, true, (301, -21), (348, -20)),
        (
            HorizontalTb,
            1,
            (TopCenter, TopOuter),
            false,
            (162, -21),
            (348, -20),
        ),
        (
            HorizontalTb,
            2,
            (BottomOuter, BottomCenter),
            false,
            (0, 194),
            (174, 194),
        ),
        (
            VerticalRl,
            2,
            (BottomOuter, TopOuter),
            false,
            (135, 369),
            (159, -15),
        ),
        (VerticalRl, 1, center, false, (72, -16), (84, 369)),
    ] {
        let pair = labels.with_positions(head, number);
        let pair = if compact {
            pair.with_narrow_pair()
        } else {
            pair
        };
        let placed = grid
            .place_labels(mode, page, pair)
            .map_err(|e| FixtureError::Mismatch(e.to_string()))?;
        ensure_eq!(placed.running_head().map(PagePoint::coordinates), Some(h));
        ensure_eq!(placed.page_number().map(PagePoint::coordinates), Some(n));
    }
    let narrow = PageGrid::new(9, 6, 20, 1)?;
    ensure!(
        narrow
            .place_labels(HorizontalTb, 1, labels.with_positions(TopOuter, TopOuter))
            .is_err()
    );
    ensure!(
        narrow
            .place_labels(HorizontalTb, 1, labels.with_positions(TopCenter, TopOuter))
            .is_err()
    );
    ensure!(
        grid.place_labels(HorizontalTb, 1, labels.with_positions(TopCenter, TopCenter))
            .is_err()
    );
    Ok(())
}

#[test]
fn page_grid_sets_vertical_labels_on_the_fore_edge() -> Result<(), FixtureError> {
    use WritingMode::{HorizontalTb, VerticalRl};
    use jlreq_core::{LabelPosition::ForeEdge, PageLabels, Size};
    let inline = InlineExtent::from_units;
    let grid = PageGrid::new(9, 52, 18, 1)?.with_gaps(block(8), inline(0))?;
    let labels = PageLabels::new(
        Some(Size::new(inline(36), block(7))?),
        Some(Size::new(inline(12), block(6))?),
    )
    .with_positions(ForeEdge, ForeEdge);
    for (page, h, n) in [(1, (-15, 36), (-14, 411)), (2, (306, 36), (306, 411))] {
        let placed = grid
            .place_labels(VerticalRl, page, labels)
            .map_err(|e| FixtureError::Mismatch(e.to_string()))?;
        ensure_eq!(placed.running_head().map(PagePoint::coordinates), Some(h));
        ensure_eq!(placed.page_number().map(PagePoint::coordinates), Some(n));
    }
    ensure!(grid.place_labels(HorizontalTb, 1, labels).is_err());
    ensure!(
        grid.place_labels(VerticalRl, 1, labels.with_gap(block(7)))
            .is_err()
    );
    let short = PageGrid::new(9, 14, 3, 1)?;
    ensure!(short.place_labels(VerticalRl, 1, labels).is_err());
    let enough = PageGrid::new(9, 15, 3, 1)?;
    ensure!(enough.place_labels(VerticalRl, 1, labels).is_ok());
    Ok(())
}

/// Figures 229 to 232 use three columns out of five.
#[test]
fn spanning_headings_choose_the_first_legal_column_before_balancing() -> Result<(), FixtureError> {
    use jlreq_core::{BlockHeading, SpanningHeading};
    let grid = PageGrid::new(8, 19, 40, 5)?.with_gaps(block(4), InlineExtent::from_units(16))?;
    let heading = BlockHeading::new(3)?;
    let span = SpanningHeading::new(heading, 3)?;
    ensure_eq!(span.heading(), heading);
    ensure_eq!(span.columns(), 3);
    ensure_eq!(span.requested_column(), None);
    ensure_eq!(span.measure(grid), Some(InlineExtent::from_units(488)));
    for (column, line, start) in [
        (0, 31, 0),
        (1, 19, 0),
        (1, 20, 1),
        (1, 21, 1),
        (3, 39, 2),
        (4, 29, 2),
    ] {
        ensure_eq!(span.first_column(grid, column, line), Some(start));
    }
    let odd = PageGrid::new(8, 19, 41, 5)?;
    ensure_eq!(span.first_column(odd, 2, 20), Some(1));
    ensure_eq!(span.first_column(odd, 2, 21), Some(2));
    let pinned = span.with_first_column(2)?;
    ensure_eq!(pinned.requested_column(), Some(2));
    ensure_eq!(pinned.first_column(grid, 0, 0), Some(2));
    let full = SpanningHeading::new(heading, 5)?;
    ensure_eq!(full.measure(grid), Some(InlineExtent::from_units(824)));
    ensure_eq!(full.first_column(grid, 3, 25), Some(0));
    ensure!(SpanningHeading::new(heading, 1).is_err());
    ensure!(span.with_first_column(-1).is_err());
    ensure_eq!(span.with_first_column(3)?.first_column(grid, 3, 20), None);
    ensure_eq!(SpanningHeading::new(heading, 6)?.measure(grid), None);
    for (column, line) in [(-1, 0), (5, 0), (0, -1), (0, 40)] {
        ensure_eq!(span.first_column(grid, column, line), None);
    }
    Ok(())
}

fn blocks<const N: usize>(units: [i32; N]) -> [BlockExtent; N] {
    units.map(BlockExtent::from_units)
}

/// Each fixture line covers one three-byte character.
fn line_range(from: usize, at: usize) -> Result<core::ops::Range<usize>, FixtureError> {
    let start = at
        .checked_mul(3)
        .and_then(|offset| from.checked_add(offset))
        .ok_or(FixtureError::Missing("line start"))?;
    let end = start
        .checked_add(3)
        .ok_or(FixtureError::Missing("line end"))?;
    Ok(start..end)
}

/// `count` lines of `extent`, all in paragraph `paragraph`, numbered from `from`.
fn lines(
    count: usize,
    extent: i32,
    paragraph: usize,
    from: usize,
) -> Result<Vec<FlowLine>, FixtureError> {
    (0..count)
        .map(|at| {
            FlowLine::new(
                line_range(from, at)?,
                BlockExtent::from_units(extent),
                paragraph,
            )
            .map_err(FixtureError::from)
        })
        .collect()
}

#[test]
fn a_run_of_lines_fills_regions_in_order() -> Result<(), FixtureError> {
    let plan = RegionPlan::builder(BlockExtent::from_units(2_000)).build()?;
    let flowed = flow(&lines(5, 1_000, 0, 0)?, &plan)?;
    ensure_eq!(
        flowed
            .regions()
            .iter()
            .map(jlreq_core::Region::lines)
            .collect::<Vec<_>>(),
        [0..2, 2..4, 4..5]
    );
    let first = flowed
        .regions()
        .first()
        .ok_or(FixtureError::Missing("first region"))?;
    ensure_eq!(first.block_extent().units(), 2_000);
    ensure_eq!(first.offered().units(), 2_000);

    let last = flowed
        .regions()
        .get(2)
        .ok_or(FixtureError::Missing("third region"))?;
    ensure_eq!(last.block_extent().units(), 1_000);
    ensure!(flowed.diagnostics().is_empty());
    Ok(())
}

#[test]
fn the_gap_between_two_lines_is_not_charged_before_the_first() -> Result<(), FixtureError> {
    {
        let plan = RegionPlan::builder(BlockExtent::from_units(2_300))
            .line_gap(block(200))
            .build()?;
        let flowed = flow(&lines(3, 1_000, 0, 0)?, &plan)?;
        ensure_eq!(
            flowed
                .regions()
                .iter()
                .map(|region| (region.lines(), region.block_extent().units()))
                .collect::<Vec<_>>(),
            [(0..2, 2_200), (2..3, 1_000)]
        );
    }

    {
        let plan = RegionPlan::builder(BlockExtent::from_units(3_400))
            .line_gap(block(200))
            .build()?;
        let flowed = flow(&lines(3, 1_000, 0, 0)?, &plan)?;
        ensure_eq!(flowed.regions().len(), 1);
        let first = flowed
            .regions()
            .first()
            .ok_or(FixtureError::Missing("first region"))?;
        ensure_eq!(first.block_extent().units(), 3_400);
    }
    Ok(())
}

#[test]
fn a_widow_is_bought_by_leaving_the_earlier_region_short() -> Result<(), FixtureError> {
    let run = lines(4, 1_000, 0, 0)?;
    let natural = flow(
        &run,
        &RegionPlan::builder(BlockExtent::from_units(3_000)).build()?,
    )?;
    ensure_eq!(
        natural
            .regions()
            .iter()
            .map(jlreq_core::Region::lines)
            .collect::<Vec<_>>(),
        [0..3, 3..4],
        "with nothing to say otherwise the regions fill"
    );

    let guarded = flow(
        &run,
        &RegionPlan::builder(BlockExtent::from_units(3_000))
            .widow(2)
            .build()?,
    )?;
    ensure_eq!(
        guarded
            .regions()
            .iter()
            .map(jlreq_core::Region::lines)
            .collect::<Vec<_>>(),
        [0..2, 2..4],
        "the widow is bought by shortening the region before it"
    );
    ensure!(guarded.diagnostics().is_empty());
    Ok(())
}

#[test]
fn an_orphan_is_bought_by_moving_the_paragraph_whole() -> Result<(), FixtureError> {
    let mut run = lines(3, 1_000, 0, 0)?;
    run.extend(lines(3, 1_000, 1, 9)?);
    let natural = flow(
        &run,
        &RegionPlan::builder(BlockExtent::from_units(4_000)).build()?,
    )?;
    ensure_eq!(
        natural
            .regions()
            .iter()
            .map(jlreq_core::Region::lines)
            .collect::<Vec<_>>(),
        [0..4, 4..6]
    );

    let guarded = flow(
        &run,
        &RegionPlan::builder(BlockExtent::from_units(4_000))
            .orphan(2)
            .build()?,
    )?;
    ensure_eq!(
        guarded
            .regions()
            .iter()
            .map(jlreq_core::Region::lines)
            .collect::<Vec<_>>(),
        [0..3, 3..6],
        "the paragraph moves whole rather than leaving its head behind"
    );
    Ok(())
}

#[test]
fn a_forced_break_begins_a_region_wherever_it_stands() -> Result<(), FixtureError> {
    let mut run = lines(6, 1_000, 0, 0)?;
    let forced = run.get_mut(2).ok_or(FixtureError::Missing("third line"))?;
    *forced = forced.clone().starting_a_region();
    let flowed = flow(
        &run,
        &RegionPlan::builder(BlockExtent::from_units(4_000)).build()?,
    )?;
    ensure_eq!(
        flowed
            .regions()
            .iter()
            .map(jlreq_core::Region::lines)
            .collect::<Vec<_>>(),
        [0..2, 2..6],
        "no region spans a line that must begin one"
    );

    let mut same = lines(2, 1_000, 0, 0)?;
    let first = same
        .first_mut()
        .ok_or(FixtureError::Missing("first line"))?;
    *first = first.clone().starting_a_region();
    ensure_eq!(
        flow(
            &same,
            &RegionPlan::builder(BlockExtent::from_units(4_000)).build()?
        )?
        .regions()
        .len(),
        1
    );
    Ok(())
}

#[test]
fn leading_regions_may_differ_from_the_ones_after_them() -> Result<(), FixtureError> {
    let plan = RegionPlan::builder(BlockExtent::from_units(3_000))
        .extents(blocks([1_000, 2_000]))
        .build()?;
    let flowed = flow(&lines(6, 1_000, 0, 0)?, &plan)?;
    ensure_eq!(
        flowed
            .regions()
            .iter()
            .map(|region| (region.lines(), region.offered().units()))
            .collect::<Vec<_>>(),
        [(0..1, 1_000), (1..3, 2_000), (3..6, 3_000)]
    );
    Ok(())
}

#[test]
fn a_line_taller_than_its_region_is_set_and_reported() -> Result<(), FixtureError> {
    let plan = RegionPlan::builder(BlockExtent::from_units(500)).build()?;
    let flowed = flow(&lines(2, 1_000, 0, 0)?, &plan)?;
    ensure_eq!(flowed.regions().len(), 2, "composition never refuses");
    let first = flowed
        .regions()
        .first()
        .ok_or(FixtureError::Missing("first region"))?;
    ensure_eq!(first.block_extent().units(), 1_000);
    let codes: Vec<&str> = flowed
        .diagnostics()
        .iter()
        .map(jlreq_core::Diagnostic::code)
        .collect();
    ensure_eq!(codes, ["layout.region-overfull", "layout.region-overfull"]);
    let diagnostic = flowed
        .diagnostics()
        .first()
        .ok_or(FixtureError::Missing("overfull diagnostic"))?;
    ensure_eq!(diagnostic.range(), Some(0..3));
    Ok(())
}

#[test]
fn a_capped_plan_reports_what_it_could_not_place() -> Result<(), FixtureError> {
    let plan = RegionPlan::builder(BlockExtent::from_units(2_000))
        .count(2)
        .build()?;
    let flowed = flow(&lines(6, 1_000, 0, 0)?, &plan)?;
    ensure_eq!(flowed.regions().len(), 2);
    ensure_eq!(flowed.placed(), 0..4);
    ensure_eq!(
        flowed
            .diagnostics()
            .iter()
            .map(jlreq_core::Diagnostic::code)
            .collect::<Vec<_>>(),
        ["layout.regions-exhausted"]
    );
    Ok(())
}

#[test]
fn an_empty_run_flows_to_nothing_and_a_plan_validates_its_own_numbers() -> Result<(), FixtureError>
{
    let plan = RegionPlan::builder(BlockExtent::from_units(2_000)).build()?;
    let flowed = flow(&[], &plan)?;
    ensure!(flowed.regions().is_empty());
    ensure_eq!(flowed.placed(), 0..0);

    let errors = [
        (
            refused(
                RegionPlan::builder(BlockExtent::from_units(0)).build(),
                "zero region extent",
            )?,
            InputErrorCode::InvalidRegionExtent,
        ),
        (
            refused(
                RegionPlan::builder(BlockExtent::from_units(2_000))
                    .line_gap(block(-1))
                    .build(),
                "negative region gap",
            )?,
            InputErrorCode::InvalidRegionGap,
        ),
        (
            refused(
                RegionPlan::builder(BlockExtent::from_units(2_000))
                    .extents(blocks([1_000, 0]))
                    .build(),
                "zero stated extent",
            )?,
            InputErrorCode::InvalidRegionExtent,
        ),
        (
            refused(
                RegionPlan::builder(BlockExtent::from_units(2_000))
                    .count(0)
                    .build(),
                "zero region count",
            )?,
            InputErrorCode::InvalidRegionCount,
        ),
        (
            refused(
                FlowLine::new(0..1, BlockExtent::from_units(-1), 0),
                "negative line extent",
            )?,
            InputErrorCode::InvalidLineExtent,
        ),
    ];
    for (error, code) in errors {
        ensure_eq!(error.code(), code);
        ensure!(!error.message().is_empty());
    }
    RegionPlan::builder(BlockExtent::from_units(1))
        .extents(blocks([1]))
        .build()?;
    Ok(())
}

#[test]
fn the_search_is_charged_and_can_be_refused() -> Result<(), FixtureError> {
    let plan = RegionPlan::builder(BlockExtent::from_units(100_000))
        .limits(CompositionLimits::default().with_max_search_transitions(4))
        .build()?;
    let error = refused(flow(&lines(64, 1_000, 0, 0)?, &plan), "the budget is small")?;
    ensure_eq!(error.code(), "compose.transition-limit");
    Ok(())
}

/// Every way a run of `count` lines can be cut, as a list of cut points.
///
/// The block axis has one candidate per line boundary and no legality question to ask first, so the whole arrangement space is the power set of the interior boundaries.
/// That is exactly what makes an exhaustive oracle affordable here, and an exhaustive oracle is what stands in for a second implementation on an axis no second implementation could derive (`jlreq_core::verify::FlowFault`).
fn every_arrangement(count: usize) -> Vec<Vec<usize>> {
    let mut all = vec![vec![0]];
    for boundary in 1..count {
        let extra = all
            .iter()
            .cloned()
            .map(|mut cuts| {
                cuts.push(boundary);
                cuts
            })
            .collect::<Vec<_>>();
        all.extend(extra);
    }
    for cuts in &mut all {
        cuts.push(count);
    }
    all
}

/// What one arrangement costs, by the rules [ADR 0034](../../docs/adr/0034-the-block-axis-is-a-search-with-no-specification.md) publishes — written here from that page rather than from `region.rs`, so that the two can disagree.
fn cost_of(cuts: &[usize], lines: &[FlowLine], plan: &RegionPlan) -> Option<u128> {
    const BREAK: u128 = 1_000_000_000;
    const OVERFULL: u128 = 1_000_000_000_000;
    let mut total = 0_u128;
    for (ordinal, pair) in cuts.windows(2).enumerate() {
        let (&start, rest) = pair.split_first()?;
        let &end = rest.first()?;
        let held = lines.get(start..end)?;
        let own: i128 = held
            .iter()
            .map(|line| i128::from(line.block_extent().units()))
            .sum();
        let Ok(gaps) = i128::try_from(held.windows(2).count()) else {
            return None;
        };
        let consumed = own.checked_add(gaps.checked_mul(i128::from(plan.line_gap().units()))?)?;
        let offered = i128::from(
            plan.extents()
                .get(ordinal)
                .copied()
                .unwrap_or_else(|| plan.extent())
                .units(),
        );
        if consumed > offered {
            if held.len() > 1 {
                return None;
            }
            total = total.checked_add(OVERFULL)?;
        }
        let last = end == lines.len();
        if !last {
            let slack = offered.max(consumed).abs_diff(consumed);
            total = total.checked_add(slack.checked_mul(slack)?)?;
        }

        if held.iter().skip(1).any(FlowLine::starts_region) {
            return None;
        }
        let (Some(previous), Some(next)) = (held.last(), lines.get(end)) else {
            continue;
        };
        if last || next.starts_region() || previous.paragraph() != next.paragraph() {
            continue;
        }
        let before = lines
            .get(..end)?
            .iter()
            .rev()
            .take_while(|line| line.paragraph() == previous.paragraph())
            .count();
        if before < usize::from(plan.orphan()) {
            total = total.checked_add(BREAK)?;
        }
        let after = lines
            .get(end..)
            .unwrap_or_default()
            .iter()
            .take_while(|line| line.paragraph() == next.paragraph())
            .count();
        if after < usize::from(plan.widow()) {
            total = total.checked_add(BREAK)?;
        }
    }
    Some(total)
}

#[test]
fn the_search_finds_an_arrangement_no_other_beats() -> Result<(), FixtureError> {
    let plans = [
        RegionPlan::builder(BlockExtent::from_units(2_000)).build()?,
        RegionPlan::builder(BlockExtent::from_units(2_500))
            .line_gap(block(200))
            .build()?,
        RegionPlan::builder(BlockExtent::from_units(3_000))
            .orphan(2)
            .build()?,
        RegionPlan::builder(BlockExtent::from_units(3_000))
            .widow(2)
            .build()?,
        RegionPlan::builder(BlockExtent::from_units(3_000))
            .orphan(2)
            .widow(2)
            .build()?,
        RegionPlan::builder(BlockExtent::from_units(4_000))
            .extents(blocks([1_000, 2_000]))
            .build()?,
        RegionPlan::builder(BlockExtent::from_units(700)).build()?,
    ];
    let shapes: [&[(usize, i32)]; 6] = [
        &[(0, 1_000), (0, 1_000), (0, 1_000), (0, 1_000)],
        &[(0, 1_000), (0, 1_000), (1, 1_000), (1, 1_000), (1, 1_000)],
        &[(0, 700), (0, 1_300), (1, 900), (2, 1_100), (2, 500)],
        &[
            (0, 1_000),
            (1, 1_000),
            (2, 1_000),
            (3, 1_000),
            (4, 1_000),
            (5, 1_000),
        ],
        &[(0, 0), (0, 1_000), (0, 0), (1, 1_000)],
        &[
            (0, 1_500),
            (0, 1_500),
            (0, 1_500),
            (0, 1_500),
            (0, 1_500),
            (0, 1_500),
            (0, 1_500),
        ],
    ];
    for shape in shapes {
        let run: Vec<FlowLine> = shape
            .iter()
            .enumerate()
            .map(|(at, (paragraph, extent))| {
                FlowLine::new(
                    line_range(0, at)?,
                    BlockExtent::from_units(*extent),
                    *paragraph,
                )
                .map_err(FixtureError::from)
            })
            .collect::<Result<_, _>>()?;
        for plan in &plans {
            let chosen = flow(&run, plan)?;
            let report = jlreq_core::verify::inspect_flow(&chosen, &run, plan);
            ensure!(report.is_sound(), "{report}");

            let cuts: Vec<usize> = core::iter::once(0)
                .chain(chosen.regions().iter().map(|region| region.lines().end))
                .collect();
            let mine = cost_of(&cuts, &run, plan)
                .ok_or(FixtureError::Missing("legal search arrangement"))?;
            let best = every_arrangement(run.len())
                .into_iter()
                .filter_map(|candidate| cost_of(&candidate, &run, plan))
                .min()
                .ok_or(FixtureError::Missing("legal exhaustive arrangement"))?;
            ensure_eq!(
                mine,
                best,
                "shape {shape:?} under extent {extent}: the search chose {cuts:?}",
                extent = plan.extent().units()
            );
        }
    }
    Ok(())
}

#[test]
fn a_forced_break_is_honored_by_the_search_and_by_the_oracle() -> Result<(), FixtureError> {
    let plan = RegionPlan::builder(BlockExtent::from_units(5_000)).build()?;
    for forced in 1..6_usize {
        let mut run = lines(6, 1_000, 0, 0)?;
        let boundary = run
            .get_mut(forced)
            .ok_or(FixtureError::Missing("forced line"))?;
        *boundary = boundary.clone().starting_a_region();
        let chosen = flow(&run, &plan)?;
        let report = jlreq_core::verify::inspect_flow(&chosen, &run, &plan);
        ensure!(report.is_sound(), "{report}");
        ensure!(
            chosen
                .regions()
                .iter()
                .any(|region| region.lines().start == forced),
            "a region begins at the line that must begin one"
        );
    }
    Ok(())
}

#[test]
fn a_region_holds_what_exactly_fills_it_and_not_one_unit_more() -> Result<(), FixtureError> {
    let run = lines(2, 1_000, 0, 0)?;
    let exact = flow(
        &run,
        &RegionPlan::builder(BlockExtent::from_units(2_000)).build()?,
    )?;
    ensure_eq!(exact.regions().len(), 1);
    let first = exact
        .regions()
        .first()
        .ok_or(FixtureError::Missing("first region"))?;
    ensure_eq!(first.block_extent().units(), 2_000);
    ensure!(exact.diagnostics().is_empty());

    let short = flow(
        &run,
        &RegionPlan::builder(BlockExtent::from_units(1_999)).build()?,
    )?;
    ensure_eq!(short.regions().len(), 2, "one unit short is short");
    ensure!(short.diagnostics().is_empty());

    {
        let plan = RegionPlan::builder(BlockExtent::from_units(2_200))
            .line_gap(block(200))
            .build()?;
        ensure_eq!(flow(&run, &plan)?.regions().len(), 1);
    }
    {
        let plan = RegionPlan::builder(BlockExtent::from_units(2_199))
            .line_gap(block(200))
            .build()?;
        ensure_eq!(flow(&run, &plan)?.regions().len(), 2);
    }
    Ok(())
}

#[test]
fn a_plan_reports_the_numbers_it_was_given() -> Result<(), FixtureError> {
    let plain = RegionPlan::builder(BlockExtent::from_units(2_000)).build()?;
    ensure_eq!(plain.extent().units(), 2_000);
    ensure_eq!(plain.count(), None);
    ensure_eq!(plain.line_gap().units(), 0);
    ensure_eq!(plain.orphan(), 1);
    ensure_eq!(plain.widow(), 1);
    ensure!(plain.extents().is_empty());

    let stated = RegionPlan::builder(BlockExtent::from_units(2_000))
        .count(7)
        .line_gap(block(120))
        .orphan(3)
        .widow(4)
        .extents(blocks([900, 1_100]))
        .build()?;
    ensure_eq!(stated.count(), Some(7));
    ensure_eq!(stated.line_gap().units(), 120);
    ensure_eq!(stated.orphan(), 3);
    ensure_eq!(stated.widow(), 4);
    ensure_eq!(stated.extents(), blocks([900, 1_100]));
    ensure_eq!(
        stated.limits().max_search_transitions(),
        CompositionLimits::DEFAULT_MAX_SEARCH_TRANSITIONS
    );
    Ok(())
}

#[test]
fn a_paragraph_boundary_is_where_the_ordinal_changes() -> Result<(), FixtureError> {
    let mut run = lines(1, 1_000, 0, 0)?;
    run.extend(lines(1, 1_000, 1, 3)?);
    run.extend(lines(1, 1_000, 2, 6)?);
    let plan = RegionPlan::builder(BlockExtent::from_units(2_000))
        .orphan(5)
        .widow(5)
        .build()?;
    ensure_eq!(
        flow(&run, &plan)?
            .regions()
            .iter()
            .map(jlreq_core::Region::lines)
            .collect::<Vec<_>>(),
        [0..2, 2..3],
        "a break between two paragraphs is free however large the minima are"
    );

    let together = lines(3, 1_000, 0, 0)?;
    ensure_eq!(
        flow(&together, &plan)?
            .regions()
            .iter()
            .map(jlreq_core::Region::lines)
            .collect::<Vec<_>>(),
        [0..2, 2..3],
        "the arrangement is the same, but now it is the only one and is charged for"
    );
    Ok(())
}

#[test]
fn a_cap_of_exactly_the_regions_needed_reports_nothing() -> Result<(), FixtureError> {
    let run = lines(6, 1_000, 0, 0)?;
    let exact = flow(
        &run,
        &RegionPlan::builder(BlockExtent::from_units(2_000))
            .count(3)
            .build()?,
    )?;
    ensure_eq!(exact.regions().len(), 3);
    ensure_eq!(exact.placed(), 0..6);
    ensure!(exact.diagnostics().is_empty());

    let tight = flow(
        &run,
        &RegionPlan::builder(BlockExtent::from_units(2_000))
            .count(2)
            .build()?,
    )?;
    ensure_eq!(tight.regions().len(), 2);
    ensure_eq!(tight.placed(), 0..4);
    ensure_eq!(tight.diagnostics().len(), 1);
    Ok(())
}

/// A line of no extent is what makes two arrangements cost the same.
///
/// The last region is free, so two arrangements tie only when every region before the last has zero slack in both — which needs a line that consumes nothing.
/// That is not a contrivance: an empty paragraph between two others is exactly that line, and the tie rule is what decides where it goes.
fn tied_run() -> Result<Vec<FlowLine>, FixtureError> {
    Ok(vec![
        FlowLine::new(0..3, BlockExtent::from_units(1_000), 0)?,
        FlowLine::new(3..6, BlockExtent::from_units(0), 0)?,
        FlowLine::new(6..9, BlockExtent::from_units(1_000), 0)?,
    ])
}

#[test]
fn among_equal_arrangements_the_last_region_begins_earliest() -> Result<(), FixtureError> {
    let run = tied_run()?;
    let flowed = flow(
        &run,
        &RegionPlan::builder(BlockExtent::from_units(1_000)).build()?,
    )?;
    ensure_eq!(
        flowed
            .regions()
            .iter()
            .map(jlreq_core::Region::lines)
            .collect::<Vec<_>>(),
        [0..1, 1..3]
    );
    ensure!(
        jlreq_core::verify::inspect_flow(
            &flowed,
            &run,
            &RegionPlan::builder(BlockExtent::from_units(1_000)).build()?
        )
        .is_sound()
    );
    Ok(())
}

#[test]
fn among_equal_arrangements_the_fewest_regions_win() -> Result<(), FixtureError> {
    let run = vec![
        FlowLine::new(0..3, BlockExtent::from_units(2_000), 0)?,
        FlowLine::new(3..6, BlockExtent::from_units(0), 0)?,
    ];
    let plan = RegionPlan::builder(BlockExtent::from_units(2_000))
        .extents(blocks([2_000, 2_000]))
        .build()?;
    let flowed = flow(&run, &plan)?;
    ensure_eq!(
        flowed
            .regions()
            .iter()
            .map(jlreq_core::Region::lines)
            .collect::<Vec<_>>(),
        vec![0..2],
        "one region, not two, when both cost the same"
    );
    let report = jlreq_core::verify::inspect_flow(&flowed, &run, &plan);
    ensure!(report.is_sound(), "{report}");
    Ok(())
}

#[test]
fn a_widow_counts_only_its_own_paragraphs_remaining_lines() -> Result<(), FixtureError> {
    let mut run = lines(3, 1_000, 0, 0)?;
    run.extend(lines(3, 1_000, 1, 9)?);
    let plan = RegionPlan::builder(BlockExtent::from_units(4_000))
        .widow(3)
        .build()?;
    ensure_eq!(
        flow(&run, &plan)?
            .regions()
            .iter()
            .map(jlreq_core::Region::lines)
            .collect::<Vec<_>>(),
        [0..3, 3..6],
        "the break falls between the two paragraphs, where it costs nothing"
    );
    Ok(())
}

#[test]
fn a_widow_in_a_paragraph_that_is_not_the_last_is_still_a_widow() -> Result<(), FixtureError> {
    let mut run = lines(4, 1_000, 0, 0)?;
    run.extend(lines(2, 1_000, 1, 12)?);
    let plan = RegionPlan::builder(BlockExtent::from_units(3_000))
        .widow(3)
        .build()?;
    ensure_eq!(
        flow(&run, &plan)?
            .regions()
            .iter()
            .map(jlreq_core::Region::lines)
            .collect::<Vec<_>>(),
        [0..1, 1..4, 4..6],
        "the only breaks that leave three of the first paragraph behind are before its \
         second line and after its last"
    );
    Ok(())
}

#[test]
fn the_charged_budget_is_reported_exactly() -> Result<(), FixtureError> {
    let plan = RegionPlan::builder(BlockExtent::from_units(100_000))
        .limits(CompositionLimits::default().with_max_search_transitions(4))
        .build()?;
    let error = refused(flow(&lines(64, 1_000, 0, 0)?, &plan), "the budget is small")?;
    ensure_eq!(error.code(), "compose.transition-limit");
    ensure_eq!(
        error.resource_limit(),
        Some((CompositionResource::SearchTransitions, 4, 5)),
        "the refusal is raised by the transition after the last one the budget allowed"
    );
    Ok(())
}

#[test]
fn a_truncated_plan_keeps_only_the_diagnostics_of_what_it_placed() -> Result<(), FixtureError> {
    let run = lines(6, 1_000, 0, 0)?;
    let flowed = flow(
        &run,
        &RegionPlan::builder(BlockExtent::from_units(500))
            .count(2)
            .build()?,
    )?;
    ensure_eq!(flowed.placed(), 0..2);
    ensure_eq!(
        flowed
            .diagnostics()
            .iter()
            .map(|found| (found.code(), found.range()))
            .collect::<Vec<_>>(),
        [
            ("layout.region-overfull", Some(0..3)),
            ("layout.region-overfull", Some(3..6)),
            ("layout.regions-exhausted", Some(6..9)),
        ]
    );
    Ok(())
}
