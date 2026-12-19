// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

use super::{FootnoteFragment, Rect};
use jlreq_core::{PageGrid, WritingMode};

#[kani::proof]
#[kani::unwind(4)]
fn footnote_rows_merge_only_in_the_same_page_and_column() {
    let grid = PageGrid::new(8, 4, 3, 2).expect("grid");
    let column: usize = kani::any();
    kani::assume(column <= 2);
    let vertical = kani::any::<bool>();
    let mode = if vertical {
        WritingMode::VerticalRl
    } else {
        WritingMode::HorizontalTb
    };
    let place = |n| grid.position(mode, n, 0).expect("column");
    let mut links = Vec::with_capacity(2);
    let mut last = None;
    let separator = kani::any::<bool>().then_some(if vertical {
        Rect::from_fixed(0, 1, 1, 4)
    } else {
        Rect::from_fixed(0, 1, 4, 1)
    });
    FootnoteFragment::record(&mut links, &mut last, (place(0), separator), 1).expect("first row");
    FootnoteFragment::record(&mut links, &mut last, (place(column), None), 2).expect("second row");
    let split = column != 0;
    let first = links.first().expect("nonempty");
    let tail = links.last().expect("nonempty");
    kani::assert(
        links.len() == if split { 2 } else { 1 }
            && first.lines == (1..if split { 2 } else { 3 })
            && first.previous().is_none()
            && first.next() == split.then_some(1)
            && first.separator() == separator
            && tail.separator() == if split { None } else { separator }
            && tail.lines() == (if split { 2 } else { 1 }..3)
            && tail.previous() == split.then_some(0)
            && tail.next().is_none()
            && last == Some(usize::from(split)),
        "jlreq-law-assertion:each-note-line-belongs-to-one-fragment",
    );
    kani::cover!(
        separator.is_none() && split,
        "jlreq-law-branch:split-endnote"
    );
    kani::cover!(
        !vertical && separator.is_some() && split,
        "jlreq-law-branch:split-footnote"
    );
    kani::cover!(
        vertical && separator.is_some() && column == 2,
        "jlreq-law-branch:split-sidenote"
    );
    kani::cover!(
        vertical && separator.is_none() && column == 2,
        "jlreq-law-branch:vertical-endnote"
    );
    kani::cover!(column == 0, "jlreq-law-branch:two-rows-one-column");
    kani::cover!(column == 1, "jlreq-law-branch:continued-in-another-column");
    kani::cover!(column == 2, "jlreq-law-branch:continued-on-another-page");
    kani::cover!(true, "jlreq-law-reached");
}

#[kani::proof]
#[kani::unwind(3)]
fn margin_note_kind_preserves_the_reference_offset() {
    use crate::document::{Anchor, BlockRole, DocumentBlock};
    let offset: usize = kani::any();
    let side: bool = kani::any();
    let anchor = Anchor::new(String::new(), offset);
    let block = DocumentBlock {
        id: String::new(),
        range: 0..1,
        role: if side {
            BlockRole::Sidenote(anchor)
        } else {
            BlockRole::Footnote(anchor)
        },
    };
    kani::assert(
        block.note_anchor().map(Anchor::offset) == Some(offset)
            && block
                .margin_note()
                .map(|(a, vertical)| (a.offset(), vertical))
                == Some((offset, side))
            && block.sidenote().is_some() == side
            && block.footnote().is_some() != side
            && block.endnote().is_none(),
        "jlreq-law-assertion:one-margin-note-kind-at-the-source-offset",
    );
    kani::cover!(
        side && offset > 0,
        "jlreq-law-branch:sidenote-later-in-the-line"
    );
    kani::cover!(!side, "jlreq-law-branch:horizontal-margin-note");
    kani::cover!(true, "jlreq-law-reached");
}

