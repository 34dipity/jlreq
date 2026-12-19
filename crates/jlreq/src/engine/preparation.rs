// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;
use std::sync::Arc;

use harfrust::Direction;
use icu_segmenter::GraphemeClusterSegmenter;
use jlreq_core::{BlockExtent, InlineExtent};
use unicode_bidi::Level;

use super::result::ranges_overlap;
use crate::document::TextRole;
use crate::font::FontSlot;
use crate::{
    Diagnostic, Document, FontId, FontLibrary, FontResource, FontSlant, FontStyle, FontVariation,
    LayoutError, LayoutOptions, OpenTypeFeature, Resource, ResourceLimits, SpanStyle, WritingMode,
};

#[derive(Debug)]
pub(super) struct CallState {
    pub(super) runs: usize,
    glyphs: usize,
    core_operations: usize,
    max_runs: usize,
    max_glyphs: usize,
    pub(super) used_fonts: BTreeMap<FontSlot, FontId>,
    pub(super) diagnostics: Vec<Diagnostic>,
    pub(super) font_candidates: BTreeMap<FontCandidateKey, Arc<[FontId]>>,
    pub(super) font_selections: BTreeMap<FontSelectionKey, (FontId, bool)>,
    pub(super) reported_families: BTreeSet<String>,
    #[cfg(test)]
    pub(super) shape_calls: usize,
}

impl CallState {
    pub(super) const fn new(options: &LayoutOptions) -> Self {
        Self {
            runs: 0,
            glyphs: 0,
            core_operations: 0,
            max_runs: options.limits.runs,
            max_glyphs: options.limits.glyphs,
            used_fonts: BTreeMap::new(),
            diagnostics: Vec::new(),
            font_candidates: BTreeMap::new(),
            font_selections: BTreeMap::new(),
            reported_families: BTreeSet::new(),
            #[cfg(test)]
            shape_calls: 0,
        }
    }

    pub(super) const fn charge_run(&mut self) -> Result<(), LayoutError> {
        charge_count(&mut self.runs, 1, Resource::Runs, self.max_runs)
    }

    pub(super) const fn charge_glyphs(&mut self, amount: usize) -> Result<(), LayoutError> {
        charge_count(&mut self.glyphs, amount, Resource::Glyphs, self.max_glyphs)
    }

    pub(super) fn core_limits(
        &self,
        limits: ResourceLimits,
    ) -> Result<jlreq_core::CompositionLimits, LayoutError> {
        let remaining = limits
            .core_operations
            .checked_sub(self.core_operations)
            .ok_or_else(|| {
                LayoutError::resource(
                    Resource::CoreOperations,
                    limits.core_operations,
                    self.core_operations,
                )
            })?;
        Ok(limits.core().with_max_search_transitions(remaining))
    }

    pub(super) fn charge_core_operations(
        &mut self,
        amount: usize,
        limits: ResourceLimits,
    ) -> Result<(), LayoutError> {
        self.core_operations = limits
            .core()
            .charge_search_transitions(self.core_operations, amount)
            .map_err(map_core_resource_error)?;
        Ok(())
    }

    pub(super) fn core_error(
        &self,
        error: jlreq_core::ComposeError,
        limits: ResourceLimits,
    ) -> LayoutError {
        let Some((jlreq_core::CompositionResource::SearchTransitions, _, observed)) =
            error.resource_limit()
        else {
            return map_core_resource_error(error);
        };
        match limits
            .core()
            .charge_search_transitions(self.core_operations, observed)
        {
            Err(budget_error) => map_core_resource_error(budget_error),
            Ok(total_observed) => LayoutError::resource(
                Resource::CoreOperations,
                limits.core_operations,
                total_observed,
            ),
        }
    }

