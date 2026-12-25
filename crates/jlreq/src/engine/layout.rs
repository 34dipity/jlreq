// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::collections::BTreeMap;
use std::fmt;
use std::ops::Range;
use std::sync::Arc;

use harfrust::{
    Direction, Feature, Language, ShapeOptions, ShaperData, ShaperInstance, UnicodeBuffer,
    Variation,
};
use icu_segmenter::GraphemeClusterSegmenter;
use unicode_bidi::{Level, ParagraphBidiInfo};

use super::lowering::{
    RubyRunSource, annotation_options, collect_breaks, collect_tab_stops, document_bytes,
    paragraph_bytes, paragraph_segments, paragraph_style_for, ruby_annotation_options, ruby_runs,
};
use super::preparation::{
    AttachmentShape, AttachmentText, CallState, EffectiveStyle, FontCandidateKey, FontSelectionKey,
    GraphemeItem, PreparedCluster, PreparedText, RawGlyph, ScriptClass, StyleResolver, check_limit,
    emphasis_size, resolved_variations, validate_call,
};
use super::result::{
    LineMapping, advance_block, diagnostic_severity, map_core_lines, next_paragraph_block_offset,
    ranges_overlap,
};
use super::shaping::{
    ShapedRun, SpanText, aggregate_run, script_class, sentence_boundaries, shape_direction,
};
use crate::document::DocumentConstruct;
use crate::font::FontSlot;
use crate::trace::{DocumentTrace, Fact, RunDirection, Script, Site};
use crate::{
    Alignment, BaseDirection, Diagnostic, DiagnosticSeverity, Document, DocumentBuilder, FontId,
    FontLibrary, FontResource, FontVariation, LayoutError, LayoutOptions, OpenTypeFeature, Point,
    Resource, SpanStyle, TextLayout, TextLine, WritingMode,
};

#[cfg(kani)]
mod kani_laws;

mod footnotes;
mod labels;

#[cfg(test)]
mod reachability;

struct FontCache {
    bytes: Arc<[u8]>,
    face_index: u32,
    shaper_data: Arc<ShaperData>,
}

fn take_reserved_unicode_buffer(
    loan: &mut Option<UnicodeBuffer>,
    codepoints: usize,
) -> Result<UnicodeBuffer, LayoutError> {
    let mut buffer = loan.take().unwrap_or_default();
    buffer.clear();
    reservation_result(buffer.reserve(codepoints), codepoints)?;
    Ok(buffer)
}

const fn reservation_result(
    accepted: bool,
    requested_codepoints: usize,
) -> Result<(), LayoutError> {
    if accepted {
        Ok(())
    } else {
        Err(LayoutError::ShapingBufferReservation {
            requested_codepoints,
        })
    }
}

#[derive(Clone, Copy)]
struct HarfRustClusters {
    limit: usize,
    observed: usize,
}

impl HarfRustClusters {
    fn new(observed: usize) -> Self {
        let limit = match usize::try_from(u32::MAX) {
            Ok(limit) => limit,
            Err(_) => usize::MAX,
        };
        Self { limit, observed }
    }

    fn encode(self, offset: usize) -> Result<u32, LayoutError> {
        match u32::try_from(offset) {
            Ok(cluster) => Ok(cluster),
            Err(_) => Err(self.error()),
        }
    }

    fn decode(self, cluster: u32) -> Result<usize, LayoutError> {
        match usize::try_from(cluster) {
            Ok(cluster) => Ok(cluster),
            Err(_) => Err(self.error()),
        }
    }

    const fn error(self) -> LayoutError {
        LayoutError::resource(Resource::InputBytes, self.limit, self.observed)
    }
}

fn font_ref(bytes: &[u8], face_index: u32) -> Result<harfrust::FontRef<'_>, LayoutError> {
    match harfrust::FontRef::from_index(bytes, face_index) {
        Ok(font) => Ok(font),
        Err(_) => Err(LayoutError::invalid_font(face_index)),
    }
}

struct ShapeRequest<'a> {
    source: &'a str,
    range: Range<usize>,
    resource: &'a FontResource,
    size: jlreq_core::BlockExtent,
    direction: Direction,
    language: &'a str,
    features: &'a [OpenTypeFeature],
    variations: &'a [FontVariation],
}

struct AnnotationMetrics {
    source: Range<usize>,
    inline: jlreq_core::InlineExtent,
}

struct PrepareRequest<'a> {
    source: &'a str,
    paragraph_index: usize,
    global_offset: usize,
    spans: &'a [(Range<usize>, SpanStyle)],
    inline_sizes: &'a [AnnotationMetrics],
    mandatory_breaks: &'a [usize],
    fonts: &'a FontLibrary,
    options: &'a LayoutOptions,
    diagnostic_range: Option<Range<usize>>,
}

#[derive(Clone, Copy)]
struct ShapingItems<'a> {
    request: &'a PrepareRequest<'a>,
    graphemes: &'a [GraphemeItem],
    frame: &'a TraceFrame,
}
#[derive(Clone, Copy)]
struct RunRequest<'a> {
    text: SpanText<'a>,
    graphemes: &'a [GraphemeItem],
    fonts: &'a FontLibrary,
    frame: &'a TraceFrame,
}

struct SelectRequest<'a> {
    source: &'a str,
    range: Range<usize>,
    fonts: &'a FontLibrary,
    style: &'a EffectiveStyle,
    direction: Direction,
    site: Site,
}

#[derive(Clone, Copy)]
struct LowerRequest<'a> {
    document: &'a Document,
    prepared: &'a PreparedText,
    fonts: &'a FontLibrary,
    options: &'a LayoutOptions,
}

struct ConstructParagraph<'a> {
    context: LowerRequest<'a>,
    index: usize,
    range: &'a Range<usize>,
    next_construct: &'a mut usize,
}

struct AnnotationRequest<'a> {
    source: &'a str,
    associations: &'a [crate::RubyRun],
    scale: crate::RubyScale,
    context: LowerRequest<'a>,
    paragraph_index: usize,
    paragraph_offset: usize,
    diagnostic_range: Range<usize>,
}

#[derive(Clone, Copy)]
struct RubyStyleRequest<'a> {
    kind: crate::RubyKind,
    global_base: &'a Range<usize>,
    declared: &'a [crate::RubyRun],
    annotation: &'a str,
    prepared: &'a PreparedText,
    paragraph_offset: usize,
}

/// Where a stretch of prepared text belongs in the document, for the trace.
///
/// A construct's annotation is exactly the text that carries its own diagnostic range: its offsets are into a string the document does not contain, so both a diagnostic and a trace site have to name the construct instead.
/// The two travel on one carrier rather than as two flags that could disagree, which is [ADR 0019]'s rule applied here.
///
/// [ADR 0019]: https://github.com/34dipity/jlreq/blob/main/docs/adr/0019-one-fact-one-carrier.md
#[derive(Debug, Clone)]
struct TraceFrame {
    paragraph: usize,
    offset: usize,
    attributed: Option<Range<usize>>,
}

impl TraceFrame {
    const fn new(paragraph: usize, offset: usize, attributed: Option<Range<usize>>) -> Self {
        Self {
            paragraph,
            offset,
            attributed,
        }
    }

    /// The document site a paragraph-local byte range belongs to.
    fn site(&self, local: &Range<usize>) -> Result<Site, LayoutError> {
        let range = match &self.attributed {
            Some(range) => range.clone(),
            None => document_bytes(local, self.offset)?,
        };
        Ok(Site::in_paragraph(self.paragraph, range))
    }

    const fn annotation(&self) -> bool {
        self.attributed.is_some()
    }
}

fn source_piece<'a>(source: &'a str, range: &Range<usize>) -> Result<&'a str, LayoutError> {
    source
        .get(range.clone())
        .ok_or_else(|| super::bidi::invalid_state(range.clone()))
}

/// The segmenter yields both the initial and the terminal byte positions.
fn grapheme_ranges(source: &str) -> impl Iterator<Item = Range<usize>> + '_ {
    GraphemeClusterSegmenter::new()
        .segment_str(source)
        .skip(1)
        .scan(0, |start, end| Some(std::mem::replace(start, end)..end))
}

/// Font resources and validated options for one layout call.
#[derive(Debug, Clone)]
pub struct LayoutContext<'a> {
    fonts: &'a FontLibrary,
    options: LayoutOptions,
}

impl<'a> LayoutContext<'a> {
    /// Bind one font library to the options used for composition.
    #[must_use]
    pub const fn new(fonts: &'a FontLibrary, options: LayoutOptions) -> Self {
        Self { fonts, options }
    }
}

/// Reusable high-level layout engine.
///
/// Font parsing and shaping caches are retained between calls.
/// Returned layouts never borrow the engine, and an error leaves it immediately reusable.
pub struct LayoutEngine {
    fonts: BTreeMap<FontSlot, FontCache>,
    composer: jlreq_core::Composer,
    unicode_buffer: Option<UnicodeBuffer>,
    shape_features: Vec<Feature>,
    shape_variations: Vec<Variation>,
}

/// Say what the engine is holding, not just how much of it.
///
/// This is the type a person reaches for when a glyph came from the wrong face, and a single count answers none of the questions they have.
/// The cached faces are named by identifier and TTC face index — the pair `select_font` actually resolves against — and the shaper's reusable buffer is reported as held or in flight, because a `None` there means a previous `shape_font` call unwound between taking and returning it.
///
/// The parsed font data itself is deliberately not printed: it is megabytes of `Arc<[u8]>` and `Debug` output is read in a terminal.
impl fmt::Debug for LayoutEngine {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let faces: Vec<_> = self
            .fonts
            .iter()
            .map(|(slot, cached)| (slot.get(), cached.face_index, cached.bytes.len()))
            .collect();
        formatter
            .debug_struct("LayoutEngine")
            .field("cached_fonts", &self.fonts.len())
            .field("faces_id_index_bytes", &faces)
            .field("shaper_buffer_held", &self.unicode_buffer.is_some())
            .field("feature_scratch", &self.shape_features.len())
            .field("variation_scratch", &self.shape_variations.len())
            .finish_non_exhaustive()
    }
}

