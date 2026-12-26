// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::collections::BTreeMap;
use std::ops::Range;
use std::sync::Arc;

use harfrust::Direction;
use jlreq_core::{BlockOffset, InlineExtent, InlineOffset};
use unicode_bidi::{BidiInfo, Level};

use super::lowering::document_bytes;
use super::preparation::{AttachmentShape, PreparedCluster, PreparedText, RawGlyph};
use crate::result::{EditingCell, GlyphlessCell};
use crate::trace::{DocumentTrace, Fact, Site};
use crate::units::{
    inline_gap, preceding_gaps, raw_block_offset, raw_difference, raw_inline_extent,
    raw_inline_offset, raw_sum,
};
use crate::{
    AnnotationSource, DiagnosticSeverity, GlyphPlacement, GlyphTransform, LayoutError,
    LayoutOptions, Point, Rect, TextLine, Trim, WritingMode,
};

/// `visual_order` held to the Lean models its theorems are about, row by row over the vectors those models wrote (`proofs/lean/README.md`).
///
/// Compiled only under `--cfg jlreq_lean_vectors`, which `just lean` passes, because the vectors sit above this crate's root and a packaged crate carries none of them.
#[cfg(test)]
#[cfg(jlreq_lean_vectors)]
mod lean_vectors;

pub(super) struct LineMapping<'a> {
    pub(super) prepared: &'a PreparedText,
    pub(super) source: &'a str,
    pub(super) attachments: &'a [Option<AttachmentShape>],
    pub(super) construct_globals: &'a [(Range<usize>, usize)],
    pub(super) atomic_constructs: &'a [Range<usize>],
    pub(super) lane_constructs: &'a [(Range<usize>, usize)],
    pub(super) global_offset: usize,
    pub(super) block_offset: BlockOffset,
    pub(super) paragraph_index: usize,
}

pub(super) fn map_core_lines(
    layout: &jlreq_core::Layout,
    mapping: &LineMapping<'_>,
    options: &LayoutOptions,
    trace: &mut DocumentTrace,
) -> Result<Vec<TextLine>, LayoutError> {
    let prepared = mapping.prepared;
    if !prepared.bidi.matches_source(mapping.source) {
        return Err(super::bidi::invalid_state(0..mapping.source.len()));
    }
    let mut result = Vec::with_capacity(layout.lines().len());
    let mut used_clusters = vec![0_usize; prepared.clusters.len()];
    for (index, line) in layout.lines().iter().enumerate() {
        let renderer = LineRenderer {
            mapping,
            options,
            line,
            index,
            levels: prepared.bidi.line(line.range())?,
        };
        let mut cells = renderer.cells(&mut used_clusters)?;
        let placed = renderer.place_cells(&mut cells, trace)?;
        result.push(renderer.finish(placed)?);
    }
    Ok(result)
}

