// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What each reduction does, rather than only what they do together.
//!
//! [`replay::shrink`] is tested elsewhere the way a caller meets it: a reported bundle goes in and a small one comes out.
//! That is the right test for the whole, and it is a poor test for the parts — a run of text deleted in the middle moves every span,
//! paragraph style, construct and break that sat after it, and a reduction family that stopped working would simply stop contributing, which a smaller-than-before assertion does not notice.
//!
//! It matters more here than it would elsewhere.
//! A shrunk bundle is what a maintainer reads instead of the report, so arithmetic that moves a range to the wrong place does not produce a wrong answer, it produces a *convincing* one: a repro that still satisfies the predicate while pointing at text the reporter never named.
//!
//! So each test below states one reduction, holds everything else still with a predicate that refuses it, and reads the offsets back.

mod boundary_support;
mod condition_support;
mod equality_support;
mod options_support;

use boundary_support::FixtureError;
use condition_support::ensure;
use equality_support::ensure_eq;
use options_support::layout_options;

use std::error::Error;
use std::ops::Range;
use std::sync::Arc;

use jlreq::{DocumentBuilder, FontLibrary, FontStyle, ParagraphStyle, SpanStyle, TextRole, replay};

/// Generous for these documents and small enough that a shrink which stopped converging says so in a moment rather than after ten thousand layouts.
///
/// A greedy shrinker's cost is bounded by its keeps, and each of these has a handful; the budget is the difference between a reduction that no longer terminates being reported here and being reported by a test runner's timeout, which names nothing.
const BUDGET: usize = 2_000;

fn fonts() -> Result<FontLibrary, jlreq::LayoutError> {
    let mut fonts = FontLibrary::new();
    fonts.register_face(
        Arc::<[u8]>::from(font_test_data::TINOS_SUBSET),
        jlreq::FontFaceOptions::new("Tinos", FontStyle::NORMAL).with_index(0),
    )?;
    Ok(fonts)
}

/// The text is Latin so that a byte offset is a character offset and the arithmetic under test is legible in the assertion rather than in a comment.
const TEXT: &str = "abcdefghij";

/// The cut every test below arranges to be the one that is taken: `def`, which starts where one range ends and ends where another begins.
const CUT: Range<usize> = 3..6;
const AFTER_CUT: &str = "abcghij";

fn build(
    fonts: &FontLibrary,
    with: impl FnOnce(&mut DocumentBuilder) -> Result<(), jlreq::LayoutError>,
) -> Result<replay::Bundle, jlreq::LayoutError> {
    let mut builder = DocumentBuilder::new(TEXT.to_owned());
    with(&mut builder)?;
    let document = builder.build()?;
    let options = layout_options(240.0, 16.0)?;
    replay::read(&replay::write(&document, &options, fonts))
}

/// A shrink that reached a fixed point made one pass per keep and one more that kept nothing.
///
/// It is the cheapest statement that the reductions are still converging: a shrinker that accepts a candidate no smaller than what it had keeps passing over the same document,
/// and this count says so at once rather than by spending the budget.
fn converged(shrunk: &replay::Shrunk) {
    assert!(
        !shrunk.is_exhausted(),
        "the stated budget did not reach a fixed point: {} tried",
        shrunk.tried()
    );
    assert_eq!(
        Some(shrunk.rounds()),
        shrunk.kept().checked_add(1),
        "{} keep(s) over {} pass(es)",
        shrunk.kept(),
        shrunk.rounds()
    );
}

fn ranges(bundle: &replay::Bundle) -> Vec<Range<usize>> {
    bundle.document().spans().map(|(range, _)| range).collect()
}