impl Default for LayoutEngine {
    fn default() -> Self {
        Self::new()
    }
}

impl LayoutEngine {
    /// Build an empty reusable engine.
    #[must_use]
    pub fn new() -> Self {
        Self {
            fonts: BTreeMap::new(),
            composer: jlreq_core::Composer::new(),
            unicode_buffer: Some(UnicodeBuffer::new()),
            shape_features: Vec::new(),
            shape_variations: Vec::new(),
        }
    }

    /// Shape, compose, reorder, and physically place plain UTF-8 text.
    ///
    /// # Errors
    ///
    /// [`LayoutError::NoFonts`] when `fonts` holds no registered face.
    /// [`LayoutError::ResourceLimit`] when a [`crate::ResourceLimits`] maximum is passed.
    /// [`LayoutError::ShapingBufferReservation`] when the shaper refuses a buffer reservation.
    /// [`LayoutError::CoreInput`] carries the core's refusal of the shaped input.
    /// [`LayoutError::CoreComposition`] carries its refusal while composing.
    pub fn layout(
        &mut self,
        text: &str,
        fonts: &FontLibrary,
        options: LayoutOptions,
    ) -> Result<TextLayout, LayoutError> {
        let document = DocumentBuilder::new(text).build()?;
        self.layout_document(&document, fonts, options)
    }

    /// Lay out plain UTF-8 text, recording why the result came out as it did.
    ///
    /// The trace is a runtime choice and never a second code path, so what it explains is exactly what [`layout`](Self::layout) does.
    /// See [`crate::trace`] for the format and for choosing which families to record.
    ///
    /// # Errors
    ///
    /// Exactly [`layout`](Self::layout)'s errors.
    pub fn layout_traced(
        &mut self,
        text: &str,
        context: LayoutContext<'_>,
        trace: &mut DocumentTrace,
    ) -> Result<TextLayout, LayoutError> {
        let document = DocumentBuilder::new(text).build()?;
        self.layout_document_inner(&document, context, trace)
    }

    /// Shape, compose, reorder, and physically place a typed document.
    ///
    /// # Errors
    ///
    /// [`LayoutError::NoFonts`] when `fonts` holds no registered face.
    /// [`LayoutError::ResourceLimit`] when a [`crate::ResourceLimits`] maximum is passed.
    /// [`LayoutError::ShapingBufferReservation`] when the shaper refuses a buffer reservation.
    /// [`LayoutError::CoreInput`] carries the core's refusal of the shaped input.
    /// [`LayoutError::CoreComposition`] carries its refusal while composing.
    /// A range that cuts a paragraph in half reports `document.paragraph-style-splits-paragraph`.
    pub fn layout_document(
        &mut self,
        document: &Document,
        fonts: &FontLibrary,
        options: LayoutOptions,
    ) -> Result<crate::DocumentLayout, LayoutError> {
        self.layout_document_inner(
            document,
            LayoutContext::new(fonts, options),
            &mut DocumentTrace::off(),
        )
    }

    /// Lay out a typed document, recording why the result came out as it did.
    ///
    /// A paragraph that refuses still leaves its reasoning behind: the core's trace is absorbed before the refusal is returned, because that is the case a reader most needs it for.
    ///
    /// # Errors
    ///
    /// Exactly [`layout_document`](Self::layout_document)'s errors.
    pub fn layout_document_traced(
        &mut self,
        document: &Document,
        context: LayoutContext<'_>,
        trace: &mut DocumentTrace,
    ) -> Result<crate::DocumentLayout, LayoutError> {
        self.layout_document_inner(document, context, trace)
    }

    fn layout_document_inner(
        &mut self,
        document: &Document,
        context: LayoutContext<'_>,
        trace: &mut DocumentTrace,
    ) -> Result<TextLayout, LayoutError> {
        let LayoutContext { fonts, options } = context;
        let options = &options;
        validate_call(document, fonts, options)?;
        validate_mandatory_graphemes(document)?;
        if document.text.is_empty() {
            return Ok(TextLayout {
                blocks: Vec::new(),
                pages: Vec::new(),
                footnotes: Vec::new(),
                sidenotes: Vec::new(),
                parallel_notes: Vec::new(),
                endnotes: Vec::new(),
                tables: Vec::new(),
                source_order: Vec::new(),
                illustrations: Vec::new(),
                source: String::new(),
                lines: Vec::new(),
                fonts: Vec::new(),
                diagnostics: Vec::new(),
                writing_mode: options.writing_mode,
                options: options.clone(),
            });
        }

        let segments = paragraph_segments(&document.text);
        check_limit(
            Resource::Paragraphs,
            options.limits.paragraphs,
            segments.len(),
        )?;
        validate_construct_paragraphs(document, &segments)?;
        trace.record(
            Site::document(0..document.text.len()),
            Fact::TextSegmented {
                paragraphs: segments.len(),
                bytes: document.text.len(),
                writing_mode: options.writing_mode,
                base_direction: options.base_direction,
                line_extent: crate::units::inline_extent(options.line_extent.raw()),
                font_size: crate::units::inline_extent(options.font_size.raw()),
            },
        );
        let mut state = LayoutState {
            tables: Vec::new(),
            footnotes: Vec::new(),
            sidenotes: Vec::new(),
            parallel_notes: Vec::new(),
            endnotes: Vec::new(),
            pages: Vec::new(),
            illustrations: Vec::new(),
            document,
            fonts,
            options,
            call: CallState::new(options),
            lines: Vec::new(),
            block_offset: crate::units::block_offset(0_i32),
            next_construct: 0_usize,
        };
        if options.page_format.is_some() {
            self.layout_pages(&mut state, &segments, trace)?;
            let pages = self.finish_pages(&mut state)?;
            return Ok(state.finish(pages));
        }
        for (index, segment) in segments.iter().enumerate() {
            let plan = plan_paragraph(document, options, ParagraphSite { index, segment })?;
            plan.record(trace);
            self.layout_paragraph(&mut state, plan, trace)?;
        }
        Ok(state.finish(Vec::new()))
    }

    fn layout_paragraph(
        &mut self,
        state: &mut LayoutState<'_>,
        plan: ParagraphPlan<'_>,
        trace: &mut DocumentTrace,
    ) -> Result<(), LayoutError> {
        if plan.content.is_empty() {
            state.append_empty(&plan);
            return Ok(());
        }
        let measured = self.measure_paragraph(state, (plan, state.options), trace)?;
        let options = state.options;
        let paragraph_lines = self.compose_fixed(measured, state, trace)?;
        state.block_offset = crate::units::block_offset(next_paragraph_block_offset(
            &paragraph_lines,
            crate::units::raw_block_offset(state.block_offset),
            options,
        ));
        state.lines.extend(paragraph_lines);
        Ok(())
    }

    fn compose_fixed(
        &mut self,
        measured: MeasuredParagraph<'_>,
        state: &mut LayoutState<'_>,
        trace: &mut DocumentTrace,
    ) -> Result<Vec<TextLine>, LayoutError> {
        let options = state.options;
        self.composer
            .set_limits(state.call.core_limits(options.limits)?);
        let mut core_trace = trace.core_trace();
        let composed = self.composer.compose_traced(
            &measured.paragraph,
            measured.plan.policy(options),
            &mut core_trace,
        );
        trace.absorb(
            measured.plan.index,
            measured.plan.segment.content.start,
            &mut core_trace,
        )?;
        let layout = composed.map_err(|error| state.call.core_error(error, options.limits))?;
        state
            .call
            .charge_core_operations(self.composer.search_transitions(), options.limits)?;
        state.render(measured, &layout, trace)
    }

    fn layout_pages(
        &mut self,
        state: &mut LayoutState<'_>,
        segments: &[super::preparation::ParagraphSegment],
        trace: &mut DocumentTrace,
    ) -> Result<(), LayoutError> {
        let options = state.options;
        let format = options.page_format.ok_or_else(incomplete_page)?;
        let mut measured = Vec::with_capacity(segments.len());
        let mut notes = Vec::new();
        let mut pending = Vec::new();
        let note_options = format
            .grid
            .parallel_area()
            .map(|area| footnotes::parallel::options(options, area))
            .transpose()?;
        let (orphan, widow) = format.line_minima();
        let mut pages = jlreq_core::PagePlan::new(format.grid)
            .with_minima(orphan.get(), widow.get())
            .with_blank_lines();
        for (index, segment) in segments.iter().enumerate() {
            let block = state.document.block_at(segment.content.start);
            let parallel = block.and_then(crate::DocumentBlock::parallel_note);
            let style = footnotes::parallel::style(options, note_options.as_ref(), parallel)?;
            let mut plan = plan_paragraph(state.document, style, ParagraphSite { index, segment })?;
            if let Some(named) = block {
                pages = reserve_block(pages, measured.len(), named)?;
                plan.apply_block(state.document, named, format.grid)?;
            }
            plan.record(trace);
            let source = self.measure_paragraph(state, (plan, style), trace)?;
            if let Some(mark) = parallel {
                pending.push((mark, self.compose_fixed(source, state, trace)?));
            } else if let Some(mark) = block.and_then(crate::DocumentBlock::margin_note) {
                notes.push(self.compose_note((mark, source), state, trace)?);
            } else {
                measured.push(source);
            }
        }
        let pages = footnotes::reserve(pages, &measured, &notes, state.document)?;
        let pages = add_objects(pages, state.document, &measured)?;
        let inputs = measured
            .iter()
            .map(|m| (&m.paragraph, m.plan.policy(options)))
            .collect::<Vec<_>>();
        self.composer
            .set_limits(state.call.core_limits(options.limits)?);
        let results = self
            .composer
            .compose_page_sequence(&inputs, &pages)
            .map_err(|error| {
                if let jlreq_core::PageError::Composition(cause) = error {
                    state.call.core_error(cause, options.limits)
                } else {
                    LayoutError::invalid_document(
                        error.code(),
                        None,
                        "no complete placement fits the page grid",
                    )
                }
            })?;
        state
            .call
            .charge_core_operations(self.composer.search_transitions(), options.limits)?;
        state.illustrations = crate::PlacedIllustration::collect(
            &state.document.images,
            &results,
            options.writing_mode,
        )
        .ok_or_else(incomplete_page)?;
        let mut placed = footnotes::Rows::default();
        for (source, result) in pair_placements(measured, results)? {
            state.record_objects(&result)?;
            let start = source.plan.segment.content.start;
            let endnote = state
                .document
                .block_at(start)
                .and_then(crate::DocumentBlock::endnote)
                .map(|_| start);
            let rows = state.render(source, result.layout(), trace)?;
            placed.add((rows, endnote), &result, &mut notes)?;
        }
        placed.parallel(pending, state.document, format.grid)?;
        placed.finish(state, &mut notes, format.grid)?;
        state.check_objects()
    }

