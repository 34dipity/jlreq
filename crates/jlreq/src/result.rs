// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::ops::Range;
use std::sync::Arc;

use icu_segmenter::options::{SentenceBreakInvariantOptions, WordBreakInvariantOptions};
use icu_segmenter::{GraphemeClusterSegmenter, SentenceSegmenter, WordSegmenter};

use crate::units::{
    Fixed26_6, finite, fixed_difference, fixed_sum, partition_fixed_interval, raw_block_extent,
    raw_difference, raw_inline_extent, raw_sum, squared_distance, to_f32,
};
use crate::{
    CoordinateTransform, FontId, FontResource, LayoutError, LayoutOptions, OptionKind, Severity,
    TrimSide, WritingMode,
};

/// Physical point represented internally in deterministic 26.6 fixed point.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct Point {
    x: Fixed26_6,
    y: Fixed26_6,
}

impl Point {
    /// Validate and quantize a physical point.
    ///
    /// # Errors
    ///
    /// [`LayoutError::InvalidOption`] when `x` or `y` is not a finite 26.6 fixed-point value.
    pub fn try_new(x: f32, y: f32) -> Result<Self, LayoutError> {
        let x = finite(x, OptionKind::Point)?;
        let y = finite(y, OptionKind::Point)?;
        Ok(Self {
            x: Fixed26_6::from_f32(x),
            y: Fixed26_6::from_f32(y),
        })
    }

    pub(crate) const fn from_fixed(x: i32, y: i32) -> Self {
        Self {
            x: Fixed26_6::from_raw(x),
            y: Fixed26_6::from_raw(y),
        }
    }

    const fn from_components(x: Fixed26_6, y: Fixed26_6) -> Self {
        Self { x, y }
    }

    /// Horizontal coordinate.
    #[must_use]
    pub fn x(self) -> f32 {
        self.x.to_f32()
    }

    /// Vertical coordinate.
    #[must_use]
    pub fn y(self) -> f32 {
        self.y.to_f32()
    }

    /// Raw 26.6 horizontal coordinate.
    #[must_use]
    pub const fn x_26_6(self) -> i32 {
        self.x.raw()
    }

    /// Raw 26.6 vertical coordinate.
    #[must_use]
    pub const fn y_26_6(self) -> i32 {
        self.y.raw()
    }
}

/// Physical distance along both axes in deterministic 26.6 fixed point.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct Displacement {
    x: Fixed26_6,
    y: Fixed26_6,
}

impl Displacement {
    const fn from_fixed(x: i32, y: i32) -> Self {
        Self {
            x: Fixed26_6::from_raw(x),
            y: Fixed26_6::from_raw(y),
        }
    }

    /// Horizontal component.
    #[must_use]
    pub fn x(self) -> f32 {
        self.x.to_f32()
    }

    /// Vertical component.
    #[must_use]
    pub fn y(self) -> f32 {
        self.y.to_f32()
    }

    /// Exact horizontal component in 26.6 fixed point.
    #[must_use]
    pub const fn x_26_6(self) -> i32 {
        self.x.raw()
    }

    /// Exact vertical component in 26.6 fixed point.
    #[must_use]
    pub const fn y_26_6(self) -> i32 {
        self.y.raw()
    }
}

/// Axis-aligned physical rectangle in deterministic 26.6 fixed point.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct Rect {
    x: Fixed26_6,
    y: Fixed26_6,
    width: Fixed26_6,
    height: Fixed26_6,
}

impl Rect {
    pub(crate) const fn from_fixed(x: i32, y: i32, width: i32, height: i32) -> Self {
        Self {
            x: Fixed26_6::from_raw(x),
            y: Fixed26_6::from_raw(y),
            width: Fixed26_6::from_raw(width),
            height: Fixed26_6::from_raw(height),
        }
    }

    const fn from_components(
        x: Fixed26_6,
        y: Fixed26_6,
        width: Fixed26_6,
        height: Fixed26_6,
    ) -> Self {
        Self {
            x,
            y,
            width,
            height,
        }
    }

    pub(crate) const fn from_composed(
        origin: (jlreq_core::InlineOffset, jlreq_core::BlockOffset),
        extent: (jlreq_core::InlineExtent, jlreq_core::BlockExtent),
        writing_mode: WritingMode,
    ) -> Self {
        let (inline, block) = origin;
        let (inline_extent, block_extent) = extent;
        let block = match writing_mode {
            WritingMode::HorizontalTb => block,
            WritingMode::VerticalRl => block.retreated_by(block_extent),
        };
        FlowRect {
            inline_start: Fixed26_6::from_raw(crate::units::raw_inline_offset(inline)),
            block_start: Fixed26_6::from_raw(crate::units::raw_block_offset(block)),
            inline_extent: Fixed26_6::from_raw(raw_inline_extent(inline_extent)),
            block_extent: Fixed26_6::from_raw(raw_block_extent(block_extent)),
        }
        .physical(writing_mode)
    }

    /// Left edge.
    #[must_use]
    pub fn x(self) -> f32 {
        self.x.to_f32()
    }

    /// Top edge.
    #[must_use]
    pub fn y(self) -> f32 {
        self.y.to_f32()
    }

    /// Width.
    #[must_use]
    pub fn width(self) -> f32 {
        self.width.to_f32()
    }

    /// Height.
    #[must_use]
    pub fn height(self) -> f32 {
        self.height.to_f32()
    }

    /// Exact left edge in 26.6 fixed point.
    #[must_use]
    pub const fn x_26_6(self) -> i32 {
        self.x.raw()
    }

    /// Exact top edge in 26.6 fixed point.
    #[must_use]
    pub const fn y_26_6(self) -> i32 {
        self.y.raw()
    }

    /// Exact width in 26.6 fixed point.
    #[must_use]
    pub const fn width_26_6(self) -> i32 {
        self.width.raw()
    }

    /// Exact height in 26.6 fixed point.
    #[must_use]
    pub const fn height_26_6(self) -> i32 {
        self.height.raw()
    }

    /// Whether the point lies in this rectangle, edges included.
    ///
    /// Every rectangle this crate returns is a layout cell, and cells meet edge to edge, so a point on a shared edge belongs to both.
    /// Hit testing here resolves that by order rather than by exclusion, and a caller comparing a cursor against [`Self::contains`] gets the same answer this crate does.
    #[must_use]
    pub fn contains(self, point: Point) -> bool {
        point.x >= self.x
            && point.y >= self.y
            && point.x <= fixed_sum(self.x, self.width)
            && point.y <= fixed_sum(self.y, self.height)
    }

    /// The smallest rectangle holding both, in the same quantized units.
    ///
    /// [`TextLayout::selection_rects`] returns one rectangle per visually contiguous run, so a caller that wants a single repaint region folds them with this rather than reimplementing saturating fixed-point arithmetic.
    #[must_use]
    pub const fn union(self, other: Self) -> Self {
        let min_x = self.x.min(other.x);
        let min_y = self.y.min(other.y);
        let max_x = fixed_sum(self.x, self.width).max(fixed_sum(other.x, other.width));
        let max_y = fixed_sum(self.y, self.height).max(fixed_sum(other.y, other.height));
        Self::from_components(
            min_x,
            min_y,
            fixed_difference(max_x, min_x),
            fixed_difference(max_y, min_y),
        )
    }
}

#[cfg(test)]
impl Rect {
    /// The exact edge and size of both axes as one value, for a comparison.
    pub(crate) const fn exact(self) -> (i32, i32, i32, i32) {
        (
            self.x.raw(),
            self.y.raw(),
            self.width.raw(),
            self.height.raw(),
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct FlowRect {
    inline_start: Fixed26_6,
    block_start: Fixed26_6,
    inline_extent: Fixed26_6,
    block_extent: Fixed26_6,
}

impl FlowRect {
    const fn from_physical(rect: Rect, mode: WritingMode) -> Self {
        match mode {
            WritingMode::HorizontalTb => Self {
                inline_start: rect.x,
                block_start: rect.y,
                inline_extent: rect.width,
                block_extent: rect.height,
            },
            WritingMode::VerticalRl => Self {
                inline_start: rect.y,
                block_start: rect.x,
                inline_extent: rect.height,
                block_extent: rect.width,
            },
        }
    }

    const fn physical(self, mode: WritingMode) -> Rect {
        match mode {
            WritingMode::HorizontalTb => Rect::from_components(
                self.inline_start,
                self.block_start,
                self.inline_extent,
                self.block_extent,
            ),
            WritingMode::VerticalRl => Rect::from_components(
                self.block_start,
                self.inline_start,
                self.block_extent,
                self.inline_extent,
            ),
        }
    }

    const fn inline_end(self) -> Fixed26_6 {
        fixed_sum(self.inline_start, self.inline_extent)
    }
}

/// Annotation stream attribution for a glyph not stored in the main source string.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct AnnotationSource {
    construct: usize,
    range: Range<usize>,
}

impl AnnotationSource {
    pub(crate) const fn new(construct: usize, range: Range<usize>) -> Self {
        Self { construct, range }
    }

    /// Ordinal in the document's construct list.
    #[must_use]
    pub const fn construct(&self) -> usize {
        self.construct
    }

    /// UTF-8 byte range in the annotation string.
    #[must_use]
    pub fn range(&self) -> Range<usize> {
        self.range.clone()
    }
}

#[derive(Clone)]
pub(crate) struct LayoutFontId(FontId);

impl LayoutFontId {
    pub(crate) const fn id(&self) -> &FontId {
        &self.0
    }

    fn get(&self) -> usize {
        self.0.get()
    }
}

impl From<FontId> for LayoutFontId {
    fn from(id: FontId) -> Self {
        Self(id)
    }
}

impl PartialEq for LayoutFontId {
    fn eq(&self, other: &Self) -> bool {
        self.0.slot() == other.0.slot()
    }
}

impl Eq for LayoutFontId {}

impl std::fmt::Debug for LayoutFontId {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.fmt(formatter)
    }
}

/// One glyph in visual draw order with no renderer-specific handles.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GlyphPlacement {
    pub(crate) font_id: LayoutFontId,
    pub(crate) glyph_id: u32,
    pub(crate) source_range: Range<usize>,
    pub(crate) annotation: Option<AnnotationSource>,
    pub(crate) x: i32,
    pub(crate) y: i32,
    pub(crate) advance_x: i32,
    pub(crate) advance_y: i32,
    pub(crate) offset_x: i32,
    pub(crate) offset_y: i32,
    pub(crate) font_size: jlreq_core::BlockExtent,
    pub(crate) inline_size: jlreq_core::InlineExtent,
    pub(crate) variations: Arc<[crate::FontVariation]>,
    pub(crate) transform: CoordinateTransform,
    pub(crate) bidi_level: u8,
    pub(crate) writing_mode: WritingMode,
    pub(crate) construct: Option<usize>,
}

impl GlyphPlacement {
    /// Font resource identifier.
    #[must_use]
    pub const fn font_id(&self) -> &FontId {
        self.font_id.id()
    }

    /// OpenType glyph identifier.
    /// Zero is `.notdef`.
    #[must_use]
    pub const fn glyph_id(&self) -> u32 {
        self.glyph_id
    }

    /// Original document UTF-8 byte range responsible for this glyph.
    #[must_use]
    pub fn source_range(&self) -> Range<usize> {
        self.source_range.clone()
    }

    /// Annotation-local attribution, if this glyph came from ruby or another attachment.
    #[must_use]
    pub const fn annotation(&self) -> Option<&AnnotationSource> {
        self.annotation.as_ref()
    }

    /// Ordinal of the typed construct this glyph belongs to, when it does.
    ///
    /// Base glyphs inside a construct's range and the construct's own annotation glyphs both report the same ordinal, which indexes [`crate::Document::construct`] and matches [`AnnotationSource::construct`].
    /// Editors use this to select or highlight a whole ruby group or other structure at once.
    #[must_use]
    pub const fn construct(&self) -> Option<usize> {
        self.construct
    }

    /// Physical glyph origin: the cell's inline-start, block-end corner.
    ///
    /// In horizontal text that is the cell's left and bottom edges; in vertical text its **right** and top, because the block axis runs in −x. It is the corner, not the baseline — see [`Self::draw_origin`] — and it is the unoffset one, so a shaper offset moves `draw_origin` and not this.
    #[must_use]
    pub const fn origin(&self) -> Point {
        Point::from_fixed(self.x, self.y)
    }

    /// Physical draw origin after applying the shaper's glyph offset.
    ///
    /// **This is not the baseline.** It is [`Self::origin`] — the cell's inline-start, block-end corner — moved by the shaper's own offset for this glyph.
    /// An outline placed here sits one descent too far along the block axis, which for a typical Japanese face is about a tenth of an em:
    /// small enough to look like hinting, wrong enough to misalign every underline.
    /// The baseline is one em-relative descent back from the cell's block-end edge, and [`FontMetrics::descent`](crate::FontMetrics::descent) is negative, which is exactly the correction:
    ///
    /// ```rust,ignore
    /// let cell = glyph.cell_bounds();
    /// let descent = layout
    ///     .font(glyph.font_id())
    ///     .and_then(jlreq::FontResource::metrics)
    ///     .map_or(0.0, |metrics| metrics.descent());
    /// let baseline_y = cell.y() + cell.height() + descent * glyph.font_size();
    /// ```
    ///
    /// Apply [`Self::transform`] after positioning.
    /// `docs/design/geometry.md` states the whole coordinate system, and `examples/render_svg.rs` draws a layout using this expression so a wrong reading is visible.
    #[must_use]
    pub const fn draw_origin(&self) -> Point {
        Point::from_fixed(
            raw_sum(self.x, self.offset_x),
            raw_sum(self.y, self.offset_y),
        )
    }

    /// Shaped advance, from the origin of this glyph to the next one.
    #[must_use]
    pub const fn advance(&self) -> Displacement {
        Displacement::from_fixed(self.advance_x, self.advance_y)
    }

