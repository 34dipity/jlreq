// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What a declared frame does: [ADR 0017]'s normalized geometry.
//!
//! §3.1.2 states that the character advance of commas (cl-07), full stops (cl-06), opening brackets (cl-01), closing brackets (cl-02) and middle dots (cl-05) is **half-width**, and that a given amount is added beside each — after a comma, after a full stop, after a closing bracket, before an opening bracket, and a quarter em on each side of a middle dot — "which makes them appear as if they were intrinsically full-width".
//!
//! A modern font reports one em for the same glyph, with that blank half already inside the advance.
//! `Frame` is the caller's statement of which of the two it supplied, and ADR 0017 decides what the composer does with the answer: on the ideographic frame the conditional space is already inside the advance and is **trimmed**, on every other frame it is added,
//! and every unit trimmed is reported with the sentence that states it.
//!
//! The property that follows is what this file measures: **the same text, declared on either frame with the advance that frame describes, composes to identical geometry.** An implementation that adds Table 1's amount to an advance that already contains it passes the half-em half of every pair here and fails the full-em half.
//!
//! [ADR 0017]: ../../../docs/adr/0017-normalized-line-geometry.md

mod composition_support;
mod text_support;
use composition_support::FixtureError;

use std::error::Error;

mod check_support;
use check_support::check;
mod equality_support;
use equality_support::check_eq;

use jlreq_core::{Cluster, Frame, Layout, Paragraph, ShapedText, Size, Style, TrimSide};

/// One em, in the caller's units.
const EM: i32 = 1_000;

/// Half an em: what §3.1.2 says the five punctuation classes actually occupy.
const HALF: i32 = 500;

/// A quarter em: what §3.1.2 adds on each side of a middle dot.
const QUARTER: i32 = 250;

/// The five characters §3.1.2 names, one of each class.
const PUNCTUATION: &str = "、。「」・";

/// Compose one source whose clusters each carry the advance the frame describes.
fn compose(
    source: &str,
    frame: Frame,
    advance: &dyn Fn(char) -> i32,
) -> Result<Layout, FixtureError> {
    let clusters = text_support::characters(source).map(|(range, character)| {
        Cluster::new(
            range,
            jlreq_core::InlineExtent::from_units(advance(character)),
        )
    });
    let text = ShapedText::new(source, Size::square(EM)?, frame, clusters)?;
    let paragraph =
        Paragraph::builder(text, jlreq_core::InlineExtent::from_units(20_000)).build()?;
    Ok(jlreq_core::compose(&paragraph, &Style::jlreq_2020())?)
}

/// The advance a font reports on the ideographic frame: one em for everything.
const fn ideographic(_: char) -> i32 {
    EM
}

/// The advance a half-em frame describes: the character's own width.
fn intrinsic(character: char) -> i32 {
    if PUNCTUATION.contains(character) {
        HALF
    } else {
        EM
    }
}

/// Every placement, as `(range, inline, advance)`, plus its line's own extent.
fn geometry(layout: &Layout) -> Vec<(usize, usize, i32, i32, i32)> {
    layout
        .lines()
        .iter()
        .flat_map(|line| {
            line.clusters().iter().map(move |placement| {
                (
                    placement.range().start,
                    placement.range().end,
                    placement.inline().units(),
                    placement.advance().units(),
                    line.inline_extent().units(),
                )
            })
        })
        .collect()
}

/// One source per class §3.1.2 names, in a context that spends the space, and one that spends several at once.
const SOURCES: [&str; 6] = [
    "日、日",
    "日。日",
    "日「日",
    "日」日",
    "日・日",
    "「日」、日。",
];

#[test]
fn the_same_text_composes_alike_on_either_frame() -> Result<(), Box<dyn Error>> {
    for source in SOURCES {
        let full = compose(source, Frame::FullEm, &ideographic)?;
        let half = compose(source, Frame::HalfEm, &intrinsic)?;
        check_eq!(
            geometry(&full),
            geometry(&half),
            "{source}: the ideographic frame and the half-em frame disagree"
        );
    }
    Ok(())
}