    fn measure_paragraph<'a>(
        &mut self,
        state: &mut LayoutState<'_>,
        (plan, options): (ParagraphPlan<'a>, &LayoutOptions),
        trace: &mut DocumentTrace,
    ) -> Result<MeasuredParagraph<'a>, LayoutError> {
        let document = state.document;
        let fonts = state.fonts;
        let paragraph_index = plan.index;
        let segment = plan.segment;
        let content = plan.content;
        let mut prepared = self.prepare_text(
            &PrepareRequest {
                source: content,
                paragraph_index,
                global_offset: segment.content.start,
                spans: &document.spans,
                inline_sizes: &[],
                mandatory_breaks: &document.mandatory_breaks,
                fonts,
                options,
                diagnostic_range: None,
            },
            &mut state.call,
            trace,
        )?;

        let warichu = warichu_ranges(document, &segment.content)?;
        for range in &warichu {
            prepared.reduce_to_half(range);
        }
        let shaped = prepared.to_core(content, plan.cell.square_size()?)?;
        let mut construct_paragraph = ConstructParagraph {
            context: LowerRequest {
                document,
                prepared: &prepared,
                fonts,
                options,
            },
            index: paragraph_index,
            range: &segment.content,
            next_construct: &mut state.next_construct,
        };
        let (constructs, attachments, construct_globals) =
            self.lower_constructs(&mut construct_paragraph, &mut state.call, trace)?;
        let paragraph = build_core_paragraph(
            (document, options),
            &plan,
            &prepared,
            CoreParagraphInput { shaped, constructs },
        )?;
        trace_breaks(trace, paragraph_index, &segment.content, paragraph.breaks());
        Ok(MeasuredParagraph {
            plan,
            prepared,
            warichu,
            paragraph,
            attachments,
            construct_globals,
        })
    }

    fn ensure_cache(&mut self, resource: &FontResource) -> Result<(), LayoutError> {
        let needs_replacement = self.fonts.get(&resource.id().slot()).is_none_or(|cached| {
            cached.face_index != resource.face_index()
                || !Arc::ptr_eq(&cached.bytes, &resource.bytes)
        });
        if needs_replacement {
            font_ref(resource.bytes(), resource.face_index())?;
            self.fonts.insert(
                resource.id().slot(),
                FontCache {
                    bytes: Arc::clone(&resource.bytes),
                    face_index: resource.face_index(),
                    shaper_data: Arc::clone(&resource.shaper_data),
                },
            );
        }
        Ok(())
    }

    fn shape_font(&mut self, request: ShapeRequest<'_>) -> Result<Vec<RawGlyph>, LayoutError> {
        let ShapeRequest {
            source,
            range,
            resource,
            size,
            direction,
            language,
            features,
            variations,
        } = request;
        self.ensure_cache(resource)?;
        self.shape_variations.clear();
        self.shape_variations
            .extend(variations.iter().map(|variation| Variation {
                tag: harfrust::Tag::new(&variation.tag().bytes()),
                value: variation.value(),
            }));
        self.shape_features.clear();
        self.shape_features.extend(features.iter().map(|feature| {
            Feature::new(
                harfrust::Tag::new(&feature.tag().bytes()),
                feature.value(),
                ..,
            )
        }));
        let cached = self
            .fonts
            .get(&resource.id().slot())
            .ok_or_else(|| LayoutError::invalid_font(resource.face_index()))?;
        let font = font_ref(&cached.bytes, cached.face_index)?;
        let instance = ShaperInstance::from_variations(&font, &self.shape_variations);
        let shaper = cached
            .shaper_data
            .shaper(&font)
            .instance(Some(&instance))
            .build();
        let piece = source_piece(source, &range)?;
        let mut buffer =
            take_reserved_unicode_buffer(&mut self.unicode_buffer, piece.chars().count())?;
        let clusters = HarfRustClusters::new(source.len());
        for (relative, character) in piece.char_indices() {
            let cluster = clusters.encode(
                range
                    .start
                    .checked_add(relative)
                    .ok_or_else(|| super::bidi::invalid_state(range.clone()))?,
            )?;
            buffer.add(character, cluster);
        }
        buffer.set_direction(direction);
        if let Some(language) = Language::new(language) {
            buffer.set_language(language);
        }
        buffer.guess_segment_properties();
        let glyphs = shaper.shape(
            buffer,
            ShapeOptions::new()
                .scale(Some(crate::units::raw_block_extent(size)))
                .features(&self.shape_features),
        );
        let raw = glyphs
            .glyph_infos()
            .iter()
            .zip(glyphs.glyph_positions())
            .map(|(info, position)| {
                let cluster = clusters.decode(info.cluster)?;
                Ok(RawGlyph {
                    font_id: resource.id().clone(),
                    glyph_id: info.glyph_id,
                    cluster,
                    x_advance: position.x_advance,
                    y_advance: position.y_advance,
                    x_offset: position.x_offset,
                    y_offset: position.y_offset,
                })
            })
            .collect::<Result<Vec<_>, LayoutError>>()?;
        self.unicode_buffer = Some(glyphs.clear());
        Ok(raw)
    }

    fn prepare_text(
        &mut self,
        request: &PrepareRequest<'_>,
        call: &mut CallState,
        trace: &mut DocumentTrace,
    ) -> Result<PreparedText, LayoutError> {
        let source = request.source;
        let options = request.options;
        if source.is_empty() {
            return Ok(PreparedText {
                clusters: Vec::new(),
                bidi: super::bidi::ParagraphLevels::empty(),
            });
        }
        let frame = TraceFrame::new(
            request.paragraph_index,
            request.global_offset,
            request.diagnostic_range.clone(),
        );
        let (bidi, graphemes) = self.itemize(request, call, trace)?;
        let (clusters, runs) = self.shape_items(
            ShapingItems {
                request,
                graphemes: &graphemes,
                frame: &frame,
            },
            call,
            trace,
        )?;
        trace.record(
            frame.site(&(0..source.len()))?,
            Fact::TextItemized {
                graphemes: graphemes.len(),
                runs,
                clusters: clusters.len(),
                base_level: bidi.paragraph_level.number(),
                mixed_levels: graphemes
                    .iter()
                    .any(|item| item.level != bidi.paragraph_level),
                annotation: frame.annotation(),
            },
        );
        let mut prepared = PreparedText {
            clusters,
            bidi: super::bidi::ParagraphLevels::from_native(bidi),
        };
        prepared.apply_declared_condensation(options.writing_mode);
        Ok(prepared)
    }

    fn itemize<'a>(
        &mut self,
        request: &PrepareRequest<'a>,
        call: &mut CallState,
        trace: &mut DocumentTrace,
    ) -> Result<(ParagraphBidiInfo<'a>, Vec<GraphemeItem>), LayoutError> {
        let PrepareRequest {
            source,
            global_offset,
            spans,
            fonts,
            options,
            ref diagnostic_range,
            ..
        } = *request;
        let frame = TraceFrame::new(
            request.paragraph_index,
            global_offset,
            diagnostic_range.clone(),
        );
        let base_level = match options.base_direction {
            BaseDirection::Auto => None,
            BaseDirection::LeftToRight => Some(Level::ltr()),
            BaseDirection::RightToLeft => Some(Level::rtl()),
        };
        let bidi = ParagraphBidiInfo::new(source, base_level);
        let mut graphemes = Vec::new();
        let mut styles = StyleResolver::new(spans, options, global_offset);
        for range in grapheme_ranges(source) {
            let global = document_bytes(&range, global_offset)?;
            let effective = resolve_grapheme_style(request, &global, &mut styles, call)?;
            let level = bidi
                .levels
                .get(range.start)
                .copied()
                .ok_or_else(|| super::bidi::invalid_state(range.clone()))?;
            let piece = source_piece(source, &range)?;
            let script = script_class(piece);
            let direction = shape_direction(options.writing_mode, level, script);
            let is_tab = piece == "\t";
            let (font_id, missing) = if is_tab {
                (fonts.primary().ok_or(LayoutError::NoFonts)?.clone(), false)
            } else {
                self.select_font(
                    SelectRequest {
                        source,
                        range: range.clone(),
                        fonts,
                        style: &effective,
                        direction,
                        site: frame.site(&range)?,
                    },
                    call,
                    trace,
                )?
            };
            if missing {
                call.diagnostics.push(Diagnostic {
                    code: "font.missing-glyph",
                    severity: DiagnosticSeverity::Warning,
                    range: Some(diagnostic_range.clone().unwrap_or(global)),
                    message: "no fallback face covers the complete grapheme; primary .notdef was retained",
                    jlreq: None,
                });
            }
            graphemes.push(GraphemeItem {
                range,
                level,
                script,
                direction,
                font_id,
                effective,
                is_tab,
            });
        }

        Ok((bidi, graphemes))
    }

    fn shape_items(
        &mut self,
        items: ShapingItems<'_>,
        call: &mut CallState,
        trace: &mut DocumentTrace,
    ) -> Result<(Vec<PreparedCluster>, usize), LayoutError> {
        let ShapingItems {
            request,
            graphemes,
            frame,
        } = items;
        let PrepareRequest {
            source,
            fonts,
            mandatory_breaks,
            global_offset,
            ..
        } = *request;
        let sentences = sentence_boundaries(source);
        let span_text = SpanText {
            source,
            sentences: &sentences,
        };
        let mut clusters = Vec::new();
        let mut runs = 0_usize;
        let groups = graphemes.chunk_by(|left, right| {
            !left.is_tab
                && !right.is_tab
                && right.same_run(left)
                && mandatory_breaks
                    .binary_search_by_key(&Some(right.range.start), |offset| {
                        offset.checked_sub(global_offset)
                    })
                    .is_err()
        });
        for group in groups {
            if let [item] = group
                && item.is_tab
            {
                let resource = fonts
                    .get(&item.font_id)
                    .ok_or_else(crate::font::unknown_font_id)?;
                clusters.push(PreparedCluster {
                    range: item.range.clone(),
                    advance: jlreq_core::InlineExtent::zero(),
                    size: item.effective.size,
                    inline_size: item.effective.inline_em,
                    frame: jlreq_core::Frame::Proportional,
                    role: None,
                    variations: resolved_variations(&item.effective, resource),
                    glyphs: Vec::new(),
                });
                continue;
            }
            runs = runs
                .checked_add(1)
                .ok_or_else(|| super::bidi::invalid_state(0..source.len()))?;
            clusters.extend(self.shape_run(
                RunRequest {
                    text: span_text,
                    graphemes: group,
                    fonts,
                    frame,
                },
                call,
                trace,
            )?);
        }
        Ok((clusters, runs))
    }

    fn shape_run(
        &mut self,
        request: RunRequest<'_>,
        call: &mut CallState,
        trace: &mut DocumentTrace,
    ) -> Result<Vec<PreparedCluster>, LayoutError> {
        let RunRequest {
            text: span_text,
            graphemes,
            fonts,
            frame,
        } = request;
        let source = span_text.source;
        call.charge_run()?;
        let first = graphemes
            .first()
            .ok_or_else(|| super::bidi::invalid_state(0..source.len()))?;
        let last = graphemes
            .last()
            .ok_or_else(|| super::bidi::invalid_state(0..source.len()))?;
        let run_range = first.range.start..last.range.end;
        let resource = fonts
            .get(&first.font_id)
            .ok_or_else(crate::font::unknown_font_id)?;
        let variations = resolved_variations(&first.effective, resource);
        #[cfg(test)]
        call.charge_shape();
        let raw = self.shape_font(ShapeRequest {
            source,
            range: run_range.clone(),
            resource,
            size: first.effective.size,
            direction: first.direction,
            language: &first.effective.language,
            features: &first.effective.features,
            variations: &variations,
        })?;
        call.used_fonts
            .insert(first.font_id.slot(), first.font_id.clone());
        call.charge_glyphs(raw.len())?;
        trace.record(
            frame.site(&run_range)?,
            Fact::ShapingRun {
                script: trace_script(first.script),
                direction: trace_direction(first.direction),
                level: first.level.number(),
                face: first.font_id.get(),
                glyphs: raw.len(),
                annotation: frame.annotation(),
            },
        );
        aggregate_run(
            span_text,
            ShapedRun {
                range: run_range,
                glyphs: raw,
                style: &first.effective,
                direction: first.direction,
                variations: &variations,
            },
        )
    }

    fn select_font(
        &mut self,
        request: SelectRequest<'_>,
        call: &mut CallState,
        trace: &mut DocumentTrace,
    ) -> Result<(FontId, bool), LayoutError> {
        let SelectRequest {
            source,
            range,
            fonts,
            style,
            direction,
            site,
        } = request;
        let candidate_key = FontCandidateKey::new(style);
        let selection_key = FontSelectionKey::new(
            source_piece(source, &range)?,
            style,
            direction,
            candidate_key.clone(),
        );
        if let Some(selection) = call.font_selections.get(&selection_key) {
            return Ok(selection.clone());
        }
        let candidates = Arc::clone(call.font_candidates.entry(candidate_key).or_insert_with(
            || {
                Arc::from(
                    fonts
                        .ordered_candidates(&style.families, style.font_style)
                        .into_boxed_slice(),
                )
            },
        ));
        for (position, id) in (1_usize..).zip(candidates.iter().cloned()) {
            let resource = fonts.get(&id).ok_or_else(crate::font::unknown_font_id)?;
            let variations = resolved_variations(style, resource);
            #[cfg(test)]
            call.charge_shape();
            let glyphs = self.shape_font(ShapeRequest {
                source,
                range: range.clone(),
                resource,
                size: style.size,
                direction,
                language: &style.language,
                features: &style.features,
                variations: &variations,
            })?;
            if !glyphs.is_empty() && glyphs.iter().all(|glyph| glyph.glyph_id != 0) {
                trace.record(
                    site,
                    Fact::FaceChosen {
                        face: id.get(),
                        family: resource.family().to_owned(),
                        position,
                        candidates: candidates.len(),
                    },
                );
                let selection = (id, false);
                call.font_selections
                    .insert(selection_key, selection.clone());
                return Ok(selection);
            }
        }
        let primary = fonts.primary().ok_or(LayoutError::NoFonts)?;
        trace.record(
            site,
            Fact::FaceFallback {
                face: primary.get(),
                family: fonts
                    .get(primary)
                    .map_or_else(String::new, |resource| resource.family().to_owned()),
                candidates: candidates.len(),
            },
        );
        let selection = (primary.clone(), true);
        call.font_selections
            .insert(selection_key, selection.clone());
        Ok(selection)
    }

    fn prepare_annotation(
        &mut self,
        request: AnnotationRequest<'_>,
        call: &mut CallState,
        trace: &mut DocumentTrace,
    ) -> Result<(PreparedText, jlreq_core::Size), LayoutError> {
        let context = request.context;
        let mut spans = Vec::new();
        let mut inline_sizes = Vec::new();
        let mut default_size = None;
        for association in request.associations {
            let base = association.base();
            let invalid_base = || {
                LayoutError::invalid_document(
                    "document.invalid-construct-range",
                    Some(base.clone()),
                    "an annotation base must name shaped text inside its paragraph",
                )
            };
            let local_start = base
                .start
                .checked_sub(request.paragraph_offset)
                .ok_or_else(invalid_base)?;
            let cluster = context
                .prepared
                .clusters
                .iter()
                .find(|cluster| cluster.range.contains(&local_start))
                .ok_or_else(invalid_base)?;
            let character = context
                .document
                .text
                .get(base.clone())
                .and_then(|text| text.chars().next())
                .ok_or_else(invalid_base)?;
            let end = base
                .start
                .checked_add(character.len_utf8())
                .ok_or_else(invalid_base)?;
            let inherited =
                StyleResolver::new(&context.document.spans, context.options, base.start)
                    .resolve(&(base.start..end))?;
            let size = jlreq_core::Size::new(
                request.scale.resolve_inline(cluster.inline_size),
                request.scale.resolve_block(cluster.size),
            )?;
            spans.push((
                association.annotation(),
                inherited.annotation_span(size.block())?,
            ));
            inline_sizes.push(AnnotationMetrics {
                source: association.annotation(),
                inline: size.inline(),
            });
            default_size.get_or_insert(size);
        }
        let size = default_size.ok_or_else(|| {
            LayoutError::invalid_document(
                "document.invalid-construct-range",
                Some(request.diagnostic_range.clone()),
                "an annotation needs a nonempty association with its base text",
            )
        })?;
        let mut options = if request.scale == crate::RubyScale::HALF {
            annotation_options(context.options)
        } else {
            ruby_annotation_options(context.options, request.scale)
        };
        options.features.clear();
        let prepared = self.prepare_text(
            &PrepareRequest {
                source: request.source,
                paragraph_index: request.paragraph_index,
                global_offset: 0,
                spans: &spans,
                inline_sizes: &inline_sizes,
                mandatory_breaks: &[],
                fonts: context.fonts,
                options: &options,
                diagnostic_range: Some(request.diagnostic_range),
            },
            call,
            trace,
        )?;
        Ok((prepared, size))
    }

    fn lower_constructs(
        &mut self,
        paragraph: &mut ConstructParagraph<'_>,
        call: &mut CallState,
        trace: &mut DocumentTrace,
    ) -> Result<LoweredConstructs, LayoutError> {
        let mut constructs = Vec::new();
        let mut attachments = Vec::new();
        let mut construct_globals = Vec::new();
        while let Some(input) = next_construct(paragraph)? {
            let local = input.location.local_range.clone();
            let global = input.location.global_ordinal;
            let (construct, attachment) = self.lower_construct(input, call, trace)?;
            construct_globals.push((local, global));
            constructs.push(construct);
            attachments.push(attachment);
        }
        Ok((constructs, attachments, construct_globals))
    }

    fn lower_construct(
        &mut self,
        input: ConstructInput<'_>,
        call: &mut CallState,
        trace: &mut DocumentTrace,
    ) -> Result<LoweredConstruct, LayoutError> {
        let ConstructInput {
            definition,
            location,
        } = input;
        let construct = match definition {
            DocumentConstruct::Ruby {
                kind,
                annotation,
                runs,
                scale,
                ..
            } => {
                return self.lower_ruby(
                    RubyLowering {
                        scale: scale.unwrap_or_else(|| location.context.options.ruby_scale()),
                        kind: *kind,
                        annotation,
                        runs,
                        location,
                    },
                    call,
                    trace,
                );
            },
            DocumentConstruct::Emphasis { mark, .. } => {
                return self.lower_emphasis(
                    EmphasisLowering {
                        mark: *mark,
                        location,
                    },
                    call,
                    trace,
                );
            },
            DocumentConstruct::ReferenceMark { mark, .. } => {
                return self.lower_uniform_annotation(
                    UniformLowering {
                        location,
                        source: mark,
                        kind: UniformAnnotation::Reference,
                    },
                    call,
                    trace,
                );
            },
            DocumentConstruct::Script {
                annotation,
                position,
                ..
            } => {
                return self.lower_uniform_annotation(
                    UniformLowering {
                        location,
                        source: annotation,
                        kind: UniformAnnotation::Script(*position),
                    },
                    call,
                    trace,
                );
            },
            DocumentConstruct::TateChuYoko(_) => {
                jlreq_core::Construct::tate_chu_yoko(location.local_range)
            },
            DocumentConstruct::Warichu(_) => jlreq_core::Construct::warichu(location.local_range),
            DocumentConstruct::Furiwake {
                columns, line_gap, ..
            } => jlreq_core::Construct::furiwake(
                location.local_range,
                *columns,
                crate::units::block_extent(*line_gap),
            ),
            DocumentConstruct::Jidori { cells, .. } => {
                jlreq_core::Construct::jidori(location.local_range, *cells)
            },
            DocumentConstruct::Formula(_) => jlreq_core::Construct::formula(location.local_range),
        };
        Ok((construct, None))
    }

    fn lower_ruby(
        &mut self,
        input: RubyLowering<'_>,
        call: &mut CallState,
        trace: &mut DocumentTrace,
    ) -> Result<LoweredConstruct, LayoutError> {
        let RubyLowering {
            location,
            kind,
            annotation,
            runs,
            scale,
        } = input;
        let prepared = location.context.prepared;
        let associations = ruby_style_associations(RubyStyleRequest {
            kind,
            global_base: &location.global_range,
            declared: runs,
            annotation,
            prepared,
            paragraph_offset: location.paragraph_offset,
        })?;
        let (annotation_prepared, annotation_size) = self.prepare_annotation(
            AnnotationRequest {
                source: annotation,
                associations: &associations,
                scale,
                context: location.context,
                paragraph_index: location.paragraph_index,
                paragraph_offset: location.paragraph_offset,
                diagnostic_range: location.global_range.clone(),
            },
            call,
            trace,
        )?;
        let shaped = annotation_prepared.to_core(annotation, annotation_size)?;
        let core_runs = ruby_runs(
            RubyRunSource {
                kind,
                local_base: &location.local_range,
                paragraph_offset: location.paragraph_offset,
                declared: runs,
            },
            prepared,
            &annotation_prepared,
            annotation.len(),
        )?;
        let ruby = jlreq_core::Ruby::new(kind.core(), location.local_range, shaped, core_runs)?;
        Ok((
            jlreq_core::Construct::ruby(ruby),
            Some(AttachmentShape {
                global_ordinal: location.global_ordinal,
                base: location.global_range,
                text: AttachmentText::Uniform(annotation_prepared),
            }),
        ))
    }

    fn lower_uniform_annotation(
        &mut self,
        input: UniformLowering<'_>,
        call: &mut CallState,
        trace: &mut DocumentTrace,
    ) -> Result<LoweredConstruct, LayoutError> {
        let UniformLowering {
            location,
            source,
            kind,
        } = input;
        let associations = [crate::RubyRun::new(
            location.global_range.clone(),
            0..source.len(),
        )];
        let (prepared, size) = self.prepare_annotation(
            AnnotationRequest {
                source,
                associations: &associations,
                scale: crate::RubyScale::HALF,
                context: location.context,
                paragraph_index: location.paragraph_index,
                paragraph_offset: location.paragraph_offset,
                diagnostic_range: location.global_range.clone(),
            },
            call,
            trace,
        )?;
        let shaped = prepared.to_core(source, size)?;
        let construct = match kind {
            UniformAnnotation::Reference => {
                jlreq_core::Construct::reference_mark(location.local_range, shaped)
            },
            UniformAnnotation::Script(position) => {
                jlreq_core::Construct::script_at(location.local_range, shaped, position.core())
            },
        };
        Ok((
            construct,
            Some(AttachmentShape {
                global_ordinal: location.global_ordinal,
                base: location.global_range,
                text: AttachmentText::Uniform(prepared),
            }),
        ))
    }

    fn lower_emphasis(
        &mut self,
        input: EmphasisLowering<'_>,
        call: &mut CallState,
        trace: &mut DocumentTrace,
    ) -> Result<LoweredConstruct, LayoutError> {
        let variants = self.prepare_emphasis(&input, call, trace)?;
        let EmphasisLowering { location, mark } = input;
        Ok((
            jlreq_core::Construct::emphasis_dots(location.local_range, mark),
            Some(AttachmentShape {
                global_ordinal: location.global_ordinal,
                base: location.global_range,
                text: AttachmentText::Emphasis(variants),
            }),
        ))
    }

    fn prepare_emphasis(
        &mut self,
        input: &EmphasisLowering<'_>,
        call: &mut CallState,
        trace: &mut DocumentTrace,
    ) -> Result<EmphasisVariants, LayoutError> {
        let EmphasisLowering { location, mark } = input;
        let document = location.context.document;
        let prepared = location.context.prepared;
        let local_range = &location.local_range;
        let global_range = &location.global_range;
        let mark_text = mark.to_string();
        let mut variants = BTreeMap::new();
        let mut styled_shapes: BTreeMap<
            (
                Option<usize>,
                jlreq_core::InlineExtent,
                jlreq_core::BlockExtent,
            ),
            PreparedText,
        > = BTreeMap::new();
        for base in prepared.clusters.iter().filter(|cluster| {
            local_range.start <= cluster.range.start && cluster.range.end <= local_range.end
        }) {
            let size = emphasis_size(jlreq_core::Size::new(base.inline_size, base.size)?)?;
            let start = base
                .range
                .start
                .checked_add(location.paragraph_offset)
                .ok_or_else(|| super::bidi::invalid_state(global_range.clone()))?;
            let end = base
                .range
                .end
                .checked_add(location.paragraph_offset)
                .ok_or_else(|| super::bidi::invalid_state(global_range.clone()))?;
            let style_index = document
                .spans
                .partition_point(|(range, _)| range.end <= start);
            let style_index = document
                .spans
                .get(style_index)
                .filter(|(range, _)| range.contains(&start))
                .map(|_| style_index);
            let style_key = (style_index, size.inline(), size.block());
            let mark_prepared = if let Some(cached) = styled_shapes.get(&style_key) {
                cached.clone()
            } else {
                let associations = [crate::RubyRun::new(start..end, 0..mark_text.len())];
                let (prepared_mark, _) = self.prepare_annotation(
                    AnnotationRequest {
                        source: &mark_text,
                        associations: &associations,
                        scale: crate::RubyScale::HALF,
                        context: location.context,
                        paragraph_index: location.paragraph_index,
                        paragraph_offset: location.paragraph_offset,
                        diagnostic_range: global_range.clone(),
                    },
                    call,
                    trace,
                )?;
                styled_shapes.insert(style_key, prepared_mark.clone());
                prepared_mark
            };
            variants.insert(
                (
                    base.range.start,
                    base.range.end,
                    size.inline(),
                    size.block(),
                ),
                mark_prepared,
            );
        }
        Ok(variants)
    }
}