struct LineRenderer<'a> {
    mapping: &'a LineMapping<'a>,
    options: &'a LayoutOptions,
    line: &'a jlreq_core::Line,
    index: usize,
    levels: super::bidi::LineLevels,
}
struct PlacedLine {
    glyphs: Vec<GlyphPlacement>,
    glyphless_cells: Vec<GlyphlessCell>,
    anchors: Vec<Option<PlacementAnchor>>,
}
impl LineRenderer<'_> {
    fn atomic_spans(&self) -> Result<Vec<Range<usize>>, LayoutError> {
        let line = self.line;
        let LineMapping {
            source,
            construct_globals,
            atomic_constructs,
            lane_constructs,
            ..
        } = *self.mapping;
        let mut atomic_spans = atomic_constructs.to_vec();
        atomic_spans.extend(lane_constructs.iter().map(|(range, _)| range.clone()));
        for attachment in line.attachments() {
            let base = attachment.base_range();
            let construct = construct_globals
                .get(attachment.construct())
                .ok_or_else(|| super::bidi::invalid_state(line.range()))?;
            if source.get(base.clone()).is_none()
                || base.start >= base.end
                || base.start < line.range().start
                || base.end > line.range().end
                || base.start < construct.0.start
                || base.end > construct.0.end
            {
                return Err(super::bidi::invalid_state(base));
            }
            if attachment.symbol().is_none() {
                atomic_spans.push(base);
            }
        }
        Ok(atomic_spans)
    }
    fn cells(&self, used_clusters: &mut [usize]) -> Result<Vec<Cell>, LayoutError> {
        let prepared = self.mapping.prepared;
        let line = self.line;
        let line_index = self.index;
        let line_levels = &self.levels;
        let LineMapping {
            construct_globals,
            lane_constructs,
            ..
        } = *self.mapping;
        let atomic_spans = self.atomic_spans()?;
        let mut cells = Vec::new();
        let epoch = line_index
            .checked_add(1)
            .ok_or_else(|| super::bidi::invalid_state(line.range()))?;
        for placement in line.clusters() {
            let range = placement.range();
            let placement_indices = placement_cluster_indices(placement.origin(), prepared, &range);
            let mut distinct_clusters = Vec::new();
            for index in placement_indices {
                let seen = used_clusters
                    .get_mut(index)
                    .ok_or_else(|| super::bidi::invalid_state(line.range()))?;
                if *seen != epoch {
                    *seen = epoch;
                    distinct_clusters.push(index);
                }
            }
            let cluster_indices = distinct_clusters;
            if cluster_indices.is_empty() {
                continue;
            }
            let first_cluster = cluster_indices
                .first()
                .and_then(|index| prepared.clusters.get(*index))
                .ok_or_else(|| super::bidi::invalid_state(line.range()))?;
            let level = line_levels.cluster_level(&first_cluster.range)?;
            let construct = match placement.origin() {
                jlreq_core::PlacementOrigin::Construct(local) => Some(
                    construct_globals
                        .get(local)
                        .map(|(_, global)| *global)
                        .ok_or_else(|| super::bidi::invalid_state(line.range()))?,
                ),
                jlreq_core::PlacementOrigin::Cluster(_) => cluster_indices
                    .first()
                    .and_then(|index| prepared.clusters.get(*index))
                    .and_then(|cluster| covering_construct(construct_globals, &cluster.range)),
                _ => None,
            };
            let geometry_owner = covering_lane_owner(lane_constructs, &first_cluster.range);
            let atomic_owner = covering_atomic_owner(&atomic_spans, &first_cluster.range);
            cells.push(Cell {
                clusters: cluster_indices,
                source_range: range,
                inline: placement.inline(),
                block: placement.block(),
                advance: placement.advance().max(InlineExtent::zero()),
                level,
                transform: core_transform(placement.transform()),
                construct,
                geometry_owner,
                atomic_owner,
                trailing_gap: InlineExtent::zero(),
            });
        }
        Ok(cells)
    }
    fn place_cells(
        &self,
        cells: &mut [Cell],
        trace: &mut DocumentTrace,
    ) -> Result<PlacedLine, LayoutError> {
        let mapping = self.mapping;
        let options = self.options;
        let line = self.line;
        let line_index = self.index;
        let LineMapping {
            global_offset,
            paragraph_index,
            ..
        } = *mapping;
        let document_range = document_bytes(&line.range(), global_offset)?;
        let visual = visual_order(cells)?;
        assign_trailing_gaps(cells, &visual);

        let mut cursor = cells
            .iter()
            .map(|cell| cell.inline)
            .min()
            .unwrap_or_else(|| line.inline_origin());
        let start_cursor = cursor;
        let mut output = PlacedLine {
            glyphs: Vec::new(),
            glyphless_cells: Vec::new(),
            anchors: vec![None; cells.len()],
        };
        for (ordinal, visual_index) in visual.into_iter().enumerate() {
            let cell = cells
                .get(visual_index)
                .ok_or_else(|| super::bidi::invalid_state(line.range()))?;
            let anchor = output
                .anchors
                .get_mut(visual_index)
                .ok_or_else(|| super::bidi::invalid_state(line.range()))?;
            *anchor = Some(PlacementAnchor {
                range: cell.source_range.clone(),
                logical: cell.inline,
                visual: cursor,
            });
            let cluster_cursor = self.append_source_cell(cell, cursor, &mut output)?;
            let step = cell
                .advance
                .max(cluster_cursor)
                .clamped_add(cell.trailing_gap);

            trace.record(
                Site::in_paragraph(paragraph_index, document_range.clone()),
                Fact::CellStepped {
                    ordinal,
                    inline: cell.inline,
                    advance: cell.advance,
                    step,
                },
            );
            cursor = cursor.advanced_by(step);
        }
        trace.record(
            Site::in_paragraph(paragraph_index, document_range),
            Fact::LinePlaced {
                line: line_index,
                cells: cells.len(),
                cursor: start_cursor,
                inline_extent: line.inline_extent(),
                content_end: cursor,
            },
        );
        append_attachments(
            &mut output.glyphs,
            &AttachmentMapping {
                line,
                mapping,
                anchors: &output.anchors,
                line_index,
                options,
            },
        )?;
        Ok(output)
    }
    fn append_source_cell(
        &self,
        cell: &Cell,
        cursor: InlineOffset,
        output: &mut PlacedLine,
    ) -> Result<InlineExtent, LayoutError> {
        let prepared = self.mapping.prepared;
        let options = self.options;
        let line = self.line;
        let line_index = self.index;
        let line_levels = &self.levels;
        let LineMapping {
            global_offset,
            block_offset,
            ..
        } = *self.mapping;
        let mut cluster_cursor = InlineExtent::zero();
        visit_logical_cluster_order(
            &cell.clusters,
            cell.level.number(),
            |cluster_index| -> Result<(), LayoutError> {
                let cluster = prepared
                    .clusters
                    .get(cluster_index)
                    .ok_or_else(|| super::bidi::invalid_state(line.range()))?;
                let bidi_level = line_levels.cluster_level(&cluster.range)?.number();
                let mut glyph_cursor = InlineExtent::zero();
                let block = adjusted_block(cell.block, line_index, block_offset, options);
                let source_range = document_bytes(&cluster.range, global_offset)?;
                if cluster.glyphs.is_empty() {
                    if cell.clusters.len() != 1_usize {
                        return Err(super::bidi::invalid_state(cell.source_range.clone()));
                    }
                    output.glyphless_cells.push(GlyphlessCell {
                        before_glyph: output.glyphs.len(),
                        cell: EditingCell::new(
                            source_range.clone(),
                            Rect::from_composed(
                                (cursor.advanced_by(cluster_cursor), block),
                                (cell.advance, cluster.size),
                                options.writing_mode,
                            ),
                            bidi_level,
                            options.writing_mode,
                        ),
                    });
                }
                for raw in &cluster.glyphs {
                    output.glyphs.push(place_raw_glyph(
                        raw,
                        cluster,
                        PlacementContext {
                            source_range: source_range.clone(),
                            annotation: None,
                            bidi_level,
                            inline: cursor.advanced_by(cluster_cursor).advanced_by(glyph_cursor),
                            block,
                            transform: cell.transform,
                            writing_mode: options.writing_mode,
                            construct: cell.construct,
                        },
                    ));
                    glyph_cursor = glyph_cursor.clamped_add(raw.inline_advance(
                        direction_from_geometry(raw, options.writing_mode, cell.transform),
                    ));
                }
                cluster_cursor = cluster_cursor.clamped_add(cluster.advance);
                Ok(())
            },
        )?;
        Ok(cluster_cursor)
    }
    fn finish(&self, placed: PlacedLine) -> Result<TextLine, LayoutError> {
        let prepared = self.mapping.prepared;
        let options = self.options;
        let line = self.line;
        let line_index = self.index;
        let LineMapping {
            global_offset,
            block_offset,
            paragraph_index,
            ..
        } = *self.mapping;
        let physical_origin = match options.writing_mode {
            WritingMode::HorizontalTb => Point::from_fixed(
                raw_inline_offset(line.inline_origin()),
                raw_block_offset(adjusted_block(
                    line.block_origin(),
                    line_index,
                    block_offset,
                    options,
                )),
            ),
            WritingMode::VerticalRl => Point::from_fixed(
                raw_block_offset(adjusted_block(
                    line.block_origin(),
                    line_index,
                    block_offset,
                    options,
                )),
                raw_inline_offset(line.inline_origin()),
            ),
        };
        let hit_bounds = TextLine::hit_bounds_for(&placed.glyphs);
        Ok(TextLine {
            range: document_bytes(&line.range(), global_offset)?,
            trims: map_trims(line, prepared, global_offset)?,
            origin: physical_origin,
            inline_extent: line.inline_extent(),
            block_extent: line.block_extent(),
            writing_mode: options.writing_mode,
            glyphs: placed.glyphs,
            glyphless_cells: placed.glyphless_cells,
            hit_bounds,
            index: 0,
            paragraph_index,
            first_in_paragraph: false,
            last_in_paragraph: false,
        })
    }
}