#[test]
fn a_full_em_comma_occupies_one_em_rather_than_one_and_a_half() -> Result<(), Box<dyn Error>> {
    let layout = compose("、日", Frame::FullEm, &ideographic)?;
    let line = layout.lines().first().ok_or("one line")?;
    check_eq!(
        line.inline_extent().units(),
        2 * EM,
        "a comma and an ideograph"
    );
    check_eq!(
        line.clusters()
            .iter()
            .map(|placement| (placement.inline().units(), placement.advance().units()))
            .collect::<Vec<_>>(),
        vec![(0, EM), (EM, EM)],
        "the comma steps one em, half of it its own and half the space §3.1.2 states"
    );
    Ok(())
}

#[test]
fn a_middle_dot_is_trimmed_on_both_sides() -> Result<(), Box<dyn Error>> {
    let layout = compose("日・日", Frame::FullEm, &ideographic)?;
    let line = layout.lines().first().ok_or("one line")?;
    check_eq!(line.inline_extent().units(), 3 * EM);
    check_eq!(
        line.clusters()
            .iter()
            .map(|placement| (placement.inline().units(), placement.advance().units()))
            .collect::<Vec<_>>(),
        vec![
            (0, EM + QUARTER),
            (EM + QUARTER, HALF + QUARTER),
            (2 * EM, EM),
        ]
    );
    Ok(())
}

#[test]
fn a_line_reports_every_unit_it_trimmed() -> Result<(), Box<dyn Error>> {
    {
        let layout = compose("日、日", Frame::FullEm, &ideographic)?;
        let line = layout.lines().first().ok_or("one line")?;
        check_eq!(
            line.trims()
                .iter()
                .map(|trim| {
                    (
                        trim.cluster(),
                        trim.amount().units(),
                        trim.side(),
                        trim.jlreq().section(),
                    )
                })
                .collect::<Vec<_>>(),
            vec![(1, HALF, TrimSide::After, Some("3.1.2"))],
            "the comma's own half em, taken off its trailing side, citing the sentence"
        );
    }

    {
        let dot = compose("日・日", Frame::FullEm, &ideographic)?;
        let line = dot.lines().first().ok_or("one line")?;
        check_eq!(
            line.trims()
                .iter()
                .map(|trim| (trim.cluster(), trim.amount().units(), trim.side()))
                .collect::<Vec<_>>(),
            vec![
                (1, QUARTER, TrimSide::Before),
                (1, QUARTER, TrimSide::After)
            ]
        );
    }

    {
        let half = compose("日、日", Frame::HalfEm, &intrinsic)?;
        let line = half.lines().first().ok_or("one line")?;
        check!(line.trims().is_empty(), "the half-em frame states no space");
    }
    Ok(())
}

#[test]
fn every_trim_cites_a_sentence_and_takes_only_what_was_there() -> Result<(), Box<dyn Error>> {
    for source in SOURCES {
        let layout = compose(source, Frame::FullEm, &ideographic)?;
        for line in layout.lines() {
            for trim in line.trims() {
                check_eq!(trim.jlreq().section(), Some("3.1.2"), "{source}");
                check!(
                    trim.amount().units() > 0,
                    "{source}: a trim of nothing is not a trim"
                );
                let cluster = line
                    .clusters()
                    .iter()
                    .find(|placement| {
                        matches!(
                            placement.origin(),
                            jlreq_core::PlacementOrigin::Cluster(ordinal) if ordinal == trim.cluster()
                        )
                    })
                    .ok_or("a trim names a cluster the line placed")?;
                check!(
                    trim.amount().units() <= EM,
                    "{source}: {} is more than the em it came out of",
                    trim.amount().units()
                );
                let _ = cluster;
            }
        }
    }
    Ok(())
}

#[test]
fn a_frame_that_contradicts_its_advance_is_reported() -> Result<(), Box<dyn Error>> {
    let layout = compose("日、日", Frame::FullEm, &intrinsic)?;
    check!(
        layout
            .diagnostics()
            .iter()
            .any(|diagnostic| diagnostic.code() == "layout.frame-contradicts-advance"),
        "a full-em frame over a half-em advance is not reported"
    );

    let honest = compose("日、日", Frame::FullEm, &ideographic)?;
    check!(
        !honest
            .diagnostics()
            .iter()
            .any(|diagnostic| diagnostic.code() == "layout.frame-contradicts-advance")
    );
    Ok(())
}
