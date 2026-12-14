// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Compose a vertical line and inspect the Latin cluster's coordinate transform.

use jlreq_core::{
    Cluster, CoordinateTransform, Frame, Paragraph, ShapedText, Size, Style, WritingMode,
};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    const EM: i32 = 1_000;
    const LINE_EXTENT: i32 = 4_000;
    let source = "縦A";
    let clusters = source.char_indices().map(|(start, character)| {
        Cluster::new(
            start..start.saturating_add(character.len_utf8()),
            jlreq_core::InlineExtent::from_units(EM),
        )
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