/// Restate the core's trims in the terms a caller works in.
///
/// The core names the cluster by ordinal, which is what an independent engine compares.
/// A caller of this crate never sees a core cluster ordinal, so the amount is restated against the document bytes the character occupies — the same coordinates every other public range uses.
/// Each reported trim must identify one prepared cluster and its complete document range.
fn map_trims(
    line: &jlreq_core::Line,
    prepared: &PreparedText,
    global_offset: usize,
) -> Result<Vec<Trim>, LayoutError> {
    let mut trims = Vec::with_capacity(line.trims().len());
    for trim in line.trims() {
        let Some(jlreq) = trim.jlreq().section() else {
            continue;
        };
        let cluster = prepared
            .clusters
            .get(trim.cluster())
            .ok_or_else(|| super::bidi::invalid_state(line.range()))?;
        trims.push(Trim {
            range: document_bytes(&cluster.range, global_offset)?,
            amount: raw_inline_extent(trim.amount()),
            side: trim.side(),
            jlreq,
        });
    }
    Ok(trims)
}

/// The order the line's cells are walked in, with an inline construct kept whole.
///
/// A line is walked in visual order with a cumulative cursor, and a warichu or furiwake lane restarts *behind* its predecessor: the cursor can only take that step back while the two cells are still next to each other in the walk.
/// Reordering the cells one by one is free to separate them, and then the lanes are laid end to end and the second one leaves the measure — which is the half of [ADR 0031](https://github.com/34dipity/jlreq/blob/main/docs/adr/0031-a-line-reserves-annotation-space-on-the-wrong-side.md) that a bidi-reordered line still had.
///
/// A maximal run with one structural span owner is one visual unit and takes its first cell's line-reset level.
/// Its cells stay in logical order, so nested attribution cannot separate a lane restart from its predecessor.
fn visual_order(cells: &[Cell]) -> Result<Vec<usize>, LayoutError> {
    let mut units: Vec<VisualUnit> = Vec::new();
    for (index, cell) in cells.iter().enumerate() {
        let end = index
            .checked_add(1)
            .ok_or_else(|| super::bidi::invalid_state(cell.source_range.clone()))?;
        let extends = cell.atomic_owner.is_some()
            && units
                .last()
                .is_some_and(|last| last.owner == cell.atomic_owner);
        match units.last_mut() {
            Some(last) if extends => last.cells.end = end,
            _ => units.push(VisualUnit {
                cells: index..end,
                level: cell.level,
                owner: cell.atomic_owner,
            }),
        }
    }
    let levels: Vec<Level> = units.iter().map(|unit| unit.level).collect();
    let reordered = BidiInfo::reorder_visual(&levels);
    if reordered.len() != units.len() {
        return Err(super::bidi::invalid_state(0..cells.len()));
    }
    let mut visual = Vec::with_capacity(cells.len());
    for index in reordered {
        let unit = units
            .get(index)
            .ok_or_else(|| super::bidi::invalid_state(0..cells.len()))?;
        visual.extend(unit.cells.clone());
    }
    Ok(visual)
}

struct VisualUnit {
    cells: Range<usize>,
    level: Level,
    owner: Option<AtomicUnitOwner>,
}

