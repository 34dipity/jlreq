// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

use core::marker::PhantomData;

use crate::units::{
    EM_720, Positive26_6, finite, fraction_720, held_fraction, non_negative, positive, quantize,
    to_f32,
};
use crate::{LayoutError, OptionKind};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct EmFraction<A: jlreq_core::Axis> {
    parts: u16,
    axis: PhantomData<A>,
}

impl<A: jlreq_core::Axis> EmFraction<A> {
    pub(crate) const fn new(parts: u16) -> Self {
        Self {
            parts,
            axis: PhantomData,
        }
    }

    pub(crate) const fn parts(self) -> u16 {
        self.parts
    }

    pub(crate) fn resolve(self, base: jlreq_core::Extent<A>) -> jlreq_core::Extent<A> {
        crate::units::resolve_extent_720th(base, self.parts)
    }
}

impl<A: jlreq_core::Axis> From<EmFraction<A>> for usize {
    fn from(value: EmFraction<A>) -> Self {
        Self::from(value.parts)
    }
}

type InlineFraction = EmFraction<jlreq_core::Inline>;
type BlockFraction = EmFraction<jlreq_core::Block>;

/// Physical writing mode requested from the high-level pipeline.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum WritingMode {
    /// Inline progression is left-to-right and lines progress top-to-bottom.
    HorizontalTb,
    /// Inline progression is top-to-bottom and lines progress right-to-left.
    VerticalRl,
}

impl WritingMode {
    test_unit_variants!(pub(crate) const ALL = [HorizontalTb, VerticalRl]);

    pub(crate) const fn core(self) -> jlreq_core::WritingMode {
        match self {
            Self::HorizontalTb => jlreq_core::WritingMode::HorizontalTb,
            Self::VerticalRl => jlreq_core::WritingMode::VerticalRl,
        }
    }
}

/// Line alignment in the available inline extent.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Alignment {
    /// Align at inline start.
    Start,
    /// Center the occupied line.
    Center,
    /// Align at inline end.
    End,
    /// Apply JLReq adjustment to non-final lines.
    Justify,
}

impl Alignment {
    test_unit_variants!(pub(crate) const ALL = [Start, Center, End, Justify]);

    pub(crate) const fn core(self) -> jlreq_core::Alignment {
        match self {
            Self::Start => jlreq_core::Alignment::Start,
            Self::Center => jlreq_core::Alignment::Center,
            Self::End => jlreq_core::Alignment::End,
            Self::Justify => jlreq_core::Alignment::Justify,
        }
    }
}

/// Paragraph base-direction policy.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum BaseDirection {
    /// Resolve from the first strong character under UAX #9.
    Auto,
    /// Force a left-to-right paragraph embedding level.
    LeftToRight,
    /// Force a right-to-left paragraph embedding level.
    RightToLeft,
}

impl BaseDirection {
    test_unit_variants!(pub(crate) const ALL = [Auto, LeftToRight, RightToLeft]);
}

/// A four-byte OpenType tag whose bytes are kept private.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct OpenTypeTag(pub(crate) [u8; 4]);

impl OpenTypeTag {
    /// Validate an OpenType tag of exactly four printable ASCII bytes.
    ///
    /// Space padding is accepted only at the end, as required by the OpenType specification for tags shorter than four visible characters.
    ///
    /// # Errors
    ///
    /// [`LayoutError::InvalidOption`] when `tag` is not four printable ASCII bytes.
    /// A space followed by anything but spaces refuses it as well.
    pub fn try_new(tag: &str) -> Result<Self, LayoutError> {
        let invalid_tag = || {
            LayoutError::invalid_option(
                OptionKind::Tag,
                "an OpenType tag must contain four printable ASCII bytes with spaces only as trailing padding",
            )
        };
        let Ok(bytes) = <[u8; 4]>::try_from(tag.as_bytes()) else {
            return Err(invalid_tag());
        };
        let printable = bytes.iter().all(|byte| matches!(byte, 0x20..=0x7e));
        let visible = bytes.iter().take_while(|&&byte| byte != b' ').count();
        let trailing_spaces_only = bytes.iter().skip(visible).all(|&byte| byte == b' ');
        if !printable || visible == 0 || !trailing_spaces_only {
            return Err(invalid_tag());
        }
        Ok(Self(bytes))
    }

    #[cfg(feature = "system-fonts")]
    pub(crate) const fn from_bytes(bytes: [u8; 4]) -> Self {
        Self(bytes)
    }

    /// Tag bytes in network order.
    #[must_use]
    pub const fn bytes(self) -> [u8; 4] {
        self.0
    }
}

/// One global OpenType feature setting.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct OpenTypeFeature {
    pub(crate) tag: OpenTypeTag,
    pub(crate) value: u32,
}

impl OpenTypeFeature {
    /// Create a feature value applied to the whole shaping run.
    #[must_use]
    pub const fn new(tag: OpenTypeTag, value: u32) -> Self {
        Self { tag, value }
    }

    /// Feature tag.
    #[must_use]
    pub const fn tag(self) -> OpenTypeTag {
        self.tag
    }

