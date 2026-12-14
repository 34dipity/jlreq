// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Feed arbitrary bytes to the facade's font registration path.
//!
//! Registration hand-parses the SFNT `name`, `head`, `hhea`, `OS/2`, and `post` tables to derive a family and design metrics, and those parsers read attacker-controlled bytes.
//! Wrapping the arbitrary input in a syntactically plausible one-table SFNT container steers the fuzzer past HarfRust's outer validation and straight into the table readers, in addition to throwing the raw bytes at registration whole.

#![no_main]

mod entry;

use std::hint::black_box;
use std::sync::Arc;

use jlreq::FontLibrary;

const TABLE_TAGS: [&[u8; 4]; 5] = [b"name", b"head", b"hhea", b"OS/2", b"post"];

fn check_font(data: &[u8]) {
    let mut fonts = FontLibrary::new();
    match black_box(fonts.register_font(Arc::<[u8]>::from(data))) {
        Ok(id) => {
            let resource = black_box(fonts.get(&id));
            assert_eq!(
                resource.map(jlreq::FontResource::family),
                fonts
                    .primary()
                    .and_then(|primary| fonts.get(primary))
                    .map(jlreq::FontResource::family)
            );
            assert!(resource.is_some_and(|held| {
                held.id() == &id
                    && held
                        .metrics()
                        .is_none_or(|m| m.ascent().is_finite() && m.descent().is_finite())
            }));
        },
        Err(error) => assert!(!error.code().is_empty()),
    }
}

fn exercise(data: &[u8]) {
    check_font(data);

    let payload = data.get(1..).unwrap_or_default();
    let count = u16::from(data.first().copied().unwrap_or_default() % 6);
    let tag_count = usize::from(count);
    let mut font = Vec::new();
    font.extend_from_slice(&0x0001_0000_u32.to_be_bytes());
    font.extend_from_slice(&count.to_be_bytes());
    font.extend_from_slice(&[0, 0, 0, 0, 0, 0]);
    let Some(header) = tag_count
        .checked_mul(16)
        .and_then(|n| n.checked_add(font.len()))
    else {
        return;
    };
    let Ok(offset) = u32::try_from(header) else {
        return;
    };
    let length = match u32::try_from(payload.len()) {
        Ok(length) => length,
        Err(_) => 0,
    };
    for tag in TABLE_TAGS.iter().take(tag_count) {
        font.extend_from_slice(*tag);
        font.extend_from_slice(&[0, 0, 0, 0]);
        font.extend_from_slice(&offset.to_be_bytes());
        font.extend_from_slice(&length.to_be_bytes());
    }
    font.extend_from_slice(payload);
    check_font(&font);
}