/// The document ordinal of the innermost construct covering a cluster range.
fn covering_construct(
    construct_globals: &[(Range<usize>, usize)],
    cluster: &Range<usize>,
) -> Option<usize> {
    let mut best: Option<(usize, usize)> = None;
    for (range, global) in construct_globals {
        if range.start <= cluster.start && cluster.end <= range.end {
            let span = range.len();
            if best.is_none_or(|(kept, _)| span < kept) {
                best = Some((span, *global));
            }
        }
    }
    best.map(|(_, global)| global)
}

fn placement_cluster_indices(
    origin: jlreq_core::PlacementOrigin,
    prepared: &PreparedText,
    range: &Range<usize>,
) -> Range<usize> {
    match origin {
        jlreq_core::PlacementOrigin::Cluster(index) => {
            let limit = prepared.clusters.len();
            index.min(limit)..index.checked_add(1).map_or(limit, |end| end.min(limit))
        },
        jlreq_core::PlacementOrigin::Construct(_) => prepared.cluster_range(range),
        _ => 0..0,
    }
}

fn visit_logical_cluster_order<E>(
    indices: &[usize],
    level: u8,
    mut visit: impl FnMut(usize) -> Result<(), E>,
) -> Result<(), E> {
    if level % 2 == 1 {
        for index in indices.iter().rev().copied() {
            visit(index)?;
        }
    } else {
        for index in indices.iter().copied() {
            visit(index)?;
        }
    }
    Ok(())
}

#[cfg(test)]
fn logical_cluster_order(indices: &[usize], level: u8) -> Vec<usize> {
    let mut ordered = Vec::with_capacity(indices.len());
    let result: Result<(), std::convert::Infallible> =
        visit_logical_cluster_order(indices, level, |index| {
            ordered.push(index);
            Ok(())
        });
    match result {
        Ok(()) => ordered,
        Err(never) => match never {},
    }
}

#[derive(Debug)]
struct Cell {
    clusters: Vec<usize>,
    source_range: Range<usize>,
    inline: InlineOffset,
    block: BlockOffset,
    advance: InlineExtent,
    level: Level,
    transform: GlyphTransform,
    construct: Option<usize>,
    geometry_owner: Option<GeometryOwner>,
    atomic_owner: Option<AtomicUnitOwner>,
    trailing_gap: InlineExtent,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct GeometryOwner(usize);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct AtomicUnitOwner {
    start: usize,
    end: usize,
}

fn covering_atomic_owner(spans: &[Range<usize>], child: &Range<usize>) -> Option<AtomicUnitOwner> {
    let mut selected = None;
    for candidate in spans {
        if super::bidi::prefer_outer_range(candidate, selected, child) {
            selected = Some(candidate);
        }
    }
    selected.map(|span| AtomicUnitOwner {
        start: span.start,
        end: span.end,
    })
}

#[derive(Clone)]
struct PlacementAnchor {
    range: Range<usize>,
    logical: InlineOffset,
    visual: InlineOffset,
}

struct AnnotationGroup<'a> {
    construct: usize,
    base: Range<usize>,
    reading: Range<usize>,
    placements: Vec<&'a jlreq_core::Attachment>,
}

fn annotation_groups<'a>(
    line: &'a jlreq_core::Line,
    shapes: &[Option<AttachmentShape>],
) -> Result<Vec<AnnotationGroup<'a>>, LayoutError> {
    let mut groups: Vec<AnnotationGroup<'a>> = Vec::new();
    let mut indices: BTreeMap<(usize, usize, usize), usize> = BTreeMap::new();
    for attachment in line.attachments() {
        let shape = shapes
            .get(attachment.construct())
            .and_then(Option::as_ref)
            .ok_or_else(|| super::bidi::invalid_state(line.range()))?;
        let prepared = shape.prepared_for(attachment.size(), &attachment.base_range())?;
        let reading = if attachment.symbol().is_some() {
            0..prepared.bidi.source_len()
        } else {
            attachment.range()
        };
        if reading.is_empty() {
            return Err(super::bidi::invalid_state(reading));
        }
        let reading = prepared.bidi.checked_range(reading)?;
        let base = attachment.base_range();
        let existing = if attachment.symbol().is_some() {
            None
        } else {
            indices
                .get(&(attachment.construct(), base.start, base.end))
                .copied()
        };
        if let Some(index) = existing {
            let group = groups
                .get_mut(index)
                .ok_or_else(|| super::bidi::invalid_state(line.range()))?;
            group.reading = super::bidi::extend_reading_range(&group.reading, &reading);
            group.placements.push(attachment);
        } else {
            if attachment.symbol().is_none() {
                indices.insert((attachment.construct(), base.start, base.end), groups.len());
            }
            groups.push(AnnotationGroup {
                construct: attachment.construct(),
                base,
                reading,
                placements: vec![attachment],
            });
        }
    }
    Ok(groups)
}

fn covering_lane_owner(
    owners: &[(Range<usize>, usize)],
    child: &Range<usize>,
) -> Option<GeometryOwner> {
    let mut selected: Option<&(Range<usize>, usize)> = None;
    for candidate in owners {
        if super::bidi::prefer_outer_range(&candidate.0, selected.map(|held| &held.0), child) {
            selected = Some(candidate);
        }
    }
    selected.map(|(_, owner)| GeometryOwner(*owner))
}