    /// Feature value.
    #[must_use]
    pub const fn value(self) -> u32 {
        self.value
    }
}

/// One variable-font axis value, quantized at the public boundary.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct FontVariation {
    pub(crate) tag: OpenTypeTag,
    pub(crate) value: i32,
}

impl FontVariation {
    /// Validate and quantize a variation setting.
    ///
    /// # Errors
    ///
    /// [`LayoutError::InvalidOption`] when `value` is not a finite 26.6 fixed-point value.
    pub fn try_new(tag: OpenTypeTag, value: f32) -> Result<Self, LayoutError> {
        let value = finite(value, OptionKind::Variation)?;
        Ok(Self {
            tag,
            value: quantize(value),
        })
    }

    /// Axis tag.
    #[must_use]
    pub const fn tag(self) -> OpenTypeTag {
        self.tag
    }

    /// Quantized user-space axis value.
    #[must_use]
    pub fn value(self) -> f32 {
        to_f32(self.value)
    }

    /// Quantized axis value in signed 26.6 fixed point.
    #[must_use]
    pub const fn value_26_6(self) -> i32 {
        self.value
    }
}

/// Direction-independent alignment at an explicit tab stop.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum TabAlignment {
    /// Content starts at the stop.
    Start,
    /// Content is centered on the stop.
    Center,
    /// Content ends at the stop.
    End,
    /// Align the start of the first shaped cluster containing this character with the stop.
    /// Align the field's inline end when the character is absent.
    Character(char),
}

impl TabAlignment {
    pub(crate) const fn core(self) -> jlreq_core::TabAlignment {
        match self {
            Self::Start => jlreq_core::TabAlignment::Start,
            Self::Center => jlreq_core::TabAlignment::Center,
            Self::End => jlreq_core::TabAlignment::End,
            Self::Character(character) => jlreq_core::TabAlignment::Character(character),
        }
    }
}

/// One explicit tab stop, positioned in the same units as the line extent.
///
/// Explicit stops replace the evenly spaced ladder derived from [`LayoutOptions::with_tab_width`] and unlock the center, end, and character (decimal-point) alignments.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct TabStop {
    pub(crate) position: Positive26_6,
    pub(crate) alignment: TabAlignment,
}

impl TabStop {
    /// Validate and quantize a stop at a positive inline position.
    ///
    /// # Errors
    ///
    /// [`LayoutError::InvalidOption`] when `position` is not a positive 26.6 fixed-point value.
    pub fn try_new(position: f32, alignment: TabAlignment) -> Result<Self, LayoutError> {
        Ok(Self {
            position: positive(position, OptionKind::TabStop)?,
            alignment,
        })
    }

    /// Inline position after 26.6 quantization.
    #[must_use]
    pub fn position(self) -> f32 {
        self.position.to_f32()
    }

    /// Alignment applied at the stop.
    #[must_use]
    pub const fn alignment(self) -> TabAlignment {
        self.alignment
    }

    pub(crate) fn core(self) -> Result<jlreq_core::TabStop, LayoutError> {
        Ok(jlreq_core::TabStop::new(
            crate::units::inline_extent(self.position.raw()),
            self.alignment.core(),
        )?)
    }
}

/// Final-line widow policy (JLReq 3.5.4).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Widow {
    /// Do not impose a final-line cluster minimum.
    Allow,
    /// Prefer at least this many base clusters on the final line.
    MinimumClusters(u16),
}

impl Widow {
    pub(crate) const fn core(self) -> jlreq_core::Widow {
        match self {
            Self::Allow => jlreq_core::Widow::Allow,
            Self::MinimumClusters(minimum) => jlreq_core::Widow::MinimumClusters(minimum),
        }
    }
}

/// Deterministic high-level resource limits for one call.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ResourceLimits {
    pub(crate) input_bytes: usize,
    pub(crate) fonts: usize,
    pub(crate) font_bytes: usize,
    pub(crate) paragraphs: usize,
    pub(crate) runs: usize,
    pub(crate) glyphs: usize,
    pub(crate) constructs: usize,
    pub(crate) core_operations: usize,
}

impl ResourceLimits {
    /// Release defaults, usable in constants.
    pub const DEFAULT: Self = Self {
        input_bytes: 16 * 1024 * 1024,
        fonts: 256,
        font_bytes: 512 * 1024 * 1024,
        paragraphs: 65_536,
        runs: 262_144,
        glyphs: 1_000_000,
        constructs: 4_096,
        core_operations: 8_000_000,
    };

    /// Maximum input bytes.
    #[must_use]
    pub const fn max_input_bytes(self) -> usize {
        self.input_bytes
    }

    /// Maximum registered fonts considered by a call.
    #[must_use]
    pub const fn max_fonts(self) -> usize {
        self.fonts
    }

    /// Maximum total bytes in registered fonts.
    #[must_use]
    pub const fn max_font_bytes(self) -> usize {
        self.font_bytes
    }

    /// Maximum paragraphs.
    #[must_use]
    pub const fn max_paragraphs(self) -> usize {
        self.paragraphs
    }

