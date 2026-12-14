// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Reduce a reported layout to the smallest one that still shows what was reported.
//!
//! A [`Bundle`] makes a disagreement reproducible; it does not make it *small*. What arrives attached to an issue is a chapter, and the sentence that misbehaves is somewhere in it, under a style that states forty things of which two matter.
//!
//! `cargo fuzz tmin` shrinks bytes, which is the right tool for a parser and the wrong one here: every byte it removes from a bundle is as likely to make the file unparsable as to make the document smaller, and a bundle that no longer reads tells a maintainer nothing.
//! What shrinks a *document* has to know what a document is made of — that a construct can be dropped, that a span can be dropped, that deleting a run of text means moving every range after it, that a policy answer that changes nothing can go back to the profile's.
//!
//! So the reductions here are domain reductions, and the predicate is the caller's: they say what "still interesting" means — a diagnostic that still fires, a glyph still in the wrong place, a panic still reached — and this walks the document down to the smallest bundle that still satisfies it.
//!
//! Nothing is invented and nothing is guessed: every candidate is built through [`DocumentBuilder`](crate::DocumentBuilder), so a reduction that would produce a document the builder refuses is simply not a candidate, and the result is always a bundle a caller can write out and hand back.

use core::ops::Range;

use super::{Bundle, Face};
use crate::document::{DocumentConstruct, TextRole};
use crate::{
    Alignment, BaseDirection, DocumentBuilder, FontStyle, GlyphScale, LayoutOptions, MetricsFrame,
    ParagraphStyle, ResourceLimits, RubyScale, SpanStyle, Widow, WritingMode,
};

/// How many candidates a default [`shrink`] will try before it stops.
///
/// A predicate that lays a document out costs milliseconds, so ten thousand of them is a handful of seconds — small enough to run without thinking about it, large enough to reach a fixed point on anything a person actually reports.
pub const DEFAULT_ATTEMPTS: usize = 10_000;
const MANDATORY_BREAK: u8 = 0;
const DISCRETIONARY_BREAK: u8 = 1;
const PROHIBITED_BREAK: u8 = 2;

/// What a shrink did.
#[derive(Debug, Clone, PartialEq)]
pub struct Shrunk {
    bundle: Bundle,
    tried: usize,
    kept: usize,
    rounds: usize,
    exhausted: bool,
}

impl Shrunk {
    /// The smallest bundle that still satisfied the predicate.
    #[must_use]
    pub const fn bundle(&self) -> &Bundle {
        &self.bundle
    }

    /// How many candidates were offered to the predicate.
    #[must_use]
    pub const fn tried(&self) -> usize {
        self.tried
    }

    /// How many of them it accepted, which is how many reductions the result holds.
    #[must_use]
    pub const fn kept(&self) -> usize {
        self.kept
    }

    /// How many passes over the whole candidate set were made.
    ///
    /// A pass accepts at most one candidate and then starts over, so a shrink that reached a fixed point made exactly one pass more than it made keeps.
    /// A count above that is how a caller sees a shrink still moving when [`is_exhausted`](Self::is_exhausted) says it stopped.
    #[must_use]
    pub const fn rounds(&self) -> usize {
        self.rounds
    }

    /// Whether the attempt budget ran out before a fixed point.
    ///
    /// A shrink that stopped here is still correct — the bundle it returns still satisfies the predicate — but it is not minimal for these reductions, and a caller with time to spare should run [`shrink_within`] again with a larger budget.
    #[must_use]
    pub const fn is_exhausted(&self) -> bool {
        self.exhausted
    }
}

/// Reduce `bundle` to the smallest one `interesting` still accepts.
///
/// The predicate is called with candidate bundles and must answer the same way for the same bundle every time; a predicate that is not a function of its argument produces a result that is not a function of the input, which is the one property a reduced repro has to have.
///
/// The original bundle is never offered to the predicate — a caller has already decided it is interesting — and the result always satisfies it, because a candidate is kept only when it does.
pub fn shrink<F>(bundle: &Bundle, interesting: F) -> Shrunk
where
    F: FnMut(&Bundle) -> bool,
{
    shrink_within(bundle, DEFAULT_ATTEMPTS, interesting)
}

