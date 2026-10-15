// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What the facade answers, written into a record field by field.
//!
//! A `TextLayout` is recorded through its public accessors alone: every line, every glyph, every trim, every face, every diagnostic, the renderings the facade itself offers, and the answers its editing queries give over the source.
//! Every float value is written as its bits, and the 26.6 integer beside it is written too, so a change in either the stored value or its conversion moves the digest.
//! The facade's own renderings of a line or a glyph print floats as text; they are recorded as well, beside the bits rather than instead of them, because a caller can read them.

use jlreq::replay::Bundle;
use jlreq::trace::DocumentTrace;
use jlreq::{
    Affinity, Diagnostic, DiagnosticSeverity, DocumentBuilder, FontLibrary, FontResource,
    FontSlant, FontStyle, FontVariation, GlyphPlacement, GlyphTransform, HitTest, LayoutError,
    Point, Rect, RegionPlan, TextLayout, TextLine, WritingMode,
};

use crate::BehaviorError;
use crate::lock::{self, Record};

/// The most byte offsets one layout's editing queries are asked at.
///
/// Every offset is asked every editing question, the caret questions once in each affinity, and each answer scans the layout, so the sweep is quadratic.
/// A source with more boundaries than this is sampled at an even stride, which is still a fixed set of offsets.
const MAX_QUERIED_OFFSETS: usize = 64;

/// The most glyph origins one layout is hit-tested at, for the same reason.
const MAX_HIT_POINTS: usize = 64;

/// A float, as its bits.
pub(crate) fn float(record: &mut Record, value: f32) {
    record.unsigned(u64::from(value.to_bits()));
}

/// An optional float, with its presence written first.
fn optional_float(record: &mut Record, value: Option<f32>) {
    record.flag(value.is_some());
    if let Some(value) = value {
        float(record, value);
    }
}

/// A point, as the bits of both coordinates and their 26.6 integers.
fn point(record: &mut Record, value: Point) {
    float(record, value.x());
    float(record, value.y());
    record.signed(i64::from(value.x_26_6()));
    record.signed(i64::from(value.y_26_6()));
}

/// A rectangle, as the bits of its four floats and its 26.6 integers.
fn rect(record: &mut Record, value: Rect) {
    float(record, value.x());
    float(record, value.y());
    float(record, value.width());
    float(record, value.height());
    let (x, y, width, height) = value.as_26_6();
    for each in <[i32; 4]>::from((x, y, width, height)) {
        record.signed(i64::from(each));
    }
}

/// Every rectangle of a list, count first.
fn rects(record: &mut Record, values: &[Rect]) {
    record.count(values.len());
    for value in values {
        rect(record, *value);
    }
}

/// A caret or hit-test answer.
fn hit(record: &mut Record, value: HitTest) {
    record.count(value.byte_offset());
    record.text(affinity_name(value.affinity()));
    record.flag(value.is_inside());
}

/// An optional caret answer.
fn optional_hit(record: &mut Record, value: Option<HitTest>) {
    record.flag(value.is_some());
    if let Some(value) = value {
        hit(record, value);
    }
}

/// An affinity, by a name that does not move when the variant is renamed.
const fn affinity_name(affinity: Affinity) -> &'static str {
    match affinity {
        Affinity::Upstream => "upstream",
        Affinity::Downstream => "downstream",
        _ => "unknown-affinity",
    }
}

/// A facade writing mode, by a name that does not move when the variant is renamed.
const fn writing_mode_name(mode: WritingMode) -> &'static str {
    match mode {
        WritingMode::HorizontalTb => "horizontal-tb",
        WritingMode::VerticalRl => "vertical-rl",
        _ => "unknown-writing-mode",
    }
}

/// A glyph transform, by a name that does not move when the variant is renamed.
const fn glyph_transform_name(transform: GlyphTransform) -> &'static str {
    match transform {
        GlyphTransform::Identity => "identity",
        GlyphTransform::RotateClockwise => "rotate-clockwise",
        GlyphTransform::TateChuYoko => "tate-chu-yoko",
        _ => "unknown-transform",
    }
}