    /// Maximum shaping runs.
    #[must_use]
    pub const fn max_runs(self) -> usize {
        self.runs
    }

    /// Maximum produced glyphs.
    #[must_use]
    pub const fn max_glyphs(self) -> usize {
        self.glyphs
    }

    /// Maximum inline constructs.
    #[must_use]
    pub const fn max_constructs(self) -> usize {
        self.constructs
    }

    /// Maximum core operations across all paragraphs in one layout call.
    #[must_use]
    pub const fn max_core_operations(self) -> usize {
        self.core_operations
    }

    /// Replace the input-byte maximum.
    #[must_use]
    pub const fn with_max_input_bytes(mut self, value: usize) -> Self {
        self.input_bytes = value;
        self
    }

    /// Replace the font-count maximum.
    #[must_use]
    pub const fn with_max_fonts(mut self, value: usize) -> Self {
        self.fonts = value;
        self
    }

    /// Replace the font-byte maximum.
    #[must_use]
    pub const fn with_max_font_bytes(mut self, value: usize) -> Self {
        self.font_bytes = value;
        self
    }

    /// Replace the paragraph maximum.
    #[must_use]
    pub const fn with_max_paragraphs(mut self, value: usize) -> Self {
        self.paragraphs = value;
        self
    }

    /// Replace the run maximum.
    #[must_use]
    pub const fn with_max_runs(mut self, value: usize) -> Self {
        self.runs = value;
        self
    }

    /// Replace the glyph maximum.
    #[must_use]
    pub const fn with_max_glyphs(mut self, value: usize) -> Self {
        self.glyphs = value;
        self
    }

    /// Replace the construct maximum.
    #[must_use]
    pub const fn with_max_constructs(mut self, value: usize) -> Self {
        self.constructs = value;
        self
    }

    /// Replace the inclusive core-operation maximum shared by all paragraphs in one layout call.
    #[must_use]
    pub const fn with_max_core_operations(mut self, value: usize) -> Self {
        self.core_operations = value;
        self
    }

    /// The same budget as the core states it.
    ///
    /// One mapping rather than two: composition charges against it and so does the block-axis flow, and a second spelling of the same correspondence would be a second place for it to drift.
    pub(crate) const fn core(self) -> jlreq_core::CompositionLimits {
        jlreq_core::CompositionLimits::DEFAULT
            .with_max_clusters(self.glyphs)
            .with_max_break_candidates(self.runs)
            .with_max_constructs(self.constructs)
            .with_max_tab_stops(self.constructs)
            .with_max_search_transitions(self.core_operations)
    }
}

impl Default for ResourceLimits {
    fn default() -> Self {
        Self::DEFAULT
    }
}

/// The size a ruby annotation is set at, one em per axis.
///
/// JLReq §3.3.3 names two.
/// The principal one is half the base size,
/// [`Self::HALF`].
/// The other is 三分ルビ, [`Self::THIRD`], whose block extent is half the base em and whose **inline** extent is a third — a reading that is condensed, not merely small, which is why one scalar cannot state it and [`GlyphPlacement::inline_size`](crate::GlyphPlacement::inline_size) exists.
///
/// The specification closes neither set: for headings at twelve points or more it says only that the ruby "is generally smaller than half the size of the base characters", with no ratio given.
/// So this states a size rather than selecting from a list, and [`Self::try_new`] is that third case.
///
/// Held in units of 1/720 of the base em, which is [ADR 0007](https://github.com/34dipity/jlreq/blob/main/docs/adr/0007-two-scalars-and-the-fixed-point-unit.md)'s unit: the fractions the specification names are halves, thirds, quarters, fifths and eighths, whose lowest common multiple is 120, and 720 keeps a quantity at either named ruby scale exact when it is restated in base ems.
/// Applying that held fraction to the base em chooses the nearest whole 26.6 subpixel, the larger at a tie, and never zero.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct RubyScale {
    pub(crate) inline: InlineFraction,
    pub(crate) block: BlockFraction,
}

impl RubyScale {
    /// §3.3.3's principal ruby size: half the base em on both axes.
    pub const HALF: Self = Self {
        inline: InlineFraction::new(match EM_720.checked_div(2) {
            Some(parts) => parts,
            None => 0,
        }),
        block: BlockFraction::new(match EM_720.checked_div(2) {
            Some(parts) => parts,
            None => 0,
        }),
    };

    /// §3.3.3's 三分ルビ: a third of the base em across the inline axis, half down the block axis.
    pub const THIRD: Self = Self {
        inline: InlineFraction::new(match EM_720.checked_div(3) {
            Some(parts) => parts,
            None => 0,
        }),
        block: BlockFraction::new(match EM_720.checked_div(2) {
            Some(parts) => parts,
            None => 0,
        }),
    };

