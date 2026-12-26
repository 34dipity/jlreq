// SPDX-FileCopyrightText: 2026 jlreq contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Shaping tables that ask for more work than the bytes that hold them.

mod font_support;
mod options_support;

use font_support::{font_of, layouts, wrapped};
use jlreq::{FontLibrary, LayoutEngine, LayoutError};
use options_support::layout_options;

fn words(values: &[u16]) -> Vec<u8> {
    values.iter().copied().flat_map(u16::to_be_bytes).collect()
}

fn longs(values: &[u32]) -> Vec<u8> {
    values.iter().copied().flat_map(u32::to_be_bytes).collect()
}

/// A glyph-rearranging state machine with the declared number of glyph classes.
fn state_machine(classes: u32) -> Vec<u8> {
    let table = longs(&[0x0002_0000, 1]);
    let chain = longs(&[1, 72, 0, 1]);
    let subtable = longs(&[56, 0, 1]);
    let header = longs(&[classes, 16, 24, 40]);
    let class_lookup = words(&[8, 0, 1, 4]);
    let states = words(&[0; 10]);
    [table, chain, subtable, header, class_lookup, states].concat()
}

/// Three substitutions in a row that each replace the missing glyph with its copies.
fn multiplication(copies: u16) -> Vec<u8> {
    let header = words(&[1, 0, 10, 30, 48]);
    let scripts = words(&[1, 0x4446, 0x4c54, 8, 4, 0, 0, 0xffff, 1, 0]);
    let features = words(&[1, 0x6363, 0x6d70, 8, 0, 3, 0, 1, 2]);
    let lookups = words(&[3, 8, 8, 8, 2, 0, 1, 8]);
    let substitution = words(&[1, 8, 1, 14, 1, 1, 0, copies]);
    let glyphs = words(&vec![0; usize::from(copies)]);
    [header, scripts, features, lookups, substitution, glyphs].concat()
}

fn glyph_count(engine: &mut LayoutEngine, font: Vec<u8>) -> Result<usize, LayoutError> {
    let mut fonts = FontLibrary::new();
    fonts.register_font(font)?;
    let options = layout_options(200.0, 16.0)?;
    Ok(engine.layout("A", &fonts, options)?.glyphs().count())
}

#[test]
fn the_size_of_a_font_file_bounds_its_state_machines() {
    let mut engine = LayoutEngine::new();
    for classes in [4, 0xf800_0000] {
        let font = font_of(&[*b"morx"], &state_machine(classes)).unwrap();
        assert_eq!(glyph_count(&mut engine, font), Ok(1));
    }
}

#[test]
fn a_run_that_outgrows_the_shaper_is_refused() {
    let mut engine = LayoutEngine::new();
    let refused = LayoutError::ShapingBufferReservation {
        requested_codepoints: 1,
    };
    assert_eq!(
        refused.to_string(),
        "shaper ran out of room: requested codepoints 1"
    );
    for (copies, glyphs) in [(8, Ok(512)), (64, Err(refused)), (4, Ok(64))] {
        let font = font_of(&[*b"GSUB"], &multiplication(copies)).unwrap();
        assert_eq!(
            glyph_count(&mut engine, font),
            glyphs,
            "{copies} copies of each glyph"
        );
    }
}

/// The fuzz harness wraps its input in the same way, so its input reaches the substitutions of the shaper.
#[test]
fn a_wrapped_table_reaches_the_shaper_in_both_writing_modes() {
    let substitutions = 6;
    for (tables, glyphs) in [(substitutions, 1_024), (substitutions - 1, 2)] {
        let mut fonts = FontLibrary::new();
        let font = wrapped(&[&[tables], &multiplication(8)[..]].concat());
        fonts.register_font(font.unwrap()).unwrap();
        for layout in layouts(&fonts) {
            assert_eq!(layout.map(|layout| layout.glyphs().count()), Ok(glyphs));
        }
    }
}
