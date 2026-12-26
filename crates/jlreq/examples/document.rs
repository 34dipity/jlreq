// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Build all nine typed inline constructs and inspect what came back.

mod arguments;

use std::error::Error;
use std::ops::Range;

use jlreq::{DocumentBuilder, FontLibrary, FontSize, LayoutOptions, LineExtent, ScriptPosition};

const FURIWAKE_RANGE: Range<usize> = 23..32;
const FURIWAKE_COLUMNS: u16 = 2;
const FURIWAKE_LINE_GAP: f32 = 1.0;
const JIDORI_RANGE: Range<usize> = 33..42;
const JIDORI_CELLS: u16 = 4;
const REFERENCE_MARK_RANGE: Range<usize> = 43..44;
const SUBSCRIPT_RANGE: Range<usize> = 45..48;
const FORMULA_RANGE: Range<usize> = 49..52;

fn main() -> Result<(), Box<dyn Error>> {
    let path = arguments::read()
        .next()
        .ok_or("pass a TTF, OTF, or TTC path")?;

    let text = "漢字12 注記 割注 振分け 字取り * H2O x+y";
    let mut document = DocumentBuilder::new(text);
    document.group_ruby(0..6, "かんじ")?;
    document.tate_chu_yoko(6..8)?;
    document.emphasis_dots(9..15, '・')?;
    document.warichu(16..22)?;

    document.furiwake(FURIWAKE_RANGE, FURIWAKE_COLUMNS, FURIWAKE_LINE_GAP)?;
    document.jidori(JIDORI_RANGE, JIDORI_CELLS)?;
    document.reference_mark(REFERENCE_MARK_RANGE, "※")?;
    document.script(SUBSCRIPT_RANGE, "2", ScriptPosition::Subscript)?;
    document.formula(FORMULA_RANGE)?;
    let document = document.build()?;

    let mut fonts = FontLibrary::new();
    fonts.register_font(std::fs::read(path)?)?;
    let options = LayoutOptions::new(LineExtent::try_new(240.0)?, FontSize::try_new(16.0)?);
    let layout = jlreq::layout_document(&document, &fonts, options)?;

    for (ordinal, construct) in document.constructs().enumerate() {
        let glyphs = layout
            .glyphs()
            .filter(|glyph| glyph.construct() == Some(ordinal))
            .count();
        println!("construct {ordinal}: {construct:?} -> {glyphs} glyph(s)");
    }
    println!(
        "{} line(s), {} glyph(s) in total",
        layout.lines().len(),
        layout.glyphs().count()
    );
    Ok(())
}