type LoweredConstruct = (jlreq_core::Construct, Option<AttachmentShape>);
type EmphasisVariants = BTreeMap<
    (
        usize,
        usize,
        jlreq_core::InlineExtent,
        jlreq_core::BlockExtent,
    ),
    PreparedText,
>;
#[derive(Clone)]
struct ConstructLocation<'a> {
    context: LowerRequest<'a>,
    paragraph_index: usize,
    paragraph_offset: usize,
    global_ordinal: usize,
    global_range: Range<usize>,
    local_range: Range<usize>,
}
struct ConstructInput<'a> {
    definition: &'a DocumentConstruct,
    location: ConstructLocation<'a>,
}
struct RubyLowering<'a> {
    location: ConstructLocation<'a>,
    kind: crate::RubyKind,
    annotation: &'a str,
    runs: &'a [crate::RubyRun],
    scale: crate::RubyScale,
}
struct EmphasisLowering<'a> {
    location: ConstructLocation<'a>,
    mark: char,
}
struct UniformLowering<'a> {
    location: ConstructLocation<'a>,
    source: &'a str,
    kind: UniformAnnotation,
}
enum UniformAnnotation {
    Reference,
    Script(crate::ScriptPosition),
}

fn next_construct<'a>(
    paragraph: &mut ConstructParagraph<'a>,
) -> Result<Option<ConstructInput<'a>>, LayoutError> {
    let context = paragraph.context;
    while let Some(definition) = context.document.constructs.get(*paragraph.next_construct) {
        let global_ordinal = *paragraph.next_construct;
        let global_range = definition.range();
        if global_range.start >= paragraph.range.end {
            return Ok(None);
        }
        *paragraph.next_construct = global_ordinal
            .checked_add(1)
            .ok_or_else(|| super::bidi::invalid_state(global_range.clone()))?;
        if !ranges_overlap(&global_range, paragraph.range) {
            continue;
        }
        if global_range.start < paragraph.range.start || global_range.end > paragraph.range.end {
            return Err(LayoutError::invalid_document(
                "document.construct-crosses-paragraph",
                Some(global_range),
                "a construct must stay inside one paragraph",
            ));
        }
        let local_range = paragraph_bytes(&global_range, paragraph.range.start)?;
        return Ok(Some(ConstructInput {
            definition,
            location: ConstructLocation {
                context,
                paragraph_index: paragraph.index,
                paragraph_offset: paragraph.range.start,
                global_ordinal,
                global_range,
                local_range,
            },
        }));
    }
    Ok(None)
}

