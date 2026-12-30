// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Compose accepted paragraphs, and hold every layout and every refusal to what the composer promises of it.
//!
//! The input chooses the text and its advances, the em size and the frame, either breaks or one construct, a tab stop, the line extent, the indent, the alignment, the widow rule, the writing mode, the style and the search budget, so that every style and writing mode is reached, and so are the arithmetic boundaries at `i32::MAX`.
//! A layout must pass `jlreq_core::verify::inspect`; for a small paragraph it must be the layout the traced composition answers; and where the composer trimmed an advance in a paragraph with no construct and no tab stop, the same text declared on the other frame must compose to the same lines (ADR 0017).
//! A refusal must be atomic: the same composer asked again refuses with the same code.

#![no_main]

#[path = "../../crates/jlreq/tests/behavior_support/composition_input.rs"]
mod composition_input;
mod entry;
mod support;

use std::hint::black_box;

use composition_input::byte;
use jlreq_core::{
    Alignment, Break, Cluster, Composer, Frame, Paragraph, ShapedText, Size, Style, TabAlignment,
    TabStop, Widow, WritingMode,
};
use support::{assert_ok, byte_text};

fn shaped_sample(data: &[u8]) -> Option<(ShapedText, usize)> {
    if data.is_empty() {
        return None;
    }

    let repeated = (0..=byte(data, 1) % 64).len();
    let source = match byte(data, 0) % 4 {
        0 => "日本Latin、組版。".repeat(repeated),
        1 => "12\t34".to_owned(),
        2 => byte_text(data),
        _ => "零幅病的入力".repeat(repeated),
    };
    if source.is_empty() {
        return None;
    }

    let advance = match byte(data, 2) % 5 {
        0 => 0,
        1 => 1,
        2 => 500,
        3 => 1_000,
        _ => i32::MAX,
    };
    let clusters = composition_input::character_ranges(&source)
        .map(|range| Cluster::new(range, jlreq_core::InlineExtent::from_units(advance)))
        .collect::<Vec<_>>();
    let first = clusters.first()?;
    let base_end = first.range().end;
    let size = assert_ok(
        Size::square(match byte(data, 3) % 3 {
            0 => 1,
            1 => 1_000,
            _ => i32::MAX,
        }),
        "a positive em is a size",
    )?;
    let frame = if byte(data, 4) & 1 == 0 {
        Frame::FullEm
    } else {
        Frame::Proportional
    };
    let text = assert_ok(
        ShapedText::new(source, size, frame, clusters),
        "one cluster per character is a shaped text, whatever its advance",
    )?;

    Some((text, base_end))
}

fn sample_paragraph(data: &[u8]) -> Option<Paragraph> {
    let (text, base_end) = shaped_sample(data)?;
    let source = text.source();
    let use_structure = byte(data, 5) & 1 != 0;
    let breaks = if use_structure {
        Vec::new()
    } else {
        source
            .char_indices()
            .skip(1)
            .map(|(offset, _)| {
                if byte(data, offset).is_multiple_of(17) {
                    Break::mandatory(offset)
                } else if byte(data, offset) & 1 == 0 {
                    Break::allowed(offset)
                } else {
                    Break::discretionary(offset)
                }
            })
            .collect()
    };
    let constructs = assert_ok(
        composition_input::structure(data, base_end),
        "the first cluster accepts a constructed sample",
    )?;
    let tabs = source
        .contains('\t')
        .then(|| {
            assert_ok(
                TabStop::new(
                    jlreq_core::InlineExtent::from_units(2_000),
                    TabAlignment::Character('.'),
                ),
                "a character tab stop at 2,000 units is a tab stop",
            )
        })
        .flatten();
    let Ok(paragraph) = Paragraph::builder(
        text,
        jlreq_core::InlineExtent::from_units(match byte(data, 7) % 4 {
            0 => 1,
            1 => 1_000,
            2 => 20_000,
            _ => i32::MAX,
        }),
    )
    .breaks(breaks)
    .constructs(constructs)
    .tab_stops(tabs)
    .first_line_indent(jlreq_core::InlineExtent::from_units(
        if byte(data, 8) & 1 == 0 { 0 } else { i32::MAX },
    ))
    .alignment(match byte(data, 9) % 4 {
        0 => Alignment::Start,
        1 => Alignment::Center,
        2 => Alignment::End,
        _ => Alignment::Justify,
    })
    .widow(Widow::MinimumClusters(u16::from(byte(data, 10))))
    .writing_mode(if byte(data, 11) & 1 == 0 {
        WritingMode::HorizontalTb
    } else {
        WritingMode::VerticalRl
    })
    .build() else {
        return None;
    };

    Some(paragraph)
}