    #[cfg(test)]
    pub(super) const fn charge_shape(&mut self) {
        self.shape_calls = self
            .shape_calls
            .checked_add(1)
            .expect("the fixture counts every shaping call");
    }
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct FontCandidateKey {
    families: Vec<String>,
    weight: u16,
    width: u16,
    slant: u8,
}

impl FontCandidateKey {
    pub(super) fn new(style: &EffectiveStyle) -> Self {
        let slant = match style.font_style.slant() {
            FontSlant::Normal => 0,
            FontSlant::Italic => 1,
            FontSlant::Oblique => 2,
        };
        Self {
            families: style.families.clone(),
            weight: style.font_style.weight(),
            width: style.font_style.width(),
            slant,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct FontSelectionKey {
    text: String,
    candidates: FontCandidateKey,
    size: BlockExtent,
    direction: u8,
    language: String,
    features: Vec<([u8; 4], u32)>,
    global_variations: Vec<([u8; 4], i32)>,
    span_variations: Vec<([u8; 4], i32)>,
}

impl FontSelectionKey {
    pub(super) fn new(
        text: &str,
        style: &EffectiveStyle,
        direction: Direction,
        candidates: FontCandidateKey,
    ) -> Self {
        let direction = match direction {
            Direction::Invalid => 0,
            Direction::LeftToRight => 1,
            Direction::RightToLeft => 2,
            Direction::TopToBottom => 3,
            Direction::BottomToTop => 4,
        };
        Self {
            text: text.to_owned(),
            candidates,
            size: style.size,
            direction,
            language: style.language.clone(),
            features: style
                .features
                .iter()
                .map(|feature| (feature.tag().bytes(), feature.value()))
                .collect(),
            global_variations: style
                .global_variations
                .iter()
                .map(|variation| (variation.tag().bytes(), variation.value_26_6()))
                .collect(),
            span_variations: style
                .span_variations
                .iter()
                .map(|variation| (variation.tag().bytes(), variation.value_26_6()))
                .collect(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct EffectiveStyle {
    pub(super) families: Vec<String>,
    pub(super) font_style: FontStyle,
    pub(super) size: BlockExtent,
    pub(super) language: String,
    pub(super) features: Vec<OpenTypeFeature>,
    global_variations: Vec<FontVariation>,
    span_variations: Vec<FontVariation>,
    pub(super) role: TextRole,
    pub(super) frame: crate::MetricsFrame,
    pub(super) inline_em: InlineExtent,
}

impl EffectiveStyle {
    pub(super) fn annotation_span(&self, size: BlockExtent) -> Result<SpanStyle, LayoutError> {
        let font_size = crate::units::Positive26_6::from_core_block(size).ok_or_else(|| {
            LayoutError::invalid_option(
                crate::OptionKind::FontSize,
                "an annotation needs a positive block size",
            )
        })?;
        Ok(SpanStyle {
            families: self.families.clone(),
            font_style: self.font_style,
            font_size: Some(font_size),
            language: Some(self.language.clone()),
            features: self.features.clone(),
            variations: self.span_variations.clone(),
            ..SpanStyle::plain()
        })
    }
}

pub(super) struct StyleResolver<'a> {
    spans: &'a [(Range<usize>, SpanStyle)],
    next: usize,
    base: Arc<EffectiveStyle>,
    selected: Option<(usize, Arc<EffectiveStyle>)>,
}

impl<'a> StyleResolver<'a> {
    pub(super) fn new(
        spans: &'a [(Range<usize>, SpanStyle)],
        options: &LayoutOptions,
        global_offset: usize,
    ) -> Self {
        Self {
            spans,
            next: spans.partition_point(|(range, _)| range.end <= global_offset),
            base: Arc::new(base_effective_style(options)),
            selected: None,
        }
    }

    pub(super) fn resolve(
        &mut self,
        global: &Range<usize>,
    ) -> Result<Arc<EffectiveStyle>, LayoutError> {
        let expired = self
            .spans
            .iter()
            .skip(self.next)
            .take_while(|(range, _)| range.end <= global.start)
            .count();
        if expired != 0 {
            self.next = self
                .next
                .checked_add(expired)
                .ok_or_else(|| super::bidi::invalid_state(global.clone()))?;
            self.selected = None;
        }
        let Some((range, style)) = self.spans.get(self.next) else {
            return Ok(Arc::clone(&self.base));
        };
        if !ranges_overlap(range, global) {
            return Ok(Arc::clone(&self.base));
        }
        if range.start > global.start || range.end < global.end {
            return Err(LayoutError::invalid_document(
                "document.span-splits-grapheme",
                Some(global.clone()),
                "a span boundary must not split a grapheme cluster",
            ));
        }
        if let Some((index, selected)) = &self.selected
            && *index == self.next
        {
            return Ok(Arc::clone(selected));
        }
        let selected = Arc::new(span_effective_style(&self.base, style));
        self.selected = Some((self.next, Arc::clone(&selected)));
        Ok(selected)
    }
}

#[derive(Debug)]
pub(super) struct GraphemeItem {
    pub(super) range: Range<usize>,
    pub(super) level: Level,
    pub(super) script: ScriptClass,
    pub(super) direction: Direction,
    pub(super) font_id: FontId,
    pub(super) effective: Arc<EffectiveStyle>,
    pub(super) is_tab: bool,
}

impl GraphemeItem {
    pub(super) fn same_run(&self, other: &Self) -> bool {
        self.font_id == other.font_id
            && self.level == other.level
            && self.script == other.script
            && self.direction == other.direction
            && (Arc::ptr_eq(&self.effective, &other.effective) || self.effective == other.effective)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ScriptClass {
    Japanese,
    Latin,
    Rtl,
    Emoji,
    Other,
}

#[derive(Debug, Clone)]
pub(super) struct RawGlyph {
    pub(super) font_id: FontId,
    pub(super) glyph_id: u32,
    pub(super) cluster: usize,
    pub(super) x_advance: i32,
    pub(super) y_advance: i32,
    pub(super) x_offset: i32,
    pub(super) y_offset: i32,
}

impl RawGlyph {
    pub(super) const fn inline_advance(&self, direction: Direction) -> InlineExtent {
        crate::units::inline_extent(match direction {
            Direction::TopToBottom | Direction::BottomToTop => {
                crate::units::advance_magnitude(self.y_advance)
            },
            Direction::Invalid | Direction::LeftToRight | Direction::RightToLeft => {
                crate::units::advance_magnitude(self.x_advance)
            },
        })
    }
}

#[derive(Debug, Clone, Copy)]
struct InlineCondensation {
    inline: InlineExtent,
    block: BlockExtent,
}

impl InlineCondensation {
    fn new(inline: InlineExtent, block: BlockExtent) -> Option<Self> {
        let inline_units = crate::units::raw_inline_extent(inline);
        let block_units = crate::units::raw_block_extent(block);
        (inline_units != block_units && block.is_positive()).then_some(Self { inline, block })
    }

    fn metric(self, value: i32) -> i32 {
        crate::units::scaled_metric(value, self.inline, self.block)
    }

    fn extent(self, value: InlineExtent) -> InlineExtent {
        crate::units::inline_extent(self.metric(crate::units::raw_inline_extent(value)))
    }
}

#[derive(Debug, Clone)]
pub(super) struct PreparedCluster {
    pub(super) range: Range<usize>,
    pub(super) advance: InlineExtent,
    pub(super) size: BlockExtent,
    pub(super) inline_size: InlineExtent,
    pub(super) frame: jlreq_core::Frame,
    pub(super) role: Option<jlreq_core::ClusterRole>,
    pub(super) variations: Arc<[FontVariation]>,
    pub(super) glyphs: Vec<RawGlyph>,
}

#[derive(Debug, Clone)]
pub(super) struct PreparedText {
    pub(super) clusters: Vec<PreparedCluster>,
    pub(super) bidi: super::bidi::ParagraphLevels,
}

fn is_ideograph(text: &str) -> bool {
    let Some(base) = text.chars().next() else {
        return false;
    };
    let scalar = u32::from(base);
    GraphemeClusterSegmenter::new().segment_str(text).nth(1) == Some(text.len())
        && crate::generated::ideograph::RANGES
            .iter()
            .any(|range| (range.first..=range.last).contains(&scalar))
}

impl PreparedText {
    /// A warichu changes its block position between lanes in both writing modes.
    pub(super) fn repeat_line_heads(
        &mut self,
        source: &str,
        layout: &jlreq_core::Layout,
        warichu: &[Range<usize>],
    ) {
        for line in layout.lines() {
            self.repeat_ideograph_at(source, line.range().start);
            if warichu.is_empty() {
                continue;
            }
            for pair in line.clusters().windows(2) {
                if let [base, mark] = pair
                    && base.block() != mark.block()
                    && source.get(mark.range()) == Some("々")
                    && warichu.iter().any(|note| {
                        note.start <= base.range().start && mark.range().end <= note.end
                    })
                {
                    self.repeat_ideograph_at(source, mark.range().start);
                }
            }
        }
    }

    /// B.2 note 14 changes the drawn character at a break.
    /// The mark keeps its own source bytes, placement, and editing cell.
    fn repeat_ideograph_at(&mut self, source: &str, head: usize) {
        if !source
            .get(head..)
            .is_some_and(|tail| tail.starts_with('々'))
        {
            return;
        }
        let at = self
            .clusters
            .partition_point(|cluster| cluster.range.start < head);
        let Some((preceding, rest)) = self.clusters.split_at_mut_checked(at) else {
            return;
        };
        let (Some(base), Some(mark)) = (preceding.last(), rest.first_mut()) else {
            return;
        };
        if base.range.end != head
            || mark.range.start != head
            || source.get(mark.range.clone()) != Some("々")
            || !source.get(base.range.clone()).is_some_and(is_ideograph)
        {
            return;
        }
        let ([original], [target]) = (base.glyphs.as_slice(), mark.glyphs.as_mut_slice()) else {
            return;
        };
        if original.glyph_id != 0 {
            target.font_id.clone_from(&original.font_id);
            target.glyph_id = original.glyph_id;
            mark.variations = Arc::clone(&base.variations);
        }
    }

    pub(super) fn to_core(
        &self,
        source: &str,
        default_size: jlreq_core::Size,
    ) -> Result<jlreq_core::ShapedText, LayoutError> {
        self.to_core_with(source, default_size)
    }

    /// The core text at a stated default em, which `to_core` makes square.
    fn to_core_with(
        &self,
        source: &str,
        size: jlreq_core::Size,
    ) -> Result<jlreq_core::ShapedText, LayoutError> {
        let mut clusters = Vec::with_capacity(self.clusters.len());
        for cluster in &self.clusters {
            let local_size = jlreq_core::Size::new(cluster.inline_size, cluster.size)?;
            let mut core = jlreq_core::Cluster::new(cluster.range.clone(), cluster.advance)
                .with_size(local_size)
                .with_frame(cluster.frame);
            if let Some(role) = cluster.role {
                core = core.with_role(role);
            }
            clusters.push(core);
        }
        Ok(jlreq_core::ShapedText::new(
            source,
            size,
            jlreq_core::Frame::FullEm,
            clusters,
        )?)
    }

    /// Set every cluster inside `range` to half the size it was shaped at.
    ///
    /// JLReq §3.4 sets a 割注 in characters smaller than the text around it, two lanes inside the space one line takes, and `jlreq-core` reserves exactly one em for the pair.
    /// Handing it full-em clusters put two em in that one and each lane on the line beside it.
    ///
    /// Halving is a linear scale of the same outlines, so the cluster's size,
    /// its advance, and each glyph's own advance and offset all halve together;
    /// a renderer draws the glyph at the reported `font_size` and lands on the reported cell.
    /// It is not a reshape: a face whose half-size metrics differ from half its full-size metrics — a hinted bitmap strike, an optical size axis — is measured at the size the caller asked for, which [ADR 0002](../../../docs/adr/0002-caller-supplied-metrics.md) makes the caller's to state.
    /// Odd units truncate.
    pub(super) fn reduce_to_half(&mut self, range: &Range<usize>) {
        const HALVES_PER_WHOLE: i32 = 2;
        for cluster in &mut self.clusters {
            if cluster.range.start < range.start || cluster.range.end > range.end {
                continue;
            }
            cluster.advance = crate::units::half_extent(cluster.advance);
            cluster.size = crate::units::positive_extent(crate::units::half_extent(cluster.size));
            cluster.inline_size =
                crate::units::positive_extent(crate::units::half_extent(cluster.inline_size));
            for glyph in &mut cluster.glyphs {
                glyph.x_advance /= HALVES_PER_WHOLE;
                glyph.y_advance /= HALVES_PER_WHOLE;
                glyph.x_offset /= HALVES_PER_WHOLE;
                glyph.y_offset /= HALVES_PER_WHOLE;
            }
        }
    }

    /// Apply the narrowing a span declared, per cluster.
    ///
    /// A cluster whose two ems differ was shaped at its block em and has to be measured at its inline one: the advance and the glyphs' own inline metrics are the ratio of the two.
    /// The same rule applies to a span's scale and to an annotation association's inherited size.
    ///
    /// A no-op wherever no span declared one, which is every paragraph that does not — a cluster's two ems are equal unless something set them apart.
    pub(super) fn apply_declared_condensation(&mut self, mode: WritingMode) {
        for cluster in &mut self.clusters {
            let Some(scale) = InlineCondensation::new(cluster.inline_size, cluster.size) else {
                continue;
            };
            cluster.advance = scale.extent(cluster.advance);
            for glyph in &mut cluster.glyphs {
                match mode {
                    WritingMode::VerticalRl => {
                        glyph.y_advance = scale.metric(glyph.y_advance);
                        glyph.y_offset = scale.metric(glyph.y_offset);
                    },
                    WritingMode::HorizontalTb => {
                        glyph.x_advance = scale.metric(glyph.x_advance);
                        glyph.x_offset = scale.metric(glyph.x_offset);
                    },
                }
            }
        }
    }

    pub(super) fn is_boundary(&self, offset: usize, source_len: usize) -> bool {
        offset == 0
            || offset == source_len
            || self
                .clusters
                .binary_search_by_key(&offset, |cluster| cluster.range.start)
                .is_ok()
    }

    pub(super) fn cluster_range(&self, range: &Range<usize>) -> Range<usize> {
        let start = self
            .clusters
            .partition_point(|cluster| cluster.range.end <= range.start);
        let end = self
            .clusters
            .partition_point(|cluster| cluster.range.start < range.end);
        start..end
    }
}

#[derive(Debug, Clone)]
pub(super) struct AttachmentShape {
    pub(super) global_ordinal: usize,
    pub(super) base: Range<usize>,
    pub(super) text: AttachmentText,
}

#[derive(Debug, Clone)]
pub(super) enum AttachmentText {
    Uniform(PreparedText),
    Emphasis(BTreeMap<(usize, usize, InlineExtent, BlockExtent), PreparedText>),
}

impl AttachmentShape {
    pub(super) fn prepared_for(
        &self,
        size: jlreq_core::Size,
        base: &Range<usize>,
    ) -> Result<&PreparedText, LayoutError> {
        match &self.text {
            AttachmentText::Uniform(prepared) => Ok(prepared),
            AttachmentText::Emphasis(variants) => variants
                .get(&(base.start, base.end, size.inline(), size.block()))
                .ok_or_else(|| {
                    LayoutError::invalid_document(
                        "shaping.emphasis-size",
                        Some(self.base.clone()),
                        "the emphasis mark has no shape at its reserved base-relative size",
                    )
                }),
        }
    }
}

pub(super) const fn emphasis_size(
    base: jlreq_core::Size,
) -> Result<jlreq_core::Size, jlreq_core::InputError> {
    jlreq_core::Size::new(
        base.inline().half_rounded_up(),
        base.block().half_rounded_up(),
    )
}

#[cfg(kani)]
mod kani_laws;

#[cfg(test)]
#[cfg(jlreq_lean_vectors)]
mod lean_vectors;

#[derive(Debug, Clone)]
pub(super) struct ParagraphSegment {
    pub(super) content: Range<usize>,
}

pub(super) fn validate_call(
    document: &Document,
    fonts: &FontLibrary,
    options: &LayoutOptions,
) -> Result<(), LayoutError> {
    if fonts.is_empty() {
        return Err(LayoutError::NoFonts);
    }
    options.check_parallel_area()?;
    let input_limit = options.limits.input_bytes;
    let mut bytes = document.text.len();
    if let Some(copy) = document.page_labels() {
        for title in [copy.odd.as_deref(), copy.even.as_deref()]
            .into_iter()
            .flatten()
        {
            bytes = bytes.checked_add(title.len()).ok_or_else(|| {
                LayoutError::resource(Resource::InputBytes, input_limit, usize::MAX)
            })?;
        }
    }
    check_limit(Resource::InputBytes, input_limit, bytes)?;
    check_limit(Resource::Fonts, options.limits.fonts, fonts.len())?;
    let font_bytes = fonts
        .fonts()
        .iter()
        .try_fold(0_usize, |sum, font| sum.checked_add(font.bytes().len()))
        .ok_or_else(|| {
            LayoutError::resource(Resource::FontBytes, options.limits.font_bytes, usize::MAX)
        })?;
    check_limit(Resource::FontBytes, options.limits.font_bytes, font_bytes)?;
    let notes = document
        .blocks
        .iter()
        .filter_map(crate::DocumentBlock::note_anchor)
        .count();
    if options.page_format.is_none()
        && (notes != 0
            || !document.images.is_empty()
            || !document.tables.is_empty()
            || document.page_labels().is_some())
    {
        return Err(LayoutError::invalid_document(
            "document.requires-pages",
            None,
            "anchored objects and labels require a page grid",
        ));
    }
    let limit = options.limits.constructs;
    let count = document
        .constructs
        .len()
        .checked_add(document.images.len())
        .and_then(|n| n.checked_add(notes))
        .and_then(|n| n.checked_add(document.tables.len()))
        .ok_or_else(|| LayoutError::resource(Resource::Constructs, limit, usize::MAX))?;
    check_limit(Resource::Constructs, limit, count)
}

/// Record the exact charge for diagnostics whenever the counter can hold it.
const fn charge_count(
    current: &mut usize,
    amount: usize,
    resource: Resource,
    limit: usize,
) -> Result<(), LayoutError> {
    let Some(total) = current.checked_add(amount) else {
        return Err(LayoutError::resource(resource, limit, usize::MAX));
    };
    *current = total;
    check_limit(resource, limit, total)
}

pub(super) const fn check_limit(
    resource: Resource,
    limit: usize,
    observed: usize,
) -> Result<(), LayoutError> {
    if observed > limit {
        Err(LayoutError::resource(resource, limit, observed))
    } else {
        Ok(())
    }
}

pub(super) const fn map_core_resource_error(error: jlreq_core::ComposeError) -> LayoutError {
    let Some((resource, limit, observed)) = error.resource_limit() else {
        return LayoutError::CoreComposition(error);
    };
    let Some(resource) = high_level_resource(resource) else {
        return LayoutError::CoreComposition(error);
    };
    LayoutError::resource(resource, limit, observed)
}

const fn high_level_resource(resource: jlreq_core::CompositionResource) -> Option<Resource> {
    match resource {
        jlreq_core::CompositionResource::Clusters => Some(Resource::Glyphs),
        jlreq_core::CompositionResource::BreakCandidates => Some(Resource::Runs),
        jlreq_core::CompositionResource::Constructs | jlreq_core::CompositionResource::TabStops => {
            Some(Resource::Constructs)
        },
        jlreq_core::CompositionResource::SearchTransitions => Some(Resource::CoreOperations),
        _ => None,
    }
}

#[cfg(test)]
fn effective_style(
    global: &Range<usize>,
    spans: &[(Range<usize>, SpanStyle)],
    options: &LayoutOptions,
) -> Result<EffectiveStyle, LayoutError> {
    let mut selected = None;
    for (range, style) in spans {
        if ranges_overlap(range, global) {
            if range.start > global.start || range.end < global.end {
                return Err(LayoutError::invalid_document(
                    "document.span-splits-grapheme",
                    Some(global.clone()),
                    "a span boundary must not split a grapheme cluster",
                ));
            }
            selected = Some(style);
            break;
        }
    }
    let base = base_effective_style(options);
    Ok(selected.map_or_else(|| base.clone(), |style| span_effective_style(&base, style)))
}

fn base_effective_style(options: &LayoutOptions) -> EffectiveStyle {
    EffectiveStyle {
        families: Vec::new(),
        font_style: FontStyle::NORMAL,
        size: options.font_size.block_extent(),
        language: options.language.clone(),
        features: options.features.clone(),
        global_variations: options.variations.clone(),
        span_variations: Vec::new(),
        role: TextRole::Text,
        frame: crate::MetricsFrame::Auto,
        inline_em: options.font_size.inline_extent(),
    }
}

fn span_effective_style(base: &EffectiveStyle, style: &SpanStyle) -> EffectiveStyle {
    let mut result = base.clone();
    result.families.clone_from(&style.families);
    result.font_style = style.font_style;
    result.size = style
        .font_size
        .map_or(base.size, crate::units::Positive26_6::block_extent);
    if let Some(language) = &style.language {
        result.language.clone_from(language);
    }
    result.features.extend_from_slice(&style.features);
    result.span_variations.clone_from(&style.variations);
    result.role = style.role;
    result.frame = style.frame;

    let declared_block = result.size;
    let declared_inline = crate::units::inline_from_block(declared_block);
    result.size = style.scale.resolve_block(declared_block);
    result.inline_em = style.scale.resolve_inline(declared_inline);
    result
}

pub(super) fn resolved_variations(
    style: &EffectiveStyle,
    resource: &FontResource,
) -> Arc<[FontVariation]> {
    let mut merged = Vec::with_capacity(style.global_variations.len());
    overlay_variations(&mut merged, &style.global_variations);
    overlay_variations(&mut merged, resource.default_variations());
    overlay_variations(&mut merged, &style.span_variations);
    Arc::from(merged)
}

fn overlay_variations(merged: &mut Vec<FontVariation>, layer: &[FontVariation]) {
    for variation in layer {
        if let Some(index) = merged
            .iter()
            .position(|existing| existing.tag() == variation.tag())
        {
            merged.remove(index);
        }
        merged.push(*variation);
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use harfrust::Direction;
    use unicode_bidi::Level;

    use super::{
        CallState, EffectiveStyle, GraphemeItem, PreparedText, ScriptClass, StyleResolver,
        base_effective_style, check_limit, effective_style, high_level_resource,
        resolved_variations, span_effective_style,
    };
    use crate::document::TextRole;
    use crate::engine::fixtures::{cluster, fixture_fonts, raw};
    use crate::engine::result::diagnostic_severity;
    use crate::{
        DiagnosticSeverity, FontId, FontStyle, FontVariation, LayoutOptions, OpenTypeFeature,
        Resource, SpanStyle,
    };

    fn effective(size: i32) -> EffectiveStyle {
        EffectiveStyle {
            families: vec!["Primary".into()],
            font_style: FontStyle::NORMAL,
            size: crate::units::block_extent(size),
            language: "und".into(),
            features: Vec::new(),
            global_variations: Vec::new(),
            span_variations: Vec::new(),
            role: TextRole::Text,
            frame: crate::MetricsFrame::Auto,
            inline_em: crate::units::inline_extent(size),
        }
    }

    fn grapheme(font_id: &FontId) -> GraphemeItem {
        GraphemeItem {
            range: 0..1,
            level: Level::ltr(),
            script: ScriptClass::Latin,
            direction: Direction::LeftToRight,
            font_id: font_id.clone(),
            effective: Arc::new(effective(1024)),
            is_tab: false,
        }
    }

    #[test]
    fn repeated_base_is_a_unified_ideograph_without_compatibility_folding() {
        for text in ["国", "𠀀", "國\u{e0101}", "\u{fa0e}", "\u{33479}"] {
            assert!(super::is_ideograph(text), "{text:?}");
        }
        for text in [
            "\u{fa10}",
            "\u{2f800}",
            "々",
            "〻",
            "あ",
            "A",
            "",
            "国語",
            "国A",
        ] {
            assert!(!super::is_ideograph(text), "{text:?}");
        }
    }

    #[test]
    fn style_resolver_scans_forward_and_shares_one_effective_style_per_span() {
        let options = LayoutOptions::try_new(300.0, 16.0).unwrap();
        let spans = vec![
            (1..3, SpanStyle::plain().with_family("First")),
            (4..6, SpanStyle::plain().with_family("Second")),
        ];
        let mut resolver = StyleResolver::new(&spans, &options, 0);

        let base = resolver.resolve(&(0..1)).unwrap();
        let first_left = resolver.resolve(&(1..2)).unwrap();
        let first_right = resolver.resolve(&(2..3)).unwrap();
        let between = resolver.resolve(&(3..4)).unwrap();
        let second = resolver.resolve(&(4..5)).unwrap();

        assert!(Arc::ptr_eq(&first_left, &first_right));
        assert!(Arc::ptr_eq(&base, &between));
        assert_eq!(first_left.families, ["First"]);
        assert_eq!(second.families, ["Second"]);
        assert_eq!(resolver.next, 1);
    }

    #[test]
    fn maximum_run_and_glyph_limits_still_reject_unrepresentable_totals() {
        let mut options = LayoutOptions::try_new(100.0, 16.0).unwrap();
        options.limits.runs = usize::MAX;
        options.limits.glyphs = usize::MAX;
        let mut call = CallState::new(&options);
        call.runs = usize::MAX;
        call.charge_glyphs(usize::MAX).unwrap();
        let results = (call.charge_run(), call.charge_glyphs(1));
        assert!(matches!(results, (Err(_), Err(_))), "{results:?}");
        assert_eq!(results.0.unwrap_err().code(), "limit.runs");
        assert_eq!(results.1.unwrap_err().code(), "limit.glyphs");
    }

    #[test]
    fn call_charges_are_inclusive_and_accumulate() {
        let mut options = LayoutOptions::try_new(100.0, 16.0).unwrap();
        options.limits.runs = 1;
        options.limits.glyphs = 3;
        let mut call = CallState::new(&options);
        call.charge_run().unwrap();
        assert_eq!(call.runs, 1);
        assert_eq!(call.charge_run().unwrap_err().code(), "limit.runs");
        call.charge_glyphs(2).unwrap();
        assert_eq!(call.glyphs, 2);
        assert_eq!(call.charge_glyphs(2).unwrap_err().code(), "limit.glyphs");
        assert_eq!(call.glyphs, 4);
    }

    #[test]
    fn run_identity_checks_every_shaping_dimension() {
        let (_, first, second) = fixture_fonts();
        let base = grapheme(&first);
        assert!(base.same_run(&grapheme(&first)));

        let mut changed = grapheme(&second);
        assert!(!base.same_run(&changed));
        changed = grapheme(&first);
        changed.level = Level::rtl();
        assert!(!base.same_run(&changed));
        changed = grapheme(&first);
        changed.level = Level::new(2).expect("valid nested LTR level");
        assert!(!base.same_run(&changed));
        changed = grapheme(&first);
        changed.script = ScriptClass::Japanese;
        assert!(!base.same_run(&changed));
        changed = grapheme(&first);
        changed.direction = Direction::RightToLeft;
        assert!(!base.same_run(&changed));
        changed = grapheme(&first);
        Arc::make_mut(&mut changed.effective).size = crate::units::block_extent(2048);
        assert!(!base.same_run(&changed));
    }

    #[test]
    fn doubling_signed_metrics_preserves_the_sign_at_both_limits() {
        let scale = super::InlineCondensation::new(
            crate::units::inline_extent(2),
            crate::units::block_extent(1),
        )
        .unwrap();
        for (amount, expected) in [
            (i32::MIN, i32::MIN),
            (-1_073_741_825_i32, i32::MIN),
            (-1_073_741_824_i32, i32::MIN),
            (-17_i32, -34_i32),
            (0_i32, 0_i32),
            (1_073_741_823_i32, 2_147_483_646_i32),
            (1_073_741_824_i32, i32::MAX),
            (i32::MAX, i32::MAX),
        ] {
            assert_eq!(scale.metric(amount), expected, "{amount}");
        }
    }

    #[test]
    fn minimum_advance_has_a_representable_magnitude_on_both_axes() {
        let (_, id, _) = fixture_fonts();
        let mut measured = raw(&id);
        measured.x_advance = i32::MIN;
        measured.y_advance = i32::MIN;
        for direction in [Direction::LeftToRight, Direction::TopToBottom] {
            assert_eq!(
                measured.inline_advance(direction),
                crate::units::inline_extent(i32::MAX)
            );
        }
    }

    #[test]
    fn raw_advances_and_prepared_boundaries_are_directional_and_half_open() {
        let (_, id, _) = fixture_fonts();
        let glyph = raw(&id);
        assert_eq!(
            glyph.inline_advance(Direction::LeftToRight),
            crate::units::inline_extent(256)
        );
        assert_eq!(
            glyph.inline_advance(Direction::RightToLeft),
            crate::units::inline_extent(256)
        );
        assert_eq!(
            glyph.inline_advance(Direction::TopToBottom),
            crate::units::inline_extent(384)
        );
        assert_eq!(
            glyph.inline_advance(Direction::BottomToTop),
            crate::units::inline_extent(384)
        );

        let prepared = PreparedText {
            clusters: vec![cluster(2..4, &id), cluster(4..6, &id)],
            bidi: crate::engine::bidi::ParagraphLevels::empty(),
        };
        assert!(prepared.is_boundary(0, 8));
        assert!(prepared.is_boundary(8, 8));
        assert!(prepared.is_boundary(2, 8));
        assert!(prepared.is_boundary(4, 8));
        assert!(!prepared.is_boundary(1, 8));
        assert!(!prepared.is_boundary(6, 8));
    }

    #[test]
    fn limits_core_resources_and_severities_map_without_collapsing() {
        check_limit(Resource::Runs, 2, 2).unwrap();
        let error = check_limit(Resource::Runs, 2, 3).unwrap_err();
        assert_eq!(error.code(), "limit.runs");
        assert_eq!(
            high_level_resource(jlreq_core::CompositionResource::Clusters),
            Some(Resource::Glyphs)
        );
        assert_eq!(
            high_level_resource(jlreq_core::CompositionResource::BreakCandidates),
            Some(Resource::Runs)
        );
        assert_eq!(
            high_level_resource(jlreq_core::CompositionResource::Constructs),
            Some(Resource::Constructs)
        );
        assert_eq!(
            high_level_resource(jlreq_core::CompositionResource::TabStops),
            Some(Resource::Constructs)
        );
        assert_eq!(
            high_level_resource(jlreq_core::CompositionResource::SearchTransitions),
            Some(Resource::CoreOperations)
        );
        assert_eq!(
            diagnostic_severity(jlreq_core::Severity::Info),
            DiagnosticSeverity::Info
        );
        assert_eq!(
            diagnostic_severity(jlreq_core::Severity::Warning),
            DiagnosticSeverity::Warning
        );
        assert_eq!(
            diagnostic_severity(jlreq_core::Severity::Error),
            DiagnosticSeverity::Error
        );
    }

    #[test]
    fn effective_style_rejects_both_sides_of_a_split_grapheme_and_merges_values() {
        let feature = OpenTypeFeature::new(crate::OpenTypeTag::try_new("liga").unwrap(), 0);
        let variation =
            FontVariation::try_new(crate::OpenTypeTag::try_new("wght").unwrap(), 515.0).unwrap();
        let options = LayoutOptions::try_new(100.0, 16.0)
            .unwrap()
            .with_language("en")
            .unwrap()
            .with_feature(feature)
            .with_variation(variation);

        let left = vec![(2..4, SpanStyle::plain())];
        assert_eq!(
            effective_style(&(1..3), &left, &options)
                .unwrap_err()
                .code(),
            "document.span-splits-grapheme"
        );
        let right = vec![(0..2, SpanStyle::plain())];
        assert_eq!(
            effective_style(&(1..3), &right, &options)
                .unwrap_err()
                .code(),
            "document.span-splits-grapheme"
        );

        let span_feature = OpenTypeFeature::new(crate::OpenTypeTag::try_new("kern").unwrap(), 0);
        let span_variation =
            FontVariation::try_new(crate::OpenTypeTag::try_new("wdth").unwrap(), 90.0).unwrap();
        let span = SpanStyle::plain()
            .with_family("Secondary")
            .with_font_style(FontStyle::new(600, 90, crate::FontSlant::Italic))
            .with_font_size(18.0)
            .unwrap()
            .with_language("ja")
            .unwrap()
            .with_feature(span_feature)
            .with_variation(span_variation)
            .with_role(TextRole::Formula);
        let merged = effective_style(&(1..3), &[(0..4, span)], &options).unwrap();
        assert_eq!(merged.families, ["Secondary"]);
        assert_eq!(merged.size, crate::units::block_extent(18 * 64));
        assert_eq!(merged.language, "ja");
        assert_eq!(merged.features, [feature, span_feature]);
        assert_eq!(merged.global_variations, [variation]);
        assert_eq!(merged.span_variations, [span_variation]);
        assert_eq!(merged.role, TextRole::Formula);
    }

    #[test]
    fn variation_layers_merge_by_tag_in_global_system_span_order() {
        let variation = |tag, value| {
            FontVariation::try_new(crate::OpenTypeTag::try_new(tag).unwrap(), value).unwrap()
        };
        let options = LayoutOptions::try_new(100.0, 16.0)
            .unwrap()
            .with_variation(variation("wght", 400.0))
            .with_variation(variation("wdth", 90.0))
            .with_variation(variation("wght", 500.0));
        let span = SpanStyle::plain()
            .with_variation(variation("wdth", 80.0))
            .with_variation(variation("wght", 700.0));
        let style = span_effective_style(&base_effective_style(&options), &span);
        let (fonts, first, _) = fixture_fonts();
        let mut resource = fonts.get(&first).unwrap().clone();
        resource.default_variations = vec![variation("wght", 600.0), variation("opsz", 12.0)];

        let resolved = resolved_variations(&style, &resource);
        assert_eq!(
            resolved
                .iter()
                .map(|value| (value.tag().bytes(), value.value_26_6()))
                .collect::<Vec<_>>(),
            [
                (*b"opsz", 12_i32 * 64_i32),
                (*b"wdth", 80_i32 * 64_i32),
                (*b"wght", 700_i32 * 64_i32),
            ]
        );
    }
}
