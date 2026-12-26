// SPDX-FileCopyrightText: 2026 jlreq contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Font files around chosen table bytes, shared with the `font_name_table` fuzz harness.

use jlreq::{
    FontLibrary, FontSize, LayoutEngine, LayoutError, LayoutOptions, LineExtent, TextLayout,
    WritingMode,
};

/// The tables that registration reads, and then tables that shape text.
const TABLE_TAGS: [[u8; 4]; 19] = [
    *b"name", *b"head", *b"hhea", *b"OS/2", *b"post", *b"GSUB", *b"GPOS", *b"GDEF", *b"kern",
    *b"morx", *b"kerx", *b"ankr", *b"feat", *b"cmap", *b"maxp", *b"hmtx", *b"vhea", *b"vmtx",
    *b"CFF ",
];

/// A font file whose tables all hold the same bytes.
pub(crate) fn font_of(tags: &[[u8; 4]], table: &[u8]) -> Option<Vec<u8>> {
    let start = tags.len().checked_mul(16)?.checked_add(12)?;
    let (Ok(count), Ok(start), Ok(length)) = (
        u16::try_from(tags.len()),
        u32::try_from(start),
        u32::try_from(table.len()),
    ) else {
        return None;
    };
    let mut font = [0, 1, 0, 0].to_vec();
    font.extend(count.to_be_bytes());
    font.extend([0; 6]);
    for tag in tags {
        font.extend(tag);
        font.extend([0; 4]);
        font.extend(start.to_be_bytes());
        font.extend(length.to_be_bytes());
    }
    font.extend(table);
    Some(font)
}

/// A font file whose first tables, as many as the first byte counts, hold the other bytes.
pub(crate) fn wrapped(data: &[u8]) -> Option<Vec<u8>> {
    let (selector, table) = data.split_first()?;
    let choices = TABLE_TAGS.len().checked_add(1)?;
    let count = usize::from(*selector).checked_rem(choices)?;
    font_of(TABLE_TAGS.get(..count)?, table)
}

/// The layouts of one short text in both writing modes.
pub(crate) fn layouts(fonts: &FontLibrary) -> [Result<TextLayout, LayoutError>; 2] {
    let mut engine = LayoutEngine::new();
    WritingMode::ALL.map(|mode| {
        let options = LayoutOptions::new(LineExtent::try_new(200.0)?, FontSize::try_new(16.0)?);
        engine.layout("A日", fonts, options.with_writing_mode(mode))
    })
}