/// A facade diagnostic's severity, by a name that does not move when the variant is renamed.
const fn severity_name(severity: DiagnosticSeverity) -> &'static str {
    match severity {
        DiagnosticSeverity::Info => "info",
        DiagnosticSeverity::Warning => "warning",
        DiagnosticSeverity::Error => "error",
        _ => "unknown-severity",
    }
}

/// A face's slant, by a name that does not move when the variant is renamed.
const fn slant_name(slant: FontSlant) -> &'static str {
    match slant {
        FontSlant::Normal => "normal",
        FontSlant::Italic => "italic",
        FontSlant::Oblique => "oblique",
        _ => "unknown-slant",
    }
}

/// A face style.
fn font_style(record: &mut Record, style: FontStyle) {
    record.unsigned(u64::from(style.weight()));
    record.unsigned(u64::from(style.width()));
    record.text(slant_name(style.slant()));
}

/// Variation settings, count first.
fn variations(record: &mut Record, values: &[FontVariation]) {
    record.count(values.len());
    for variation in values {
        record.label("variation");
        for byte in variation.tag().bytes() {
            record.unsigned(u64::from(byte));
        }
        float(record, variation.value());
        record.signed(i64::from(variation.value_26_6()));
    }
}

/// A facade diagnostic, including its own rendering.
pub(crate) fn diagnostic(record: &mut Record, value: &Diagnostic) {
    record.label("diagnostic");
    record.text(value.code());
    record.text(severity_name(value.severity()));
    lock::optional_range(record, value.range());
    record.text(value.message());
    record.flag(value.jlreq().is_some());
    if let Some(address) = value.jlreq() {
        record.text(address);
    }
    record.text(&value.to_string());
}

/// A refusal from the facade: its code, the range and message it names, and its rendering.
pub(crate) fn error(record: &mut Record, value: &LayoutError) {
    record.label("layout-error");
    record.text(value.code());
    lock::optional_range(record, value.range());
    record.flag(value.message().is_some());
    if let Some(message) = value.message() {
        record.text(message);
    }
    record.text(&value.to_string());
}

/// A face as a layout reports it: identity, name, style, synthesis, metrics and variations.
fn face(record: &mut Record, value: &FontResource) {
    record.label("face");
    record.count(value.id().get());
    record.count(value.bytes().len());
    record.unsigned(u64::from(value.face_index()));
    record.text(value.family());
    font_style(record, value.style());
    variations(record, value.default_variations());
    let synthesis = value.synthesis();
    record.flag(synthesis.embolden());
    optional_float(record, synthesis.skew());
    record.flag(synthesis.skew_26_6().is_some());
    if let Some(skew) = synthesis.skew_26_6() {
        record.signed(i64::from(skew));
    }
    record.flag(synthesis.is_empty());
    record.flag(value.metrics().is_some());
    if let Some(metrics) = value.metrics() {
        float(record, metrics.ascent());
        float(record, metrics.descent());
        float(record, metrics.line_gap());
        optional_float(record, metrics.x_height());
        optional_float(record, metrics.cap_height());
        optional_float(record, metrics.underline_position());
        optional_float(record, metrics.underline_thickness());
    }
}

/// One placed glyph, every accessor of it.
fn glyph(record: &mut Record, value: &GlyphPlacement) {
    record.label("glyph");
    record.count(value.font_id().get());
    record.unsigned(u64::from(value.glyph_id()));
    record.range(value.source_range());
    record.flag(value.annotation().is_some());
    if let Some(annotation) = value.annotation() {
        record.count(annotation.construct());
        record.range(annotation.range());
    }
    record.flag(value.construct().is_some());
    if let Some(construct) = value.construct() {
        record.count(construct);
    }
    point(record, value.origin());
    point(record, value.draw_origin());
    for each in [
        value.x(),
        value.y(),
        value.advance_x(),
        value.advance_y(),
        value.offset_x(),
        value.offset_y(),
        value.font_size(),
        value.inline_size(),
    ] {
        float(record, each);
    }
    record.signed(i64::from(value.font_size_fixed().units()));
    record.signed(i64::from(value.inline_size_fixed().units()));
    variations(record, value.variations());
    let (x, y, advance_x, advance_y, offset_x, offset_y) = value.geometry_26_6();
    for each in <[i32; 6]>::from((x, y, advance_x, advance_y, offset_x, offset_y)) {
        record.signed(i64::from(each));
    }
    record.text(glyph_transform_name(value.transform()));
    record.text(writing_mode_name(value.writing_mode()));
    record.unsigned(u64::from(value.bidi_level()));
    rect(record, value.cell_bounds());
    record.text(&value.to_string());
}

