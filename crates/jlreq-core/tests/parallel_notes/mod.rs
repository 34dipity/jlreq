// SPDX-FileCopyrightText: 2026 jlreq contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use super::{
    FixtureError, GridOfCells, InlineExtent, PageGrid, PagePoint, WritingMode, block, ensure_eq,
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
