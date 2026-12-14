// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Compose a vertical line and inspect the Latin clusters' coordinate transforms.

use jlreq_core::{
    Cluster, CoordinateTransform, Frame, Paragraph, ShapedText, Size, Style, WritingMode,
};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    const EM: i32 = 1_000;
    const LINE_EXTENT: i32 = 4_000;
    let source = "縦AB";
    let mut scalars = source.char_indices();
    let clusters = std::iter::from_fn(|| {
        let (start, character) = scalars.next()?;
        let range = start..scalars.offset();
        Some(if character.is_ascii_alphabetic() {
            Cluster::new(range, jlreq_core::InlineExtent::from_units(EM / 2))
                .with_frame(Frame::Proportional)
        } else {
            Cluster::new(range, jlreq_core::InlineExtent::from_units(EM))
        })
    });
    let text = ShapedText::new(source, Size::square(EM)?, Frame::FullEm, clusters)?;
    let paragraph = Paragraph::builder(text, jlreq_core::InlineExtent::from_units(LINE_EXTENT))
        .writing_mode(WritingMode::VerticalRl)
        .build()?;
    let layout = jlreq_core::compose(&paragraph, &Style::jlreq_2020())?;

    let latin = layout
        .lines()
        .first()
        .and_then(|line| line.clusters().get(1))
        .ok_or("the vertical layout has no Latin cluster")?;
    if latin.transform() != CoordinateTransform::RotateClockwise {
        return Err(format!(
            "expected clockwise rotation, observed {:?}",
            latin.transform()
        )
        .into());
    }
    Ok(())
}

#[test]
fn the_vertical_example_rotates_its_latin_cluster() {
    main().expect("the example demonstrates clockwise rotation");
}
