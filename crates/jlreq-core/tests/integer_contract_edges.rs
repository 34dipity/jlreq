// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! A paragraph whose numbers reach the edges of the integer contract, held to `docs/decisions/integer-contract-edges.md`.
//!
//! A layout reports every length as an `i32`, the exact value clamped to that range where it lies outside it, and decides whether a line runs past the measure by the line's exact width.
//! An amount JLReq states in ems is the em times that fraction rounded up, and a full-em frame that has no room for §3.1.2's space is reported rather than trimmed.
//! Each test here is one of those statements at the edge where it was once answered otherwise; the `magnitude` census asks them at every class pair.

use jlreq_core::{
    BlockExtent, Break, Cluster, ComposeError, Construct, Frame, InlineExtent, InputError, Layout,
    Paragraph, Ruby, RubyKind, RubyRun, ShapedText, Size, Style, WritingMode, compose,
};

/// The largest length a layout reports.
const LARGEST: i32 = i32::MAX;

/// One em in the fixtures that are not about the size of the em.
const EM: i32 = 1_000;

/// A paragraph of `source`, shaped one cluster to a scalar value on the ideographic frame at an em of `em` with the advances given, on a measure of `measure`, with no break stated.
fn paragraph(
    source: &str,
    em: i32,
    advances: &[i32],
    measure: i32,
) -> Result<Paragraph, InputError> {
    let starts = source.char_indices().map(|(start, _)| start);
    let ends = starts.clone().skip(1).chain(core::iter::once(source.len()));
    let clusters = starts
        .zip(ends)
        .zip(advances.iter().copied())
        .map(|((start, end), advance)| Cluster::new(start..end, InlineExtent::from_units(advance)));
    let text = ShapedText::new(source, Size::square(em)?, Frame::FullEm, clusters)?;
    Paragraph::builder(text, InlineExtent::from_units(measure)).build()
}

/// The layout of `paragraph` under the default style.
fn laid_out(paragraph: &Paragraph) -> Result<Layout, ComposeError> {
    compose(paragraph, &Style::default())
}

/// The codes of a layout's diagnostics, in order.
fn codes(layout: &Layout) -> Vec<&'static str> {
    layout
        .diagnostics()
        .iter()
        .map(jlreq_core::Diagnostic::code)
        .collect()
}

/// The inline position and the advance of every cluster of every line.
fn placements(layout: &Layout) -> Vec<Vec<(i32, i32)>> {
    layout
        .lines()
        .iter()
        .map(|line| {
            line.clusters()
                .iter()
                .map(|placement| (placement.inline().units(), placement.advance().units()))
                .collect()
        })
        .collect()
}

/// A line one unit wider than the largest measure is past it, although the extent it reports is the measure.
///
/// The Rust engine once decided `layout.overfull` by the extent it reported, and a line clamped to a measure of `i32::MAX` never exceeded it.
#[test]
fn a_line_past_the_largest_measure_is_overfull_though_its_extent_is_clamped() {
    let past =
        laid_out(&paragraph("亜以", EM, &[LARGEST - EM + 1, EM], LARGEST).expect("a paragraph"))
            .expect("a layout");
    let line = past.lines().first().expect("one line");
    assert_eq!(line.inline_extent().units(), LARGEST, "the extent, clamped");
    assert_eq!(
        codes(&past),
        ["layout.overfull"],
        "one unit past the measure"
    );

    let exact =
        laid_out(&paragraph("亜以", EM, &[LARGEST - EM, EM], LARGEST).expect("a paragraph"))
            .expect("a layout");
    assert!(
        codes(&exact).is_empty(),
        "a line exactly as wide as the largest measure fits it"
    );

    let widest = laid_out(
        &paragraph("亜以宇", EM, &[LARGEST, LARGEST, LARGEST], LARGEST).expect("a paragraph"),
    )
    .expect("a layout");
    assert_eq!(
        codes(&widest),
        ["layout.overfull"],
        "three of the widest clusters there are, on one line"
    );
}