/// The same, with a stated budget of predicate calls.
pub fn shrink_within<F>(bundle: &Bundle, attempts: usize, mut interesting: F) -> Shrunk
where
    F: FnMut(&Bundle) -> bool,
{
    let mut best = bundle.clone();
    let (mut tried, mut kept, mut rounds) = (0_usize, 0_usize, 0_usize);
    let mut exhausted = false;

    for _ in 0..=attempts {
        rounds = rounds.saturating_add(1);
        let mut improved = false;
        for candidate in candidates(&best) {
            if tried >= attempts {
                exhausted = true;
                break;
            }
            tried = tried.saturating_add(1);
            if interesting(&candidate) {
                best = candidate;
                kept = kept.saturating_add(1);
                improved = true;
                break;
            }
        }
        if exhausted || !improved {
            break;
        }
    }
    Shrunk {
        bundle: best,
        tried,
        kept,
        rounds,
        exhausted,
    }
}

/// Every one-step reduction of `bundle`, largest first.
///
/// Order is the whole of a greedy shrinker's quality: deleting half the text first means one accepted candidate does the work of a thousand single-character ones, and dropping a construct before simplifying a span means the span may not need simplifying at all.
fn candidates(bundle: &Bundle) -> Vec<Bundle> {
    let mut found = Vec::new();
    text_deletions(bundle, &mut found);
    construct_deletions(bundle, &mut found);
    span_deletions(bundle, &mut found);
    paragraph_style_deletions(bundle, &mut found);
    break_deletions(bundle, &mut found);
    option_simplifications(bundle, &mut found);
    span_simplifications(bundle, &mut found);
    found
}

/// The document a bundle holds, taken apart into the pieces a reduction edits.
struct Parts {
    tables: Vec<crate::document::Anchored<crate::Table>>,
    images: Vec<crate::document::Anchored<crate::Illustration>>,
    blocks: Vec<crate::DocumentBlock>,
    text: String,
    spans: Vec<(Range<usize>, SpanStyle)>,
    paragraphs: Vec<(Range<usize>, ParagraphStyle)>,
    constructs: Vec<DocumentConstruct>,
    mandatory: Vec<usize>,
    discretionary: Vec<usize>,
    prohibited: Vec<usize>,
}

impl Parts {
    fn of(bundle: &Bundle) -> Self {
        let document = bundle.document();
        Self {
            text: document.text().to_owned(),
            blocks: document.blocks().to_vec(),
            tables: document.tables.iter().map(|(t, _)| t.clone()).collect(),
            images: document
                .images
                .iter()
                .map(|(image, _)| image.clone())
                .collect(),
            spans: document
                .spans()
                .map(|(range, style)| (range, style.clone()))
                .collect(),
            paragraphs: document
                .paragraph_styles()
                .map(|(range, style)| (range, style.clone()))
                .collect(),
            constructs: document.constructs.clone(),
            mandatory: document.mandatory_breaks().to_vec(),
            discretionary: document.discretionary_breaks().to_vec(),
            prohibited: document.prohibited_breaks().to_vec(),
        }
    }