fn exercise(data: &[u8]) {
    let Some(paragraph) = sample_paragraph(data) else {
        return;
    };
    let limits = composition_input::limits(data);
    let mut composer = Composer::with_limits(limits);
    let chosen = composition_input::style(data);
    match composer.compose(&paragraph, &chosen) {
        Ok(layout) => {
            for line in layout.lines() {
                black_box((line.range(), line.clusters(), line.attachments()));
            }
            black_box(layout.diagnostics());

            let report = jlreq_core::verify::inspect(&layout, &paragraph);
            assert!(report.is_sound(), "unsound layout: {report}");

            if paragraph.text().clusters().len() <= composition_input::MAX_TRACED_CLUSTERS {
                let mut trace =
                    jlreq_core::trace::Trace::with_categories(jlreq_core::trace::Categories::ALL);
                if let Some(traced) = assert_ok(
                    composer.compose_traced(&paragraph, &chosen, &mut trace),
                    "tracing must preserve acceptance",
                ) {
                    assert_eq!(
                        lines_of(&layout),
                        lines_of(&traced),
                        "the traced composition answered differently"
                    );
                }
            }

            assert_frames_agree(&paragraph, &layout, &chosen, &mut composer);
        },
        Err(error) => {
            black_box((error.code(), error.resource_limit()));

            let again = composer.compose(&paragraph, &chosen);
            assert_eq!(
                again.map(|_| ()).map_err(jlreq_core::ComposeError::code),
                Err(error.code()),
                "a refused composition did not refuse the same way twice"
            );
        },
    }
}

/// What a layout states about one line: its range, inline and block origin, inline and block extent, and how many clusters and attachments it carries.
type LineFacts = (core::ops::Range<usize>, i32, i32, i32, i32, usize, usize);

/// Everything a layout states about its lines, as one comparable value.
fn lines_of(layout: &jlreq_core::Layout) -> Vec<LineFacts> {
    layout
        .lines()
        .iter()
        .map(|line| {
            (
                line.range(),
                line.inline_origin().units(),
                line.block_origin().units(),
                line.inline_extent().units(),
                line.block_extent().units(),
                line.clusters().len(),
                line.attachments().len(),
            )
        })
        .collect()
}

/// The same text on the other frame composes to the same geometry.
fn assert_frames_agree(
    paragraph: &Paragraph,
    layout: &jlreq_core::Layout,
    style: &Style,
    composer: &mut Composer,
) {
    let mut taken: Vec<i32> = vec![0; paragraph.text().clusters().len()];
    let mut any = false;
    for line in layout.lines() {
        for trim in line.trims() {
            if let Some(slot) = taken.get_mut(trim.cluster()) {
                let value = slot.checked_add(trim.amount().units());
                assert!(value.is_some(), "a trim exceeds the cluster width");
                let Some(total) = value else {
                    return;
                };
                *slot = total;
                any = true;
            }
        }
    }
    if !any {
        return;
    }
    let source = paragraph.text().source();
    let mut normalized = Vec::new();
    for (cluster, amount) in paragraph.text().clusters().iter().zip(taken) {
        let width = cluster.advance().units().checked_sub(amount);
        assert!(
            width.is_some(),
            "normalizing a cluster exceeded its advance"
        );
        let Some(width) = width else {
            return;
        };
        let built = Cluster::new(cluster.range(), jlreq_core::InlineExtent::from_units(width));
        normalized.push(if amount > 0 {
            built.with_frame(Frame::HalfEm)
        } else {
            built
        });
    }
    let Ok(text) = ShapedText::new(
        source,
        paragraph.text().size(),
        paragraph.text().frame(),
        normalized,
    ) else {
        return;
    };
    let Ok(other) = Paragraph::builder(text, paragraph.line_extent())
        .breaks(paragraph.breaks().iter().copied())
        .alignment(paragraph.alignment())
        .writing_mode(paragraph.writing_mode())
        .widow(paragraph.widow())
        .build()
    else {
        return;
    };
    let Ok(second) = composer.compose(&other, style) else {
        return;
    };
    if paragraph.constructs().is_empty() && paragraph.tab_stops().is_empty() {
        assert_eq!(
            lines_of(layout),
            lines_of(&second),
            "the same text on the other frame composed differently (ADR 0017)"
        );
    }
}
