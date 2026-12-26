// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Register several faces, steer fallback, and address one by family.

mod arguments;

use std::error::Error;

use jlreq::{DocumentBuilder, FontLibrary, FontSize, LayoutOptions, LineExtent, SpanStyle};

fn main() -> Result<(), Box<dyn Error>> {
    let mut arguments = arguments::read();
    let primary_path = arguments
        .next()
        .ok_or("pass one or two font paths (Japanese first)")?;
    let secondary_path = arguments.next();

    let mut fonts = FontLibrary::new();

    let primary = fonts.register_font(std::fs::read(&primary_path)?)?;
    let secondary = match secondary_path {
        Some(path) => fonts.register_font(std::fs::read(path)?)?,
        None => primary.clone(),
    };
    fonts.set_primary(&primary)?;
    fonts.set_fallback_order([&primary, &secondary])?;
    for font in fonts.fonts() {
        println!("registered {:?} as family {:?}", font.id(), font.family());
    }

    let text = "日本語とLatinの混植";
    let derived_family = fonts
        .get(&primary)
        .map(|font| font.family().to_owned())
        .ok_or("primary font metadata")?;
    let mut document = DocumentBuilder::new(text);
    document.span(0..9, SpanStyle::plain().with_family(&derived_family))?;
    let options = LayoutOptions::new(LineExtent::try_new(320.0)?, FontSize::try_new(16.0)?);
    let layout = jlreq::layout_document(&document.build()?, &fonts, options)?;

    for glyph in layout.glyphs().take(6) {
        println!(
            "{:?} -> font {:?}",
            text.get(glyph.source_range())
                .ok_or("invalid glyph range")?,
            glyph.font_id()
        );
    }
    for diagnostic in layout.diagnostics() {
        println!("diagnostic {}: {}", diagnostic.code(), diagnostic.message());
    }
    Ok(())
}