#[kani::proof]
#[kani::unwind(3)]
fn parallel_note_kind_preserves_the_reference_offset() {
    use crate::document::{Anchor, BlockRole, DocumentBlock};
    let offset: usize = kani::any();
    let block = DocumentBlock {
        id: String::new(),
        range: 0..1,
        role: BlockRole::Parallel(Anchor::new(String::new(), offset)),
    };
    kani::assert(
        block.note_anchor().map(Anchor::offset) == Some(offset)
            && block.parallel_note().map(Anchor::offset) == Some(offset)
            && block.margin_note().is_none()
            && block.endnote().is_none(),
        "jlreq-law-assertion:parallel-note-has-a-distinct-role",
    );
    kani::cover!(offset == 0, "jlreq-law-branch:first-parallel-reference");
    kani::cover!(offset > 0, "jlreq-law-branch:later-parallel-reference");
    kani::cover!(true, "jlreq-law-reached");
}

#[kani::proof]
#[kani::unwind(13)]
fn page_exceptions_affect_only_the_chosen_leaves() {
    let page: usize = kani::any();
    let last: usize = kani::any();
    let size = super::Positive26_6::from_raw(512).expect("positive em");
    let labels = super::PageLabels::from_size(size);
    let selected = labels.omit_page_numbers_on(&[2, last]);
    kani::assert(
        selected.is_err() == (last == 0 || last == 2),
        "jlreq-law-assertion:positive-unique-pages",
    );
    match selected {
        Ok(labels) => {
            let moved = labels
                .with_bottom_center_numbers_on(&[3])
                .expect("single page");
            let show = moved.prints_number(page);
            kani::assert(
                show == (page != 2 && page != last),
                "jlreq-law-assertion:omit-only-selected-pages",
            );
            let centered = moved.number_position(page) == crate::LabelPosition::BottomCenter;
            kani::assert(
                centered == (page == 3),
                "jlreq-law-assertion:move-only-selected-pages",
            );
            kani::cover!(centered && !show, "jlreq-law-branch:hidden-center");
            kani::cover!(
                page == usize::MAX && show,
                "jlreq-law-branch:count-after-omission"
            );
        },
        Err(_) => {
            kani::cover!(last == 2, "jlreq-law-branch:duplicate-page");
        },
    }
    kani::cover!(true, "jlreq-law-reached");
}

#[kani::proof]
fn parallel_area_replay_preserves_cells_and_edges() {
    use crate::{ParallelNoteArea, ParallelNoteEdge};
    let first: bool = kani::any();
    let vertical: bool = kani::any();
    let count: u16 = kani::any();
    kani::assume(count > 0);
    let edge = match (vertical, first) {
        (true, true) => ParallelNoteEdge::Head,
        (true, false) => ParallelNoteEdge::Foot,
        (false, true) => ParallelNoteEdge::ForeEdge,
        (false, false) => ParallelNoteEdge::Right,
    };
    let cell = crate::units::to_f32(328);
    let area = ParallelNoteArea::try_new(edge, cell, i32::from(count)).expect("positive cell");
    let area = if vertical {
        area.by_spread().expect("vertical")
    } else {
        area
    };
    let em = super::Positive26_6::from_raw(512).expect("body cell");
    let base = super::PageFormat::from_cell(em, 2, 1, 1).expect("page grid");
    let grid = base.with_parallel_area(area).expect("room for all cells");
    let restored = grid.parallel_area().expect("reserved area");
    kani::assert(
        restored.characters_per_line() == i32::from(count),
        "jlreq-law-assertion:whole-cells",
    );
    kani::assert(
        restored.edge() == edge
            && restored.core.uses_spread() == vertical
            && restored.core.cell() == 328,
        "jlreq-law-assertion:replay-area",
    );
    kani::assert(
        restored.writing_mode().core() == restored.core.writing_mode()
            && grid.measure == base.measure,
        "jlreq-law-assertion:mode-and-measure",
    );
    kani::cover!(vertical && first, "jlreq-law-branch:head");
    kani::cover!(vertical && !first, "jlreq-law-branch:foot");
    kani::cover!(
        !vertical && first && count == u16::MAX,
        "jlreq-law-branch:fore"
    );
    kani::cover!(!vertical && !first && count == 1, "jlreq-law-branch:right");
    kani::cover!(true, "jlreq-law-reached");
}