/// One line, its glyphs and its trims.
fn line(record: &mut Record, value: &TextLine) {
    record.label("line");
    record.range(value.range());
    record.count(value.index());
    record.count(value.paragraph_index());
    record.flag(value.is_first_in_paragraph());
    record.flag(value.is_last_in_paragraph());
    point(record, value.origin());
    float(record, value.inline_extent());
    float(record, value.block_extent());
    record.signed(i64::from(value.inline_extent_fixed().units()));
    record.signed(i64::from(value.block_extent_fixed().units()));
    record.text(writing_mode_name(value.writing_mode()));
    rect(record, value.bounds());
    record.count(value.glyphs().len());
    for each in value.glyphs() {
        glyph(record, each);
    }
    record.count(value.trims().len());
    for trim in value.trims() {
        record.label("trim");
        record.range(trim.range());
        record.signed(i64::from(trim.amount()));
        float(record, trim.amount_f32());
        record.text(lock::trim_side_name(trim.side()));
        record.text(trim.jlreq());
    }
    record.text(&value.to_string());
}

/// Every answer a layout gives: its geometry, its faces, its diagnostics, its editing queries and how it flows into regions.
pub(crate) fn layout(record: &mut Record, value: &TextLayout) -> Result<(), BehaviorError> {
    record.label("text-layout");
    record.text(value.source());
    record.text(writing_mode_name(value.writing_mode()));
    match DocumentBuilder::new(value.source()).build() {
        Ok(document) => record.text(&jlreq::replay::write(
            &document,
            value.options(),
            &FontLibrary::new(),
        )),
        Err(refused) => error(record, &refused),
    }
    record.count(value.lines().len());
    for each in value.lines() {
        line(record, each);
    }
    record.count(value.fonts().len());
    for each in value.fonts() {
        face(record, each);
    }
    record.flag(value.bounds().is_some());
    if let Some(bounds) = value.bounds() {
        rect(record, bounds);
    }
    record.count(value.diagnostics().len());
    for each in value.diagnostics() {
        diagnostic(record, each);
    }
    editing(record, value);
    hits(record, value);
    flow(record, value)?;
    Ok(())
}

/// The byte offsets a layout's editing queries are asked at: every character boundary and the end, sampled evenly once there are more than the sweep allows.
fn queried_offsets(source: &str) -> Vec<usize> {
    let boundaries: Vec<usize> = source
        .char_indices()
        .map(|(offset, _)| offset)
        .chain([source.len()])
        .collect();
    let stride = boundaries.len().div_ceil(MAX_QUERIED_OFFSETS).max(1);
    boundaries.into_iter().step_by(stride).collect()
}

/// What the editing surface answers at each queried offset, with the caret queries asked in both affinities.
fn editing(record: &mut Record, value: &TextLayout) {
    let offsets = queried_offsets(value.source());
    record.label("editing");
    record.count(offsets.len());
    for offset in &offsets {
        let offset = *offset;
        record.count(offset);
        record.flag(value.line_index_at(offset).is_some());
        if let Some(index) = value.line_index_at(offset) {
            record.count(index);
        }
        for boundary in [
            value.next_grapheme_boundary(offset),
            value.prev_grapheme_boundary(offset),
        ] {
            record.flag(boundary.is_some());
            if let Some(boundary) = boundary {
                record.count(boundary);
            }
        }
        lock::optional_range(record, value.word_range_at(offset));
        lock::optional_range(record, value.sentence_range_at(offset));
        for affinity in [Affinity::Upstream, Affinity::Downstream] {
            optional_hit(record, value.next_visual_caret(offset, affinity));
            optional_hit(record, value.prev_visual_caret(offset, affinity));
            optional_hit(record, value.caret_previous_line(offset, affinity));
            optional_hit(record, value.caret_next_line(offset, affinity));
            let caret = value.caret_rect(offset, affinity);
            record.flag(caret.is_some());
            if let Some(caret) = caret {
                rect(record, caret);
            }
        }
        rects(record, &value.selection_rects(0..offset));
        rects(record, &value.selection_rects_filled(0..offset));
    }
}