/// Carry the core's own step from one placement to the next.
///
/// The core applies alignment adjustment and JLReq spacing to its own cursor rather than to a cluster's advance, so that space lives only in the distance between consecutive placements.
/// Physical layout walks the cells in visual order and cannot reuse each placement's inline position, so each cell carries a gap beside its advance: the line keeps the core's total width, and each gap stays with the cell it followed.
///
/// The visual cursor advances by `advance + trailing_gap`, so the gap is whatever makes that sum the step the composer actually took.
/// It is *not* the empty space between two cells, and it is signed, because a cell's `advance` is what the composer charged it rather than the distance to its neighbor:
///
/// - A conditional space at a class boundary is charged to the boundary, so the next cluster begins **inside** the preceding advance and the step is shorter than it.
///   `漢`+`A` places one quarter em and bills part of it to each side.
///   Dropping that shortfall pushes the rest of the line along, and a line with two such boundaries draws a quarter em past where it was composed.
/// - The two halves of a tate-chu-yoko run share **one** inline position and differ only in block, so their step is zero.
///   Advancing anyway spends a whole em the line was never given.
///
/// A step backwards is different in kind: a warichu or furiwake lane restarts near the line's start, which is a new lane rather than a shared coordinate,
/// and the cursor does follow that one.
///
/// The pairs are the logical ones, because the composer's coordinates are logical and the difference between two of them only means something for cells it placed next to each other.
/// Whether the cursor *traverses* a pair is a separate question, and one the restart above has to ask.
fn assign_trailing_gaps(cells: &mut [Cell], visual: &[usize]) {
    let mut walked = vec![0_usize; cells.len()];
    for (position, &index) in visual.iter().enumerate() {
        if let Some(slot) = walked.get_mut(index) {
            *slot = position;
        }
    }

    for (index, successor) in (1..cells.len()).enumerate() {
        let (Some(cell), Some(next)) = (cells.get(index), cells.get(successor)) else {
            break;
        };
        let raw = cell.inline.extent_to(next.inline);

        let traversed = walked
            .get(successor)
            .zip(walked.get(index))
            .is_some_and(|(after, before)| Some(*after) == before.checked_add(1));
        let restart = traversed
            && cell.geometry_owner.is_some()
            && cell.geometry_owner == next.geometry_owner;
        let step = if restart {
            raw
        } else {
            raw.max(InlineExtent::zero())
        };
        let gap = inline_gap(step, cell.advance);
        if let Some(current) = cells.get_mut(index) {
            current.trailing_gap = gap;
        }
    }
}

struct PlacementContext {
    source_range: Range<usize>,
    annotation: Option<AnnotationSource>,
    bidi_level: u8,
    inline: InlineOffset,
    block: BlockOffset,
    transform: GlyphTransform,
    writing_mode: WritingMode,
    construct: Option<usize>,
}

fn place_raw_glyph(
    raw: &RawGlyph,
    cluster: &PreparedCluster,
    placement: PlacementContext,
) -> GlyphPlacement {
    let PlacementContext {
        source_range,
        annotation,
        bidi_level,
        inline,
        block,
        transform,
        writing_mode,
        construct,
    } = placement;

    let inline = raw_inline_offset(inline);
    let block = raw_block_offset(block);
    let upright = transform == GlyphTransform::TateChuYoko;
    let (x, y) = match writing_mode {
        WritingMode::VerticalRl => (block, inline),
        WritingMode::HorizontalTb => (
            inline,
            raw_sum(block, crate::units::raw_block_extent(cluster.size)),
        ),
    };
    let along_x = writing_mode == WritingMode::HorizontalTb || upright;
    let (advance_x, advance_y) = if along_x {
        (crate::units::advance_magnitude(raw.x_advance), 0_i32)
    } else {
        (
            0_i32,
            crate::units::advance_magnitude(raw.y_advance)
                .max(crate::units::advance_magnitude(raw.x_advance)),
        )
    };
    let (offset_x, offset_y) = (raw.x_offset, raw_difference(0, raw.y_offset));
    GlyphPlacement {
        font_id: raw.font_id.clone().into(),
        glyph_id: raw.glyph_id,
        source_range,
        annotation,
        x,
        y,
        advance_x,
        advance_y,
        offset_x,
        offset_y,
        font_size: cluster.size,
        inline_size: cluster.inline_size,
        variations: Arc::clone(&cluster.variations),
        transform,
        bidi_level,
        writing_mode,
        construct,
    }
}

struct AttachmentMapping<'a> {
    line: &'a jlreq_core::Line,
    mapping: &'a LineMapping<'a>,
    anchors: &'a [Option<PlacementAnchor>],
    line_index: usize,
    options: &'a LayoutOptions,
}