fn pair_placements<T, U>(
    sources: Vec<T>,
    placed: U,
) -> Result<impl Iterator<Item = (T, U::Item)>, LayoutError>
where
    U: IntoIterator,
    U::IntoIter: ExactSizeIterator,
{
    let destinations = placed.into_iter();
    if sources.len() != destinations.len() {
        return Err(incomplete_page());
    }
    Ok(sources.into_iter().zip(destinations))
}

fn reserve_block(
    pages: jlreq_core::PagePlan,
    index: usize,
    block: &crate::DocumentBlock,
) -> Result<jlreq_core::PagePlan, LayoutError> {
    if let Some(title) = block.spanning_heading() {
        return Ok(pages.with_spanning_heading(index, title)?);
    }
    if let Some(title) = block.heading() {
        return Ok(pages.with_heading(index, title)?);
    }
    if let Some(title) = block.inline_heading() {
        return Ok(pages.with_inline_heading(index, title)?);
    }
    if let Some(note) = block.endnote() {
        return Ok(pages.with_endnote(index, note.format)?);
    }
    Ok(pages)
}

fn add_objects(
    mut pages: jlreq_core::PagePlan,
    document: &Document,
    measured: &[MeasuredParagraph<'_>],
) -> Result<jlreq_core::PagePlan, LayoutError> {
    let locate = |anchor: &crate::Anchor, offset: usize| {
        let index = measured.partition_point(|m| m.plan.segment.content.end <= offset);
        let p = measured.get(index).ok_or_else(incomplete_page)?;
        let byte = anchor.offset();
        if p.paragraph
            .text()
            .clusters()
            .binary_search_by_key(&byte, |c| c.range().start)
            .is_err()
        {
            return Err(crate::document::invalid_anchor());
        }
        Ok((index, byte))
    };
    for (picture, offset) in &document.images {
        let (index, byte) = locate(&picture.anchor, *offset)?;
        pages = picture.item.register(pages, index, byte)?;
    }
    for (table, offset) in &document.tables {
        let (index, byte) = locate(&table.anchor, *offset)?;
        pages = pages.with_table(index, byte, table.item.core());
    }
    Ok(pages)
}

const fn incomplete_page() -> LayoutError {
    LayoutError::invalid_document(
        "document.incomplete-page",
        None,
        "the page plan omits a measured line",
    )
}

struct LayoutState<'a> {
    tables: Vec<crate::TableFragment>,
    footnotes: Vec<crate::FootnoteFragment>,
    sidenotes: Vec<crate::NoteFragment>,
    parallel_notes: Vec<crate::NoteFragment>,
    endnotes: Vec<crate::NoteFragment>,
    illustrations: Vec<crate::PlacedIllustration>,
    pages: Vec<crate::pages::PageBody>,
    document: &'a Document,
    fonts: &'a FontLibrary,
    options: &'a LayoutOptions,
    call: CallState,
    lines: Vec<TextLine>,
    block_offset: jlreq_core::BlockOffset,
    next_construct: usize,
}
#[derive(Clone, Copy)]
struct ParagraphSite<'a> {
    index: usize,
    segment: &'a super::preparation::ParagraphSegment,
}
struct ParagraphPlan<'a> {
    cell: crate::units::Positive26_6,
    index: usize,
    segment: &'a super::preparation::ParagraphSegment,
    content: &'a str,
    overrides: Option<&'a crate::ParagraphStyle>,
    line_extent: jlreq_core::InlineExtent,
    alignment: Alignment,
    first_line_indent: jlreq_core::InlineExtent,
    widow: crate::Widow,
}
struct CoreParagraphInput {
    shaped: jlreq_core::ShapedText,
    constructs: Vec<jlreq_core::Construct>,
}
struct MeasuredParagraph<'a> {
    plan: ParagraphPlan<'a>,
    prepared: PreparedText,
    warichu: Vec<Range<usize>>,
    paragraph: jlreq_core::Paragraph,
    attachments: Vec<Option<AttachmentShape>>,
    construct_globals: Vec<(Range<usize>, usize)>,
}

