// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The two kana scripts §C.2 note 3's small-kana fallback reads.
//!
//! Source: `spec/derived/scripts.tsv` (`11058cf6dd934c2b29fe9b069553d8b557e685993bc7374ab33b27701f27553d`).
//! Generator: `xtask/src/classes.rs`, `xtask/src/generate.rs` (`0f82d9dc10f78021c6be5cbe2a0cf4b4fa82988f6a4449891f792a9785556e37`).
//! JLReq 2020-08-11; 22 entries.

/// The `Script=Hiragana` tag.
///
/// JLReq: §C.2#3
pub(crate) const HIRAGANA: u8 = 1;

/// The `Script=Katakana` tag.
///
/// JLReq: §C.2#3
pub(crate) const KATAKANA: u8 = 2;

/// One range of code points the Unicode Character Database gives one kana script.
///
/// JLReq: §C.2#3
#[derive(Debug)]
pub(crate) struct Range {
    /// The first code point of the range.
    pub(crate) first: u32,
    /// The last code point of the range, inclusive.
    pub(crate) last: u32,
    /// Which script, `HIRAGANA` or `KATAKANA`.
    pub(crate) script: u8,
}

impl Range {
    /// One row of the table below.
    const fn new(first: u32, last: u32, script: u8) -> Self {
        Self {
            first,
            last,
            script,
        }
    }
}

/// Every such range, sorted by first code point and disjoint.
///
/// Under §C.2 note 3, small kana at the start of a line can follow the rules for full-size kana.
/// The fallback uses script ranges to identify kana beyond the entries in §A.11.
///
/// JLReq: §C.2#3
pub(crate) const RANGES: &[Range] = &[
    Range::new(0x0000_3041, 0x0000_3096, HIRAGANA),
    Range::new(0x0000_309D, 0x0000_309E, HIRAGANA),
    Range::new(0x0000_309F, 0x0000_309F, HIRAGANA),
    Range::new(0x0000_30A1, 0x0000_30FA, KATAKANA),
    Range::new(0x0000_30FD, 0x0000_30FE, KATAKANA),
    Range::new(0x0000_30FF, 0x0000_30FF, KATAKANA),
    Range::new(0x0000_31F0, 0x0000_31FF, KATAKANA),
    Range::new(0x0000_32D0, 0x0000_32FE, KATAKANA),
    Range::new(0x0000_3300, 0x0000_3357, KATAKANA),
    Range::new(0x0000_FF66, 0x0000_FF6F, KATAKANA),
    Range::new(0x0000_FF71, 0x0000_FF9D, KATAKANA),
    Range::new(0x0001_AFF0, 0x0001_AFF3, KATAKANA),
    Range::new(0x0001_AFF5, 0x0001_AFFB, KATAKANA),
    Range::new(0x0001_AFFD, 0x0001_AFFE, KATAKANA),
    Range::new(0x0001_B000, 0x0001_B000, KATAKANA),
    Range::new(0x0001_B001, 0x0001_B11F, HIRAGANA),
    Range::new(0x0001_B120, 0x0001_B122, KATAKANA),
    Range::new(0x0001_B132, 0x0001_B132, HIRAGANA),
    Range::new(0x0001_B150, 0x0001_B152, HIRAGANA),
    Range::new(0x0001_B155, 0x0001_B155, KATAKANA),
    Range::new(0x0001_B164, 0x0001_B167, KATAKANA),
    Range::new(0x0001_F200, 0x0001_F200, HIRAGANA),
];