/// Every position a layout reports is the exact position clamped, never a clamped position plus an advance.
#[test]
fn every_reported_position_is_its_exact_value_clamped() {
    let layout = laid_out(
        &paragraph("亜以宇江", EM, &[LARGEST - EM, EM, EM, EM], LARGEST).expect("a paragraph"),
    )
    .expect("a layout");
    assert_eq!(
        placements(&layout),
        [vec![
            (0, LARGEST - EM),
            (LARGEST - EM, EM),
            (LARGEST, EM),
            (LARGEST, EM)
        ]],
        "the third cluster starts exactly at the largest position, and the fourth past it"
    );
    let line = layout.lines().first().expect("one line");
    assert_eq!(line.inline_extent().units(), LARGEST, "the extent, clamped");
}

/// An amount JLReq states in ems is the em times the fraction, rounded up, at an em no fraction divides.
///
/// At an em of seven units a full-em bracket's half em is four units and the half em Table 1 puts after a full stop at the line end is four more.
#[test]
fn an_amount_stated_in_ems_rounds_up_at_an_odd_em() {
    let layout = laid_out(&paragraph("「亜」。", 7, &[7, 7, 7, 7], 70).expect("a paragraph"))
        .expect("a layout");
    assert_eq!(
        placements(&layout),
        [vec![(0, 4), (4, 7), (11, 4), (15, 8)]],
        "every half of seven units is four"
    );
    let largest_odd =
        laid_out(&paragraph("「亜", 858_993_457, &[858_993_457; 2], LARGEST).expect("a paragraph"))
            .expect("a layout");
    assert_eq!(
        placements(&largest_odd),
        [vec![(0, 429_496_729), (429_496_729, 858_993_457)]],
        "half of an odd em is the larger of the two halves"
    );
}

/// A full-em frame over an advance with no room for §3.1.2's space is reported before the line's own overrun, and neither trimmed nor refused.
#[test]
fn a_frame_with_no_room_for_its_space_is_reported_before_the_line_overruns() {
    let layout =
        laid_out(&paragraph("「「", 1, &[1, 1], 1).expect("a paragraph")).expect("a layout");
    assert_eq!(
        codes(&layout),
        [
            "layout.frame-contradicts-advance",
            "layout.frame-contradicts-advance",
            "layout.overfull"
        ],
        "each bracket's contradiction, then the line's overrun"
    );
    assert!(
        layout.lines().iter().all(|line| line.trims().is_empty()),
        "nothing is trimmed from an advance that holds no space"
    );
}

/// Half of 2^31, a block extent two lines of which put the third line's exact origin at 2^31, one unit past the largest number a response holds.
const HALF_PAST: i32 = 1_073_741_824;

/// Three lines of one ideograph each, the first two `HALF_PAST` tall, and on the third a warichu over two notes a unit less than half of `HALF_PAST` tall each, in `writing_mode`.
///
/// The warichu's two sublines stand 2,147,483,646 units across the line together, and the line's one em is all the line reserves for them, so they are centered on the line by standing 1,073,741,323 units before its origin.
/// The third line's exact origin is 2^31, and the first subline's exact coordinate is 2^31 − 1,073,741,323 = 1,073,742,325, a number a response holds.
fn a_warichu_on_the_third_line(writing_mode: WritingMode) -> Result<Paragraph, InputError> {
    let tall = Size::new(
        InlineExtent::from_units(EM),
        BlockExtent::from_units(HALF_PAST),
    )?;
    let note = Size::new(
        InlineExtent::from_units(EM / 2),
        BlockExtent::from_units(HALF_PAST - 1),
    )?;
    let text = ShapedText::new(
        "亜以宇注記",
        Size::square(EM)?,
        Frame::FullEm,
        [
            Cluster::new(0..3, InlineExtent::from_units(EM)).with_size(tall),
            Cluster::new(3..6, InlineExtent::from_units(EM)).with_size(tall),
            Cluster::new(6..9, InlineExtent::from_units(EM)),
            Cluster::new(9..12, InlineExtent::from_units(EM / 2)).with_size(note),
            Cluster::new(12..15, InlineExtent::from_units(EM / 2)).with_size(note),
        ],
    )?;
    Paragraph::builder(text, InlineExtent::from_units(20 * EM))
        .breaks([Break::mandatory(3), Break::mandatory(6)])
        .constructs([Construct::warichu(9..15)])
        .writing_mode(writing_mode)
        .build()
}