#[test]
fn every_scalar_can_be_deleted_at_the_start_middle_or_end() -> Result<(), Box<dyn Error>> {
    let fonts = fonts()?;
    let options = layout_options(240.0, 16.0)?;
    for scalar in ['日', 'a', 'é', '𠮷'] {
        for (left, right) in [("", "b"), ("b", "c"), ("b", "")] {
            let source = format!("{left}{scalar}{right}");
            let expected = format!("{left}{right}");
            let document = DocumentBuilder::new(source.clone()).build()?;
            let bundle = replay::read(&replay::write(&document, &options, &fonts))?;
            let reduced = replay::shrink_within(&bundle, BUDGET, |candidate| {
                let text = candidate.document().text();
                text == source || text == expected
            });
            converged(&reduced);
            ensure_eq!(
                reduced.bundle().document().text(),
                expected,
                "source {source:?}"
            );
        }
    }
    Ok(())
}

/// A range that ends where the cut begins, and one that begins where it ends.
///
/// Both survive — the cut touches neither — and the second moves back by the width of what was removed.
/// These are the two offsets an off-by-one reaches first, and until now no test placed a range at either of them.
#[test]
fn a_deletion_moves_what_followed_it_and_leaves_what_preceded_it() -> Result<(), Box<dyn Error>> {
    let fonts = fonts()?;
    let bundle = build(&fonts, |builder| {
        builder.span(0..CUT.start, SpanStyle::plain().with_role(TextRole::Plain))?;
        builder.span(CUT.end..9, SpanStyle::plain().with_role(TextRole::Plain))?;
        Ok(())
    })?;
    ensure_eq!(ranges(&bundle), [0..3, 6..9], "the fixture as declared");

    let shrunk = replay::shrink_within(&bundle, BUDGET, |held| {
        held.document().text() == AFTER_CUT && held.document().spans().count() == 2
    });
    converged(&shrunk);
    ensure_eq!(shrunk.bundle().document().text(), AFTER_CUT);
    ensure_eq!(
        ranges(shrunk.bundle()),
        [0..3, 3..6],
        "a range ending at the cut stays put; one beginning at its end moves back by three"
    );
    Ok(())
}

/// A range the cut runs through is dropped rather than clipped.
///
/// Clipping would hand back a span the reporter never declared, which is the one thing a reduced repro may not do.
#[test]
fn a_deletion_drops_the_range_it_runs_through() -> Result<(), Box<dyn Error>> {
    let fonts = fonts()?;
    let bundle = build(&fonts, |builder| {
        builder.span(4..8, SpanStyle::plain().with_role(TextRole::Plain))?;
        Ok(())
    })?;
    ensure_eq!(ranges(&bundle), vec![4..8], "one span, laid across the cut");

    let shrunk = replay::shrink_within(&bundle, BUDGET, |held| {
        held.document().text() == AFTER_CUT && held.document().spans().count() == 0
    });
    converged(&shrunk);
    ensure_eq!(shrunk.bundle().document().text(), AFTER_CUT);
    ensure!(
        ranges(shrunk.bundle()).is_empty(),
        "a span the cut overlaps is gone, not shortened: {:?}",
        ranges(shrunk.bundle())
    );
    Ok(())
}

/// An offset is not a range, and the ends of the cut are not the same question for it.
///
/// An offset at the cut's start still names the place the cut leaves behind, so it stays;
/// one at the cut's end names the same place from the other side, so it moves back onto it; one strictly inside names a place that no longer exists, so it goes.
/// All three offsets land on or beside the same byte, which is what makes the distinction easy to get wrong and impossible to see without stating it.
#[test]
fn a_deletion_keeps_the_offsets_at_its_edges_and_drops_the_one_inside() -> Result<(), Box<dyn Error>>
{
    let fonts = fonts()?;
    let bundle = build(&fonts, |builder| {
        builder.mandatory_break(CUT.start)?;
        builder.mandatory_break(4)?;
        builder.discretionary_break(CUT.end)?;
        builder.prohibit_break(9)?;
        Ok(())
    })?;
    ensure_eq!(bundle.document().mandatory_breaks(), [3, 4]);

    let shrunk = replay::shrink_within(&bundle, BUDGET, |held| {
        let document = held.document();
        document.text() == AFTER_CUT
            && document.mandatory_breaks().len() == 1
            && document.discretionary_breaks().len() == 1
            && document.prohibited_breaks().len() == 1
    });
    converged(&shrunk);
    let document = shrunk.bundle().document();
    ensure_eq!(document.text(), AFTER_CUT);
    ensure_eq!(
        document.mandatory_breaks(),
        [CUT.start],
        "the offset at the cut's start is the place the cut leaves behind"
    );
    ensure_eq!(
        document.discretionary_breaks(),
        [CUT.start],
        "the offset at the cut's end moves back onto that same place"
    );
    ensure_eq!(
        document.prohibited_breaks(),
        [6],
        "and nine moves back three"
    );
    Ok(())
}