    /// Offset of the shaper, from [`Self::origin`] to [`Self::draw_origin`].
    #[must_use]
    pub const fn offset(&self) -> Displacement {
        Displacement::from_fixed(self.offset_x, self.offset_y)
    }

    /// Resolved font size used to shape this glyph.
    #[must_use]
    pub fn font_size(&self) -> f32 {
        to_f32(raw_block_extent(self.font_size))
    }

    /// The em **across** the inline axis, where it differs from [`Self::font_size`].
    ///
    /// One character size is two numbers, not one.
    /// JLReq §3.3.3 gives 三分ルビ a block extent of half the base em and an inline extent of a third, so a reading set at that size is condensed rather than merely small, and a single scalar cannot say it.
    /// [`ADR 0007`] made the core's size anisotropic for this reason; this is the same statement in the drawing contract.
    ///
    /// Equal to [`Self::font_size`] for every glyph whose size is square,
    /// which is all of them unless a [`RubyScale`](crate::RubyScale) or a [`GlyphScale`](crate::GlyphScale) said otherwise.
    /// A renderer sets the face at [`Self::font_size`] and scales the inline axis by this over that;
    /// where they are equal that factor is one and there is nothing to do.
    ///
    /// [`ADR 0007`]: https://github.com/34dipity/jlreq/blob/main/docs/adr/0007-two-scalars-and-the-fixed-point-unit.md
    #[must_use]
    pub fn inline_size(&self) -> f32 {
        to_f32(raw_inline_extent(self.inline_size))
    }

    /// Exact form of [`Self::font_size`].
    #[must_use]
    pub const fn font_size_26_6(&self) -> jlreq_core::BlockExtent {
        self.font_size
    }

    /// Exact form of [`Self::inline_size`].
    #[must_use]
    pub const fn inline_size_26_6(&self) -> jlreq_core::InlineExtent {
        self.inline_size
    }

    /// Effective variable-font settings used for shaping.
    ///
    /// The backing slice is shared by glyphs with the same resolved style.
    #[must_use]
    pub fn variations(&self) -> &[crate::FontVariation] {
        &self.variations
    }

    /// Local renderer transform.
    #[must_use]
    pub const fn transform(&self) -> CoordinateTransform {
        self.transform
    }

    /// The writing mode this glyph's own cell is measured in.
    ///
    /// A glyph reached through [`TextLayout::glyphs`] has no line to ask, and the block axis it advances along decides where its baseline sits and which way [`Self::cell_bounds`] extends.
    /// This is normally the layout's mode; a tate-chu-yoko run reports the mode its own short horizontal run is set in.
    #[must_use]
    pub const fn writing_mode(&self) -> WritingMode {
        self.writing_mode
    }

    /// Resolved UAX #9 embedding level.
    #[must_use]
    pub const fn bidi_level(&self) -> u8 {
        self.bidi_level
    }

    /// Physical layout-cell bounds, including advance space but not glyph ink.
    ///
    /// Rasterizer outline bounds may be smaller or may overhang this rectangle.
    #[must_use]
    pub fn cell_bounds(&self) -> Rect {
        let font_size = raw_block_extent(self.font_size);
        match (self.writing_mode, self.transform) {
            (WritingMode::VerticalRl, CoordinateTransform::TateChuYoko) => {
                let width = self.advance_x.abs().max(1);
                Rect::from_fixed(
                    raw_difference(self.x, width),
                    self.y,
                    width,
                    raw_inline_extent(self.inline_size),
                )
            },
            (WritingMode::HorizontalTb, _) => {
                let width = self.advance_x.abs().max(1);
                Rect::from_fixed(self.x, raw_difference(self.y, font_size), width, font_size)
            },
            (WritingMode::VerticalRl, _) => {
                let height = self.advance_y.abs().max(1);
                Rect::from_fixed(raw_difference(self.x, font_size), self.y, font_size, height)
            },
        }
    }
}

#[cfg(test)]
impl GlyphPlacement {
    /// The exact origin, advance, and offset as one value, for a comparison.
    pub(crate) const fn exact(&self) -> [(i32, i32); 3] {
        [
            (self.x, self.y),
            (self.advance_x, self.advance_y),
            (self.offset_x, self.offset_y),
        ]
    }
}

/// Recoverable, positioned issue accompanying a complete layout.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Diagnostic {
    pub(crate) code: &'static str,
    pub(crate) severity: Severity,
    pub(crate) range: Option<Range<usize>>,
    pub(crate) message: &'static str,
    pub(crate) jlreq: Option<&'static str>,
}

impl Diagnostic {
    pub(crate) fn from_core(value: &jlreq_core::Diagnostic, range: Option<Range<usize>>) -> Self {
        Self {
            code: value.code(),
            severity: value.severity(),
            range,
            message: value.message(),
            jlreq: value
                .jlreq()
                .and_then(jlreq_core::trace::RuleAddress::section),
        }
    }

    /// Stable machine-readable code.
    #[must_use]
    pub const fn code(&self) -> &'static str {
        self.code
    }

    /// Diagnostic severity.
    #[must_use]
    pub const fn severity(&self) -> Severity {
        self.severity
    }

    /// Responsible document byte range.
    #[must_use]
    pub fn range(&self) -> Option<Range<usize>> {
        self.range.clone()
    }

    /// Short stable English explanation.
    #[must_use]
    pub const fn message(&self) -> &'static str {
        self.message
    }

    /// The JLReq address of the rule this diagnostic reports, as the core states it for a composition's diagnostics, or `None` for a font's and a block-axis flow's, which no rule of JLReq states.
    #[must_use]
    pub const fn jlreq(&self) -> Option<&'static str> {
        self.jlreq
    }
}

/// One physical line and its glyphs in visual draw order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextLine {
    pub(crate) range: Range<usize>,
    pub(crate) trims: Vec<Trim>,
    pub(crate) origin: Point,
    pub(crate) inline_extent: jlreq_core::InlineExtent,
    pub(crate) block_extent: jlreq_core::BlockExtent,
    pub(crate) writing_mode: WritingMode,
    pub(crate) glyphs: Vec<GlyphPlacement>,
    pub(crate) glyphless_cells: Vec<GlyphlessCell>,
    pub(crate) hit_bounds: Option<Rect>,
    pub(crate) index: usize,
    pub(crate) paragraph_index: usize,
    pub(crate) first_in_paragraph: bool,
    pub(crate) last_in_paragraph: bool,
}

/// One conditional space the composer took out of an advance a caller supplied.
///
/// §3.1.2 makes commas (cl-07), full stops (cl-06), opening brackets (cl-01), closing brackets (cl-02) and middle dots (cl-05) half-width and states the amount added beside each "which makes them appear as if they were intrinsically full-width (one em)".
/// A font that reports one em for such a character has put that amount inside the advance already,
/// so composition subtracts it rather than spending a second one ([ADR 0017](https://github.com/34dipity/jlreq/blob/main/docs/adr/0017-normalized-line-geometry.md)).
///
/// The subtraction is never silent, and this is where a caller sees it.
/// A renderer that wants the cell the *caller* declared — for a selection highlight, an underline, a background fill — adds these amounts back to the glyph cell on the side each one names;
/// a caller auditing a line's arithmetic reads why a comma stepped half an em.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Trim {
    pub(crate) range: Range<usize>,
    pub(crate) amount: i32,
    pub(crate) side: TrimSide,
    pub(crate) jlreq: &'static str,
}

impl Trim {
    /// Original document bytes of the character the amount came off.
    #[must_use]
    pub fn range(&self) -> Range<usize> {
        self.range.clone()
    }

    /// How much was taken out of the advance.
    #[must_use]
    pub fn amount(&self) -> f32 {
        to_f32(self.amount)
    }

    /// Exact form of [`Self::amount`], for adding it back to a cell of the line.
    #[must_use]
    pub const fn amount_26_6(&self) -> i32 {
        self.amount
    }

    /// Which side of that character's advance the space stood on.
    #[must_use]
    pub const fn side(&self) -> TrimSide {
        self.side
    }

    /// The specification address that states the amount — §3.1.2, or the Table 1 cell.
    #[must_use]
    pub const fn jlreq(&self) -> &'static str {
        self.jlreq
    }
}

impl TextLine {
    /// Original document bytes assigned to this line.
    #[must_use]
    pub fn range(&self) -> Range<usize> {
        self.range.clone()
    }

    /// Position of this line in [`TextLayout::lines`].
    #[must_use]
    pub const fn index(&self) -> usize {
        self.index
    }

    /// Ordinal of the source paragraph this line belongs to.
    ///
    /// Paragraphs are the segments produced by the paragraph separators (`\n`, `\r\n`, U+2028, U+2029), counted from zero.
    #[must_use]
    pub const fn paragraph_index(&self) -> usize {
        self.paragraph_index
    }

    /// Whether this is its paragraph's first line — where a first-line indent renders and a drop cap would sit.
    #[must_use]
    pub const fn is_first_in_paragraph(&self) -> bool {
        self.first_in_paragraph
    }

    /// Whether this is its paragraph's final line — the line the widow policy governs.
    #[must_use]
    pub const fn is_last_in_paragraph(&self) -> bool {
        self.last_in_paragraph
    }

    /// Physical line origin.
    #[must_use]
    pub const fn origin(&self) -> Point {
        self.origin
    }

    /// Occupied inline length, excluding hanging punctuation.
    ///
    /// A line that hangs a full stop or comma past its measure — JLReq's `ぶら下げ`, selected by [`HangingPunctuation`](jlreq_core::style::HangingPunctuation) — reports the length without it, because that is the length the measure was met at.
    /// The hung glyph is still placed and still has a cell, so [`Self::bounds`] covers it and this does not.
    /// A renderer painting a line background wants the bounds; a caller checking whether the measure was met wants this.
    #[must_use]
    pub fn inline_extent(&self) -> f32 {
        to_f32(raw_inline_extent(self.inline_extent))
    }

    /// Block-axis demand.
    #[must_use]
    pub fn block_extent(&self) -> f32 {
        to_f32(raw_block_extent(self.block_extent))
    }

    /// Exact form of [`Self::inline_extent`].
    ///
    /// Compare exact values to compare two layouts, or a line with a cell of its own glyphs.
    /// The `f32` forms are for the arithmetic of a renderer.
    #[must_use]
    pub const fn inline_extent_26_6(&self) -> jlreq_core::InlineExtent {
        self.inline_extent
    }

    /// Exact form of [`Self::block_extent`].
    #[must_use]
    pub const fn block_extent_26_6(&self) -> jlreq_core::BlockExtent {
        self.block_extent
    }

    /// Glyphs in visual draw order, including automatically shaped annotations.
    #[must_use]
    pub fn glyphs(&self) -> &[GlyphPlacement] {
        &self.glyphs
    }

    /// Every conditional space this line took out of a caller's own advance, in the order the characters they came off stand on the line.
    ///
    /// Empty for a line holding none of §3.1.2's five punctuation classes, and for a line whose caller declared those characters at the width they actually occupy — a declaration and an advance that already agree leave nothing to take.
    /// See [`Trim`].
    #[must_use]
    pub fn trims(&self) -> &[Trim] {
        &self.trims
    }

    /// Writing mode used for physical conversion.
    #[must_use]
    pub const fn writing_mode(&self) -> WritingMode {
        self.writing_mode
    }

    /// Physical layout-cell bounds for the line.
    ///
    /// These are not ink bounds.
    /// They retain whitespace and include the cell bounds of ruby and other automatically positioned annotations.
    #[must_use]
    pub fn bounds(&self) -> Rect {
        let base = match self.writing_mode {
            WritingMode::HorizontalTb => Rect::from_components(
                self.origin.x,
                self.origin.y,
                Fixed26_6::from_raw(raw_inline_extent(self.inline_extent)),
                Fixed26_6::from_raw(raw_block_extent(self.block_extent)),
            ),
            WritingMode::VerticalRl => Rect::from_components(
                fixed_difference(
                    self.origin.x,
                    Fixed26_6::from_raw(raw_block_extent(self.block_extent)),
                ),
                self.origin.y,
                Fixed26_6::from_raw(raw_block_extent(self.block_extent)),
                Fixed26_6::from_raw(raw_inline_extent(self.inline_extent)),
            ),
        };
        let base = self
            .glyphless_cells
            .iter()
            .fold(base, |bounds, cell| bounds.union(cell.cell.bounds));
        self.hit_bounds.map_or(base, |bounds| base.union(bounds))
    }

    pub(crate) fn hit_bounds_for(glyphs: &[GlyphPlacement]) -> Option<Rect> {
        glyphs
            .iter()
            .map(GlyphPlacement::cell_bounds)
            .reduce(Rect::union)
    }
}

/// Which logical side of a UTF-8 position was selected.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Affinity {
    /// Position before the following cluster in logical order.
    Upstream,
    /// Position after the preceding cluster in logical order.
    Downstream,
}

impl Affinity {
    const ALL: [Self; 2] = {
        match Self::Upstream {
            Self::Upstream | Self::Downstream => {},
        }
        [Self::Upstream, Self::Downstream]
    };
}

/// Result of mapping a physical point back to source text.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct HitTest {
    byte_offset: usize,
    affinity: Affinity,
    kind: HitKind,
}

impl HitTest {
    /// UTF-8 byte boundary nearest the point.
    #[must_use]
    pub const fn byte_offset(self) -> usize {
        self.byte_offset
    }

    /// Logical edge selected at that boundary.
    #[must_use]
    pub const fn affinity(self) -> Affinity {
        self.affinity
    }