fn plan_paragraph<'a>(
    document: &'a Document,
    options: &LayoutOptions,
    site: ParagraphSite<'a>,
) -> Result<ParagraphPlan<'a>, LayoutError> {
    let ParagraphSite { index, segment } = site;
    let content = document
        .text
        .get(segment.content.clone())
        .ok_or_else(|| super::bidi::invalid_state(segment.content.clone()))?;
    let overrides = paragraph_style_for(document, &segment.content)?;
    let line_extent = overrides
        .and_then(|style| style.line_extent)
        .unwrap_or(options.line_extent)
        .inline_extent();
    let alignment = overrides
        .and_then(|style| style.alignment)
        .unwrap_or(options.alignment);
    let first_line_indent = overrides
        .and_then(|style| style.first_line_indent)
        .unwrap_or(options.first_line_indent);
    let first_line_indent = crate::units::inline_extent(first_line_indent);
    let widow = overrides
        .and_then(|style| style.widow)
        .unwrap_or(options.widow);
    Ok(ParagraphPlan {
        cell: options.font_size,
        index,
        segment,
        content,
        overrides,
        line_extent,
        alignment,
        first_line_indent,
        widow,
    })
}
impl ParagraphPlan<'_> {
    fn apply_block(
        &mut self,
        document: &Document,
        block: &crate::DocumentBlock,
        grid: jlreq_core::PageGrid,
    ) -> Result<(), LayoutError> {
        if block.heading().is_some()
            || block.inline_heading().is_some()
            || block.note_anchor().is_some()
        {
            self.use_initial_cell(document);
        }
        if block.margin_note().is_some() {
            footnotes::set_measure(self, grid)?;
        }
        Ok(())
    }

    fn use_initial_cell(&mut self, document: &Document) {
        let start = self.segment.content.start;
        let at = document
            .spans
            .partition_point(|(range, _)| range.end <= start);
        if let Some(size) = document
            .spans
            .get(at)
            .filter(|(range, _)| range.contains(&start))
            .and_then(|(_, style)| style.font_size)
        {
            self.cell = size;
        }
    }

    fn record(&self, trace: &mut DocumentTrace) {
        let Self {
            index: paragraph_index,
            segment,
            content,
            line_extent,
            alignment,
            first_line_indent,
            widow,
            ..
        } = *self;
        trace.record(
            Site::in_paragraph(paragraph_index, segment.content.clone()),
            Fact::ParagraphSegment {
                index: paragraph_index,
                blank: content.is_empty(),
                line_extent,
                alignment,
                first_line_indent,
                widow,
            },
        );
    }
    fn policy<'a>(&'a self, options: &'a LayoutOptions) -> &'a jlreq_core::Style {
        self.overrides
            .and_then(|style| style.style.as_ref())
            .unwrap_or(&options.style)
    }
}
impl LayoutState<'_> {
    fn check_objects(&self) -> Result<(), LayoutError> {
        let completed = self
            .tables
            .iter()
            .filter(|part| part.next().is_none())
            .count();
        if self.illustrations.len() != self.document.images.len()
            || completed != self.document.tables.len()
        {
            return Err(incomplete_page());
        }
        Ok(())
    }

    fn record_objects(&mut self, result: &jlreq_core::PageLayout) -> Result<(), LayoutError> {
        let mode = self.options.writing_mode;
        for (index, part) in result.tables() {
            let table = self
                .document
                .tables
                .get(*index)
                .ok_or_else(incomplete_page)?;
            crate::TableFragment::record(&mut self.tables, table, part, mode)
                .ok_or_else(incomplete_page)?;
        }
        Ok(())
    }

    fn render(
        &mut self,
        mut source: MeasuredParagraph<'_>,
        layout: &jlreq_core::Layout,
        trace: &mut DocumentTrace,
    ) -> Result<Vec<TextLine>, LayoutError> {
        let plan = &source.plan;
        self.record_core_diagnostics(layout, plan.segment)?;
        if plan.content.is_empty() {
            return Ok(vec![self.blank_line(plan)]);
        }
        if plan.policy(self.options).iteration_mark_at_line_head()
            == jlreq_core::style::IterationMarkAtLineHead::Replaced
        {
            source
                .prepared
                .repeat_line_heads(plan.content, layout, &source.warichu);
        }
        place_paragraph(&source, layout, self, trace)
    }

    fn blank_line(&self, plan: &ParagraphPlan<'_>) -> TextLine {
        let options = self.options;
        let paragraph_index = plan.index;
        let segment = plan.segment;
        let ParagraphPlan {
            line_extent,
            first_line_indent,
            alignment,
            ..
        } = *plan;
        let inline = empty_line_inline(line_extent, first_line_indent, alignment);
        let inline = crate::units::raw_inline_offset(inline);
        let origin = match options.writing_mode {
            WritingMode::HorizontalTb => {
                Point::from_fixed(inline, crate::units::raw_block_offset(self.block_offset))
            },
            WritingMode::VerticalRl => {
                Point::from_fixed(crate::units::raw_block_offset(self.block_offset), inline)
            },
        };
        TextLine {
            range: segment.content.clone(),
            trims: Vec::new(),
            origin,
            inline_extent: jlreq_core::InlineExtent::zero(),
            block_extent: options.font_size.block_extent(),
            writing_mode: options.writing_mode,
            glyphs: Vec::new(),
            glyphless_cells: Vec::new(),
            hit_bounds: None,
            index: 0,
            paragraph_index,
            first_in_paragraph: true,
            last_in_paragraph: true,
        }
    }

    fn append_empty(&mut self, plan: &ParagraphPlan<'_>) {
        let options = self.options;
        self.lines.push(self.blank_line(plan));
        self.block_offset = crate::units::block_offset(advance_block(
            crate::units::raw_block_offset(self.block_offset),
            crate::units::raw_sum(options.font_size.raw(), options.line_gap),
            options.writing_mode,
        ));
    }
    fn record_core_diagnostics(
        &mut self,
        core_layout: &jlreq_core::Layout,
        segment: &super::preparation::ParagraphSegment,
    ) -> Result<(), LayoutError> {
        for diagnostic in core_layout.diagnostics() {
            self.call.diagnostics.push(Diagnostic {
                code: diagnostic.code(),

                severity: diagnostic_severity(diagnostic.severity()),
                range: diagnostic
                    .range()
                    .map(|range| document_bytes(&range, segment.content.start))
                    .transpose()?,
                message: core_diagnostic_message(diagnostic.code()),
                jlreq: diagnostic
                    .jlreq()
                    .and_then(jlreq_core::trace::RuleAddress::section),
            });
        }
        Ok(())
    }
    fn finish(mut self, pages: Vec<crate::Page>) -> TextLayout {
        let document = self.document;
        let fonts = self.fonts;
        let options = self.options;
        let mut source_order = Vec::new();
        if !self.lines.is_sorted_by_key(|line| line.range.start) {
            source_order.extend(0..self.lines.len());
            source_order.sort_by_key(|&i| self.lines.get(i).map(|l| l.range.start));
        }
        assign_line_metadata(&mut self.lines, &source_order);
        self.call.diagnostics.sort_by_key(|diagnostic| {
            diagnostic
                .range
                .as_ref()
                .map_or((usize::MAX, usize::MAX), |range| (range.start, range.end))
        });
        let retained_fonts = self
            .call
            .used_fonts
            .values()
            .filter_map(|id| fonts.get(id).cloned())
            .collect();
        TextLayout {
            blocks: document.blocks.clone(),
            pages,
            footnotes: self.footnotes,
            sidenotes: self.sidenotes,
            parallel_notes: self.parallel_notes,
            endnotes: self.endnotes,
            tables: self.tables,
            source_order,
            illustrations: self.illustrations,
            source: document.text.clone(),
            lines: self.lines,
            fonts: retained_fonts,
            diagnostics: self.call.diagnostics,
            writing_mode: options.writing_mode,
            options: options.clone(),
        }
    }
}
fn build_core_paragraph(
    (document, options): (&Document, &LayoutOptions),
    plan: &ParagraphPlan<'_>,
    prepared: &PreparedText,
    input: CoreParagraphInput,
) -> Result<jlreq_core::Paragraph, LayoutError> {
    let segment = plan.segment;
    let content = plan.content;
    let ParagraphPlan {
        overrides,
        line_extent,
        alignment,
        first_line_indent,
        widow,
        ..
    } = *plan;
    let CoreParagraphInput { shaped, constructs } = input;
    let breaks = collect_breaks(document, &segment.content, content, prepared)?;
    let explicit_stops = overrides
        .and_then(|style| style.tab_stops.as_deref())
        .unwrap_or(&options.tab_stops);
    let tabs = collect_tab_stops(content, options, line_extent, explicit_stops)?;
    let paragraph = jlreq_core::Paragraph::builder(shaped, line_extent)
        .breaks(breaks.explicit)
        .automatic_breaks(breaks.automatic)
        .constructs(constructs)
        .tab_stops(tabs)
        .alignment(alignment.core())
        .writing_mode(options.writing_mode.core())
        .first_line_indent(first_line_indent)
        .widow(widow.core())
        .build()?;

    Ok(paragraph)
}
fn place_paragraph(
    composed: &MeasuredParagraph<'_>,
    core_layout: &jlreq_core::Layout,
    state: &LayoutState<'_>,
    trace: &mut DocumentTrace,
) -> Result<Vec<TextLine>, LayoutError> {
    let plan = &composed.plan;
    let prepared = &composed.prepared;
    let document = state.document;
    let options = state.options;
    let paragraph_index = plan.index;
    let segment = plan.segment;
    let content = plan.content;
    let block_offset = state.block_offset;
    let attachments = &composed.attachments;
    let construct_globals = &composed.construct_globals;
    let mut lane_constructs = Vec::new();
    let mut atomic_constructs = Vec::new();
    for (range, ordinal) in construct_globals {
        let construct = document
            .constructs
            .get(*ordinal)
            .ok_or_else(|| super::bidi::invalid_state(range.clone()))?;
        let owns_lanes = match construct {
            DocumentConstruct::Warichu(_) | DocumentConstruct::Furiwake { .. } => true,
            DocumentConstruct::TateChuYoko(_) => options.writing_mode == WritingMode::VerticalRl,
            DocumentConstruct::Ruby { .. }
            | DocumentConstruct::Emphasis { .. }
            | DocumentConstruct::Jidori { .. }
            | DocumentConstruct::ReferenceMark { .. }
            | DocumentConstruct::Script { .. }
            | DocumentConstruct::Formula(_) => false,
        };
        if owns_lanes {
            lane_constructs.push((range.clone(), *ordinal));
        }
        if matches!(
            construct,
            DocumentConstruct::TateChuYoko(_)
                | DocumentConstruct::Jidori { .. }
                | DocumentConstruct::Formula(_)
        ) {
            atomic_constructs.push(range.clone());
        }
    }
    let paragraph_lines = map_core_lines(
        core_layout,
        &LineMapping {
            prepared,
            source: content,
            attachments,
            construct_globals,
            atomic_constructs: &atomic_constructs,
            lane_constructs: &lane_constructs,
            global_offset: segment.content.start,
            block_offset,
            paragraph_index,
        },
        options,
        trace,
    )?;
    Ok(paragraph_lines)
}