fn append_attachments(
    glyphs: &mut Vec<GlyphPlacement>,
    context: &AttachmentMapping<'_>,
) -> Result<(), LayoutError> {
    let AttachmentMapping {
        line,
        mapping,
        anchors,
        line_index,
        options,
    } = *context;
    let shapes = mapping.attachments;
    if shapes.len() != mapping.construct_globals.len() {
        return Err(super::bidi::invalid_state(line.range()));
    }
    let matching_anchors: Vec<Vec<&PlacementAnchor>> = mapping
        .construct_globals
        .iter()
        .zip(shapes)
        .map(|((base, _), shape)| {
            if shape.is_some() {
                anchors
                    .iter()
                    .filter_map(Option::as_ref)
                    .filter(|anchor| ranges_overlap(&anchor.range, base))
                    .collect()
            } else {
                Vec::new()
            }
        })
        .collect();
    for group in annotation_groups(line, shapes)? {
        let shape = shapes
            .get(group.construct)
            .and_then(Option::as_ref)
            .ok_or_else(|| super::bidi::invalid_state(line.range()))?;
        let base = group.base.clone();
        let held = matching_anchors
            .get(group.construct)
            .ok_or_else(|| super::bidi::invalid_state(line.range()))?;
        let mut starts = None;
        for anchor in held
            .iter()
            .filter(|anchor| ranges_overlap(&anchor.range, &base))
        {
            starts = Some(super::bidi::include_anchor(
                starts,
                anchor.logical,
                anchor.visual,
            ));
        }
        let (logical_start, visual_start) =
            starts.ok_or_else(|| super::bidi::invalid_state(base.clone()))?;
        let displacement = logical_start.extent_to(visual_start);
        let global_base = document_bytes(&base, mapping.global_offset)?;
        if global_base.start < shape.base.start || global_base.end > shape.base.end {
            return Err(super::bidi::invalid_state(base));
        }
        append_annotation_group(
            glyphs,
            &group,
            shape,
            &AnnotationPosition {
                global_base,
                displacement,
                block_offset: mapping.block_offset,
                line_index,
                options,
            },
        )?;
    }
    Ok(())
}

struct AnnotationPosition<'a> {
    global_base: Range<usize>,
    displacement: InlineExtent,
    block_offset: BlockOffset,
    line_index: usize,
    options: &'a LayoutOptions,
}

fn annotation_cells(
    group: &AnnotationGroup<'_>,
    shape: &AttachmentShape,
    levels: &super::bidi::LineLevels,
) -> Result<Vec<Cell>, LayoutError> {
    let mut cells = Vec::with_capacity(group.placements.len());
    for attachment in &group.placements {
        let prepared = shape.prepared_for(attachment.size(), &attachment.base_range())?;
        let requested = if attachment.symbol().is_some() {
            group.reading.clone()
        } else {
            attachment.range()
        };
        let clusters: Vec<_> = prepared.cluster_range(&requested).collect();
        let first_cluster = clusters
            .first()
            .and_then(|index| prepared.clusters.get(*index))
            .ok_or_else(|| super::bidi::invalid_state(group.reading.clone()))?;
        cells.push(Cell {
            clusters,
            source_range: requested,
            inline: attachment.inline(),
            block: attachment.block(),
            advance: attachment.advance(),
            level: levels.cluster_level(&first_cluster.range)?,
            transform: core_transform(attachment.transform()),
            construct: None,
            geometry_owner: None,
            atomic_owner: None,
            trailing_gap: InlineExtent::zero(),
        });
    }
    Ok(cells)
}

fn append_annotation_group(
    glyphs: &mut Vec<GlyphPlacement>,
    group: &AnnotationGroup<'_>,
    shape: &AttachmentShape,
    position: &AnnotationPosition<'_>,
) -> Result<(), LayoutError> {
    let first = group
        .placements
        .first()
        .ok_or_else(|| super::bidi::invalid_state(group.reading.clone()))?;
    let annotation_levels = shape
        .prepared_for(first.size(), &first.base_range())?
        .bidi
        .line(group.reading.clone())?;
    let mut cells = annotation_cells(group, shape, &annotation_levels)?;
    let visual = visual_order(&cells)?;
    assign_trailing_gaps(&mut cells, &visual);
    let mut cursor = cells
        .iter()
        .map(|cell| cell.inline)
        .min()
        .ok_or_else(|| super::bidi::invalid_state(group.reading.clone()))?
        .advanced_by(position.displacement);
    for cell_index in visual {
        let cell = cells
            .get(cell_index)
            .ok_or_else(|| super::bidi::invalid_state(group.reading.clone()))?;
        let attachment = group
            .placements
            .get(cell_index)
            .ok_or_else(|| super::bidi::invalid_state(group.reading.clone()))?;
        let prepared = shape.prepared_for(attachment.size(), &attachment.base_range())?;
        let cluster_cursor = append_annotation_cell(
            glyphs,
            cell,
            prepared,
            &AnnotationCellContext {
                position,
                shape,
                levels: &annotation_levels,
                cursor,
                reading: &group.reading,
            },
        )?;
        cursor = cursor.advanced_by(
            cell.advance
                .max(cluster_cursor)
                .clamped_add(cell.trailing_gap),
        );
    }
    Ok(())
}

struct AnnotationCellContext<'a> {
    position: &'a AnnotationPosition<'a>,
    shape: &'a AttachmentShape,
    levels: &'a super::bidi::LineLevels,
    cursor: InlineOffset,
    reading: &'a Range<usize>,
}