    /// State a size §3.3.3 does not name, as fractions of the base em.
    ///
    /// Both axes must be finite, positive, and no larger than the base: a reading set wider or taller than the text it annotates is not ruby.
    /// Each fraction is held as the 720th of the base em nearest its exact value, the larger of the two at a tie, and as one 720th where the nearest is none, below `1/1440`.
    /// So the two named sizes round-trip exactly, a third written as `1.0 / 3.0` or to seven places as `0.333_333_3` included, and anything else lands on its nearest 720th.
    /// The rule is published as the reading [em-fraction-rounding](https://github.com/34dipity/jlreq/blob/main/docs/decisions/em-fraction-rounding.md).
    ///
    /// # Errors
    ///
    /// [`LayoutError::InvalidOption`] when an axis is not finite, positive, and at most one.
    pub fn try_new(inline: f32, block: f32) -> Result<Self, LayoutError> {
        Ok(Self {
            inline: InlineFraction::new(fraction_of_em(inline)?),
            block: BlockFraction::new(fraction_of_em(block)?),
        })
    }

    /// The inline-axis em, as a fraction of the base em.
    #[must_use]
    pub fn inline(self) -> f32 {
        fraction_720(self.inline.parts())
    }

    /// The block-axis em, as a fraction of the base em.
    #[must_use]
    pub fn block(self) -> f32 {
        fraction_720(self.block.parts())
    }

    /// This scale's inline axis against a base em in 26.6 units.
    pub(crate) fn resolve_inline(self, base: jlreq_core::InlineExtent) -> jlreq_core::InlineExtent {
        self.inline.resolve(base)
    }

    /// This scale's block axis against a base em in 26.6 units.
    pub(crate) fn resolve_block(self, base: jlreq_core::BlockExtent) -> jlreq_core::BlockExtent {
        self.block.resolve(base)
    }

    pub(crate) fn resolve_block_positive(self, base: Positive26_6) -> Positive26_6 {
        let resolved = self.resolve_block(base.block_extent());
        match Positive26_6::from_raw(crate::units::raw_block_extent(resolved)) {
            Some(value) => value,
            None => base,
        }
    }
}

/// A character set narrower or shorter than the size it is declared at.
///
/// **JLReq describes no such processing.** The vendored specification names neither of the two shapes the trade calls 長体 and 平体, and this type states nothing about Japanese composition: it is the renderer channel [ADR 0033](https://github.com/34dipity/jlreq/blob/main/docs/adr/0033-one-character-size-is-two-numbers.md) built for ruby, offered on an ordinary span.
///
/// That channel is two numbers per character.
/// A renderer sets the face at [`GlyphPlacement::font_size`](crate::GlyphPlacement::font_size) and scales the inline axis by `inline_size / font_size`, so a narrowed character declares the smaller inline fraction and a flattened one the smaller block fraction.
/// Everything downstream follows from the two sizes and needs no further rule: the advance narrows with the em, the cell is the composer's advance, and the boundary amounts Appendix B states "with respect to the corresponding character size" are taken against the axis they stand on.
///
/// Held in the same 1/720 unit `RubyScale` is, for the same reason ([ADR 0007](https://github.com/34dipity/jlreq/blob/main/docs/adr/0007-two-scalars-and-the-fixed-point-unit.md)).
/// Applying it to the declared size follows the same nearest-length rule as `RubyScale`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct GlyphScale {
    pub(crate) inline: InlineFraction,
    pub(crate) block: BlockFraction,
}

impl GlyphScale {
    /// The declared size on both axes: a character the renderer draws as the face states.
    pub const NONE: Self = Self {
        inline: InlineFraction::new(EM_720),
        block: BlockFraction::new(EM_720),
    };

    /// State the two axes as fractions of the declared size.
    ///
    /// Both must be finite, positive and no larger than one: this narrows or flattens a character, and a channel that also enlarged would be a second way to say what [`LayoutOptions::font_size`] and [`crate::SpanStyle::with_font_size`] already say.
    /// Each is held as [`RubyScale::try_new`] holds a fraction: as the nearest 720th of its exact value, the larger of the two at a tie, and as one 720th at the least.
    /// So every `f32` less than half a 720th below one, `0.999_999_94` included, is held as the declared size, and a scale stated with it is [`Self::NONE`].
    ///
    /// # Errors
    ///
    /// [`LayoutError::InvalidOption`] when an axis is not finite, positive, and at most one.
    pub fn try_new(inline: f32, block: f32) -> Result<Self, LayoutError> {
        Ok(Self {
            inline: InlineFraction::new(glyph_fraction(inline)?),
            block: BlockFraction::new(glyph_fraction(block)?),
        })
    }

    /// The inline-axis fraction of the declared size.
    #[must_use]
    pub fn inline(self) -> f32 {
        fraction_720(self.inline.parts())
    }

    /// The block-axis fraction of the declared size.
    #[must_use]
    pub fn block(self) -> f32 {
        fraction_720(self.block.parts())
    }

    /// Whether this scale leaves the character as the face states it.
    #[must_use]
    pub const fn is_none(self) -> bool {
        self.inline.parts() == EM_720 && self.block.parts() == EM_720
    }

    pub(crate) fn resolve_inline(self, base: jlreq_core::InlineExtent) -> jlreq_core::InlineExtent {
        self.inline.resolve(base)
    }