    /// Rebuild a bundle from these pieces, or nothing when the builder refuses them.
    ///
    /// A reduction that produces a document `DocumentBuilder` will not accept is not a reduction; it is simply skipped, which is what keeps every candidate a bundle a caller could have written themselves.
    fn rebuild(self, options: LayoutOptions, faces: Vec<Face>) -> Option<Bundle> {
        let mut builder = DocumentBuilder::new(self.text);
        for table in self.tables {
            if builder.table(table.id, table.anchor, table.item).is_err() {
                return None;
            }
        }
        for image in self.images {
            if builder
                .illustration(image.id, image.anchor, image.item)
                .is_err()
            {
                return None;
            }
        }
        for block in self.blocks {
            if builder.block(block).is_err() {
                return None;
            }
        }
        for (kind, offsets) in [
            (MANDATORY_BREAK, &self.mandatory),
            (DISCRETIONARY_BREAK, &self.discretionary),
            (PROHIBITED_BREAK, &self.prohibited),
        ] {
            for offset in offsets {
                let applied = match kind {
                    MANDATORY_BREAK => builder.mandatory_break(*offset),
                    DISCRETIONARY_BREAK => builder.discretionary_break(*offset),
                    _ => builder.prohibit_break(*offset),
                };
                match applied {
                    Ok(_) => {},
                    Err(_) => return None,
                }
            }
        }
        for (range, style) in self.spans {
            match builder.span(range, style) {
                Ok(_) => {},
                Err(_) => return None,
            }
        }
        for (range, style) in self.paragraphs {
            match builder.paragraph_style(range, style) {
                Ok(_) => {},
                Err(_) => return None,
            }
        }
        for construct in self.constructs {
            match super::add_construct(&mut builder, construct) {
                Ok(()) => {},
                Err(_) => return None,
            }
        }
        let document = match builder.build() {
            Ok(document) => document,
            Err(_) => return None,
        };
        Some(Bundle {
            document,
            options,
            faces,
        })
    }
}

/// Rebuild `bundle` with `parts` in place of its document.
fn with(bundle: &Bundle, parts: Parts) -> Option<Bundle> {
    parts.rebuild(bundle.options().clone(), bundle.faces().to_vec())
}

/// Rebuild `bundle` with `options` in place of its own.
fn with_options(bundle: &Bundle, options: LayoutOptions) -> Bundle {
    Bundle {
        document: bundle.document().clone(),
        options,
        faces: bundle.faces().to_vec(),
    }
}

/// Delete a run of text, in halves and then in characters, moving every range after it.
///
/// Halves first: one accepted candidate then does the work of every single-character one under it, which is what makes a greedy shrinker converge on a chapter rather than crawl.
fn text_deletions(bundle: &Bundle, found: &mut Vec<Bundle>) {
    const HALVES_PER_REDUCTION: usize = 2;
    let text = bundle.document().text();
    if text.is_empty() {
        return;
    }

    let mut cuts: Vec<Range<usize>> = Vec::new();
    let mut span = text.len();
    loop {
        let mut at = 0;
        while at < text.len() {
            cuts.push(at..at.saturating_add(span).min(text.len()));
            at = at.saturating_add(span);
        }
        if span == 1 {
            break;
        }
        span = span.div_ceil(HALVES_PER_REDUCTION);
    }
    for cut in cuts {
        if let Some(candidate) = delete(bundle, &cut) {
            found.push(candidate);
        }
    }
}

/// The bundle with `cut` removed from its text and every range moved or dropped.
fn delete(bundle: &Bundle, cut: &Range<usize>) -> Option<Bundle> {
    let held = Parts::of(bundle);
    let mut text = String::with_capacity(held.text.len());
    text.push_str(held.text.get(..cut.start)?);
    text.push_str(held.text.get(cut.end..)?);
    let parts = Parts {
        text,
        images: held.images,
        tables: held.tables,
        blocks: held
            .blocks
            .into_iter()
            .filter_map(|mut block| {
                block.range = moved(&block.range, cut)?;
                Some(block)
            })
            .collect(),
        spans: held
            .spans
            .into_iter()
            .filter_map(|(range, style)| moved(&range, cut).map(|range| (range, style)))
            .collect(),
        paragraphs: held
            .paragraphs
            .into_iter()
            .filter_map(|(range, style)| moved(&range, cut).map(|range| (range, style)))
            .collect(),
        constructs: held
            .constructs
            .into_iter()
            .filter(|construct| {
                moved(&construct.range(), cut) == Some(shifted(&construct.range(), cut))
            })
            .filter_map(|construct| moved_construct(construct, cut))
            .collect(),
        mandatory: held
            .mandatory
            .into_iter()
            .filter_map(|offset| moved_offset(offset, cut))
            .collect(),
        discretionary: held
            .discretionary
            .into_iter()
            .filter_map(|offset| moved_offset(offset, cut))
            .collect(),
        prohibited: held
            .prohibited
            .into_iter()
            .filter_map(|offset| moved_offset(offset, cut))
            .collect(),
    };
    with(bundle, parts)
}