/// Where hit testing lands at every line origin, at every glyph origin up to the cap, and at each corner of the layout's bounds.
fn hits(record: &mut Record, value: &TextLayout) {
    let mut points: Vec<Point> = value.lines().iter().map(TextLine::origin).collect();
    points.extend(
        value
            .glyphs()
            .take(MAX_HIT_POINTS)
            .map(GlyphPlacement::origin),
    );
    if let Some(bounds) = value.bounds() {
        let right = bounds.x() + bounds.width();
        let bottom = bounds.y() + bounds.height();
        for (x, y) in [
            (bounds.x(), bounds.y()),
            (right, bounds.y()),
            (bounds.x(), bottom),
            (right, bottom),
        ] {
            if let Ok(corner) = Point::try_new(x, y) {
                points.push(corner);
            }
        }
    }
    record.label("hits");
    record.count(points.len());
    for each in points {
        point(record, each);
        hit(record, value.hit_test(each));
    }
}

/// How a layout flows into fixed regions two lines of the ordinary size tall, holding orphans and widows to two.
fn flow(record: &mut Record, value: &TextLayout) -> Result<(), BehaviorError> {
    let plan = RegionPlan::try_new(40.0)?
        .orphan(2)
        .widow(2)
        .line_gap(4.0)?
        .build()?;
    record.label("flow");
    match value.flow(&plan) {
        Ok(flowed) => {
            record.count(flowed.regions().len());
            for region in flowed.regions() {
                record.range(region.lines());
                float(record, region.block_extent());
                record.signed(i64::from(region.block_extent_fixed().units()));
                float(record, region.offered());
                record.signed(i64::from(region.offered_fixed().units()));
            }
            record.range(flowed.placed());
            record.count(flowed.diagnostics().len());
            for each in flowed.diagnostics() {
                diagnostic(record, each);
            }
        },
        Err(refused) => error(record, &refused),
    }
    Ok(())
}

/// A layout the facade produced or refused.
pub(crate) fn outcome(
    record: &mut Record,
    value: &Result<TextLayout, LayoutError>,
) -> Result<(), BehaviorError> {
    match value {
        Ok(laid_out) => layout(record, laid_out)?,
        Err(refused) => error(record, refused),
    }
    Ok(())
}

/// What a document trace recorded, as the rendering the goldens hold.
pub(crate) fn trace(record: &mut Record, value: &DocumentTrace) {
    record.label("document-trace");
    record.count(value.events().len());
    record.flag(value.is_truncated());
    record.text(&value.to_string());
}

/// A replay bundle: what it writes back as, the faces it names, and what it lays out to with the given library.
pub(crate) fn bundle(
    record: &mut Record,
    value: &Bundle,
    fonts: &FontLibrary,
) -> Result<(), BehaviorError> {
    record.label("bundle");
    record.text(&jlreq::replay::write(
        value.document(),
        value.options(),
        &FontLibrary::new(),
    ));
    record.count(value.faces().len());
    for each in value.faces() {
        record.text(each.family());
        font_style(record, each.style());
        record.unsigned(u64::from(each.face_index()));
        record.count(each.byte_length());
        for byte in each.digest() {
            record.unsigned(u64::from(byte));
        }
    }
    record.count(value.mismatched_faces(fonts).len());
    outcome(record, &value.replay(fonts))
}