    pub(crate) fn resolve_block(self, base: jlreq_core::BlockExtent) -> jlreq_core::BlockExtent {
        self.block.resolve(base)
    }
}

fn glyph_fraction(value: f32) -> Result<u16, LayoutError> {
    held_fraction(
        value,
        OptionKind::GlyphScale,
        "a glyph axis must be a finite fraction of the declared size, above zero and at most one",
    )
}

fn fraction_of_em(value: f32) -> Result<u16, LayoutError> {
    held_fraction(
        value,
        OptionKind::RubyScale,
        "a ruby axis must be a finite fraction of the base em, above zero and at most one",
    )
}

/// Validated controls for automatic shaping and line layout.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LayoutOptions {
    pub(crate) page_format: Option<crate::PageFormat>,
    pub(crate) line_extent: Positive26_6,
    pub(crate) font_size: Positive26_6,
    pub(crate) writing_mode: WritingMode,
    pub(crate) alignment: Alignment,
    pub(crate) style: jlreq_core::Style,
    pub(crate) language: String,
    pub(crate) base_direction: BaseDirection,
    pub(crate) line_gap: i32,
    pub(crate) tab_width: u16,
    pub(crate) features: Vec<OpenTypeFeature>,
    pub(crate) variations: Vec<FontVariation>,
    pub(crate) widow: Widow,
    pub(crate) first_line_indent: i32,
    pub(crate) tab_stops: Vec<TabStop>,
    pub(crate) ruby_scale: RubyScale,
    pub(crate) limits: ResourceLimits,
}

impl LayoutOptions {
    const DEFAULT_TAB_WIDTH: u16 = 4;

    /// Validate the two required floating-point inputs and quantize them to 26.6.
    ///
    /// The line extent and font size are constructor invariants; every other control has a `with_*` setter and a same-named getter.
    ///
    /// # Errors
    ///
    /// [`LayoutError::InvalidOption`] when either input is not a positive 26.6 fixed-point value.
    pub fn try_new(line_extent: f32, font_size: f32) -> Result<Self, LayoutError> {
        Ok(Self::from_dimensions(
            positive(line_extent, OptionKind::LineExtent)?,
            positive(font_size, OptionKind::FontSize)?,
        ))
    }

    /// Keep the original 26.6 values when reading a replay or setting a page format.
    pub(crate) fn from_dimensions(line_extent: Positive26_6, font_size: Positive26_6) -> Self {
        Self {
            page_format: None,
            line_extent,
            font_size,
            writing_mode: WritingMode::HorizontalTb,
            alignment: Alignment::Justify,
            style: jlreq_core::Style::default(),
            language: "und".to_owned(),
            base_direction: BaseDirection::Auto,
            line_gap: 0,
            tab_width: Self::DEFAULT_TAB_WIDTH,
            features: Vec::new(),
            variations: Vec::new(),
            widow: Widow::Allow,
            first_line_indent: 0,
            tab_stops: Vec::new(),
            ruby_scale: RubyScale::HALF,
            limits: ResourceLimits::default(),
        }
    }

    /// Compose pages with the character size, line measure, and gaps of the supplied grid.
    #[must_use]
    pub fn for_pages(format: crate::PageFormat) -> Self {
        let mut options = Self::from_dimensions(format.measure, format.em);
        options.line_gap = crate::units::raw_block_extent(format.grid.line_gap());
        if let Some(area) = format.parallel_area() {
            options.writing_mode = area.writing_mode();
        }
        options.page_format = Some(format);
        options
    }

    pub(crate) fn check_parallel_area(&self) -> Result<(), LayoutError> {
        if self
            .page_format
            .and_then(crate::PageFormat::parallel_area)
            .is_some_and(|area| area.writing_mode() != self.writing_mode)
        {
            return Err(LayoutError::invalid_option(
                OptionKind::PageFormat,
                "the writing mode must match the parallel note edge",
            ));
        }
        Ok(())
    }

    /// The selected grid, or `None` for continuous text.
    #[must_use]
    pub const fn page_format(&self) -> Option<crate::PageFormat> {
        self.page_format
    }

    /// Set horizontal or vertical writing.
    #[must_use]
    pub const fn with_writing_mode(mut self, value: WritingMode) -> Self {
        self.writing_mode = value;
        self
    }

    /// Set line alignment.
    #[must_use]
    pub const fn with_alignment(mut self, value: Alignment) -> Self {
        self.alignment = value;
        self
    }

    /// Set the complete low-level JLReq policy profile.
    #[must_use]
    pub const fn with_style(mut self, value: jlreq_core::Style) -> Self {
        self.style = value;
        self
    }

    /// Set a BCP 47/OpenType language tag.
    ///
    /// # Errors
    ///
    /// [`LayoutError::InvalidOption`] when `value` is empty or longer than 63 bytes.
    /// The same error refuses any byte outside ASCII alphanumerics and the hyphen.
    pub fn with_language(mut self, value: impl Into<String>) -> Result<Self, LayoutError> {
        let value = value.into();
        if value.is_empty()
            || value.len() > 63
            || !value
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
        {
            return Err(LayoutError::invalid_option(
                OptionKind::Language,
                "language must be a non-empty ASCII language tag of at most 63 bytes",
            ));
        }
        self.language = value;
        Ok(self)
    }