/// Where `range` lands once `cut` is gone, or nothing when the cut touches it.
///
/// A range the cut overlaps is dropped rather than clipped.
/// Clipping would invent a span or a construct the reporter never declared, and a shrinker that invents is a shrinker whose output does not reproduce what was reported.
fn moved(range: &Range<usize>, cut: &Range<usize>) -> Option<Range<usize>> {
    if range.start < cut.end && cut.start < range.end {
        return None;
    }
    Some(shifted(range, cut))
}

fn shifted(range: &Range<usize>, cut: &Range<usize>) -> Range<usize> {
    let width = cut.end.saturating_sub(cut.start);
    let shift = |at: usize| {
        if at >= cut.end {
            at.saturating_sub(width)
        } else {
            at
        }
    };
    shift(range.start)..shift(range.end)
}

const fn moved_offset(offset: usize, cut: &Range<usize>) -> Option<usize> {
    if offset > cut.start && offset < cut.end {
        return None;
    }
    Some(if offset >= cut.end {
        offset.saturating_sub(cut.end.saturating_sub(cut.start))
    } else {
        offset
    })
}

/// One construct with its ranges moved past `cut`, or nothing when the cut touches any.
///
/// A ruby run indexes both the base and the annotation, and the annotation is the construct's own string rather than the document's text, so only the base side moves.
fn moved_construct(construct: DocumentConstruct, cut: &Range<usize>) -> Option<DocumentConstruct> {
    Some(match construct {
        DocumentConstruct::Ruby {
            kind,
            base,
            annotation,
            runs,
            scale,
        } => DocumentConstruct::Ruby {
            kind,
            base: moved(&base, cut)?,
            annotation,
            runs: runs
                .into_iter()
                .map(|run| {
                    moved(&run.base(), cut)
                        .map(|moved_base| crate::RubyRun::new(moved_base, run.annotation()))
                })
                .collect::<Option<Vec<_>>>()?,
            scale,
        },
        DocumentConstruct::TateChuYoko(range) => {
            DocumentConstruct::TateChuYoko(moved(&range, cut)?)
        },
        DocumentConstruct::Emphasis { range, mark } => DocumentConstruct::Emphasis {
            range: moved(&range, cut)?,
            mark,
        },
        DocumentConstruct::Warichu(range) => DocumentConstruct::Warichu(moved(&range, cut)?),
        DocumentConstruct::Furiwake {
            range,
            columns,
            line_gap,
        } => DocumentConstruct::Furiwake {
            range: moved(&range, cut)?,
            columns,
            line_gap,
        },
        DocumentConstruct::Jidori { range, cells } => DocumentConstruct::Jidori {
            range: moved(&range, cut)?,
            cells,
        },
        DocumentConstruct::ReferenceMark { range, mark } => DocumentConstruct::ReferenceMark {
            range: moved(&range, cut)?,
            mark,
        },
        DocumentConstruct::Script {
            range,
            annotation,
            position,
        } => DocumentConstruct::Script {
            range: moved(&range, cut)?,
            annotation,
            position,
        },
        DocumentConstruct::Formula(range) => DocumentConstruct::Formula(moved(&range, cut)?),
    })
}

fn construct_deletions(bundle: &Bundle, found: &mut Vec<Bundle>) {
    for at in 0..bundle.document().constructs.len() {
        let mut parts = Parts::of(bundle);
        parts.constructs.remove(at);
        found.extend(with(bundle, parts));
    }
}

fn span_deletions(bundle: &Bundle, found: &mut Vec<Bundle>) {
    for at in 0..bundle.document().spans().count() {
        let mut parts = Parts::of(bundle);
        parts.spans.remove(at);
        found.extend(with(bundle, parts));
    }
}

fn paragraph_style_deletions(bundle: &Bundle, found: &mut Vec<Bundle>) {
    for at in 0..bundle.document().paragraph_styles().count() {
        let mut parts = Parts::of(bundle);
        parts.paragraphs.remove(at);
        found.extend(with(bundle, parts));
    }
}