fn append_annotation_cell(
    glyphs: &mut Vec<GlyphPlacement>,
    cell: &Cell,
    prepared: &PreparedText,
    context: &AnnotationCellContext<'_>,
) -> Result<InlineExtent, LayoutError> {
    let mut cluster_cursor = InlineExtent::zero();
    visit_logical_cluster_order(
        &cell.clusters,
        cell.level.number(),
        |cluster_index| -> Result<(), LayoutError> {
            let cluster = prepared
                .clusters
                .get(cluster_index)
                .ok_or_else(|| super::bidi::invalid_state(context.reading.clone()))?;
            let mut glyph_cursor = InlineExtent::zero();
            for raw in &cluster.glyphs {
                glyphs.push(place_raw_glyph(
                    raw,
                    cluster,
                    PlacementContext {
                        source_range: context.position.global_base.clone(),
                        annotation: Some(AnnotationSource::new(
                            context.shape.global_ordinal,
                            cluster.range.clone(),
                        )),
                        bidi_level: context.levels.cluster_level(&cluster.range)?.number(),
                        inline: context
                            .cursor
                            .advanced_by(cluster_cursor)
                            .advanced_by(glyph_cursor),
                        block: adjusted_block(
                            cell.block,
                            context.position.line_index,
                            context.position.block_offset,
                            context.position.options,
                        ),
                        transform: cell.transform,
                        writing_mode: context.position.options.writing_mode,
                        construct: Some(context.shape.global_ordinal),
                    },
                ));
                glyph_cursor =
                    glyph_cursor.clamped_add(raw.inline_advance(direction_from_geometry(
                        raw,
                        context.position.options.writing_mode,
                        cell.transform,
                    )));
            }
            cluster_cursor = cluster_cursor.clamped_add(cluster.advance);
            Ok(())
        },
    )?;
    Ok(cluster_cursor)
}

fn adjusted_block(
    core_block: BlockOffset,
    line_index: usize,
    block_offset: BlockOffset,
    options: &LayoutOptions,
) -> BlockOffset {
    let gap = preceding_gaps(options.line_gap, line_index);
    let origin = block_offset.translated_by(core_block);
    match options.writing_mode {
        WritingMode::HorizontalTb => origin.advanced_by(gap),
        WritingMode::VerticalRl => origin.retreated_by(gap),
    }
}

const fn core_transform(value: jlreq_core::CoordinateTransform) -> GlyphTransform {
    let mapped = match value {
        jlreq_core::CoordinateTransform::Identity => Some(GlyphTransform::Identity),
        jlreq_core::CoordinateTransform::RotateClockwise => Some(GlyphTransform::RotateClockwise),
        jlreq_core::CoordinateTransform::TateChuYoko => Some(GlyphTransform::TateChuYoko),
        _ => None,
    };
    match mapped {
        Some(transform) => transform,
        None => GlyphTransform::Identity,
    }
}

fn direction_from_geometry(
    raw: &RawGlyph,
    mode: WritingMode,
    transform: GlyphTransform,
) -> Direction {
    if mode == WritingMode::VerticalRl
        && transform != GlyphTransform::TateChuYoko
        && raw.y_advance != 0
    {
        Direction::TopToBottom
    } else {
        Direction::LeftToRight
    }
}

pub(super) const fn advance_block(value: i32, amount: i32, mode: WritingMode) -> i32 {
    match mode {
        WritingMode::HorizontalTb => raw_sum(value, amount),
        WritingMode::VerticalRl => raw_difference(value, amount),
    }
}

pub(super) fn next_paragraph_block_offset(
    lines: &[TextLine],
    current: i32,
    options: &LayoutOptions,
) -> i32 {
    if lines.is_empty() {
        return advance_block(
            current,
            raw_sum(options.font_size.raw(), options.line_gap),
            options.writing_mode,
        );
    }
    match options.writing_mode {
        WritingMode::HorizontalTb => {
            let bottom = lines
                .iter()
                .map(|line| {
                    let (_, y, _, height) = line.bounds().as_26_6();
                    raw_sum(y, height)
                })
                .max()
                .unwrap_or(current);
            raw_sum(bottom, options.line_gap)
        },
        WritingMode::VerticalRl => {
            let left = lines
                .iter()
                .map(|line| line.bounds().as_26_6().0)
                .min()
                .unwrap_or(current);
            raw_difference(left, options.line_gap)
        },
    }
}

pub(super) const fn ranges_overlap(left: &Range<usize>, right: &Range<usize>) -> bool {
    left.start < right.end && right.start < left.end
}

pub(super) const fn diagnostic_severity(value: jlreq_core::Severity) -> DiagnosticSeverity {
    let mapped = match value {
        jlreq_core::Severity::Info => Some(DiagnosticSeverity::Info),
        jlreq_core::Severity::Warning => Some(DiagnosticSeverity::Warning),
        jlreq_core::Severity::Error => Some(DiagnosticSeverity::Error),
        _ => None,
    };
    match mapped {
        Some(severity) => severity,
        None => DiagnosticSeverity::Warning,
    }
}

#[cfg(test)]
mod tests {
    use harfrust::Direction;
    use jlreq_core::{BlockOffset, InlineOffset};

    use super::{
        PlacementContext, adjusted_block, advance_block, direction_from_geometry,
        logical_cluster_order, place_raw_glyph, placement_cluster_indices, ranges_overlap,
    };
    use crate::engine::fixtures::{cluster, fixture_fonts, raw};
    use crate::engine::preparation::PreparedText;
    use crate::lengths::layout_options;
    use crate::{GlyphTransform, WritingMode};