/// The block coordinate of every cluster of a layout's line `index`.
fn blocks(layout: &Layout, index: usize) -> Vec<i32> {
    layout.lines().get(index).map_or_else(Vec::new, |line| {
        line.clusters()
            .iter()
            .map(|placement| placement.block().units())
            .collect()
    })
}

/// A block coordinate is its line's exact origin with its offset in the line, clamped, never the clamped origin with the offset.
///
/// The Rust engine once centered the warichu on the origin it reported, 2^31 − 1, and set the first subline one unit short of where it stands.
#[test]
fn a_block_coordinate_is_the_exact_origin_with_its_offset_clamped() {
    let horizontal =
        laid_out(&a_warichu_on_the_third_line(WritingMode::HorizontalTb).expect("a paragraph"))
            .expect("a layout");
    assert_eq!(
        horizontal
            .lines()
            .get(2)
            .map(|line| line.block_origin().units()),
        Some(LARGEST),
        "the third line's origin, 2^31, clamped"
    );
    assert_eq!(
        blocks(&horizontal, 2),
        [LARGEST, 1_073_742_325, LARGEST],
        "the ideograph at the origin, the first subline back inside the range, the second past it"
    );

    let vertical =
        laid_out(&a_warichu_on_the_third_line(WritingMode::VerticalRl).expect("a paragraph"))
            .expect("a layout");
    assert_eq!(
        vertical
            .lines()
            .get(2)
            .map(|line| line.block_origin().units()),
        Some(i32::MIN),
        "the third line's origin, −2^31, which a response holds exactly"
    );
    assert_eq!(
        blocks(&vertical, 2),
        [i32::MIN, -1_073_742_325, i32::MIN],
        "the same arrangement along the block axis vertical writing runs backwards"
    );
}

/// The next line starts past the exact block extent of the line before it, not past the extent that line reports.
///
/// An ideograph 2^31 − 1 units tall with an emphasis dot beside it, half its height rounded up, makes a line 3,221,225,471 units across, and the next line's origin in vertical writing is that far along the negative block axis, clamped to −2^31.
/// The Rust engine once added up the clamped extents and set the next line at −(2^31 − 1).
#[test]
fn the_next_line_starts_past_the_exact_extent_of_the_line_before() {
    let text = ShapedText::new(
        "亜以",
        Size::square(EM).expect("a size"),
        Frame::FullEm,
        [
            Cluster::new(0..3, InlineExtent::from_units(EM)).with_size(
                Size::new(
                    InlineExtent::from_units(EM),
                    BlockExtent::from_units(LARGEST),
                )
                .expect("a size"),
            ),
            Cluster::new(3..6, InlineExtent::from_units(EM)),
        ],
    )
    .expect("a text");
    let paragraph = Paragraph::builder(text, InlineExtent::from_units(20 * EM))
        .breaks([Break::mandatory(3)])
        .constructs([Construct::emphasis_dots(0..3, '\u{2022}')])
        .writing_mode(WritingMode::VerticalRl)
        .build()
        .expect("a paragraph");
    let layout = laid_out(&paragraph).expect("a layout");
    let extents: Vec<(i32, i32)> = layout
        .lines()
        .iter()
        .map(|line| (line.block_origin().units(), line.block_extent().units()))
        .collect();
    assert_eq!(
        extents,
        [(0, LARGEST), (i32::MIN, EM)],
        "the first line's extent clamped, and the second line's origin clamped from the exact sum"
    );
}

/// Half an em, the size of every reading and annotation character here.
const HALF: i32 = EM / 2;

/// `source` shaped at half an em, one cluster to a scalar value, as a reading or an annotation is.
fn reading(source: &str) -> Result<ShapedText, InputError> {
    let starts = source.char_indices().map(|(start, _)| start);
    let ends = starts.clone().skip(1).chain(core::iter::once(source.len()));
    let clusters = starts
        .zip(ends)
        .map(|(start, end)| Cluster::new(start..end, InlineExtent::from_units(HALF)));
    ShapedText::new(source, Size::square(HALF)?, Frame::FullEm, clusters)
}

