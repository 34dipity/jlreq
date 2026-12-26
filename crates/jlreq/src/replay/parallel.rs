// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Preserve note dimensions as fixed-point values and counts as whole cells.

use super::{
    Fields, OptionField as Key, field_i32, field_name, malformed, non_negative_units, number,
    positive_units, unknown_field,
};
use crate::units::{block_extent, inline_extent, raw_block_extent, raw_inline_extent};
use crate::{FontSize, LayoutError, OptionKind, PageFormat, ParallelNoteArea, ParallelNoteEdge};

pub(super) fn write(out: &mut String, area: ParallelNoteArea) {
    let core = area.core;
    field_name(out, Key::ParallelEdge, area.edge().name());
    field_i32(out, Key::ParallelCell, core.cell());
    field_i32(out, Key::ParallelCharacters, area.characters_per_line());
    field_i32(out, Key::ParallelLineGap, raw_block_extent(core.line_gap()));
    field_i32(out, Key::ParallelNoteGap, raw_block_extent(core.note_gap()));
    if let Some(gap) = core.clearance() {
        field_i32(out, Key::ParallelClearance, raw_inline_extent(gap));
    }
    if core.uses_spread() {
        field_name(out, Key::ParallelAdjustment, "spread");
    }
}

pub(super) fn present(fields: &Fields<'_, Key>) -> bool {
    [
        Key::ParallelEdge,
        Key::ParallelCell,
        Key::ParallelCharacters,
        Key::ParallelLineGap,
        Key::ParallelNoteGap,
        Key::ParallelClearance,
        Key::ParallelAdjustment,
    ]
    .into_iter()
    .any(|key| fields.get(key).is_some())
}

pub(super) fn read(fields: &Fields<'_, Key>, grid: PageFormat) -> Result<PageFormat, LayoutError> {
    use ParallelNoteEdge::{Foot, ForeEdge, Head, Right};
    if !present(fields) {
        return Ok(grid);
    }
    let need = |key| {
        fields.get(key).ok_or_else(|| {
            malformed("a parallel note area needs an edge, cell size and character count")
        })
    };
    let name = need(Key::ParallelEdge)?;
    let edge = [Head, Foot, Right, ForeEdge]
        .into_iter()
        .find(|p| p.name() == name)
        .ok_or_else(unknown_field)?;
    let cell = positive_units(need(Key::ParallelCell)?, OptionKind::FontSize)?;
    let font_size = FontSize(cell);
    let count = number(need(Key::ParallelCharacters)?)?;
    let mut area = jlreq_core::ParallelNoteArea::new(edge, cell.raw(), count)?;
    let spacing = |key, kind| {
        fields
            .get(key)
            .map(|v| non_negative_units(v, kind).map(block_extent))
            .transpose()
    };
    let line =
        spacing(Key::ParallelLineGap, OptionKind::LineGap)?.unwrap_or_else(|| area.line_gap());
    area = area.with_line_gap(line)?.with_note_gap(
        spacing(Key::ParallelNoteGap, OptionKind::ParallelNoteGap)?.unwrap_or(line),
    )?;
    if let Some(gap) = fields.get(Key::ParallelClearance) {
        area = area.with_clearance(inline_extent(non_negative_units(
            gap,
            OptionKind::ParallelClearance,
        )?))?;
    }
    let core = match fields.get(Key::ParallelAdjustment) {
        Some("spread") => area.by_spread()?,
        None | Some("page") => area,
        _ => return Err(unknown_field()),
    };
    grid.with_parallel_area(ParallelNoteArea { font_size, core })
}