#[kani::proof]
fn page_minima_preserve_order_and_dimensions() {
    use std::num::NonZeroU16;
    let first: NonZeroU16 = kani::any();
    let last: NonZeroU16 = kani::any();
    let em = super::Positive26_6::from_raw(1024).expect("positive em");
    let page = super::PageFormat::from_cell(em, 4, 3, 2).expect("page grid");
    let configured = page.with_line_minima(first, last);
    let (orphan, widow) = configured.line_minima();
    kani::assert(
        page.line_minima() == (NonZeroU16::MIN, NonZeroU16::MIN)
            && configured.grid == page.grid
            && orphan == first
            && widow == last,
        "jlreq-law-assertion:line-minima-preserve-the-grid-and-field-order",
    );
    kani::cover!(
        first == NonZeroU16::MIN && last == NonZeroU16::MAX,
        "jlreq-law-branch:largest-trailing-count"
    );
    kani::cover!(
        last == NonZeroU16::MIN && first == NonZeroU16::MAX,
        "jlreq-law-branch:largest-leading-count"
    );
    kani::cover!(true, "jlreq-law-reached");
}

#[kani::proof]
#[kani::unwind(4)]
fn running_heads_choose_copy_by_the_physical_page_number() {
    let page: usize = kani::any();
    let double: bool = kani::any();
    let size = super::Positive26_6::from_raw(512).expect("positive em");
    let odd = String::from("s");
    let even = double.then(|| String::from("c"));
    let labels = super::PageLabels {
        odd: Some(odd),
        even,
        ..super::PageLabels::from_size(size)
    };
    let selected = labels.running_head(page);
    let wanted = if page & 1 == 1 {
        Some("s")
    } else if double {
        Some("c")
    } else {
        None
    };
    kani::assert(
        selected == wanted,
        "jlreq-law-assertion:running-head-parity",
    );
    kani::cover!(
        page == usize::MAX && selected == Some("s"),
        "jlreq-law-branch:last-odd-page"
    );
    kani::cover!(
        page == 2 && selected == Some("c"),
        "jlreq-law-branch:double-head"
    );
    kani::cover!(
        page == 2 && selected.is_none(),
        "jlreq-law-branch:single-head"
    );
    kani::cover!(true, "jlreq-law-reached");
}

fn table_column(column: usize) -> (bool, usize) {
    use super::PageBody;
    let grid = PageGrid::new(8, 4, 3, 2).expect("grid");
    let place = |n| {
        grid.position(WritingMode::HorizontalTb, n, 0)
            .expect("column")
    };
    let mut pages = Vec::with_capacity(2);
    let mut columns = Vec::with_capacity(2);
    columns.push(super::PageColumn {
        index: 0,
        lines: 0..1,
    });
    pages.push(PageBody {
        number: 1,
        spread: 0,
        left: false,
        columns,
        lines: 0..1,
    });
    PageBody::include(&mut pages, place(column), 1..1).expect("table");
    let first = pages.first().expect("body page");
    let end = pages.last().expect("table page");
    let target = end.columns.last().expect("column");
    let valid = first.lines == (0..1)
        && first.columns.first().is_some_and(|c| c.lines() == (0..1))
        && pages.len() == if column == 2 { 2 } else { 1 }
        && end.lines == (if column == 2 { 1 } else { 0 }..1)
        && target.index() == if column == 1 { 1 } else { 0 }
        && target.lines() == (if column == 0 { 0 } else { 1 }..1);
    (valid, target.lines().len())
}

#[kani::proof]
#[kani::unwind(3)]
fn a_table_shares_the_last_text_column() {
    let (valid, lines) = table_column(0);
    kani::assert(valid, "jlreq-law-assertion:preserved-text-range");
    kani::cover!(lines == 1, "jlreq-law-branch:table-after-text");
    kani::cover!(true, "jlreq-law-reached");
}

#[kani::proof]
#[kani::unwind(3)]
fn an_empty_text_column_contains_a_table() {
    let (valid, lines) = table_column(1);
    kani::assert(valid, "jlreq-law-assertion:empty-column-range");
    kani::cover!(lines == 0, "jlreq-law-branch:table-only-column");
    kani::cover!(true, "jlreq-law-reached");
}

#[kani::proof]
#[kani::unwind(3)]
fn an_empty_text_page_contains_a_table() {
    let (valid, lines) = table_column(2);
    kani::assert(valid, "jlreq-law-assertion:empty-page-range");
    kani::cover!(lines == 0, "jlreq-law-branch:table-only-page");
    kani::cover!(true, "jlreq-law-reached");
}