    /// Set paragraph base direction.
    #[must_use]
    pub const fn with_base_direction(mut self, value: BaseDirection) -> Self {
        self.base_direction = value;
        self
    }

    /// Set extra block-axis distance between adjacent lines.
    ///
    /// # Errors
    ///
    /// [`LayoutError::InvalidOption`] when `value` is not a non-negative 26.6 fixed-point value.
    pub fn with_line_gap(mut self, value: f32) -> Result<Self, LayoutError> {
        self.line_gap = non_negative(value, OptionKind::LineGap)?;
        if let Some(format) = self.page_format {
            self.page_format = Some(format.gaps(
                crate::units::block_extent(self.line_gap),
                format.grid.column_gap(),
            )?);
        }
        Ok(self)
    }

    /// Set the tab interval in space cells.
    ///
    /// # Errors
    ///
    /// [`LayoutError::InvalidOption`] when `value` is zero.
    pub fn with_tab_width(mut self, value: u16) -> Result<Self, LayoutError> {
        if value == 0 {
            return Err(LayoutError::invalid_option(
                OptionKind::TabWidth,
                "tab width must be at least one space cell",
            ));
        }
        self.tab_width = value;
        Ok(self)
    }

    /// Add one global OpenType feature.
    #[must_use]
    pub fn with_feature(mut self, value: OpenTypeFeature) -> Self {
        self.features.push(value);
        self
    }

    /// Replace every global OpenType feature.
    /// An empty iterator clears them.
    #[must_use]
    pub fn with_features<I>(mut self, values: I) -> Self
    where
        I: IntoIterator<Item = OpenTypeFeature>,
    {
        self.features = values.into_iter().collect();
        self
    }

    /// Add one global variable-font axis value.
    #[must_use]
    pub fn with_variation(mut self, value: FontVariation) -> Self {
        self.variations.push(value);
        self
    }

    /// Replace every global variable-font axis value.
    /// An empty iterator clears them.
    #[must_use]
    pub fn with_variations<I>(mut self, values: I) -> Self
    where
        I: IntoIterator<Item = FontVariation>,
    {
        self.variations = values.into_iter().collect();
        self
    }

    /// Set the document-wide final-line widow policy.
    #[must_use]
    pub const fn with_widow(mut self, value: Widow) -> Self {
        self.widow = value;
        self
    }

    /// Set the document-wide non-negative first-line indent (字下げ).
    ///
    /// Layout additionally requires the indent to be smaller than the line extent.
    ///
    /// # Errors
    ///
    /// [`LayoutError::InvalidOption`] when `value` is not a non-negative 26.6 fixed-point value.
    pub fn with_first_line_indent(mut self, value: f32) -> Result<Self, LayoutError> {
        self.first_line_indent = non_negative(value, OptionKind::FirstLineIndent)?;
        Ok(self)
    }

    /// Replace the document-wide explicit tab stops.
    ///
    /// Non-empty stops replace the evenly spaced ladder derived from [`with_tab_width`](Self::with_tab_width); an empty iterator restores the ladder.
    /// Stops only apply to paragraphs that contain a tab.
    #[must_use]
    pub fn with_tab_stops<I>(mut self, values: I) -> Self
    where
        I: IntoIterator<Item = TabStop>,
    {
        self.tab_stops = values.into_iter().collect();
        self
    }

    /// Set the size ruby annotations are composed at.
    ///
    /// Ruby only.
    /// §3.3.9 fixes the emphasis dot at half the base and makes it no one's parameter, and a reference mark and a superscript are sized the same way, so this moves the reading and nothing else.
    #[must_use]
    pub const fn with_ruby_scale(mut self, value: RubyScale) -> Self {
        self.ruby_scale = value;
        self
    }

    /// Replace all high-level resource limits.
    #[must_use]
    pub const fn with_limits(mut self, value: ResourceLimits) -> Self {
        self.limits = value;
        self
    }

    /// Available inline length after 26.6 quantization.
    #[must_use]
    pub fn line_extent(&self) -> f32 {
        self.line_extent.to_f32()
    }

    /// Main text size after 26.6 quantization.
    #[must_use]
    pub fn font_size(&self) -> f32 {
        self.font_size.to_f32()
    }

    /// Current writing mode.
    #[must_use]
    pub const fn writing_mode(&self) -> WritingMode {
        self.writing_mode
    }

    /// Current line alignment.
    #[must_use]
    pub const fn alignment(&self) -> Alignment {
        self.alignment
    }

    /// Current low-level JLReq policy profile.
    #[must_use]
    pub const fn style(&self) -> &jlreq_core::Style {
        &self.style
    }

    /// Current shaping language tag.
    #[must_use]
    pub fn language(&self) -> &str {
        &self.language
    }

    /// Current paragraph base direction.
    #[must_use]
    pub const fn base_direction(&self) -> BaseDirection {
        self.base_direction
    }