fn resolve_grapheme_style(
    request: &PrepareRequest<'_>,
    global: &Range<usize>,
    styles: &mut StyleResolver<'_>,
    call: &mut CallState,
) -> Result<Arc<EffectiveStyle>, LayoutError> {
    let PrepareRequest {
        inline_sizes,
        fonts,
        ref diagnostic_range,
        ..
    } = *request;
    let mut effective = styles.resolve(global)?;
    if let Some(metrics) = inline_sizes
        .iter()
        .find(|metrics| metrics.source.start <= global.start && global.end <= metrics.source.end)
    {
        let mut inherited = (*effective).clone();
        inherited.inline_em = metrics.inline;
        effective = Arc::new(inherited);
    }
    report_unknown_families(
        &effective,
        fonts,
        diagnostic_range.clone().unwrap_or_else(|| global.clone()),
        call,
    );
    Ok(effective)
}

fn report_unknown_families(
    effective: &EffectiveStyle,
    fonts: &FontLibrary,
    range: Range<usize>,
    call: &mut CallState,
) {
    for family in &effective.families {
        if !fonts.has_family(family) && !call.reported_families.contains(family) {
            call.reported_families.insert(family.clone());
            call.diagnostics.push(Diagnostic {
                        code: "font.unknown-family",
                        severity: DiagnosticSeverity::Warning,
                        range: Some(range.clone()),
                        message:
                            "no registered face declares the requested family; the library fallback order was used",
                        jlreq: None,
                    });
        }
    }
}

fn validate_mandatory_graphemes(document: &Document) -> Result<(), LayoutError> {
    let segmenter = GraphemeClusterSegmenter::new();
    let mut boundaries = segmenter.segment_str(&document.text);
    for offset in &document.mandatory_breaks {
        if boundaries.by_ref().find(|boundary| boundary >= offset) != Some(*offset) {
            return Err(LayoutError::invalid_document(
                "document.invalid-break",
                Some(*offset..*offset),
                "a mandatory break must not split a grapheme cluster",
            ));
        }
    }
    Ok(())
}

fn validate_construct_paragraphs(
    document: &Document,
    segments: &[super::preparation::ParagraphSegment],
) -> Result<(), LayoutError> {
    for construct in &document.constructs {
        let range = construct.range();
        let index = segments.partition_point(|segment| segment.content.end <= range.start);
        let contained = segments.get(index).is_some_and(|segment| {
            segment.content.start <= range.start && range.end <= segment.content.end
        });
        if !contained {
            return Err(LayoutError::invalid_document(
                "document.construct-crosses-paragraph",
                Some(range),
                "a construct must stay inside one paragraph",
            ));
        }
    }
    Ok(())
}

fn ruby_style_associations(
    request: RubyStyleRequest<'_>,
) -> Result<Vec<crate::RubyRun>, LayoutError> {
    let RubyStyleRequest {
        kind,
        global_base,
        declared,
        annotation,
        prepared,
        paragraph_offset,
    } = request;
    if !declared.is_empty() {
        return Ok(declared.to_vec());
    }
    let invalid = || {
        LayoutError::invalid_document(
            "document.invalid-construct-range",
            Some(global_base.clone()),
            "an annotation base must name shaped text inside its paragraph",
        )
    };
    let local_start = global_base
        .start
        .checked_sub(paragraph_offset)
        .ok_or_else(invalid)?;
    let local_end = global_base
        .end
        .checked_sub(paragraph_offset)
        .ok_or_else(invalid)?;
    let bases: Vec<_> = prepared
        .clusters
        .iter()
        .filter(|cluster| local_start <= cluster.range.start && cluster.range.end <= local_end)
        .collect();
    let readings: Vec<_> = grapheme_ranges(annotation).collect();
    if kind == crate::RubyKind::Mono && bases.len() == readings.len() {
        return bases
            .iter()
            .zip(readings)
            .map(|(base, reading)| {
                let start = base
                    .range
                    .start
                    .checked_add(paragraph_offset)
                    .ok_or_else(invalid)?;
                let end = base
                    .range
                    .end
                    .checked_add(paragraph_offset)
                    .ok_or_else(invalid)?;
                Ok(crate::RubyRun::new(start..end, reading))
            })
            .collect();
    }
    Ok(vec![crate::RubyRun::new(
        global_base.clone(),
        0..annotation.len(),
    )])
}

/// The lowered core constructs, per-construct attachment shapes, and each construct's paragraph-local range paired with its document ordinal.
type LoweredConstructs = (
    Vec<jlreq_core::Construct>,
    Vec<Option<AttachmentShape>>,
    Vec<(Range<usize>, usize)>,
);

fn assign_line_metadata(lines: &mut [TextLine], source_order: &[usize]) {
    let physical = |i: usize| source_order.get(i).copied().unwrap_or(i);
    for logical in 0..lines.len() {
        let index = physical(logical);
        if let Some(line) = lines.get(index) {
            let different = |i| {
                lines
                    .get(physical(i))
                    .is_none_or(|other| other.paragraph_index != line.paragraph_index)
            };
            let first = logical.checked_sub(1).is_none_or(different);
            let last = logical.checked_add(1).is_none_or(different);
            if let Some(row) = lines.get_mut(index) {
                row.index = index;
                row.first_in_paragraph = first;
                row.last_in_paragraph = last;
            }
        }
    }
}

/// Where a blank paragraph's caret sits on the inline axis.
///
/// An empty line occupies no inline space, so alignment distributes the whole measure that the indent does not claim.
/// Justify aligns like start, matching the core's treatment of a line it cannot stretch.
const fn empty_line_inline(
    line_extent: jlreq_core::InlineExtent,
    first_line_indent: jlreq_core::InlineExtent,
    alignment: Alignment,
) -> jlreq_core::InlineOffset {
    let remaining = crate::units::inline_gap(line_extent, first_line_indent)
        .max(jlreq_core::InlineExtent::zero());
    let offset = match alignment {
        Alignment::Start | Alignment::Justify => jlreq_core::InlineExtent::zero(),
        Alignment::Center => crate::units::half_extent(remaining),
        Alignment::End => remaining,
    };
    jlreq_core::InlineOffset::zero()
        .advanced_by(first_line_indent)
        .advanced_by(offset)
}

