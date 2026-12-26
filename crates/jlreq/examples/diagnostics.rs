// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Distinguish recoverable diagnostics from hard errors and stay reusable.

mod arguments;

use std::error::Error;

use jlreq::{
    DocumentBuilder, FontLibrary, FontSize, LayoutEngine, LayoutOptions, LineExtent,
    ResourceLimits, SpanStyle,
};

fn main() -> Result<(), Box<dyn Error>> {
    let path = arguments::read()
        .next()
        .ok_or("pass a TTF, OTF, or TTC path")?;
    let mut fonts = FontLibrary::new();
    fonts.register_font(std::fs::read(path)?)?;
    let mut engine = LayoutEngine::new();
    let options = LayoutOptions::new(LineExtent::try_new(240.0)?, FontSize::try_new(16.0)?);

    let mut document = DocumentBuilder::new("covered \u{10ffff}");
    document.span(0..7, SpanStyle::plain().with_family("No Such Family"))?;
    let layout = engine.layout_document(&document.build()?, &fonts, options.clone())?;
    for diagnostic in layout.diagnostics() {
        println!(
            "diagnostic {} ({:?}) at {:?}: {}",
            diagnostic.code(),
            diagnostic.severity(),
            diagnostic.range(),
            diagnostic.message(),
        );
    }

    let one_glyph = ResourceLimits::default().with_max_glyphs(1);
    match engine.layout("組版", &fonts, options.clone().with_limits(one_glyph)) {
        Ok(_) => println!("unexpectedly fit within one glyph"),
        Err(error) => println!(
            "error {}: {}",
            error.code(),
            error.message().unwrap_or("(no message)")
        ),
    }
    let recovered = engine.layout("組版", &fonts, options)?;
    println!("engine reused: {} glyph(s)", recovered.glyphs().count());
    Ok(())
}