    /// Current extra block-axis distance between adjacent lines.
    #[must_use]
    pub fn line_gap(&self) -> f32 {
        to_f32(self.line_gap)
    }

    /// Current tab interval in space cells.
    #[must_use]
    pub const fn tab_width(&self) -> u16 {
        self.tab_width
    }

    /// Current global OpenType features, in application order.
    #[must_use]
    pub fn features(&self) -> &[OpenTypeFeature] {
        &self.features
    }

    /// Current global variable-font axis values, in application order.
    #[must_use]
    pub fn variations(&self) -> &[FontVariation] {
        &self.variations
    }

    /// Current document-wide final-line widow policy.
    #[must_use]
    pub const fn widow(&self) -> Widow {
        self.widow
    }

    /// Current document-wide first-line indent after 26.6 quantization.
    #[must_use]
    pub fn first_line_indent(&self) -> f32 {
        to_f32(self.first_line_indent)
    }

    /// Current document-wide explicit tab stops, in application order.
    #[must_use]
    pub fn tab_stops(&self) -> &[TabStop] {
        &self.tab_stops
    }

    /// Current ruby size.
    #[must_use]
    pub const fn ruby_scale(&self) -> RubyScale {
        self.ruby_scale
    }

    /// Current limits.
    #[must_use]
    pub const fn limits(&self) -> ResourceLimits {
        self.limits
    }
}

#[cfg(test)]
mod tests {
    use super::{FontVariation, LayoutOptions, OpenTypeTag, ResourceLimits};

    struct Digest(u64);

    impl core::hash::Hasher for Digest {
        fn finish(&self) -> u64 {
            self.0
        }

        fn write(&mut self, bytes: &[u8]) {
            for &byte in bytes {
                self.0 = (self.0 ^ u64::from(byte)).rotate_left(5);
            }
        }
    }

    #[test]
    fn release_resource_defaults_are_exact_byte_counts() {
        let limits = ResourceLimits::default();
        assert_eq!(limits.max_input_bytes(), 16_777_216);
        assert_eq!(limits.max_fonts(), 256);
        assert_eq!(limits.max_font_bytes(), 536_870_912);
        assert_eq!(limits.max_paragraphs(), 65_536);
        assert_eq!(limits.max_runs(), 262_144);
        assert_eq!(limits.max_glyphs(), 1_000_000);
        assert_eq!(limits.max_constructs(), 4_096);
        assert_eq!(limits.max_core_operations(), 8_000_000);
    }

    #[test]
    fn layout_language_accepts_exactly_the_documented_length_boundary() {
        LayoutOptions::try_new(100.0, 16.0)
            .unwrap()
            .with_language("a".repeat(63))
            .unwrap();
        LayoutOptions::try_new(100.0, 16.0)
            .unwrap()
            .with_language("a".repeat(64))
            .unwrap_err();
        LayoutOptions::try_new(100.0, 16.0)
            .unwrap()
            .with_language("a".repeat(65))
            .unwrap_err();
    }

    #[test]
    fn opentype_tags_accept_only_printable_bytes_and_trailing_padding() {
        for valid in ["wght", "abc ", "a   ", "~~~~"] {
            assert_eq!(
                OpenTypeTag::try_new(valid).unwrap().bytes(),
                valid.as_bytes()
            );
        }
        for invalid in ["abc", "abcde", " abc", "a bc", "    ", "ab\n ", "éab"] {
            assert!(OpenTypeTag::try_new(invalid).is_err(), "{invalid:?}");
        }
    }

    #[test]
    fn font_variations_are_fixed_point_equal_and_hashable() {
        use std::hash::{Hash, Hasher};

        let tag = OpenTypeTag::try_new("wght").unwrap();
        let first = FontVariation::try_new(tag, 650.124).unwrap();
        let same_cell = FontVariation::try_new(tag, 650.125).unwrap();
        let different = FontVariation::try_new(tag, 650.14).unwrap();
        assert_eq!(first.value_26_6(), 41_608_i32);
        assert_eq!(first.value().to_bits(), 650.125_f32.to_bits());
        assert_eq!(first, same_cell);
        assert_ne!(first, different);
        let hash = |value: FontVariation| {
            let mut state = Digest(0xcbf2_9ce4_8422_2325);
            value.hash(&mut state);
            state.finish()
        };
        assert_eq!(hash(first), hash(same_cell));
        assert_ne!(hash(first), hash(different));
    }
}

#[cfg(test)]
mod ruby_scale_tests {
    use super::{EM_720, GlyphScale, RubyScale};

    const fn inline(value: i32) -> jlreq_core::InlineExtent {
        jlreq_core::InlineExtent::from_units(value)
    }

    const fn block(value: i32) -> jlreq_core::BlockExtent {
        jlreq_core::BlockExtent::from_units(value)
    }