/// A paragraph style is a reduction of its own, and nothing else can remove one.
#[test]
fn a_paragraph_style_nobody_needs_is_a_reduction_by_itself() -> Result<(), Box<dyn Error>> {
    let fonts = fonts()?;
    let bundle = build(&fonts, |builder| {
        builder.paragraph_style(0..TEXT.len(), ParagraphStyle::new())?;
        Ok(())
    })?;
    ensure_eq!(bundle.document().paragraph_styles().count(), 1);

    let shrunk = replay::shrink_within(&bundle, BUDGET, |held| held.document().text() == TEXT);
    converged(&shrunk);
    ensure_eq!(
        shrunk.bundle().document().paragraph_styles().count(),
        0,
        "a declaration the report does not depend on is not part of the report"
    );
    ensure!(shrunk.kept() > 0);
    Ok(())
}

/// Each kind of break is a reduction of its own, and each goes back as the kind it was.
#[test]
fn every_kind_of_break_can_be_dropped_and_none_is_put_back_as_another() -> Result<(), Box<dyn Error>>
{
    let fonts = fonts()?;
    let bundle = build(&fonts, |builder| {
        builder.mandatory_break(CUT.start)?;
        builder.discretionary_break(CUT.end)?;
        builder.prohibit_break(9)?;
        Ok(())
    })?;

    let shrunk = replay::shrink_within(&bundle, BUDGET, |held| held.document().text() == TEXT);
    converged(&shrunk);
    let document = shrunk.bundle().document();
    ensure!(
        document.mandatory_breaks().is_empty()
            && document.discretionary_breaks().is_empty()
            && document.prohibited_breaks().is_empty(),
        "mandatory {:?}, discretionary {:?}, prohibited {:?}",
        document.mandatory_breaks(),
        document.discretionary_breaks(),
        document.prohibited_breaks()
    );
    ensure!(
        shrunk.kept() >= 3,
        "each break cost its own keep: {} kept",
        shrunk.kept()
    );
    Ok(())
}

/// A span that has to stay is still simplified down to what `SpanStyle::plain` states.
#[test]
fn a_span_that_cannot_be_dropped_is_reduced_to_what_it_says_by_default()
-> Result<(), Box<dyn Error>> {
    let fonts = fonts()?;
    let bundle = build(&fonts, |builder| {
        builder.span(
            0..CUT.start,
            SpanStyle::plain()
                .with_role(TextRole::Plain)
                .with_families(["Tinos".to_owned()]),
        )?;
        Ok(())
    })?;

    let shrunk = replay::shrink_within(&bundle, BUDGET, |held| {
        held.document().text() == TEXT && held.document().spans().count() == 1
    });
    converged(&shrunk);
    let (range, style) = shrunk
        .bundle()
        .document()
        .spans()
        .next()
        .ok_or("the span the predicate required")?;
    ensure_eq!(range, 0..CUT.start);
    ensure_eq!(
        style,
        &SpanStyle::plain(),
        "every control nobody needs is back at what it states by default"
    );
    Ok(())
}