/// Four characters of `source` on the largest measure with no break stated, the first `first` units wide and the rest an em each, with `construct` over them.
fn annotated(source: &str, first: i32, construct: Construct) -> Result<Paragraph, InputError> {
    let text = ShapedText::new(
        source,
        Size::square(EM)?,
        Frame::FullEm,
        [
            Cluster::new(0..3, InlineExtent::from_units(first)),
            Cluster::new(3..6, InlineExtent::from_units(EM)),
            Cluster::new(6..9, InlineExtent::from_units(EM)),
            Cluster::new(9..12, InlineExtent::from_units(EM)),
        ],
    )?;
    Paragraph::builder(text, InlineExtent::from_units(LARGEST))
        .constructs([construct])
        .build()
}

/// The inline position of every attachment of a layout's first line.
fn attachment_inlines(layout: &Layout) -> Vec<i32> {
    layout.lines().first().map_or_else(Vec::new, |line| {
        line.attachments()
            .iter()
            .map(|attachment| attachment.inline().units())
            .collect()
    })
}

/// An attachment's inline position is its base's exact position with its offset, clamped, never the base's clamped position with the offset.
///
/// Of four ideographs the first of which is 2^31 − 1 units wide, a mono ruby over the second and the third sets each reading character a quarter em into its base, at 2,147,483,897 and 2,147,484,897, both reported as 2^31 − 1.
/// A reference mark three reading characters wide over the third stands a quarter em before its base's exact position of 2,147,484,647, at 2,147,484,397, reported as 2^31 − 1.
/// The Rust engine once set both from their bases' clamped positions, where a base past the edge is as wide as nothing: the readings at 2,147,483,397, and the reference mark at 2,147,482,897.
#[test]
fn an_attachment_is_set_from_its_base_s_exact_position() {
    let ruby = Ruby::new(
        RubyKind::Mono,
        3..9,
        reading("にほ").expect("a reading"),
        [RubyRun::new(3..6, 0..3), RubyRun::new(6..9, 3..6)],
    )
    .expect("a ruby");
    let ruby_layout =
        laid_out(&annotated("日日日日", LARGEST, Construct::ruby(ruby)).expect("a paragraph"))
            .expect("a layout");
    assert_eq!(
        attachment_inlines(&ruby_layout),
        [LARGEST, LARGEST],
        "each reading character a quarter em into a base past the edge"
    );

    let mark = Construct::reference_mark(6..9, reading("にほん").expect("an annotation"));
    let mark_layout =
        laid_out(&annotated("日日日日", LARGEST, mark).expect("a paragraph")).expect("a layout");
    assert_eq!(
        attachment_inlines(&mark_layout),
        [LARGEST, LARGEST, LARGEST],
        "a reference mark a quarter em before a base past the edge"
    );
}

/// A reading that hangs back from a base past the edge can stand inside the range, and stands where the base's exact position puts it.
///
/// After an ideograph of 2,147,482,847 units and `の`, the third character's exact position is 2,147,483,847.
/// A mono ruby three reading characters wide over it hangs a quarter em back over the kana, and starts at 2,147,483,597.
/// The Rust engine once measured the base between its clamped positions, as nothing wide, and started the reading half its own width before them, at 2,147,482,897.
#[test]
fn a_reading_hanging_back_from_a_base_past_the_edge_stands_at_its_exact_position() {
    let ruby = Ruby::new(
        RubyKind::Mono,
        6..9,
        reading("にほん").expect("a reading"),
        [RubyRun::new(6..9, 0..9)],
    )
    .expect("a ruby");
    let layout = laid_out(
        &annotated("日の日日", LARGEST - 800, Construct::ruby(ruby)).expect("a paragraph"),
    )
    .expect("a layout");
    assert_eq!(
        placements(&layout)
            .first()
            .and_then(|line| line.get(2))
            .copied(),
        Some((LARGEST, 1_250)),
        "the base, past the edge, and a quarter em after it where the reading passes it"
    );
    assert_eq!(
        attachment_inlines(&layout),
        [2_147_483_597, LARGEST, LARGEST],
        "the reading, from a quarter em before the base's exact position"
    );
}