    /// The two sizes §3.3.3 names are exact in this unit, which is the whole reason ADR-0007 chose 1/720 of the em rather than a float.
    /// Exactness is claimed in the 1/720 unit, not in `f32`: a third is not a binary fraction, which is the whole reason ADR-0007 picked an integer unit whose lowest common multiple covers what the specification names.
    #[test]
    fn the_two_named_sizes_are_exact() {
        assert_eq!(
            RubyScale::HALF.resolve_inline(inline(i32::from(EM_720))),
            inline(360)
        );
        assert_eq!(
            RubyScale::THIRD.resolve_inline(inline(i32::from(EM_720))),
            inline(240)
        );
        assert_eq!(RubyScale::HALF, RubyScale::HALF);

        assert_eq!(RubyScale::try_new(0.5, 0.5).unwrap(), RubyScale::HALF);
        assert_eq!(
            RubyScale::try_new(1.0 / 3.0, 0.5).unwrap(),
            RubyScale::THIRD
        );

        let step = 1.0 / f32::from(EM_720);
        assert!((RubyScale::HALF.inline() - 0.5).abs() < step);
        assert!((RubyScale::THIRD.inline() - 1.0 / 3.0).abs() < step);
        assert!((RubyScale::THIRD.block() - 0.5).abs() < step);
    }

    /// A base em resolves per axis, and the two named sizes divide a 720-unit em without a remainder — which is what "exact" is claiming.
    #[test]
    fn each_axis_resolves_against_the_base_em_on_its_own() {
        assert_eq!(RubyScale::HALF.resolve_inline(inline(720)), inline(360));
        assert_eq!(RubyScale::HALF.resolve_block(block(720)), block(360));
        assert_eq!(RubyScale::THIRD.resolve_inline(inline(720)), inline(240));
        assert_eq!(RubyScale::THIRD.resolve_block(block(720)), block(360));

        assert_ne!(
            RubyScale::THIRD.resolve_inline(inline(1024)).units(),
            RubyScale::THIRD.resolve_block(block(1024)).units()
        );

        assert_eq!(RubyScale::THIRD.resolve_inline(inline(1024)), inline(341));
        assert_eq!(RubyScale::THIRD.resolve_inline(inline(1025)), inline(342));
        assert_eq!(RubyScale::HALF.resolve_block(block(1025)), block(513));

        assert_eq!(RubyScale::THIRD.resolve_inline(inline(1)), inline(1));
        assert_eq!(
            RubyScale::HALF.resolve_block(block(i32::MAX)),
            block(1_073_741_824)
        );
    }

    /// A ruby larger than its base is not ruby, and neither is one of no size.
    #[test]
    fn a_size_outside_the_base_is_refused() {
        for (inline, block) in [
            (0.0, 0.5),
            (0.5, 0.0),
            (-0.5, 0.5),
            (1.5, 0.5),
            (0.5, 1.5),
            (f32::NAN, 0.5),
            (0.5, f32::INFINITY),
        ] {
            assert!(
                RubyScale::try_new(inline, block).is_err(),
                "({inline}, {block}) was accepted"
            );
        }

        RubyScale::try_new(1.0, 1.0).unwrap();

        let smallest = RubyScale::try_new(1.0 / f32::from(EM_720) / 4.0, 0.5).unwrap();
        assert_eq!(
            smallest.resolve_inline(inline(i32::from(EM_720))),
            inline(1)
        );
    }

    /// Both constructors hold a stated fraction as its nearest 720th, the larger at a tie, and never as none.
    ///
    /// They truncated, so a third written to seven places was 239 units of 1/720 em rather than [`RubyScale::THIRD`]'s 240, and the largest `f32` below one narrowed a character that [`GlyphScale::NONE`] leaves alone.
    #[test]
    fn a_stated_fraction_is_held_as_its_nearest_720th() {
        assert_eq!(
            RubyScale::try_new(0.333_333_3, 0.5).expect("a third is a proportion of the base em"),
            RubyScale::THIRD,
            "a third written to seven places lies less than half a 720th below 240 units"
        );
        assert!(
            GlyphScale::try_new(0.999_999_94, 0.999_999_94)
                .expect("a proportion below one is a glyph scale")
                .is_none(),
            "the largest f32 below one lies less than half a 720th below the declared size"
        );
        for (inline, block, held, why) in [
            (
                0.031_25_f32,
                0.968_75_f32,
                (23_u16, 698_u16),
                "22.5 and 697.5 units are ties, and each rounds up",
            ),
            (
                0.553_472_2,
                0.5,
                (398, 360),
                "an f32 product rounded onto 398.5 is not the exact 398.499_999_05",
            ),
            (
                0.000_694_444_4,
                0.002_083_333_4,
                (1, 2),
                "a nearest of none is one 720th, and just above 1.5 units is two",
            ),
        ] {
            let ruby =
                RubyScale::try_new(inline, block).expect("each row is a proportion of the em");
            let glyph =
                GlyphScale::try_new(inline, block).expect("each row is a proportion of the em");
            assert_eq!(
                (ruby.inline.parts(), ruby.block.parts()),
                held,
                "ruby ({inline}, {block}): {why}"
            );
            assert_eq!(
                (glyph.inline.parts(), glyph.block.parts()),
                held,
                "glyph ({inline}, {block}): {why}"
            );
        }
    }
}
