// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Feed arbitrary bytes to the façade as font files, and lay out a short text with each font that it accepts.
//!
//! The bytes first go to registration as a whole file.
//! Then the first byte chooses how many tables a valid directory lists, and the other bytes fill each of those tables.
//! Registration reads the `name`, `head`, `hhea`, `OS/2`, and `post` tables, and the layout reads the tables that shape text.

#![no_main]

mod entry;

#[path = "../../crates/jlreq/tests/font_support/mod.rs"]
mod font_support;

use std::hint::black_box;

use font_support::{layouts, wrapped};
use jlreq::{FontLibrary, FontResource};

fn check_font(data: Vec<u8>) {
    let mut fonts = FontLibrary::new();
    match black_box(fonts.register_font(data)) {
        Ok(id) => {
            let resource = black_box(fonts.get(&id));
            assert_eq!(
                resource.map(FontResource::family),
                fonts
                    .primary()
                    .and_then(|primary| fonts.get(primary))
                    .map(FontResource::family)
            );
            assert!(resource.is_some_and(|held| {
                held.id() == &id
                    && held
                        .metrics()
                        .is_none_or(|m| m.ascent().is_finite() && m.descent().is_finite())
            }));
            for layout in black_box(layouts(&fonts)) {
                if let Err(error) = layout {
                    assert_ne!(error.code(), "");
                }
            }
        },
        Err(error) => assert_ne!(error.code(), ""),
    }
}

fn exercise(data: &[u8]) {
    check_font(data.to_vec());
    if let Some(font) = wrapped(data) {
        check_font(font);
    }
}