fn break_deletions(bundle: &Bundle, found: &mut Vec<Bundle>) {
    for kind in [DISCRETIONARY_BREAK, PROHIBITED_BREAK, MANDATORY_BREAK] {
        let count = match kind {
            MANDATORY_BREAK => bundle.document().mandatory_breaks().len(),
            DISCRETIONARY_BREAK => bundle.document().discretionary_breaks().len(),
            _ => bundle.document().prohibited_breaks().len(),
        };
        for at in 0..count {
            let mut parts = Parts::of(bundle);
            match kind {
                MANDATORY_BREAK => parts.mandatory.remove(at),
                DISCRETIONARY_BREAK => parts.discretionary.remove(at),
                _ => parts.prohibited.remove(at),
            };
            found.extend(with(bundle, parts));
        }
    }
}

/// Every option sent back to what a bundle would carry if nobody had set it.
///
/// One at a time and never in combination, so that what survives is exactly the set of options the reported behavior actually depends on — including which of the twenty-three composition policies matter, each of which is offered on its own.
fn option_simplifications(bundle: &Bundle, found: &mut Vec<Bundle>) {
    let held = bundle.options();
    let mut offer = |options: LayoutOptions| {
        if &options != held {
            found.push(with_options(bundle, options));
        }
    };

    offer(held.clone().with_writing_mode(WritingMode::HorizontalTb));
    offer(held.clone().with_alignment(Alignment::Start));
    offer(held.clone().with_base_direction(BaseDirection::Auto));
    offer(held.clone().with_widow(Widow::Allow));
    offer(held.clone().with_ruby_scale(RubyScale::HALF));
    offer(held.clone().with_limits(ResourceLimits::default()));
    offer(held.clone().with_features([]));
    offer(held.clone().with_variations([]));
    offer(held.clone().with_tab_stops([]));
    if let Ok(plain) = held.clone().with_language("und") {
        offer(plain);
    }
    if let Ok(flat) = held.clone().with_line_gap(crate::units::zero()) {
        offer(flat);
    }
    if let Ok(flush) = held.clone().with_first_line_indent(crate::units::zero()) {
        offer(flush);
    }

    offer(held.clone().with_style(jlreq_core::Style::default()));
    let default = jlreq_core::Style::default();
    for (question, answer) in default.answers() {
        if let Ok(style) = held
            .style()
            .to_builder()
            .answer(question, answer)
            .and_then(jlreq_core::StyleBuilder::build)
        {
            offer(held.clone().with_style(style));
        }
    }
}

/// Every span control sent back to what [`SpanStyle::plain`] states.
fn span_simplifications(bundle: &Bundle, found: &mut Vec<Bundle>) {
    let spans: Vec<(Range<usize>, SpanStyle)> = bundle
        .document()
        .spans()
        .map(|(range, style)| (range, style.clone()))
        .collect();
    for (at, (_, style)) in spans.iter().enumerate() {
        let mut offers = vec![
            style.clone().with_families(Vec::<String>::new()),
            style.clone().with_font_style(FontStyle::NORMAL),
            style.clone().with_role(TextRole::Text),
            style.clone().with_frame(MetricsFrame::Auto),
            style.clone().with_scale(GlyphScale::NONE),
            style.clone().with_features([]),
            style.clone().with_variations([]),
        ];

        let mut without_size = SpanStyle::plain()
            .with_families(style.families().to_vec())
            .with_font_style(style.font_style())
            .with_role(style.role())
            .with_frame(style.frame())
            .with_scale(style.scale())
            .with_features(style.features().to_vec())
            .with_variations(style.variations().to_vec());
        if let Some(Ok(held)) = style
            .language()
            .map(|language| without_size.clone().with_language(language))
        {
            without_size = held;
        }
        offers.push(without_size.clone());
        if let Some(Ok(held)) = style
            .font_size()
            .map(|size| without_size.with_font_size(size))
        {
            offers.push(held);
        }
        for simpler in offers {
            if &simpler == style {
                continue;
            }
            let mut parts = Parts::of(bundle);
            if let Some(slot) = parts.spans.get_mut(at) {
                slot.1 = simpler;
            }
            found.extend(with(bundle, parts));
        }
    }
}
