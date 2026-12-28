// SPDX-FileCopyrightText: 2026 jlreq contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use super::{
    FixtureError, FlowLine, GridOfCells, InlineExtent, InputErrorCode, PageGrid, PagePoint,
    WritingMode, block, blocks, ensure, ensure_eq, refused,
};

#[test]
fn parallel_notes_share_the_body_depth_but_keep_their_own_measure() -> Result<(), FixtureError> {
    use jlreq_core::{
        BlockOffset, ParallelNoteArea,
        ParallelNoteEdge::{Foot, Head},
    };
    let at = BlockOffset::from_units;
    let grid = PageGrid::of_cells(8, 3, 2, 2)?;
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
    let grid = PageGrid::of_cells(8, 3, 2, 2)?.with_gaps(block(4), InlineExtent::from_units(16))?;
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
fn parallel_notes_leave_a_carried_footnote_and_its_rule_in_the_shifted_body()
-> Result<(), FixtureError> {
    use jlreq_core::{
        FootnoteLine, FootnotePlacement, ParallelNoteArea, ParallelNoteEdge::ForeEdge,
    };
    let page = PageGrid::of_cells(8, 4, 2, 1)?
        .with_parallel_area(ParallelNoteArea::new(ForeEdge, 5, 3)?)?;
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
fn parallel_notes_check_both_edges_and_replace_a_previous_reservation() -> Result<(), FixtureError>
{
    use jlreq_core::{
        BlockOffset, ParallelNoteArea,
        ParallelNoteEdge::{Foot, Head},
    };
    let at = BlockOffset::from_units;
    let grid = PageGrid::of_cells(8, 3, 2, 1)?;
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
        PageGrid::of_cells(i32::MAX, 1, 1, 1)?
            .with_parallel_area(bottom)
            .is_err()
    );
    let full = PageGrid::of_cells(8, 1, 1, 2)?.with_parallel_area(bottom)?;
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

    let grid = PageGrid::of_cells(8, 4, 10, 1)?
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
    let narrow = head.with_line_gap(block(2))?;
    ensure_eq!(narrow.line_gap(), block(2));
    ensure_eq!(narrow.note_gap(), block(4));
    let compact = narrow.with_clearance(inline(3))?.with_note_gap(block(2))?;
    ensure_eq!(compact.reservation(9), Some(inline(108)));
    ensure_eq!(compact.line_gap(), block(2));
    ensure_eq!(compact.note_gap(), block(2));
    let wider = compact.with_note_gap(block(5))?;
    ensure_eq!(wider.line_gap(), block(2));
    ensure_eq!(wider.note_gap(), block(5));
    let spaced = wider.with_line_gap(block(1))?;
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
    ensure_eq!(one.with_note_gap(block(0))?.line_gap(), block(1));
    ensure_eq!(one.with_line_gap(block(0))?.note_gap(), block(1));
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
        one.with_line_gap(block(-1)),
        one.with_note_gap(block(-1)),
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
    let grid = PageGrid::of_cells(2, 5, 5, 1)?;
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
fn parallel_notes_refuse_an_impossible_spread_instead_of_wrapping_the_page_number()
-> Result<(), FixtureError> {
    let at = jlreq_core::BlockOffset::from_units;
    let grid = PageGrid::of_cells(2, 5, 5, 1)?;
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
fn parallel_notes_preserve_the_opening_and_pack_across_both_leaves() -> Result<(), FixtureError> {
    let at = jlreq_core::BlockOffset::from_units;
    let grid = PageGrid::of_cells(2, 5, 5, 1)?;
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
fn parallel_notes_compare_gaps_without_clamping_the_last_edge() -> Result<(), FixtureError> {
    let at = jlreq_core::BlockOffset::from_units;
    let grid = PageGrid::of_cells(i32::MAX, 1, 1, 1)?;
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
fn parallel_notes_keep_each_reference_until_the_next_line_needs_space() -> Result<(), FixtureError>
{
    let at = jlreq_core::BlockOffset::from_units;
    let grid = PageGrid::of_cells(2, 5, 5, 1)?;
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
    let grid = PageGrid::of_cells(2, 5, 5, 1)?;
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
fn parallel_notes_require_a_target_and_room_for_each_line() -> Result<(), FixtureError> {
    let grid = PageGrid::of_cells(2, 5, 5, 1)?;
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
