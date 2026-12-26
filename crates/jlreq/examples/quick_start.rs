// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Load an explicit font and print the size of a draw-ready layout.

mod arguments;

use std::error::Error;

use jlreq::{FontLibrary, FontSize, LayoutOptions, LineExtent};

fn main() -> Result<(), Box<dyn Error>> {
    let path = arguments::read()
        .next()
        .ok_or("pass a TTF, OTF, or TTC path")?;
    let mut fonts = FontLibrary::new();
    fonts.register_font(std::fs::read(path)?)?;
    let options = LayoutOptions::new(LineExtent::try_new(240.0)?, FontSize::try_new(16.0)?);
    let layout = jlreq::layout("日本語組版 — draw-ready glyphs", &fonts, options)?;
    println!(
        "{} line(s), {} glyph(s), {} diagnostic(s)",
        layout.lines().len(),
        layout.glyphs().count(),
        layout.diagnostics().len()
    );
    Ok(())
}
