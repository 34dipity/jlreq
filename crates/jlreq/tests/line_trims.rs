// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What a line says about the space it took out of a caller's own advance.
//!
//! [ADR 0017](../../../docs/adr/0017-normalized-line-geometry.md) makes composition work in the geometry §3.1.2 states rather than the one the caller declared, so a comma supplied at one em is composed at a half em and the other half is spent by the boundary beside it.
//! The core reports every unit it took; this file is where the facade is asked whether a caller can see it, in the terms a caller works in — document bytes and 26.6 units, not core cluster ordinals.
//!
//! The fixture face covers none of this text, so every advance is a `.notdef` advance and one em wide.
//! That is what makes the assertion sharp rather than incidental: the comma is *declared* full-em by the facade's own heuristic and *measured* at one em, which is exactly the arrangement §3.1.2 describes.

mod boundary_support;
mod condition_support;
mod equality_support;
mod options_support;

use boundary_support::FixtureError;
use condition_support::ensure;
use equality_support::ensure_eq;
use options_support::layout_options;

use std::sync::Arc;

use jlreq::{
    DocumentBuilder, FontLibrary, FontStyle, MetricsFrame, SpanStyle, TextLayout, TrimSide,
};

fn fixture() -> Result<FontLibrary, jlreq::LayoutError> {
    let mut fonts = FontLibrary::new();
    fonts.register_face(
        Arc::<[u8]>::from(font_test_data::NOTO_SANS_JP_CFF),
        jlreq::FontFaceOptions::new("Noto Sans JP", FontStyle::NORMAL).with_index(0),
    )?;
    Ok(fonts)
}

/// The size these layouts are composed at, and one em in the 26.6 units they report.
const POINTS: f32 = 32.0;
const EM: i32 = 32 * 64;
const LINE_EXTENT: f32 = POINTS * 10.0;

fn compose(text: &str) -> Result<TextLayout, jlreq::LayoutError> {
    let fonts = fixture()?;
    jlreq::layout(text, &fonts, layout_options(LINE_EXTENT, POINTS)?)
}

#[test]
fn a_comma_reports_the_half_em_that_was_already_inside_its_advance()
-> Result<(), Box<dyn std::error::Error>> {
    let layout = compose("日、日")?;
    let line = layout.lines().first().expect("one line");
    let trims = line.trims();
    ensure_eq!(trims.len(), 1, "one class here is one of §3.1.2's five");
    let trim = &trims[0];
    ensure_eq!(
        trim.range(),
        3..6,
        "the trim names the comma's own document bytes, not a cluster ordinal"
    );
    ensure_eq!(
        trim.amount(),
        EM / 2,
        "the advance in hand less the half em §3.1.2 calls the intrinsic width"
    );
    ensure_eq!(
        trim.side(),
        TrimSide::After,
        "§3.1.2 puts a comma's space after it"
    );
    ensure_eq!(trim.jlreq(), "3.1.2");

    ensure!((trim.amount_f32() - 16.0).abs() < f32::EPSILON);
    Ok(())
}

#[test]
fn each_of_the_five_classes_is_trimmed_on_the_side_the_section_names()
-> Result<(), Box<dyn std::error::Error>> {
    let layout = compose("「日」、日・日")?;
    let line = layout.lines().first().expect("one line");
    let seen: Vec<_> = line
        .trims()
        .iter()
        .map(|trim| (trim.range(), trim.side(), trim.amount()))
        .collect();
    ensure_eq!(
        seen,
        vec![
            (0..3, TrimSide::Before, EM / 2),
            (6..9, TrimSide::After, EM / 2),
            (9..12, TrimSide::After, EM / 2),
            (15..18, TrimSide::Before, EM / 4),
            (15..18, TrimSide::After, EM / 4),
        ],
        "before an opening bracket; after a closing bracket and a comma; a quarter on each \
         side of a middle dot"
    );
    Ok(())
}

#[test]
fn a_caller_that_declares_the_half_em_body_is_taken_at_its_word()
-> Result<(), Box<dyn std::error::Error>> {
    let fonts = fixture()?;
    let mut document = DocumentBuilder::new("日、日");
    document.span(0..9, SpanStyle::plain().with_frame(MetricsFrame::HalfEm))?;
    let options = layout_options(LINE_EXTENT, POINTS)?;
    let layout = jlreq::layout_document(&document.build()?, &fonts, options)?;
    let line = layout.lines().first().expect("one line");
    ensure!(
        line.trims().is_empty(),
        "a declared half-em body holds no conditional space, so nothing is taken from it"
    );
    Ok(())
}

#[test]
fn an_ordinary_line_reports_no_trim() -> Result<(), Box<dyn std::error::Error>> {
    let layout = compose("日本語組版")?;
    for line in layout.lines() {
        ensure!(
            line.trims().is_empty(),
            "§3.1.2 names five punctuation classes and none of them is here"
        );
    }
    Ok(())
}