    #[test]
    fn minimum_advance_matches_the_physical_cell_on_both_axes() {
        let (_, id, _) = fixture_fonts();
        let mut measured = raw(&id);
        measured.x_advance = i32::MIN;
        measured.y_advance = i32::MIN;
        for (mode, advances) in [
            (WritingMode::HorizontalTb, (i32::MAX, 0_i32)),
            (WritingMode::VerticalRl, (0_i32, i32::MAX)),
        ] {
            let placed = place_raw_glyph(
                &measured,
                &cluster(0..1, &id),
                PlacementContext {
                    source_range: 0..1,
                    annotation: None,
                    bidi_level: 0,
                    inline: InlineOffset::zero(),
                    block: BlockOffset::zero(),
                    transform: GlyphTransform::Identity,
                    writing_mode: mode,
                    construct: None,
                },
            );
            let (_, _, x, y, _, _) = placed.geometry_26_6();
            assert_eq!((x, y), advances);
        }
    }

    #[test]
    fn placement_origins_bidi_order_and_physical_geometry_are_exact() {
        let (_, id, _) = fixture_fonts();
        let prepared = PreparedText {
            clusters: vec![cluster(0..2, &id), cluster(2..4, &id), cluster(4..6, &id)],
            bidi: crate::engine::bidi::ParagraphLevels::empty(),
        };
        assert_eq!(
            placement_cluster_indices(jlreq_core::PlacementOrigin::Cluster(2), &prepared, &(0..6)),
            2..3
        );
        assert_eq!(
            placement_cluster_indices(
                jlreq_core::PlacementOrigin::Construct(0),
                &prepared,
                &(1..5)
            ),
            0..3
        );
        assert_eq!(logical_cluster_order(&[0, 1, 2], 0), [0, 1, 2]);
        assert_eq!(logical_cluster_order(&[0, 1, 2], 1), [2, 1, 0]);

        let raw = raw(&id);
        let horizontal = place_raw_glyph(
            &raw,
            &prepared.clusters[0],
            PlacementContext {
                source_range: 0..2,
                annotation: None,
                bidi_level: 0,
                inline: InlineOffset::from_units(320),
                block: BlockOffset::from_units(640),
                transform: GlyphTransform::Identity,
                writing_mode: WritingMode::HorizontalTb,
                construct: None,
            },
        );
        assert_eq!(
            horizontal.geometry_26_6(),
            (320_i32, 832_i32, 256_i32, 0_i32, 64_i32, 128_i32)
        );
        let vertical = place_raw_glyph(
            &raw,
            &prepared.clusters[0],
            PlacementContext {
                source_range: 0..2,
                annotation: None,
                bidi_level: 0,
                inline: InlineOffset::from_units(320),
                block: BlockOffset::from_units(640),
                transform: GlyphTransform::Identity,
                writing_mode: WritingMode::VerticalRl,
                construct: None,
            },
        );
        assert_eq!(
            vertical.geometry_26_6(),
            (640_i32, 320_i32, 0_i32, 384_i32, 64_i32, 128_i32)
        );
        let tate_chu_yoko = place_raw_glyph(
            &raw,
            &prepared.clusters[0],
            PlacementContext {
                source_range: 0..2,
                annotation: None,
                bidi_level: 0,
                inline: InlineOffset::from_units(320),
                block: BlockOffset::from_units(640),
                transform: GlyphTransform::TateChuYoko,
                writing_mode: WritingMode::VerticalRl,
                construct: None,
            },
        );

        assert_eq!(
            tate_chu_yoko.geometry_26_6(),
            (640_i32, 320_i32, 256_i32, 0_i32, 64_i32, 128_i32)
        );
    }

    #[test]
    fn block_and_direction_helpers_distinguish_every_geometry_branch() {
        let horizontal = layout_options(100.0, 16.0)
            .unwrap()
            .with_line_gap(2.0)
            .unwrap();
        assert_eq!(
            adjusted_block(
                BlockOffset::from_units(10),
                3,
                BlockOffset::from_units(20),
                &horizontal
            )
            .units(),
            414_i32
        );
        let vertical = horizontal.with_writing_mode(WritingMode::VerticalRl);
        assert_eq!(
            adjusted_block(
                BlockOffset::from_units(10),
                3,
                BlockOffset::from_units(20),
                &vertical
            )
            .units(),
            -354_i32
        );

        let (_, id, _) = fixture_fonts();
        let with_vertical_advance = raw(&id);
        assert_eq!(
            direction_from_geometry(
                &with_vertical_advance,
                WritingMode::VerticalRl,
                GlyphTransform::Identity
            ),
            Direction::TopToBottom
        );
        assert_eq!(
            direction_from_geometry(
                &with_vertical_advance,
                WritingMode::VerticalRl,
                GlyphTransform::TateChuYoko
            ),
            Direction::LeftToRight
        );
        assert_eq!(
            direction_from_geometry(
                &with_vertical_advance,
                WritingMode::HorizontalTb,
                GlyphTransform::Identity
            ),
            Direction::LeftToRight
        );
        let mut without_vertical_advance = with_vertical_advance;
        without_vertical_advance.y_advance = 0_i32;
        assert_eq!(
            direction_from_geometry(
                &without_vertical_advance,
                WritingMode::VerticalRl,
                GlyphTransform::RotateClockwise
            ),
            Direction::LeftToRight
        );

        assert_eq!(advance_block(100, 30, WritingMode::HorizontalTb), 130_i32);
        assert_eq!(advance_block(100, 30, WritingMode::VerticalRl), 70_i32);
        assert!(ranges_overlap(&(0..2), &(1..3)));
        assert!(!ranges_overlap(&(0..1), &(1..2)));
        assert!(!ranges_overlap(&(1..2), &(0..1)));
    }
}