/// Say how many opportunities of each strength the composer was given.
///
/// Count the interior candidates accepted by the core, excluding its mandatory paragraph end.
fn trace_breaks(
    trace: &mut DocumentTrace,
    paragraph: usize,
    range: &Range<usize>,
    breaks: &[jlreq_core::Break],
) {
    let interior = breaks
        .iter()
        .take_while(|entry| entry.offset() < range.len());
    let mandatory = interior
        .clone()
        .filter(|entry| entry.is_mandatory())
        .count();
    let discretionary = interior
        .clone()
        .filter(|entry| entry.is_discretionary())
        .count();
    trace.record(
        Site::in_paragraph(paragraph, range.clone()),
        Fact::BreaksCollected {
            allowed: interior
                .filter(|entry| !entry.is_mandatory() && !entry.is_discretionary())
                .count(),
            discretionary,
            mandatory,
        },
    );
}

/// The facade's own coarse script partition, as the trace names it.
const fn trace_script(class: ScriptClass) -> Script {
    match class {
        ScriptClass::Japanese => Script::Japanese,
        ScriptClass::Latin => Script::Latin,
        ScriptClass::Rtl => Script::Rtl,
        ScriptClass::Emoji => Script::Emoji,
        ScriptClass::Other => Script::Other,
    }
}

/// The direction a run was shaped in, as the trace names it.
const fn trace_direction(direction: Direction) -> RunDirection {
    match direction {
        Direction::LeftToRight => RunDirection::LeftToRight,
        Direction::RightToLeft => RunDirection::RightToLeft,
        Direction::TopToBottom => RunDirection::TopToBottom,
        Direction::BottomToTop | Direction::Invalid => RunDirection::Other,
    }
}

/// Say what a core diagnostic means, in the facade's own words.
///
/// `jlreq_core::Diagnostic` carries no message, so every core-originating diagnostic used to arrive at a caller wearing one constant sentence and could only be told apart by its code.
/// The core's codes are already a closed set with a documented meaning each, so the sentence is derived here rather than added to a core output type: the seam gains the message and the core keeps the shape the census was run against.
///
/// A code this does not know is a core release ahead of this facade.
/// It says so plainly rather than guessing, and the code itself remains the compatibility key.
fn core_diagnostic_message(code: &str) -> &'static str {
    match code {
        "layout.overfull" => {
            "the line could not be reduced to the measure; its extent exceeds the line extent"
        },
        "layout.widow" => "the final line holds fewer base clusters than the widow policy asks for",
        _ => {
            "the core composer produced a recoverable layout diagnostic this release does not name"
        },
    }
}

/// Every warichu in this paragraph, as byte ranges local to its content.
///
/// Read from the document rather than from the lowered constructs because the clusters have to carry the reduced size *before* they are handed to the composer, and the constructs are lowered after that.
fn warichu_ranges(
    document: &Document,
    content: &Range<usize>,
) -> Result<Vec<Range<usize>>, LayoutError> {
    document
        .constructs()
        .filter_map(|construct| match construct {
            crate::InlineConstruct::Warichu { range } => Some(range),
            crate::InlineConstruct::Ruby { .. }
            | crate::InlineConstruct::TateChuYoko { .. }
            | crate::InlineConstruct::EmphasisDots { .. }
            | crate::InlineConstruct::Furiwake { .. }
            | crate::InlineConstruct::Jidori { .. }
            | crate::InlineConstruct::ReferenceMark { .. }
            | crate::InlineConstruct::Script { .. }
            | crate::InlineConstruct::Formula { .. } => None,
        })
        .filter(|range| content.start <= range.start && range.end <= content.end)
        .map(|range| paragraph_bytes(&range, content.start))
        .collect()
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::{LayoutEngine, PrepareRequest, take_reserved_unicode_buffer};
    use crate::engine::fixtures::fixture_fonts;
    use crate::engine::preparation::CallState;
    use crate::trace::DocumentTrace;
    use crate::{FontLibrary, FontResource, FontStyle, LayoutOptions};

    #[test]
    fn native_buffer_refusal_is_reported_and_the_engine_recovers() {
        let (fonts, _, _) = fixture_fonts();
        let options = LayoutOptions::try_new(200.0, 16.0).unwrap();
        let mut engine = LayoutEngine::new();
        let first = engine
            .layout("日本語 abc", &fonts, options.clone())
            .unwrap();
        assert!(engine.unicode_buffer.is_some());
        let refused =
            take_reserved_unicode_buffer(&mut engine.unicode_buffer, usize::MAX).map(|_| ());
        assert_eq!(
            refused,
            Err(crate::LayoutError::ShapingBufferReservation {
                requested_codepoints: usize::MAX
            }),
            "the native reservation failure must be returned"
        );
        assert!(engine.unicode_buffer.is_none());
        let recovered = engine
            .layout("日本語 abc", &fonts, options.clone())
            .unwrap();
        let fresh = LayoutEngine::new()
            .layout("日本語 abc", &fonts, options)
            .unwrap();
        assert_eq!(recovered, fresh);
        assert_eq!(recovered, first);
        assert!(engine.unicode_buffer.is_some());
    }

    #[test]
    fn engine_debug_and_font_cache_observe_face_and_byte_identity() {
        let (fonts, id, _) = fixture_fonts();
        let resource = fonts.get(&id).unwrap().clone();
        let mut engine = LayoutEngine::new();
        assert!(format!("{engine:?}").contains("cached_fonts: 0"));
        engine.ensure_cache(&resource).unwrap();
        assert!(format!("{engine:?}").contains("cached_fonts: 1"));

        let replacement = FontResource {
            bytes: Arc::from(resource.bytes().to_vec()),
            ..resource.clone()
        };
        assert!(!Arc::ptr_eq(&resource.bytes, &replacement.bytes));
        engine.ensure_cache(&replacement).unwrap();
        assert!(Arc::ptr_eq(
            &engine.fonts[&id.slot()].bytes,
            &replacement.bytes
        ));

        let invalid_face = FontResource {
            face_index: u32::MAX,
            ..replacement
        };
        assert!(engine.ensure_cache(&invalid_face).is_err());
    }

    /// The type a person reaches for when a glyph came from the wrong face must say what it is holding, not only how much of it.
    #[test]
    fn the_engine_debug_names_the_faces_it_cached() {
        let (fonts, first, _) = fixture_fonts();
        let options = LayoutOptions::try_new(200.0, 16.0).unwrap();
        let mut engine = LayoutEngine::new();
        assert!(format!("{engine:?}").contains("cached_fonts: 0"));

        let layout = engine.layout("A", &fonts, options).unwrap();
        assert_eq!(layout.source(), "A");
        let rendered = format!("{engine:?}");
        assert!(rendered.contains("cached_fonts: 1"), "{rendered}");
        assert!(
            rendered.contains(&format!("({}, 0, ", first.get())),
            "the cached face is named by id and TTC face index: {rendered}"
        );
        assert!(rendered.contains("shaper_buffer_held: true"), "{rendered}");
    }

    #[test]
    fn preparation_groups_only_identical_non_tab_runs() {
        let (fonts, _, _) = fixture_fonts();
        let options = LayoutOptions::try_new(200.0, 16.0).unwrap();
        let mut engine = LayoutEngine::new();
        let mut call = CallState::new(&options);
        let prepared = engine
            .prepare_text(
                &PrepareRequest {
                    source: "AB",
                    paragraph_index: 0,
                    global_offset: 0,
                    spans: &[],
                    inline_sizes: &[],
                    mandatory_breaks: &[],
                    fonts: &fonts,
                    options: &options,
                    diagnostic_range: None,
                },
                &mut call,
                &mut DocumentTrace::off(),
            )
            .unwrap();
        assert_eq!(call.runs, 1);
        assert_eq!(prepared.clusters.len(), 2);

        let mut tabbed_call = CallState::new(&options);
        let tabbed_prepared = engine
            .prepare_text(
                &PrepareRequest {
                    source: "A\tB",
                    paragraph_index: 0,
                    global_offset: 0,
                    spans: &[],
                    inline_sizes: &[],
                    mandatory_breaks: &[],
                    fonts: &fonts,
                    options: &options,
                    diagnostic_range: None,
                },
                &mut tabbed_call,
                &mut DocumentTrace::off(),
            )
            .unwrap();
        assert_eq!(tabbed_call.runs, 2);
        assert_eq!(tabbed_prepared.clusters.len(), 3);
        assert!(tabbed_prepared.clusters[1].glyphs.is_empty());
    }

    #[test]
    fn repeated_graphemes_reuse_exact_fallback_shaping_within_each_call() {
        let mut fonts = FontLibrary::new();
        fonts
            .register_face(
                Arc::<[u8]>::from(font_test_data::NOTO_SANS_JP_CFF),
                crate::FontFaceOptions::new("Japanese", FontStyle::NORMAL).with_index(0),
            )
            .unwrap();
        let emoji = fonts
            .register_face(
                Arc::<[u8]>::from(font_test_data::NOTO_COLOR_EMOJI_FLAGS),
                crate::FontFaceOptions::new("Emoji", FontStyle::NORMAL).with_index(0),
            )
            .unwrap();
        let options = LayoutOptions::try_new(300.0, 16.0).unwrap();
        let mut engine = LayoutEngine::new();

        for _ in 0_i32..2_i32 {
            let mut call = CallState::new(&options);
            let prepared = engine
                .prepare_text(
                    &PrepareRequest {
                        source: "🇪🇨🇪🇨🇪🇨🇪🇨",
                        paragraph_index: 0,
                        global_offset: 0,
                        spans: &[],
                        inline_sizes: &[],
                        mandatory_breaks: &[],
                        fonts: &fonts,
                        options: &options,
                        diagnostic_range: None,
                    },
                    &mut call,
                    &mut DocumentTrace::off(),
                )
                .unwrap();
            assert_eq!(prepared.clusters.len(), 4);
            assert_eq!(call.font_candidates.len(), 1);
            assert_eq!(call.font_selections.len(), 1);
            assert_eq!(call.shape_calls, 3, "two fallbacks plus one shaping run");
            assert!(
                call.shape_calls < 9,
                "uncached fallback would shape both faces for every grapheme"
            );
            assert!(
                prepared
                    .clusters
                    .iter()
                    .flat_map(|cluster| &cluster.glyphs)
                    .all(|glyph| glyph.font_id == emoji)
            );
        }
    }
}