    /// Whether the point fell inside a glyph cell rather than merely nearest to it.
    #[must_use]
    pub const fn is_inside(self) -> bool {
        matches!(self.kind, HitKind::Inside)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
enum HitKind {
    Nearest,
    Inside,
}

impl HitKind {
    fn for_point(point: Point, bounds: Rect) -> Self {
        if bounds.contains(point) {
            Self::Inside
        } else {
            Self::Nearest
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Direction {
    Previous,
    Next,
}

impl Direction {
    fn accepts(self, candidate: Fixed26_6, current: Fixed26_6) -> bool {
        match self {
            Self::Previous => candidate < current,
            Self::Next => candidate > current,
        }
    }

    const fn neighbor(self, index: usize) -> Option<usize> {
        match self {
            Self::Previous => index.checked_sub(1_usize),
            Self::Next => index.checked_add(1_usize),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum VisualEdge {
    Start,
    End,
}

const BIDI_LEVEL_PARITY: u8 = 2;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct CaretStop {
    rect: Rect,
    line_index: usize,
    byte_offset: usize,
    affinity: Affinity,
}

impl CaretStop {
    const fn hit(self) -> HitTest {
        HitTest {
            byte_offset: self.byte_offset,
            affinity: self.affinity,
            kind: HitKind::Inside,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct GlyphlessCell {
    pub(crate) before_glyph: usize,
    pub(crate) cell: EditingCell,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct EditingCell {
    source_range: Range<usize>,
    bounds: Rect,
    bidi_level: u8,
    writing_mode: WritingMode,
}

impl EditingCell {
    pub(crate) const fn new(
        source_range: Range<usize>,
        bounds: Rect,
        bidi_level: u8,
        writing_mode: WritingMode,
    ) -> Self {
        Self {
            source_range,
            bounds,
            bidi_level,
            writing_mode,
        }
    }

    fn grapheme_cells(&self, source: &str) -> Option<Vec<Self>> {
        const BOUNDARY_PAIR: usize = 2;
        let text = source.get(self.source_range.clone())?;
        let mut segments = GraphemeClusterSegmenter::new().segment_str(text);
        let first = segments.next()?;
        let second = segments.next()?;
        let third = segments.next()?;
        let boundaries = [first, second, third]
            .into_iter()
            .chain(segments)
            .collect::<Vec<_>>();
        let mut ranges = boundaries
            .windows(BOUNDARY_PAIR)
            .filter_map(|pair| match pair {
                [start, end] => Some((start, end)),
                _ => None,
            })
            .map(|(start, end)| {
                Some(
                    self.source_range.start.checked_add(*start)?
                        ..self.source_range.start.checked_add(*end)?,
                )
            })
            .collect::<Option<Vec<_>>>()?;
        if self.bidi_level % BIDI_LEVEL_PARITY == 1_u8 {
            ranges.reverse();
        }
        let count = ranges.len();
        ranges
            .into_iter()
            .enumerate()
            .map(|(ordinal, source_range)| {
                Some(Self {
                    source_range,
                    bounds: self.partition_bounds(ordinal, count)?,
                    bidi_level: self.bidi_level,
                    writing_mode: self.writing_mode,
                })
            })
            .collect()
    }

    fn partition_bounds(&self, ordinal: usize, count: usize) -> Option<Rect> {
        let flow = FlowRect::from_physical(self.bounds, self.writing_mode);
        let (inline_start, inline_extent) =
            partition_fixed_interval(flow.inline_start, flow.inline_extent, ordinal, count)?;
        Some(
            FlowRect {
                inline_start,
                inline_extent,
                ..flow
            }
            .physical(self.writing_mode),
        )
    }
}

/// Complete renderer-independent layout that owns every font resource it references.
///
/// Editing geometry divides multi-grapheme shaping clusters into equal inline cells.
/// Carets, hit testing, and selections therefore retain the positions inside a ligature.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextLayout {
    pub(crate) tables: Vec<crate::TableFragment>,
    pub(crate) footnotes: Vec<crate::NoteFragment>,
    pub(crate) sidenotes: Vec<crate::NoteFragment>,
    pub(crate) parallel_notes: Vec<crate::NoteFragment>,
    pub(crate) endnotes: Vec<crate::NoteFragment>,
    pub(crate) source_order: Vec<usize>,
    pub(crate) illustrations: Vec<crate::PlacedIllustration>,
    pub(crate) blocks: Vec<crate::DocumentBlock>,
    pub(crate) pages: Vec<crate::Page>,
    pub(crate) source: String,
    pub(crate) lines: Vec<TextLine>,
    pub(crate) fonts: Vec<FontResource>,
    pub(crate) diagnostics: Vec<Diagnostic>,
    pub(crate) writing_mode: WritingMode,
    pub(crate) options: LayoutOptions,
}

mod page_geometry;

impl TextLayout {
    /// Table fragments in page and column order.
    #[must_use]
    pub fn tables(&self) -> &[crate::TableFragment] {
        &self.tables
    }

    /// Parallel note fragments in page and reference order.
    #[must_use]
    pub fn parallel_notes(&self) -> &[crate::NoteFragment] {
        &self.parallel_notes
    }

    /// Endnote fragments in page and column order.
    #[must_use]
    pub fn endnotes(&self) -> &[crate::NoteFragment] {
        &self.endnotes
    }

    /// Vertical sidenotes in page and column order.
    #[must_use]
    pub fn sidenotes(&self) -> &[crate::NoteFragment] {
        &self.sidenotes
    }

    /// Footnote fragments in page and column order.
    #[must_use]
    pub fn footnotes(&self) -> &[crate::NoteFragment] {
        &self.footnotes
    }

    /// Visit each placed line in the order of its bytes in the original document.
    /// The line index still refers to [`Self::lines`].
    pub fn lines_in_source_order(&self) -> impl Iterator<Item = &TextLine> {
        (0..self.lines.len()).filter_map(|i| {
            let index = self.source_order.get(i).copied().unwrap_or(i);
            self.lines.get(index)
        })
    }

    /// Physical illustration rectangles in order of reference.
    #[must_use]
    pub fn illustrations(&self) -> &[crate::PlacedIllustration] {
        &self.illustrations
    }

    /// Named paragraphs in source order.
    #[must_use]
    pub fn blocks(&self) -> &[crate::DocumentBlock] {
        &self.blocks
    }

    /// The named paragraph containing the line at the given logical index.
    #[must_use]
    pub fn block_for_line(&self, index: usize) -> Option<&crate::DocumentBlock> {
        let line = self.lines.get(index)?;
        let at = self
            .blocks
            .partition_point(|block| block.range.end <= line.range.start);
        self.blocks.get(at).filter(|block| {
            block.range.start <= line.range.start && line.range.end <= block.range.end
        })
    }

    /// Pages in reading order, or an empty slice for continuous text.
    #[must_use]
    pub fn pages(&self) -> &[crate::Page] {
        &self.pages
    }

    /// Original unnormalized UTF-8 text.
    #[must_use]
    pub fn source(&self) -> &str {
        &self.source
    }

    /// Writing mode the layout was produced in.
    ///
    /// Available even for an empty layout, which has no lines to ask.
    #[must_use]
    pub const fn writing_mode(&self) -> WritingMode {
        self.writing_mode
    }

    /// The exact options the layout was produced with.
    ///
    /// Editors can clone this value to lay the same content out again after an edit without retaining their own copy.
    #[must_use]
    pub const fn options(&self) -> &LayoutOptions {
        &self.options
    }

    /// Lines in paragraph order.
    #[must_use]
    pub fn lines(&self) -> &[TextLine] {
        &self.lines
    }

    /// Font resources sufficient to draw every returned glyph.
    #[must_use]
    pub fn fonts(&self) -> &[FontResource] {
        &self.fonts
    }

    /// Look up the exact retained font registration.
    #[must_use]
    pub fn font(&self, id: &FontId) -> Option<&FontResource> {
        match self
            .fonts
            .binary_search_by_key(&id.get(), |font| font.id.get())
        {
            Ok(index) => self.fonts.get(index).filter(|font| font.id == *id),
            Err(_) => None,
        }
    }

    /// Union of all physical line-cell bounds, or `None` for an empty layout.
    ///
    /// This is a layout-cell boundary rather than an ink boundary: whitespace and annotation cells are included.
    #[must_use]
    pub fn bounds(&self) -> Option<Rect> {
        self.lines.iter().map(TextLine::bounds).reduce(Rect::union)
    }

    /// Recoverable issues in source order.
    #[must_use]
    pub fn diagnostics(&self) -> &[Diagnostic] {
        &self.diagnostics
    }

    /// Iterate every glyph in global visual draw order.
    pub fn glyphs(&self) -> impl Iterator<Item = &GlyphPlacement> {
        self.lines.iter().flat_map(|line| line.glyphs.iter())
    }

    /// Index of the line holding the caret position `offset`, when one holds it.
    ///
    /// Every offset a caret can occupy is addressable: an offset inside a line belongs to it, an offset ending a line belongs to that line unless the next line starts there (a wrap, where the following line owns the position), and an empty line — a blank paragraph — holds its own start.
    /// A layout without lines or an offset past the end of the text returns `None`.
    #[must_use]
    pub fn line_index_at(&self, offset: usize) -> Option<usize> {
        if offset > self.source.len() {
            return None;
        }
        if !self.source_order.is_empty() {
            let at = self.source_order.partition_point(|&i| {
                self.lines
                    .get(i)
                    .is_some_and(|line| line.range.start <= offset)
            });
            return self.source_order.get(at.checked_sub(1)?).copied();
        }
        self.lines
            .partition_point(|line| line.range.start <= offset)
            .checked_sub(1)
    }

    /// The grapheme-cluster boundary strictly after `offset`, when one exists.
    ///
    /// This is the position an editor's forward arrow or delete works on;
    /// stepping bytes or chars instead can land inside a combining sequence or emoji.
    /// Mid-cluster offsets snap forward to the cluster's end.
    #[must_use]
    pub fn next_grapheme_boundary(&self, offset: usize) -> Option<usize> {
        GraphemeClusterSegmenter::new()
            .segment_str(&self.source)
            .find(|boundary| *boundary > offset)
    }

    /// The grapheme-cluster boundary strictly before `offset`, when one exists.
    #[must_use]
    pub fn prev_grapheme_boundary(&self, offset: usize) -> Option<usize> {
        GraphemeClusterSegmenter::new()
            .segment_str(&self.source)
            .take_while(|boundary| *boundary < offset)
            .last()
    }

    /// The UAX #29 word segment containing `offset`, when one exists.
    ///
    /// Segmentation uses the dictionary-backed automatic segmenter, so double-click selection works for Japanese text without spaces.
    /// The enclosing segment is returned even over whitespace or punctuation;
    /// inspect the source slice to distinguish.
    /// `offset` past the end returns `None`.
    #[must_use]
    pub fn word_range_at(&self, offset: usize) -> Option<Range<usize>> {
        Self::segment_range_at(
            offset,
            WordSegmenter::new_auto(WordBreakInvariantOptions::default()).segment_str(&self.source),
        )
    }

    /// The UAX #29 sentence segment containing `offset`, when one exists.
    #[must_use]
    pub fn sentence_range_at(&self, offset: usize) -> Option<Range<usize>> {
        Self::segment_range_at(
            offset,
            SentenceSegmenter::new(SentenceBreakInvariantOptions::default())
                .segment_str(&self.source),
        )
    }

    fn segment_range_at(
        offset: usize,
        boundaries: impl Iterator<Item = usize>,
    ) -> Option<Range<usize>> {
        let mut start = 0;
        for boundary in boundaries {
            if boundary > offset {
                return Some(start..boundary);
            }
            start = boundary;
        }
        None
    }

    /// The caret one visual position toward the line's inline end.
    ///
    /// "Visual" means the reading surface: in bidi text this can jump logically, and at a line's end it continues onto the following line.
    /// The starting position must be a valid caret on this layout.
    #[must_use]
    pub fn next_visual_caret(&self, offset: usize, affinity: Affinity) -> Option<HitTest> {
        self.step_visual_caret(offset, affinity, Direction::Next)
    }

    /// The caret one visual position toward the line's inline start.
    #[must_use]
    pub fn prev_visual_caret(&self, offset: usize, affinity: Affinity) -> Option<HitTest> {
        self.step_visual_caret(offset, affinity, Direction::Previous)
    }

    fn step_visual_caret(
        &self,
        offset: usize,
        affinity: Affinity,
        direction: Direction,
    ) -> Option<HitTest> {
        let current = self.caret_stop(offset, affinity)?;
        let current_inline = self.rect_inline_start(current.rect);
        let same_line = self
            .caret_candidates(current.line_index)
            .into_iter()
            .filter(|candidate| {
                direction.accepts(self.rect_inline_start(candidate.rect), current_inline)
            })
            .min_by_key(|candidate| {
                let inline = self.rect_inline_start(candidate.rect);
                let distance = inline.abs_diff(current_inline);
                (
                    distance,
                    candidate.byte_offset,
                    matches!(candidate.affinity, Affinity::Downstream),
                )
            });
        if let Some(next) = same_line {
            return Some(next.hit());
        }
        let neighbor = direction.neighbor(current.line_index)?;
        let candidates = self.caret_candidates(neighbor).into_iter();
        let extreme = match direction {
            Direction::Next => candidates.min_by_key(|candidate| {
                (
                    self.rect_inline_start(candidate.rect),
                    candidate.byte_offset,
                )
            }),
            Direction::Previous => candidates.max_by_key(|candidate| {
                (
                    self.rect_inline_start(candidate.rect),
                    std::cmp::Reverse(candidate.byte_offset),
                )
            }),
        };
        extreme.map(CaretStop::hit)
    }

    /// The caret at the same inline position on the previous line.
    ///
    /// Lines are in reading order, so in horizontal writing this is the line above and in vertical writing the column to the right.
    /// The first line returns `None`.
    #[must_use]
    pub fn caret_previous_line(&self, offset: usize, affinity: Affinity) -> Option<HitTest> {
        self.caret_on_neighbor_line(offset, affinity, Direction::Previous)
    }

    /// The caret at the same inline position on the following line.
    #[must_use]
    pub fn caret_next_line(&self, offset: usize, affinity: Affinity) -> Option<HitTest> {
        self.caret_on_neighbor_line(offset, affinity, Direction::Next)
    }

    /// Opening page and subsequent pairs in reading order.
    pub fn spreads(&self) -> impl Iterator<Item = crate::Spread<'_>> {
        self.pages
            .chunk_by(|a, b| a.spread_index() == b.spread_index())
            .enumerate()
            .map(|(index, pages)| crate::Spread { index, pages })
    }

    /// The page on which the requested side of the caret appears.
    #[must_use]
    pub fn caret_page(&self, byte_offset: usize, affinity: Affinity) -> Option<usize> {
        let stop = self.caret_stop(byte_offset, affinity)?;
        self.page_for_line(stop.line_index).map(crate::Page::number)
    }

    fn page_lines(&self, number: usize) -> Option<&[TextLine]> {
        let page = self.pages.get(number.checked_sub(1)?)?;
        self.lines.get(page.lines())
    }

    /// Exact selected runs on one page, in physical coordinates.
    #[must_use]
    pub fn selection_rects_on_page(&self, number: usize, range: Range<usize>) -> Vec<Rect> {
        self.selected_runs(range, self.page_lines(number).unwrap_or_default())
    }

    /// One filled rectangle per selected line on one page.
    #[must_use]
    pub fn selection_rects_filled_on_page(&self, number: usize, range: Range<usize>) -> Vec<Rect> {
        self.filled_runs(range, self.page_lines(number).unwrap_or_default())
    }

    /// Find a page by the zero-based index of a document line.
    /// Continuous text has no page number.
    #[must_use]
    pub fn page_for_line(&self, index: usize) -> Option<&crate::Page> {
        let at = self.pages.partition_point(|page| page.lines().end <= index);
        self.pages.get(at).filter(|p| p.lines().contains(&index))
    }

    pub(crate) fn column_for_line(&self, index: usize) -> Option<&crate::PageColumn> {
        let columns = self.page_for_line(index)?.columns();
        let at = columns.partition_point(|column| column.lines().end <= index);
        columns.get(at).filter(|c| c.lines().contains(&index))
    }

    fn column_start(&self, index: usize) -> Option<i32> {
        let col = self.column_for_line(index)?.index();
        let (x, y) = self
            .options
            .page_format?
            .grid
            .line_origin(self.writing_mode, col, 0)?
            .coordinates();
        Some(match self.writing_mode {
            WritingMode::HorizontalTb => x,
            WritingMode::VerticalRl => y,
        })
    }

    fn neighbor_inline(&self, from: CaretStop, to: usize) -> Option<Fixed26_6> {
        let inline = self.rect_inline_start(from.rect);
        if self.pages.is_empty() {
            return Some(inline);
        }
        let start = self.column_start(from.line_index)?;
        let end = self.column_start(to)?;
        let shift = i64::from(end).checked_sub(i64::from(start))?;
        let value = i64::from(inline.raw()).checked_add(shift)?;
        let Ok(shifted) = i32::try_from(value) else {
            return None;
        };
        Some(Fixed26_6::from_raw(shifted))
    }

    fn caret_on_neighbor_line(
        &self,
        offset: usize,
        affinity: Affinity,
        direction: Direction,
    ) -> Option<HitTest> {
        let current = self.caret_stop(offset, affinity)?;
        let target = direction.neighbor(current.line_index)?;
        let line = self.lines.get(target)?;
        let bounds = line.bounds();
        let inline = self.neighbor_inline(current, target)?;
        let point = match self.writing_mode {
            WritingMode::HorizontalTb => {
                Point::from_components(inline, fixed_sum(bounds.y, bounds.height.half()))
            },
            WritingMode::VerticalRl => {
                Point::from_components(fixed_sum(bounds.x, bounds.width.half()), inline)
            },
        };
        Some(if self.pages.is_empty() {
            self.hit_test(point)
        } else {
            self.hit_in(point, std::slice::from_ref(line))
        })
    }

    const fn rect_inline_start(&self, rect: Rect) -> Fixed26_6 {
        FlowRect::from_physical(rect, self.writing_mode).inline_start
    }

    fn caret_candidates(&self, line_index: usize) -> Vec<CaretStop> {
        let Some(line) = self.lines.get(line_index) else {
            return Vec::new();
        };
        let mut offsets = self
            .editing_cells(line)
            .into_iter()
            .flat_map(|glyph| [glyph.source_range.start, glyph.source_range.end])
            .chain([line.range.start, line.range.end])
            .collect::<Vec<_>>();
        offsets.sort_unstable();
        offsets.dedup();
        offsets
            .into_iter()
            .flat_map(|candidate_offset| {
                Affinity::ALL
                    .into_iter()
                    .filter_map(move |candidate_affinity| {
                        self.caret_stop(candidate_offset, candidate_affinity)
                    })
            })
            .filter(|candidate| candidate.line_index == line_index)
            .collect()
    }

    fn editing_cells(&self, line: &TextLine) -> Vec<EditingCell> {
        let mut clusters: Vec<EditingCell> = Vec::new();
        let mut glyphless = line.glyphless_cells.iter().peekable();
        for (ordinal, glyph) in line.glyphs.iter().enumerate() {
            while let Some(cell) = glyphless.next_if(|cell| cell.before_glyph <= ordinal) {
                clusters.push(cell.cell.clone());
            }
            if glyph.annotation.is_some() {
                continue;
            }
            if let Some(previous) = clusters.last_mut().filter(|previous| {
                previous.source_range == glyph.source_range
                    && previous.bidi_level == glyph.bidi_level
                    && previous.writing_mode == glyph.writing_mode
            }) {
                previous.bounds = previous.bounds.union(glyph.cell_bounds());
            } else {
                clusters.push(EditingCell {
                    source_range: glyph.source_range.clone(),
                    bounds: glyph.cell_bounds(),
                    bidi_level: glyph.bidi_level,
                    writing_mode: glyph.writing_mode,
                });
            }
        }
        clusters.extend(glyphless.map(|cell| cell.cell.clone()));
        let mut cells = Vec::with_capacity(clusters.len());
        for cluster in clusters {
            if let Some(parts) = cluster.grapheme_cells(&self.source) {
                cells.extend(parts);
            } else {
                cells.push(cluster);
            }
        }
        cells
    }

    /// Selection rectangles with each line filled to its layout edge.
    ///
    /// [`selection_rects`](Self::selection_rects) returns exact glyph-cell unions; this variant returns what editors usually paint instead — one rectangle per touched line, extended to the line's trailing layout edge whenever the selection continues past that line, and to its leading edge whenever the selection began earlier.
    /// A bidi selection yields each line's bounding box rather than split runs.
    /// A selected empty paragraph contributes a zero-inline-extent rectangle at its caret origin.
    /// The document-end caret is excluded by the selection's half-open range.
    /// The same validity rules apply: an empty or misaligned range yields no rectangles.
    #[must_use]
    pub fn selection_rects_filled(&self, range: Range<usize>) -> Vec<Rect> {
        self.filled_runs(range, &self.lines)
    }

    fn filled_runs(&self, range: Range<usize>, lines: &[TextLine]) -> Vec<Rect> {
        if !is_valid_selection_range(&self.source, &range) {
            return Vec::new();
        }
        let mut result = Vec::new();
        for line in lines {
            let clamped = range.start.max(line.range.start)..range.end.min(line.range.end);
            let pieces = self.selection_rects(clamped);
            let mut piece_iter = pieces.iter().copied();
            let first = piece_iter.next().or_else(|| {
                (line.range.is_empty() && range.contains(&line.range.start)).then(|| line.bounds())
            });
            let Some(first) = first else {
                continue;
            };
            let merged =
                FlowRect::from_physical(piece_iter.fold(first, Rect::union), self.writing_mode);
            let bounds = FlowRect::from_physical(line.bounds(), self.writing_mode);
            let mut lead = merged.inline_start;
            let mut trail = merged.inline_end();
            if range.start < line.range.start {
                lead = lead.min(bounds.inline_start);
            }
            if range.end > line.range.end {
                trail = trail.max(bounds.inline_end());
            }
            result.push(
                FlowRect {
                    inline_start: lead,
                    inline_extent: fixed_difference(trail, lead),
                    ..merged
                }
                .physical(self.writing_mode),
            );
        }
        result
    }

    /// Map a physical point to the nearest logical UTF-8 boundary.
    #[must_use]
    pub fn hit_test(&self, point: Point) -> HitTest {
        self.hit_in(point, &self.lines)
    }

    /// Find the nearest character on one page using page coordinates.
    /// The first page has number one.
    /// An absent page or a page with no text has no hit.
    #[must_use]
    pub fn hit_test_on_page(&self, number: usize, point: Point) -> Option<HitTest> {
        let lines = self.page_lines(number)?;
        (!lines.is_empty()).then(|| self.hit_in(point, lines))
    }

    fn hit_in(&self, point: Point, lines: &[TextLine]) -> HitTest {
        let line = nearest_rect_index(point, lines.iter().map(TextLine::bounds))
            .and_then(|index| lines.get(index));
        let Some(line) = line else {
            return HitTest {
                byte_offset: 0,
                affinity: Affinity::Downstream,
                kind: HitKind::Nearest,
            };
        };

        let mut best: Option<(EditingCell, i64, HitKind)> = None;
        for glyph in self.editing_cells(line) {
            let bounds = glyph.bounds;
            let kind = HitKind::for_point(point, bounds);
            let distance = rect_distance(point, bounds);
            if best.as_ref().is_none_or(|(_, old_distance, old_kind)| {
                better_hit(kind, distance, *old_kind, *old_distance)
            }) {
                best = Some((glyph, distance, kind));
            }
        }
        let Some((glyph, _, kind)) = best else {
            return HitTest {
                byte_offset: line.range.start,
                affinity: Affinity::Downstream,
                kind: HitKind::for_point(point, line.bounds()),
            };
        };
        let bounds = glyph.bounds;
        let after_visual_midpoint = is_after_visual_midpoint(point, bounds, glyph.writing_mode);
        let logical_after = is_logically_after(after_visual_midpoint, glyph.bidi_level);
        HitTest {
            byte_offset: if logical_after {
                glyph.source_range.end
            } else {
                glyph.source_range.start
            },
            affinity: if logical_after {
                Affinity::Downstream
            } else {
                Affinity::Upstream
            },
            kind,
        }
    }

    /// Convenience wrapper around [`Self::hit_test`].
    ///
    /// # Errors
    ///
    /// [`LayoutError::InvalidOption`] when `x` or `y` is not a finite 26.6 fixed-point value.
    pub fn hit_test_xy(&self, x: f32, y: f32) -> Result<HitTest, LayoutError> {
        Ok(self.hit_test(Point::try_new(x, y)?))
    }

    /// Return a one-subpixel caret for one logical side of a UTF-8 boundary.
    ///
    /// Affinity disambiguates wrapping, paragraph breaks, and bidirectional boundaries.
    /// Passing back both fields of [`HitTest`] reproduces the same visual edge.
    #[must_use]
    pub fn caret_rect(&self, byte_offset: usize, affinity: Affinity) -> Option<Rect> {
        self.caret_stop(byte_offset, affinity).map(|stop| stop.rect)
    }

    fn caret_stop(&self, byte_offset: usize, affinity: Affinity) -> Option<CaretStop> {
        if !is_valid_caret_offset(&self.source, byte_offset) {
            return None;
        }
        for (line_index, line) in self.lines.iter().enumerate() {
            let mut candidates =
                self.editing_cells(line)
                    .into_iter()
                    .filter(|glyph| match affinity {
                        Affinity::Upstream => glyph.source_range.start == byte_offset,
                        Affinity::Downstream => glyph.source_range.end == byte_offset,
                    });
            if let Some(first) = candidates.next() {
                let bounds =
                    candidates.fold(first.bounds, |bounds, glyph| bounds.union(glyph.bounds));
                return Some(CaretStop {
                    rect: caret_for_bounds(
                        bounds,
                        visual_edge(affinity, first.bidi_level),
                        first.writing_mode,
                    ),
                    line_index,
                    byte_offset,
                    affinity,
                });
            }
        }
        self.unnamed_caret_stop(byte_offset, affinity)
    }

    fn unnamed_caret_stop(&self, byte_offset: usize, affinity: Affinity) -> Option<CaretStop> {
        let named = self
            .lines
            .iter()
            .flat_map(|line| line.glyphs.iter())
            .filter(|glyph| glyph.annotation.is_none())
            .any(|glyph| {
                glyph.source_range.start == byte_offset || glyph.source_range.end == byte_offset
            });
        if named {
            return None;
        }
        let line_index = self.line_index_at(byte_offset)?;
        let line = self.lines.get(line_index)?;
        if let Some(cell) = line
            .glyphless_cells
            .iter()
            .map(|held| &held.cell)
            .find(|cell| {
                cell.source_range.start == byte_offset || cell.source_range.end == byte_offset
            })
        {
            let edge = if cell.source_range.start == byte_offset {
                Affinity::Upstream
            } else {
                Affinity::Downstream
            };
            return Some(CaretStop {
                rect: caret_for_bounds(
                    cell.bounds,
                    visual_edge(edge, cell.bidi_level),
                    cell.writing_mode,
                ),
                line_index,
                byte_offset,
                affinity,
            });
        }
        if byte_offset > line.range.end
            && !self
                .source
                .get(line.range.end..byte_offset)
                .is_some_and(|gap| {
                    gap.chars()
                        .all(|character| matches!(character, '\n' | '\r' | '\u{2028}' | '\u{2029}'))
                })
        {
            return None;
        }
        let preceding = line
            .glyphs
            .iter()
            .filter(|glyph| glyph.annotation.is_none())
            .filter(|glyph| glyph.source_range.end.cmp(&byte_offset) == std::cmp::Ordering::Less)
            .max_by_key(|glyph| glyph.source_range.end);
        let rect = preceding.map_or_else(
            || empty_line_caret(line),
            |glyph| {
                caret_for_bounds(
                    glyph.cell_bounds(),
                    visual_edge(Affinity::Downstream, glyph.bidi_level),
                    glyph.writing_mode,
                )
            },
        );
        Some(CaretStop {
            rect,
            line_index,
            byte_offset,
            affinity,
        })
    }

    /// Return one rectangle per visually contiguous selected run on each line.
    #[must_use]
    pub fn selection_rects(&self, range: Range<usize>) -> Vec<Rect> {
        self.selected_runs(range, &self.lines)
    }

    fn selected_runs(&self, range: Range<usize>, lines: &[TextLine]) -> Vec<Rect> {
        if !is_valid_selection_range(&self.source, &range) {
            return Vec::new();
        }
        let mut result = Vec::new();
        for line in lines {
            let mut current = None;
            for glyph in self.editing_cells(line) {
                if ranges_overlap(&glyph.source_range, &range) {
                    let bounds = glyph.bounds;
                    current = Some(current.map_or(bounds, |rect: Rect| rect.union(bounds)));
                } else if let Some(bounds) = current.take() {
                    result.push(bounds);
                }
            }
            if let Some(bounds) = current {
                result.push(bounds);
            }
        }
        result
    }
}

fn axis_distance(value: Fixed26_6, start: Fixed26_6, extent: Fixed26_6) -> i64 {
    let end = fixed_sum(start, extent);
    let before = fixed_difference(start, value).max(Fixed26_6::ZERO);
    let after = fixed_difference(value, end).max(Fixed26_6::ZERO);
    i64::from(before.max(after).raw())
}

fn rect_distance(point: Point, bounds: Rect) -> i64 {
    let dx = axis_distance(point.x, bounds.x, bounds.width);
    let dy = axis_distance(point.y, bounds.y, bounds.height);
    squared_distance(dx, dy)
}

fn nearest_rect_index(point: Point, bounds: impl IntoIterator<Item = Rect>) -> Option<usize> {
    let mut nearest = None;
    for (index, candidate) in bounds.into_iter().enumerate() {
        let distance = rect_distance(point, candidate);
        if nearest.is_none_or(|(_, kept)| distance < kept) {
            nearest = Some((index, distance));
        }
    }
    nearest.map(|(index, _)| index)
}

fn better_hit(kind: HitKind, distance: i64, old_kind: HitKind, old_distance: i64) -> bool {
    kind > old_kind || (kind == old_kind && distance < old_distance)
}

fn is_after_visual_midpoint(point: Point, bounds: Rect, mode: WritingMode) -> bool {
    match mode {
        WritingMode::HorizontalTb => point.x >= fixed_sum(bounds.x, bounds.width.half()),
        WritingMode::VerticalRl => point.y >= fixed_sum(bounds.y, bounds.height.half()),
    }
}

const fn is_logically_after(after_visual_midpoint: bool, bidi_level: u8) -> bool {
    after_visual_midpoint ^ (bidi_level % BIDI_LEVEL_PARITY == 1)
}

const fn is_valid_caret_offset(source: &str, offset: usize) -> bool {
    offset <= source.len() && source.is_char_boundary(offset)
}

const fn visual_edge(affinity: Affinity, bidi_level: u8) -> VisualEdge {
    match (affinity, bidi_level % BIDI_LEVEL_PARITY) {
        (Affinity::Upstream, 1) | (Affinity::Downstream, 0) => VisualEdge::End,
        _ => VisualEdge::Start,
    }
}

const fn caret_for_bounds(bounds: Rect, edge: VisualEdge, mode: WritingMode) -> Rect {
    let flow = FlowRect::from_physical(bounds, mode);
    FlowRect {
        inline_start: match edge {
            VisualEdge::Start => flow.inline_start,
            VisualEdge::End => flow.inline_end(),
        },
        inline_extent: Fixed26_6::ONE,
        ..flow
    }
    .physical(mode)
}

fn empty_line_caret(line: &TextLine) -> Rect {
    let bounds = line.bounds();
    match line.writing_mode {
        WritingMode::HorizontalTb => {
            Rect::from_components(line.origin.x, bounds.y, Fixed26_6::ONE, bounds.height)
        },
        WritingMode::VerticalRl => {
            Rect::from_components(bounds.x, line.origin.y, bounds.width, Fixed26_6::ONE)
        },
    }
}

const fn is_valid_selection_range(source: &str, range: &Range<usize>) -> bool {
    if range.start >= range.end {
        return false;
    }
    source.is_char_boundary(range.start) && source.is_char_boundary(range.end)
}

const fn ranges_overlap(left: &Range<usize>, right: &Range<usize>) -> bool {
    left.start < right.end && right.start < left.end
}

/// The three result types a person prints while investigating a layout.
///
/// The README used to hand-assemble these strings, which is the usual sign a type owes its caller a readable default.
/// `Debug` is not that default: it is not a stable format, and it prints every field at equal weight, so the one that matters is buried.
///
/// Coordinates print in caller units, since that is what the caller supplied and what a renderer consumes; the 26.6 accessors remain for anyone who needs the exact integers.
impl std::fmt::Display for Diagnostic {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let severity = match self.severity {
            Severity::Info => "info",
            Severity::Warning => "warning",
            Severity::Error => "error",
        };
        write!(formatter, "{severity}: {message}", message = self.message)?;
        if let Some(range) = self.range.as_ref() {
            write!(formatter, " at bytes {}..{}", range.start, range.end)?;
        }
        write!(formatter, " ({code}", code = self.code)?;
        if let Some(jlreq) = self.jlreq {
            write!(formatter, ", JLReq {jlreq}")?;
        }
        formatter.write_str(")")
    }
}

impl std::fmt::Display for TextLine {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let mode = match self.writing_mode {
            WritingMode::HorizontalTb => "horizontal-tb",
            WritingMode::VerticalRl => "vertical-rl",
        };
        write!(
            formatter,
            "line {index} of paragraph {paragraph} bytes {start}..{end} \
             at ({x}, {y}) {inline}x{block} {mode} {glyphs} glyph(s)",
            index = self.index,
            paragraph = self.paragraph_index,
            start = self.range.start,
            end = self.range.end,
            x = self.origin.x(),
            y = self.origin.y(),
            inline = to_f32(raw_inline_extent(self.inline_extent)),
            block = to_f32(raw_block_extent(self.block_extent)),
            glyphs = self.glyphs.len(),
        )
    }
}

impl std::fmt::Display for GlyphPlacement {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let origin = self.draw_origin();
        write!(
            formatter,
            "glyph {glyph} from face {face} for bytes {start}..{end} \
             at ({x}, {y}) advance ({ax}, {ay}) size {size}",
            glyph = self.glyph_id,
            face = self.font_id.get(),
            start = self.source_range.start,
            end = self.source_range.end,
            x = origin.x(),
            y = origin.y(),
            ax = to_f32(self.advance_x),
            ay = to_f32(self.advance_y),
            size = to_f32(raw_block_extent(self.font_size)),
        )?;

        if raw_inline_extent(self.inline_size) != raw_block_extent(self.font_size) {
            write!(
                formatter,
                " condensed to {}",
                to_f32(raw_inline_extent(self.inline_size))
            )?;
        }
        if self.transform != CoordinateTransform::Identity {
            let transform = match self.transform {
                CoordinateTransform::Identity => "identity",
                CoordinateTransform::RotateClockwise => "rotate-clockwise",
                CoordinateTransform::TateChuYoko => "tate-chu-yoko",
            };
            write!(formatter, " {transform}")?;
        }
        if let Some(annotation) = self.annotation.as_ref() {
            write!(
                formatter,
                " annotating construct {}",
                annotation.construct()
            )?;
        }
        Ok(())
    }
}

#[cfg(kani)]
mod kani_laws;

#[cfg(test)]
mod tests {
    use std::fmt::Write as _;
    use std::ops::Range;
    use std::sync::Arc;

    use super::{
        Affinity, AnnotationSource, Diagnostic, Fixed26_6, FlowRect, FontId, GlyphPlacement,
        HitKind, HitTest, LayoutOptions, Point, Rect, TextLayout, TextLine, VisualEdge,
        WritingMode, axis_distance, better_hit, caret_for_bounds, empty_line_caret, fixed_sum,
        is_after_visual_midpoint, is_logically_after, is_valid_caret_offset,
        is_valid_selection_range, ranges_overlap, rect_distance, visual_edge,
    };
    use crate::{CoordinateTransform, Severity};

    struct RefusingAfter {
        accepted: usize,
    }

    impl std::fmt::Write for RefusingAfter {
        fn write_str(&mut self, _: &str) -> std::fmt::Result {
            if self.accepted == 0_usize {
                return Err(std::fmt::Error);
            }
            self.accepted = self.accepted.checked_sub(1_usize).ok_or(std::fmt::Error)?;
            Ok(())
        }
    }

    fn every_display_error_is_propagated(value: &impl std::fmt::Display) {
        let mut completed = false;
        for accepted in 0_usize..64_usize {
            let mut writer = RefusingAfter { accepted };
            if write!(&mut writer, "{value}").is_ok() {
                completed = true;
                break;
            }
        }
        assert!(completed);
    }

    fn test_options() -> LayoutOptions {
        crate::lengths::layout_options(100.0, 10.0).unwrap()
    }

    fn assert_float(actual: f32, expected: f32) {
        assert_eq!(actual.to_bits(), expected.to_bits());
    }

    const fn inline(units: i32) -> jlreq_core::InlineExtent {
        jlreq_core::InlineExtent::from_units(units)
    }

    const fn block(units: i32) -> jlreq_core::BlockExtent {
        jlreq_core::BlockExtent::from_units(units)
    }

    fn font_id() -> FontId {
        let mut fonts = crate::FontLibrary::new();
        fonts
            .register_font(Arc::<[u8]>::from(font_test_data::NOTO_SANS_JP_CFF))
            .unwrap()
    }

    fn glyph(mode: WritingMode) -> GlyphPlacement {
        GlyphPlacement {
            font_id: font_id().into(),
            glyph_id: 77,
            source_range: 2..5,
            annotation: Some(AnnotationSource::new(3, 7..11)),
            x: 128,
            y: 320,
            advance_x: 256,
            advance_y: -384,
            offset_x: 96,
            offset_y: -128,
            font_size: block(192),
            inline_size: inline(192),
            variations: Arc::from([crate::FontVariation::try_new(
                crate::OpenTypeTag::try_new("wght").unwrap(),
                650.0,
            )
            .unwrap()]),
            transform: CoordinateTransform::RotateClockwise,
            bidi_level: 2,
            writing_mode: mode,
            construct: Some(3),
        }
    }

    /// The readable defaults exist so nobody hand-assembles these strings again, so they are pinned exactly rather than probed for substrings.
    #[test]
    fn the_result_types_read_without_help() {
        let diagnostic = Diagnostic {
            code: "layout.overfull",
            severity: Severity::Warning,
            range: Some(4..9),
            message: "the line could not be reduced to the measure",
            jlreq: Some("3.8.1"),
        };
        assert_eq!(
            diagnostic.to_string(),
            "warning: the line could not be reduced to the measure at bytes 4..9 \
             (layout.overfull, JLReq 3.8.1)"
        );
        every_display_error_is_propagated(&diagnostic);

        let bare = Diagnostic {
            code: "font.unknown-family",
            severity: Severity::Info,
            range: None,
            message: "no registered face declares the requested family",
            jlreq: None,
        };
        assert_eq!(
            bare.to_string(),
            "info: no registered face declares the requested family (font.unknown-family)"
        );

        let mut condensed = glyph(WritingMode::VerticalRl);
        condensed.inline_size = inline(128);
        assert_eq!(
            condensed.to_string(),
            "glyph 77 from face 0 for bytes 2..5 at (3.5, 3) advance (4, -6) size 3 \
             condensed to 2 rotate-clockwise annotating construct 3"
        );
        every_display_error_is_propagated(&condensed);

        let placed = glyph(WritingMode::VerticalRl);
        assert_eq!(
            placed.to_string(),
            "glyph 77 from face 0 for bytes 2..5 at (3.5, 3) advance (4, -6) size 3 \
             rotate-clockwise annotating construct 3"
        );

        let line = TextLine {
            trims: Vec::new(),
            range: 2..5,
            origin: Point::from_fixed(64, 128),
            inline_extent: inline(192),
            block_extent: block(640),
            writing_mode: WritingMode::HorizontalTb,
            glyphs: vec![placed],
            glyphless_cells: Vec::new(),
            hit_bounds: None,
            index: 1,
            paragraph_index: 0,
            first_in_paragraph: false,
            last_in_paragraph: true,
        };
        assert_eq!(
            line.to_string(),
            "line 1 of paragraph 0 bytes 2..5 at (1, 2) 3x10 horizontal-tb 1 glyph(s)"
        );
    }

    /// An identity transform stays silent, because the common case must not print noise.
    #[test]
    fn an_untransformed_unannotated_glyph_says_only_what_it_must() {
        let mut plain = glyph(WritingMode::HorizontalTb);
        plain.transform = CoordinateTransform::Identity;
        plain.annotation = None;
        assert_eq!(
            plain.to_string(),
            "glyph 77 from face 0 for bytes 2..5 at (3.5, 3) advance (4, -6) size 3"
        );
    }

    fn linear_hit_test(layout: &TextLayout, point: Point) -> HitTest {
        let Some(line) = layout
            .lines
            .iter()
            .min_by_key(|line| rect_distance(point, line.bounds()))
        else {
            return HitTest {
                byte_offset: 0,
                affinity: Affinity::Downstream,
                kind: HitKind::Nearest,
            };
        };
        let mut best: Option<(&GlyphPlacement, i64, HitKind)> = None;
        for glyph in line
            .glyphs
            .iter()
            .filter(|glyph| glyph.annotation.is_none())
        {
            let bounds = glyph.cell_bounds();
            let kind = HitKind::for_point(point, bounds);
            let dx = axis_distance(point.x, bounds.x, bounds.width);
            let dy = axis_distance(point.y, bounds.y, bounds.height);
            let distance = dx
                .checked_mul(dx)
                .and_then(|x| dy.checked_mul(dy).and_then(|y| x.checked_add(y)))
                .expect("two squared fixed-point deltas fit in i64");
            if best.is_none_or(|(_, old_distance, old_kind)| {
                better_hit(kind, distance, old_kind, old_distance)
            }) {
                best = Some((glyph, distance, kind));
            }
        }
        let Some((glyph, _, kind)) = best else {
            return HitTest {
                byte_offset: line.range.start,
                affinity: Affinity::Downstream,
                kind: HitKind::for_point(point, line.bounds()),
            };
        };
        let bounds = glyph.cell_bounds();
        let after_visual_midpoint = is_after_visual_midpoint(point, bounds, glyph.writing_mode);
        let logical_after = is_logically_after(after_visual_midpoint, glyph.bidi_level);
        HitTest {
            byte_offset: if logical_after {
                glyph.source_range.end
            } else {
                glyph.source_range.start
            },
            affinity: if logical_after {
                Affinity::Downstream
            } else {
                Affinity::Upstream
            },
            kind,
        }
    }

    fn linear_caret_rect(
        layout: &TextLayout,
        byte_offset: usize,
        affinity: Affinity,
    ) -> Option<Rect> {
        if !is_valid_caret_offset(&layout.source, byte_offset) {
            return None;
        }
        for line in &layout.lines {
            let mut candidates = line
                .glyphs
                .iter()
                .filter(|glyph| glyph.annotation.is_none())
                .filter(|glyph| match affinity {
                    Affinity::Upstream => glyph.source_range.start == byte_offset,
                    Affinity::Downstream => glyph.source_range.end == byte_offset,
                });
            if let Some(glyph) = candidates.next() {
                let bounds = glyph.cell_bounds();
                let edge = visual_edge(affinity, glyph.bidi_level);
                return Some(match glyph.writing_mode {
                    WritingMode::HorizontalTb => Rect::from_components(
                        match edge {
                            VisualEdge::Start => bounds.x,
                            VisualEdge::End => fixed_sum(bounds.x, bounds.width),
                        },
                        bounds.y,
                        Fixed26_6::ONE,
                        bounds.height,
                    ),
                    WritingMode::VerticalRl => Rect::from_components(
                        bounds.x,
                        match edge {
                            VisualEdge::Start => bounds.y,
                            VisualEdge::End => fixed_sum(bounds.y, bounds.height),
                        },
                        bounds.width,
                        Fixed26_6::ONE,
                    ),
                });
            }
            if line.range.start == byte_offset
                && !line.glyphs.iter().any(|glyph| glyph.annotation.is_none())
            {
                return Some(empty_line_caret(line));
            }
        }
        None
    }

    fn linear_selection_rects(layout: &TextLayout, range: Range<usize>) -> Vec<Rect> {
        if !is_valid_selection_range(&layout.source, &range) {
            return Vec::new();
        }
        let mut result = Vec::new();
        for line in &layout.lines {
            let mut current = None;
            for glyph in line
                .glyphs
                .iter()
                .filter(|glyph| glyph.annotation.is_none())
            {
                if ranges_overlap(&glyph.source_range, &range) {
                    let bounds = glyph.cell_bounds();
                    current = Some(current.map_or(bounds, |rect: Rect| rect.union(bounds)));
                } else if let Some(bounds) = current.take() {
                    result.push(bounds);
                }
            }
            if let Some(bounds) = current {
                result.push(bounds);
            }
        }
        result
    }

    fn assert_hit_kinds(rect: Rect) {
        for x in [127_i32, 128_i32, 256_i32, 384_i32, 385_i32] {
            for y in [-193_i32, -192_i32, 0_i32, 128_i32, 129_i32] {
                let point = Point::from_fixed(x, y);
                let expected = if rect.contains(point) {
                    HitKind::Inside
                } else {
                    HitKind::Nearest
                };
                assert_eq!(HitKind::for_point(point, rect), expected);
            }
        }
    }

    #[test]
    fn rectangle_accessors_preserve_all_signed_fixed_components() {
        let rect = Rect::from_fixed(128_i32, -192_i32, 256_i32, 320_i32);
        assert_float(rect.x(), 2.0_f32);
        assert_float(rect.y(), -3.0_f32);
        assert_float(rect.width(), 4.0_f32);
        assert_float(rect.height(), 5.0_f32);
        assert_eq!(rect.exact(), (128_i32, -192_i32, 256_i32, 320_i32));
        assert!(rect.contains(Point::from_fixed(128_i32, -192_i32)));
        assert!(rect.contains(Point::from_fixed(384_i32, 128_i32)));
        assert!(!rect.contains(Point::from_fixed(127_i32, -192_i32)));
        assert!(!rect.contains(Point::from_fixed(128_i32, 129_i32)));
        assert_hit_kinds(rect);
        for mode in WritingMode::ALL {
            assert_eq!(FlowRect::from_physical(rect, mode).physical(mode), rect);
        }
    }

    fn assert_hit_priority() {
        assert!(better_hit(
            HitKind::Inside,
            100_i64,
            HitKind::Nearest,
            1_i64
        ));
        assert!(!better_hit(
            HitKind::Nearest,
            1_i64,
            HitKind::Inside,
            100_i64
        ));
        assert!(better_hit(HitKind::Nearest, 4_i64, HitKind::Nearest, 5_i64));
        assert!(!better_hit(
            HitKind::Nearest,
            5_i64,
            HitKind::Nearest,
            5_i64
        ));
        assert!(!better_hit(
            HitKind::Nearest,
            6_i64,
            HitKind::Nearest,
            5_i64
        ));
        assert!(better_hit(HitKind::Inside, 4_i64, HitKind::Inside, 5_i64));
    }

    fn assert_midpoints(bounds: Rect) {
        for (point, mode, expected) in [
            (
                Point::from_fixed(139_i32, 259_i32),
                WritingMode::HorizontalTb,
                false,
            ),
            (
                Point::from_fixed(140_i32, 259_i32),
                WritingMode::HorizontalTb,
                true,
            ),
            (
                Point::from_fixed(139_i32, 259_i32),
                WritingMode::VerticalRl,
                false,
            ),
            (
                Point::from_fixed(139_i32, 260_i32),
                WritingMode::VerticalRl,
                true,
            ),
        ] {
            assert_eq!(is_after_visual_midpoint(point, bounds, mode), expected);
        }
    }

    fn assert_caret_edges(bounds: Rect) {
        for (mode, edge, expected) in [
            (
                WritingMode::HorizontalTb,
                VisualEdge::Start,
                (100_i32, 200_i32, 1_i32, 120_i32),
            ),
            (
                WritingMode::HorizontalTb,
                VisualEdge::End,
                (180_i32, 200_i32, 1_i32, 120_i32),
            ),
            (
                WritingMode::VerticalRl,
                VisualEdge::Start,
                (100_i32, 200_i32, 80_i32, 1_i32),
            ),
            (
                WritingMode::VerticalRl,
                VisualEdge::End,
                (100_i32, 320_i32, 80_i32, 1_i32),
            ),
        ] {
            assert_eq!(caret_for_bounds(bounds, edge, mode).exact(), expected);
        }
    }

    #[test]
    fn hit_distance_priority_and_both_writing_mode_midpoints_are_exact() {
        let fixed = Fixed26_6::from_raw;
        assert_eq!(
            axis_distance(fixed(5_i32), fixed(10_i32), fixed(4_i32)),
            5_i64
        );
        assert_eq!(
            axis_distance(fixed(10_i32), fixed(10_i32), fixed(4_i32)),
            0_i64
        );
        assert_eq!(
            axis_distance(fixed(12_i32), fixed(10_i32), fixed(4_i32)),
            0_i64
        );
        assert_eq!(
            axis_distance(fixed(14_i32), fixed(10_i32), fixed(4_i32)),
            0_i64
        );
        assert_eq!(
            axis_distance(fixed(15_i32), fixed(10_i32), fixed(4_i32)),
            1_i64
        );
        assert_hit_priority();
        let bounds = Rect::from_fixed(100_i32, 200_i32, 80_i32, 120_i32);
        assert_midpoints(bounds);
        for (after, level, expected) in [
            (false, 0_u8, false),
            (true, 0_u8, true),
            (false, 1_u8, true),
            (true, 1_u8, false),
            (false, 2_u8, false),
            (false, 3_u8, true),
        ] {
            assert_eq!(is_logically_after(after, level), expected);
        }
        assert_caret_edges(bounds);
    }

    #[test]
    fn caret_offsets_preserve_utf8_boundaries() {
        let source = "éAB";
        assert!(is_valid_caret_offset(source, 0));
        assert!(!is_valid_caret_offset(source, 1));
        assert!(is_valid_caret_offset(source, 2));
        assert!(is_valid_caret_offset(source, source.len()));
        assert!(!is_valid_caret_offset(source, source.len() + 1));
    }

    #[test]
    fn caret_edges_follow_affinity_and_bidi_level() {
        assert_eq!(visual_edge(Affinity::Upstream, 0), VisualEdge::Start);
        assert_eq!(visual_edge(Affinity::Downstream, 0), VisualEdge::End);
        assert_eq!(visual_edge(Affinity::Upstream, 1), VisualEdge::End);
        assert_eq!(visual_edge(Affinity::Downstream, 1), VisualEdge::Start);
    }

    #[test]
    fn selection_ranges_preserve_half_open_utf8_edges() {
        let source = "éAB";
        assert!(is_valid_selection_range(source, &(0..2)));
        assert!(!is_valid_selection_range(source, &(2..2)));
        assert!(!is_valid_selection_range(source, &(0..source.len() + 1)));
        assert!(!is_valid_selection_range(source, &(1..2)));
        assert!(!is_valid_selection_range(source, &(0..1)));
        assert!(ranges_overlap(&(2..5), &(1..3)));
        assert!(!ranges_overlap(&(2..5), &(0..2)));
        assert!(!ranges_overlap(&(2..5), &(5..6)));
    }
    #[test]
    fn empty_layout_geometry_queries_are_total() {
        let empty = TextLayout {
            illustrations: Vec::new(),
            tables: Vec::new(),
            footnotes: Vec::new(),
            sidenotes: Vec::new(),
            parallel_notes: Vec::new(),
            endnotes: Vec::new(),
            source_order: Vec::new(),
            blocks: Vec::new(),
            pages: Vec::new(),
            source: String::new(),
            lines: Vec::new(),
            fonts: Vec::new(),
            diagnostics: Vec::new(),
            writing_mode: WritingMode::HorizontalTb,
            options: test_options(),
        };
        assert_eq!(empty.bounds(), None);
        assert_eq!(empty.line_index_at(0_usize), None);
        assert_eq!(TextLine::hit_bounds_for(&[]), None);
    }

    #[test]
    fn boundary_queries_are_total() {
        let layout = stacked_layout();
        assert_eq!(layout.next_grapheme_boundary(layout.source.len()), None);
        assert_eq!(layout.next_grapheme_boundary(usize::MAX), None);
        assert_eq!(layout.prev_grapheme_boundary(0_usize), None);
        assert_eq!(
            layout.prev_grapheme_boundary(layout.source.len() + 1_usize),
            Some(layout.source.len())
        );
        assert_eq!(layout.word_range_at(layout.source.len()), None);
        assert_eq!(layout.sentence_range_at(layout.source.len()), None);
        assert_eq!(
            layout.next_visual_caret(usize::MAX, Affinity::Upstream),
            None
        );
        assert_eq!(layout.prev_visual_caret(0_usize, Affinity::Upstream), None);
        assert_eq!(
            layout.caret_previous_line(0_usize, Affinity::Upstream),
            None
        );
        assert_eq!(
            layout.rect_inline_start(Rect::from_fixed(11, 13, 17, 19)),
            Fixed26_6::from_raw(11)
        );
        let mut vertical = layout.clone();
        vertical.writing_mode = WritingMode::VerticalRl;
        assert_eq!(
            vertical.rect_inline_start(Rect::from_fixed(11, 13, 17, 19)),
            Fixed26_6::from_raw(13)
        );
        assert_eq!(layout.selection_rects_filled(0..usize::MAX), []);
    }
    #[test]
    fn glyph_identity_and_annotation_accessors_preserve_source_geometry() {
        let horizontal = glyph(WritingMode::HorizontalTb);
        assert_eq!(horizontal.font_id().get(), 0);
        assert_eq!(horizontal.glyph_id(), 77);
        assert_eq!(horizontal.source_range(), 2..5);
        let annotation = horizontal.annotation().unwrap();
        assert_eq!(annotation.construct(), 3);
        assert_eq!(annotation.range(), 7..11);
        assert_eq!(horizontal.origin().x_26_6(), 128_i32);
        assert_eq!(horizontal.origin().y_26_6(), 320_i32);
        assert_eq!(horizontal.draw_origin().x_26_6(), 224_i32);
        assert_eq!(horizontal.draw_origin().y_26_6(), 192_i32);
    }

    #[test]
    fn glyph_drawing_accessors_preserve_fixed_coordinates() {
        let horizontal = glyph(WritingMode::HorizontalTb);
        assert_float(horizontal.origin().x(), 2.0);
        assert_float(horizontal.origin().y(), 5.0);
        assert_float(horizontal.advance().x(), 4.0);
        assert_float(horizontal.advance().y(), -6.0);
        assert_float(horizontal.offset().x(), 1.5);
        assert_float(horizontal.offset().y(), -2.0);
        assert_float(horizontal.font_size(), 3.0);
        assert_eq!(horizontal.font_size_26_6(), block(192));
        assert_eq!(horizontal.variations()[0].value_26_6(), 650_i32 * 64_i32);
        assert_eq!(
            horizontal.exact(),
            [(128_i32, 320_i32), (256_i32, -384_i32), (96_i32, -128_i32)]
        );
    }

    #[test]
    fn glyph_transforms_preserve_both_writing_mode_cells() {
        let horizontal = glyph(WritingMode::HorizontalTb);
        assert_eq!(horizontal.transform(), CoordinateTransform::RotateClockwise);
        assert_eq!(horizontal.bidi_level(), 2);
        assert_eq!(
            horizontal.cell_bounds().exact(),
            (128_i32, 128_i32, 256_i32, 192_i32)
        );

        let vertical = glyph(WritingMode::VerticalRl);
        assert_eq!(
            vertical.cell_bounds().exact(),
            (-64_i32, 320_i32, 192_i32, 384_i32)
        );

        let mut tate_chu_yoko = vertical;
        tate_chu_yoko.transform = CoordinateTransform::TateChuYoko;
        assert_eq!(
            tate_chu_yoko.cell_bounds().exact(),
            (-128_i32, 320_i32, 256_i32, 192_i32)
        );
    }
    #[test]
    fn diagnostic_accessors_preserve_code_range_and_explanation() {
        let diagnostic = geometry_diagnostic();
        assert_eq!(diagnostic.code(), "test.code");
        assert_eq!(diagnostic.severity(), Severity::Error);
        assert_eq!(diagnostic.range(), Some(2..5));
        assert_eq!(diagnostic.message(), "test message");
        assert_eq!(diagnostic.jlreq(), Some("3.1.2"));
    }

    const fn geometry_diagnostic() -> Diagnostic {
        Diagnostic {
            code: "test.code",
            severity: Severity::Error,
            range: Some(2..5),
            message: "test message",
            jlreq: Some("3.1.2"),
        }
    }

    fn geometry_line() -> TextLine {
        let mut rendered = glyph(WritingMode::HorizontalTb);
        rendered.annotation = None;
        let glyphs = vec![rendered];
        let hit_bounds = TextLine::hit_bounds_for(&glyphs);
        TextLine {
            trims: Vec::new(),
            range: 2..5,
            origin: Point::from_fixed(32, 64),
            inline_extent: inline(448),
            block_extent: block(192),
            writing_mode: WritingMode::HorizontalTb,
            glyphs,
            glyphless_cells: Vec::new(),
            hit_bounds,
            index: 0,
            paragraph_index: 0,
            first_in_paragraph: true,
            last_in_paragraph: true,
        }
    }

    #[test]
    fn line_accessors_preserve_drawn_geometry() {
        let line = geometry_line();
        assert_eq!(line.range(), 2..5);
        assert_eq!(line.origin().x_26_6(), 32_i32);
        assert_eq!(line.origin().y_26_6(), 64_i32);
        assert_float(line.inline_extent(), 7.0);
        assert_float(line.block_extent(), 3.0);
        assert_eq!(line.writing_mode(), WritingMode::HorizontalTb);
        assert_eq!(line.glyphs().len(), 1);
        assert_eq!(line.bounds().exact(), (32_i32, 64_i32, 448_i32, 256_i32));
    }

    fn geometry_layout() -> TextLayout {
        TextLayout {
            illustrations: Vec::new(),
            tables: Vec::new(),
            footnotes: Vec::new(),
            sidenotes: Vec::new(),
            parallel_notes: Vec::new(),
            endnotes: Vec::new(),
            source_order: Vec::new(),
            blocks: Vec::new(),
            pages: Vec::new(),
            source: "abXYZq".to_owned(),
            lines: vec![geometry_line()],
            fonts: Vec::new(),
            diagnostics: vec![geometry_diagnostic()],
            writing_mode: WritingMode::HorizontalTb,
            options: test_options(),
        }
    }

    #[test]
    fn hit_caret_and_selection_values_are_exact() {
        let layout = geometry_layout();
        assert_eq!(
            layout.bounds().unwrap().exact(),
            (32_i32, 64_i32, 448_i32, 256_i32)
        );
        let before = layout.hit_test(Point::from_fixed(160, 200));
        assert_eq!(before.byte_offset(), 2);
        assert_eq!(before.affinity(), Affinity::Upstream);
        assert!(before.is_inside());
        let after = layout.hit_test(Point::from_fixed(352, 200));
        assert_eq!(after.byte_offset(), 5);
        assert_eq!(after.affinity(), Affinity::Downstream);
        assert!(after.is_inside());
        assert_eq!(
            layout.caret_rect(2, Affinity::Upstream).unwrap().exact(),
            (128_i32, 128_i32, 1_i32, 192_i32)
        );
        assert_eq!(
            layout.caret_rect(5, Affinity::Downstream).unwrap().exact(),
            (384_i32, 128_i32, 1_i32, 192_i32)
        );
        assert_eq!(
            layout.selection_rects(2..5)[0].exact(),
            (128_i32, 128_i32, 256_i32, 192_i32)
        );
        assert_eq!(layout.selection_rects(0..2), Vec::<Rect>::new());
        assert_eq!(layout.selection_rects(5..6), Vec::<Rect>::new());

        let mut rtl = layout;
        rtl.lines[0].glyphs[0].bidi_level = 1;
        assert_eq!(
            rtl.caret_rect(2, Affinity::Upstream).unwrap().exact(),
            (384_i32, 128_i32, 1_i32, 192_i32)
        );
        assert_eq!(
            rtl.caret_rect(5, Affinity::Downstream).unwrap().exact(),
            (128_i32, 128_i32, 1_i32, 192_i32)
        );
    }

    #[test]
    fn empty_line_carets_preserve_both_writing_mode_origins() {
        let empty_horizontal = TextLayout {
            illustrations: Vec::new(),
            tables: Vec::new(),
            footnotes: Vec::new(),
            sidenotes: Vec::new(),
            parallel_notes: Vec::new(),
            endnotes: Vec::new(),
            source_order: Vec::new(),
            blocks: Vec::new(),
            pages: Vec::new(),
            source: "A".into(),
            lines: vec![TextLine {
                trims: Vec::new(),
                range: 0..0,
                origin: Point::from_fixed(320, 640),
                inline_extent: inline(0),
                block_extent: block(192),
                writing_mode: WritingMode::HorizontalTb,
                glyphs: Vec::new(),
                glyphless_cells: Vec::new(),
                hit_bounds: None,
                index: 0,
                paragraph_index: 0,
                first_in_paragraph: true,
                last_in_paragraph: true,
            }],
            fonts: Vec::new(),
            diagnostics: Vec::new(),
            writing_mode: WritingMode::HorizontalTb,
            options: test_options(),
        };
        assert_eq!(
            empty_horizontal
                .caret_rect(0, Affinity::Downstream)
                .unwrap()
                .exact(),
            (320_i32, 640_i32, 1_i32, 192_i32)
        );
        assert!(
            empty_horizontal
                .caret_rect(1, Affinity::Downstream)
                .is_none()
        );
        let mut empty_vertical = empty_horizontal;
        empty_vertical.lines[0].writing_mode = WritingMode::VerticalRl;
        assert_eq!(
            empty_vertical
                .caret_rect(0, Affinity::Downstream)
                .unwrap()
                .exact(),
            (128_i32, 640_i32, 192_i32, 1_i32)
        );
    }
    #[test]
    fn affinity_round_trips_wrapped_edges_and_empty_lines() {
        let layout = wrapped_layout();
        let wrapped_end = layout.hit_test(Point::from_fixed(48, 32));
        assert_eq!(
            (wrapped_end.byte_offset(), wrapped_end.affinity()),
            (1, Affinity::Downstream)
        );
        assert_eq!(
            layout
                .caret_rect(wrapped_end.byte_offset(), wrapped_end.affinity())
                .unwrap()
                .exact(),
            (64_i32, 0_i32, 1_i32, 64_i32)
        );
        let wrapped_start = layout.hit_test(Point::from_fixed(16, 160));
        assert_eq!(
            (wrapped_start.byte_offset(), wrapped_start.affinity()),
            (1, Affinity::Upstream)
        );
        assert_eq!(
            layout
                .caret_rect(wrapped_start.byte_offset(), wrapped_start.affinity())
                .unwrap()
                .exact(),
            (0_i32, 128_i32, 1_i32, 64_i32)
        );
        let empty = layout.hit_test(Point::from_fixed(0, 280));
        assert_eq!(empty.byte_offset(), 3);
        assert_eq!(empty.affinity(), Affinity::Downstream);
        assert_eq!(
            layout
                .caret_rect(empty.byte_offset(), empty.affinity())
                .unwrap()
                .exact(),
            (0_i32, 256_i32, 1_i32, 64_i32)
        );
    }

    fn wrapped_layout() -> TextLayout {
        let mut top = glyph(WritingMode::HorizontalTb);
        top.annotation = None;
        top.source_range = 0..1;
        top.x = 0_i32;
        top.y = 64_i32;
        top.advance_x = 64_i32;
        top.font_size = block(64);
        top.bidi_level = 0;
        let mut bottom = top.clone();
        bottom.source_range = 1..2;
        bottom.y = 192_i32;
        let top_glyphs = vec![top];
        let bottom_glyphs = vec![bottom];
        TextLayout {
            illustrations: Vec::new(),
            tables: Vec::new(),
            footnotes: Vec::new(),
            sidenotes: Vec::new(),
            parallel_notes: Vec::new(),
            endnotes: Vec::new(),
            source_order: Vec::new(),
            blocks: Vec::new(),
            pages: Vec::new(),
            source: "ab\n".into(),
            lines: vec![
                wrapped_line(0..1, Point::from_fixed(0, 0), top_glyphs, inline(64)),
                wrapped_line(1..2, Point::from_fixed(0, 128), bottom_glyphs, inline(64)),
                wrapped_line(3..3, Point::from_fixed(0, 256), Vec::new(), inline(0)),
            ],
            fonts: Vec::new(),
            diagnostics: Vec::new(),
            writing_mode: WritingMode::HorizontalTb,
            options: test_options(),
        }
    }

    fn wrapped_line(
        range: Range<usize>,
        origin: Point,
        glyphs: Vec<GlyphPlacement>,
        extent: jlreq_core::InlineExtent,
    ) -> TextLine {
        TextLine {
            trims: Vec::new(),
            range,
            origin,
            inline_extent: extent,
            block_extent: block(64),
            writing_mode: WritingMode::HorizontalTb,
            hit_bounds: TextLine::hit_bounds_for(&glyphs),
            glyphs,
            glyphless_cells: Vec::new(),
            index: 0,
            paragraph_index: 0,
            first_in_paragraph: true,
            last_in_paragraph: true,
        }
    }

    fn bidi_hit_layout() -> TextLayout {
        let mut visual = Vec::new();
        for (position, range, level) in [
            (0_i32, 0..1, 0),
            (64_i32, 3..4, 1),
            (128_i32, 2..3, 1),
            (192_i32, 1..2, 1),
            (256_i32, 4..5, 0),
        ] {
            let mut placed = glyph(WritingMode::HorizontalTb);
            placed.annotation = None;
            placed.source_range = range;
            placed.x = position;
            placed.y = 64_i32;
            placed.advance_x = 64_i32;
            placed.font_size = block(64);
            placed.bidi_level = level;
            visual.push(placed);
        }
        let bidi_line = TextLine {
            trims: Vec::new(),
            range: 0..5,
            origin: Point::from_fixed(0, 0),
            inline_extent: inline(320),
            block_extent: block(64),
            writing_mode: WritingMode::HorizontalTb,
            hit_bounds: TextLine::hit_bounds_for(&visual),
            glyphs: visual,
            glyphless_cells: Vec::new(),
            index: 0,
            paragraph_index: 0,
            first_in_paragraph: true,
            last_in_paragraph: true,
        };
        TextLayout {
            illustrations: Vec::new(),
            tables: Vec::new(),
            footnotes: Vec::new(),
            sidenotes: Vec::new(),
            parallel_notes: Vec::new(),
            endnotes: Vec::new(),
            source_order: Vec::new(),
            blocks: Vec::new(),
            pages: Vec::new(),
            source: "abcde".into(),
            lines: vec![bidi_line],
            fonts: Vec::new(),
            diagnostics: Vec::new(),
            writing_mode: WritingMode::HorizontalTb,
            options: test_options(),
        }
    }

    #[test]
    fn affinity_round_trips_bidi_visual_edges() {
        let bidi = bidi_hit_layout();
        for glyph in bidi.glyphs() {
            let bounds = glyph.cell_bounds();
            for (x, expected) in [
                (fixed_sum(bounds.x, Fixed26_6::from_raw(16)), bounds.x),
                (
                    fixed_sum(bounds.x, Fixed26_6::from_raw(48)),
                    fixed_sum(bounds.x, bounds.width),
                ),
            ] {
                let hit = bidi.hit_test(Point::from_components(x, Fixed26_6::from_raw(32)));
                assert_eq!(
                    bidi.caret_rect(hit.byte_offset(), hit.affinity())
                        .unwrap()
                        .exact()
                        .0,
                    expected.raw()
                );
            }
        }
    }
    #[test]
    fn bidi_selection_returns_only_visually_contiguous_runs() {
        let mut visual = Vec::new();
        for (position, range) in [0..1, 3..4, 2..3, 1..2, 4..5].into_iter().enumerate() {
            let mut placed = glyph(WritingMode::HorizontalTb);
            placed.annotation = None;
            placed.source_range = range;
            placed.x = i32::try_from(position).unwrap().checked_mul(64).unwrap();
            placed.y = 64_i32;
            placed.advance_x = 64_i32;
            placed.font_size = block(64);
            visual.push(placed);
        }
        let line = TextLine {
            trims: Vec::new(),
            range: 0..5,
            origin: Point::from_fixed(0, 0),
            inline_extent: inline(320),
            block_extent: block(64),
            writing_mode: WritingMode::HorizontalTb,
            hit_bounds: TextLine::hit_bounds_for(&visual),
            glyphs: visual,
            glyphless_cells: Vec::new(),
            index: 0,
            paragraph_index: 0,
            first_in_paragraph: true,
            last_in_paragraph: true,
        };
        let layout = TextLayout {
            illustrations: Vec::new(),
            tables: Vec::new(),
            footnotes: Vec::new(),
            sidenotes: Vec::new(),
            parallel_notes: Vec::new(),
            endnotes: Vec::new(),
            source_order: Vec::new(),
            blocks: Vec::new(),
            pages: Vec::new(),
            source: "abcde".into(),
            lines: vec![line],
            fonts: Vec::new(),
            diagnostics: Vec::new(),
            writing_mode: WritingMode::HorizontalTb,
            options: test_options(),
        };

        assert_eq!(
            layout
                .selection_rects(0..2)
                .iter()
                .map(|rect| rect.exact())
                .collect::<Vec<_>>(),
            [
                (0_i32, 0_i32, 64_i32, 64_i32),
                (192_i32, 0_i32, 64_i32, 64_i32)
            ]
        );
        assert_eq!(
            layout.selection_rects(1..4),
            [Rect::from_fixed(64, 0, 192, 64)]
        );
        assert_eq!(
            layout.selection_rects(0..5),
            [Rect::from_fixed(0, 0, 320, 64)]
        );
    }

    /// Three stacked lines of two glyphs each: bytes 0..2, 2..4, 4..6.
    fn stacked_layout() -> TextLayout {
        let mut lines = Vec::new();
        for (index, (range, split, y, baseline)) in [
            (0..2, 1, 0_i32, 64_i32),
            (2..4, 3, 64_i32, 128_i32),
            (4..6, 5, 128_i32, 192_i32),
        ]
        .into_iter()
        .enumerate()
        {
            let mut left = glyph(WritingMode::HorizontalTb);
            left.annotation = None;
            left.source_range = range.start..split;
            left.x = 0_i32;

            left.y = baseline;
            left.advance_x = 64_i32;
            left.font_size = block(64);
            left.bidi_level = 0;
            let mut right = left.clone();
            right.source_range = split..range.end;
            right.x = 64_i32;
            let glyphs = vec![left, right];
            lines.push(TextLine {
                trims: Vec::new(),
                range,
                origin: Point::from_fixed(-32, y),
                inline_extent: inline(192),
                block_extent: block(64),
                writing_mode: WritingMode::HorizontalTb,
                hit_bounds: TextLine::hit_bounds_for(&glyphs),
                glyphs,
                glyphless_cells: Vec::new(),
                index,
                paragraph_index: 0,
                first_in_paragraph: index == 0,
                last_in_paragraph: index == 2,
            });
        }
        TextLayout {
            illustrations: Vec::new(),
            tables: Vec::new(),
            footnotes: Vec::new(),
            sidenotes: Vec::new(),
            parallel_notes: Vec::new(),
            endnotes: Vec::new(),
            source_order: Vec::new(),
            blocks: Vec::new(),
            pages: Vec::new(),
            source: "abcdef".to_owned(),
            lines,
            fonts: Vec::new(),
            diagnostics: Vec::new(),
            writing_mode: WritingMode::HorizontalTb,
            options: test_options(),
        }
    }

    /// Three vertical columns of two glyphs each, contiguous and progressing right to left the way `WritingMode::VerticalRl` composes them.
    fn stacked_vertical_layout() -> TextLayout {
        let mut lines = Vec::new();
        for (index, (range, split, block_origin)) in
            [(0..2, 1, 0_i32), (2..4, 3, -64_i32), (4..6, 5, -128_i32)]
                .into_iter()
                .enumerate()
        {
            let mut first = glyph(WritingMode::VerticalRl);
            first.annotation = None;
            first.source_range = range.start..split;

            first.x = block_origin;
            first.y = 0_i32;
            first.advance_x = 0_i32;
            first.advance_y = 64_i32;
            first.font_size = block(64);
            first.bidi_level = 0;
            first.transform = CoordinateTransform::Identity;
            let mut second = first.clone();
            second.source_range = split..range.end;
            second.y = 64_i32;
            let glyphs = vec![first, second];
            lines.push(TextLine {
                trims: Vec::new(),
                range,
                origin: Point::from_fixed(block_origin, 0),
                inline_extent: inline(128),
                block_extent: block(64),
                writing_mode: WritingMode::VerticalRl,
                hit_bounds: None,
                glyphs,
                glyphless_cells: Vec::new(),
                index,
                paragraph_index: 0,
                first_in_paragraph: index == 0,
                last_in_paragraph: index == 2,
            });
        }
        TextLayout {
            illustrations: Vec::new(),
            tables: Vec::new(),
            footnotes: Vec::new(),
            sidenotes: Vec::new(),
            parallel_notes: Vec::new(),
            endnotes: Vec::new(),
            source_order: Vec::new(),
            blocks: Vec::new(),
            pages: Vec::new(),
            source: "abcdef".to_owned(),
            lines,
            fonts: Vec::new(),
            diagnostics: Vec::new(),
            writing_mode: WritingMode::VerticalRl,
            options: test_options(),
        }
    }

    #[test]
    fn vertical_line_geometry_probes_the_column_it_targets() {
        let layout = stacked_vertical_layout();
        let bounds: Vec<_> = layout
            .lines
            .iter()
            .map(|line| line.bounds().exact())
            .collect();
        assert_eq!(bounds[0].0.checked_add(bounds[0].2).unwrap(), 0_i32);
        assert_eq!(bounds[1].0.checked_add(bounds[1].2).unwrap(), bounds[0].0);

        let next = layout
            .caret_next_line(0, Affinity::Upstream)
            .expect("a following column exists");
        assert_eq!(layout.line_index_at(next.byte_offset()), Some(1));
        let further = layout
            .caret_next_line(next.byte_offset(), next.affinity())
            .expect("a third column exists");
        assert_eq!(layout.line_index_at(further.byte_offset()), Some(2));
        let back = layout
            .caret_previous_line(further.byte_offset(), further.affinity())
            .expect("a preceding column exists");
        assert_eq!(layout.line_index_at(back.byte_offset()), Some(1));

        let mut narrow = stacked_vertical_layout();
        for (line, origin) in narrow.lines.iter_mut().zip([0_i32, -1_i32, -2_i32]) {
            line.origin = Point::from_fixed(origin, 0_i32);
            line.block_extent = block(1_i32);
            for glyph in &mut line.glyphs {
                glyph.x = origin;
                glyph.font_size = block(1_i32);
            }
        }
        let narrow_next = narrow
            .caret_next_line(0_usize, Affinity::Upstream)
            .expect("a following one-subpixel column exists");
        assert_eq!(
            narrow.line_index_at(narrow_next.byte_offset()),
            Some(1_usize)
        );
    }

    #[test]
    fn line_geometry_queries_pick_the_line_the_caret_is_actually_on() {
        let layout = stacked_layout();

        for (offset, affinity, expected) in [
            (0_usize, Affinity::Upstream, 0_usize),
            (2, Affinity::Upstream, 1),
            (2, Affinity::Downstream, 0),
            (4, Affinity::Upstream, 2),
            (4, Affinity::Downstream, 1),
            (6, Affinity::Downstream, 2),
        ] {
            let stop = layout
                .caret_stop(offset, affinity)
                .unwrap_or_else(|| panic!("offset {offset} {affinity:?} has no caret"));
            assert_eq!(stop.line_index, expected);
            assert_eq!(layout.caret_rect(offset, affinity), Some(stop.rect));
        }

        for (boundary, previous, next) in [(2_usize, 0_usize, 1_usize), (4_usize, 1_usize, 2_usize)]
        {
            let forward = layout
                .next_visual_caret(boundary, Affinity::Downstream)
                .expect("a wrap has a following visual caret");
            assert_eq!(
                (forward.byte_offset(), forward.affinity()),
                (boundary, Affinity::Upstream)
            );
            assert_eq!(
                layout
                    .caret_stop(forward.byte_offset(), forward.affinity())
                    .map(|stop| stop.line_index),
                Some(next)
            );
            let backward = layout
                .prev_visual_caret(boundary, Affinity::Upstream)
                .expect("a wrap has a preceding visual caret");
            assert_eq!(
                (backward.byte_offset(), backward.affinity()),
                (boundary, Affinity::Downstream)
            );
            assert_eq!(
                layout
                    .caret_stop(backward.byte_offset(), backward.affinity())
                    .map(|stop| stop.line_index),
                Some(previous)
            );
        }

        let start = layout
            .caret_next_line(0, Affinity::Upstream)
            .expect("a following line exists");
        assert_eq!(layout.line_index_at(start.byte_offset()), Some(1));
        let further = layout
            .caret_next_line(start.byte_offset(), start.affinity())
            .expect("a third line exists");
        assert_eq!(layout.line_index_at(further.byte_offset()), Some(2));
        assert_eq!(
            layout.caret_next_line(further.byte_offset(), further.affinity()),
            None,
            "the final line has no following line"
        );
        let back = layout
            .caret_previous_line(further.byte_offset(), further.affinity())
            .expect("a preceding line exists");
        assert_eq!(layout.line_index_at(back.byte_offset()), Some(1));
    }

    #[test]
    fn filled_selection_extends_only_continuing_sides() {
        let layout = stacked_layout();

        let middle = layout.selection_rects_filled(2..4);
        assert_eq!(middle.len(), 1);
        let exact_middle = layout
            .selection_rects(2..4)
            .into_iter()
            .reduce(Rect::union)
            .expect("the middle line is selected");
        assert_eq!(middle[0].exact(), exact_middle.exact());

        let spanning = layout.selection_rects_filled(1..5);
        assert_eq!(spanning.len(), 3);
        let bounds: Vec<_> = layout
            .lines
            .iter()
            .map(|line| line.bounds().exact())
            .collect();
        assert_eq!(
            spanning[0].exact().0,
            64_i32,
            "the first line keeps its own leading edge"
        );
        assert_eq!(
            spanning[0]
                .exact()
                .0
                .checked_add(spanning[0].exact().2)
                .unwrap(),
            bounds[0].0.checked_add(bounds[0].2).unwrap(),
            "the first line fills to its trailing edge"
        );
        assert_eq!(spanning[1].exact().0, bounds[1].0);
        assert_eq!(
            spanning[1]
                .exact()
                .0
                .checked_add(spanning[1].exact().2)
                .unwrap(),
            bounds[1].0.checked_add(bounds[1].2).unwrap(),
            "the interior line fills both edges"
        );
        assert_eq!(spanning[2].exact().0, bounds[2].0);
        assert_eq!(
            spanning[2]
                .exact()
                .0
                .checked_add(spanning[2].exact().2)
                .unwrap(),
            64_i32,
            "the last line keeps its own trailing edge"
        );
    }

    #[test]
    fn filled_selection_keeps_flush_and_empty_edges() {
        let layout = stacked_layout();
        let bounds_of_middle = layout.lines[1].bounds().exact();
        assert!(
            bounds_of_middle.0 < 0_i32,
            "the line cell reaches past its glyphs"
        );
        let flush_start = layout.selection_rects_filled(2..3);
        assert_eq!(flush_start.len(), 1);
        assert_eq!(
            flush_start[0].exact().0,
            0_i32,
            "a selection flush with the line start keeps the glyph edge"
        );
        let flush_end = layout.selection_rects_filled(3..4);
        assert_eq!(flush_end.len(), 1);
        assert_eq!(
            flush_end[0]
                .exact()
                .0
                .checked_add(flush_end[0].exact().2)
                .unwrap(),
            128_i32,
            "a selection flush with the line end keeps the glyph edge"
        );
        assert_eq!(layout.selection_rects_filled(3..3), Vec::<Rect>::new());
    }
    #[test]
    fn indexed_result_queries_match_full_linear_scans_across_lines() {
        let mut lines = Vec::new();
        for (range, split, y) in [(0..2, 1, 64_i32), (2..4, 3, 192_i32), (4..6, 5, 320_i32)] {
            let mut left = glyph(WritingMode::HorizontalTb);
            left.annotation = None;
            left.source_range = range.start..split;
            left.x = 0_i32;
            left.y = y;
            left.advance_x = 64_i32;
            left.font_size = block(64);
            let mut right = left.clone();
            right.source_range = split..range.end;
            right.x = 64_i32;
            right.bidi_level = u8::from(range.start == 2);
            let glyphs = vec![left, right];
            lines.push(TextLine {
                trims: Vec::new(),
                range,
                origin: Point::from_fixed(0, y),
                inline_extent: inline(128),
                block_extent: block(64),
                writing_mode: WritingMode::HorizontalTb,
                hit_bounds: TextLine::hit_bounds_for(&glyphs),
                glyphs,
                glyphless_cells: Vec::new(),
                index: 0,
                paragraph_index: 0,
                first_in_paragraph: true,
                last_in_paragraph: true,
            });
        }
        let layout = TextLayout {
            illustrations: Vec::new(),
            tables: Vec::new(),
            footnotes: Vec::new(),
            sidenotes: Vec::new(),
            parallel_notes: Vec::new(),
            endnotes: Vec::new(),
            source_order: Vec::new(),
            blocks: Vec::new(),
            pages: Vec::new(),
            source: "abcdef".to_owned(),
            lines,
            fonts: Vec::new(),
            diagnostics: Vec::new(),
            writing_mode: WritingMode::HorizontalTb,
            options: test_options(),
        };

        for x in [-32_i32, 0_i32, 63_i32, 64_i32, 96_i32, 160_i32] {
            for y in [0_i32, 64_i32, 128_i32, 192_i32, 256_i32, 320_i32, 384_i32] {
                let point = Point::from_fixed(x, y);
                assert_eq!(layout.hit_test(point), linear_hit_test(&layout, point));
            }
        }
        for offset in 0..=layout.source.len() {
            for affinity in Affinity::ALL {
                assert_eq!(
                    layout.caret_rect(offset, affinity),
                    linear_caret_rect(&layout, offset, affinity)
                );
            }
        }
        for range in [0..1, 0..2, 1..3, 2..4, 3..6, 5..6] {
            assert_eq!(
                layout.selection_rects(range.clone()),
                linear_selection_rects(&layout, range)
            );
        }
    }
}
