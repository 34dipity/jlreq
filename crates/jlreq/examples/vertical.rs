// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Lay the same text out horizontally and vertically and compare geometry.

mod arguments;

use std::error::Error;

use jlreq::{FontLibrary, FontSize, GlyphTransform, LayoutOptions, LineExtent, WritingMode};

fn main() -> Result<(), Box<dyn Error>> {
    let path = arguments::read()
        .next()
        .ok_or("pass a TTF, OTF, or TTC path")?;
    let mut fonts = FontLibrary::new();
    fonts.register_font(std::fs::read(path)?)?;
    let text = "縦書きとLatin混在の例";

    let options = LayoutOptions::new(LineExtent::try_new(200.0)?, FontSize::try_new(16.0)?);
    let horizontal = jlreq::layout(text, &fonts, options.clone())?;
    let vertical = jlreq::layout(
        text,
        &fonts,
        options.with_writing_mode(WritingMode::VerticalRl),
    )?;

    println!(
        "horizontal: {} line(s); vertical: {} column(s)",
        horizontal.lines().len(),
        vertical.lines().len()
    );
    let rotated = vertical
        .glyphs()
        .filter(|glyph| glyph.transform() == GlyphTransform::RotateClockwise)
        .count();
    println!("vertical Latin glyphs rotated clockwise: {rotated}");
    for line in vertical.lines() {
        println!(
            "column {} at x={:.1} covers bytes {:?}",
            line.index(),
            line.origin().x(),
            line.range()
        );
    }
    Ok(())
}
