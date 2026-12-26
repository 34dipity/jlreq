// SPDX-FileCopyrightText: 2026 jlreq contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Shaping tables that ask for more work than the bytes that hold them.

use std::num::TryFromIntError;

use jlreq::{FontLibrary, LayoutEngine, LayoutError, LayoutOptions};

fn words(values: &[u16]) -> Vec<u8> {
    values.iter().copied().flat_map(u16::to_be_bytes).collect()
}

fn longs(values: &[u32]) -> Vec<u8> {
    values.iter().copied().flat_map(u32::to_be_bytes).collect()
}

fn font_of(tag: [u8; 4], parts: &[Vec<u8>]) -> Result<Vec<u8>, TryFromIntError> {
    let table = parts.concat();
    let version = longs(&[0x0001_0000]);
    let directory = words(&[1, 0, 0, 0]);
    let range = longs(&[0, 28, u32::try_from(table.len())?]);
    Ok([version, directory, tag.to_vec(), range, table].concat())
}

/// A glyph-rearranging state machine with the declared number of glyph classes.
fn state_machine(classes: u32) -> Result<Vec<u8>, TryFromIntError> {
    let table = longs(&[0x0002_0000, 1]);
    let chain = longs(&[1, 72, 0, 1]);
    let subtable = longs(&[56, 0, 1]);
    let header = longs(&[classes, 16, 24, 40]);
    let class_lookup = words(&[8, 0, 1, 4]);
    let states = words(&[0; 10]);
    font_of(
        *b"morx",
        &[table, chain, subtable, header, class_lookup, states],
    )
}

/// Three substitutions in a row that each replace the missing glyph with its copies.
fn multiplication(copies: u16) -> Result<Vec<u8>, TryFromIntError> {
    let header = words(&[1, 0, 10, 30, 48]);
    let scripts = words(&[1, 0x4446, 0x4c54, 8, 4, 0, 0, 0xffff, 1, 0]);
    let features = words(&[1, 0x6363, 0x6d70, 8, 0, 3, 0, 1, 2]);
    let lookups = words(&[3, 8, 8, 8, 2, 0, 1, 8]);
    let substitution = words(&[1, 8, 1, 14, 1, 1, 0, copies]);
    let glyphs = words(&vec![0; usize::from(copies)]);
    font_of(
        *b"GSUB",
        &[header, scripts, features, lookups, substitution, glyphs],
    )
}

fn glyph_count(engine: &mut LayoutEngine, font: Vec<u8>) -> Result<usize, LayoutError> {
    let mut fonts = FontLibrary::new();
    fonts.register_font(font)?;
    let options = LayoutOptions::try_new(200.0, 16.0)?;
    Ok(engine.layout("A", &fonts, options)?.glyphs().count())
}

#[test]
fn the_size_of_a_font_file_bounds_its_state_machines() {
    let mut engine = LayoutEngine::new();
    for classes in [4, 0xf800_0000] {
        let font = state_machine(classes).unwrap();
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
        let font = multiplication(copies).unwrap();
        assert_eq!(
            glyph_count(&mut engine, font),
            glyphs,
            "{copies} copies of each glyph"
        );
    }
}
