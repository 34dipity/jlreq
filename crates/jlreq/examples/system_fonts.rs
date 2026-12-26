// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Discover an OS font family through the opt-in `system-fonts` feature.
//!
//! Run with `cargo run --example system_fonts --features system-fonts -- "Family Name"`.

mod arguments;

use std::error::Error;

use jlreq::{FontLibrary, FontSize, FontStyle, LayoutOptions, LineExtent};

fn main() -> Result<(), Box<dyn Error>> {
    let family = arguments::read()
        .next()
        .ok_or("pass an installed family name, e.g. \"Yu Gothic\"")?;

    let mut fonts = FontLibrary::new();
    let id = fonts.register_system_family(&family, FontStyle::NORMAL)?;
    let resource = fonts.get(&id).ok_or("the registered face is readable")?;
    println!(
        "registered {:?}: family {:?}, {} byte(s), default axes {:?}, synthesis {:?}",
        id,
        resource.family(),
        resource.bytes().len(),
        resource.default_variations(),
        resource.synthesis(),
    );

    let options = LayoutOptions::new(LineExtent::try_new(240.0)?, FontSize::try_new(16.0)?);
    let layout = jlreq::layout("システムフォントの例", &fonts, options)?;
    println!(
        "{} line(s), {} glyph(s)",
        layout.lines().len(),
        layout.glyphs().count()
    );
    Ok(())
}
