// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The ideographs in cl-19 that the table in Appendix A.19 omits.
//!
//! Source: `spec/derived/ideographs.tsv` (`f811dda0e915824bdb41e742a3270641c457f650c453c36b51208d81f938c181`).
//! Generator: `xtask/src/classes.rs`, `xtask/src/generate.rs` (`f430fe765f46b0f15f21147f3919bffceb99bf5e0da24095a050cfae1b418258`).
//! JLReq 2020-08-11; 16 entries.

/// One range of code points the Unicode Character Database gives `Unified_Ideograph=Yes`.
///
/// JLReq: §A.19
#[derive(Debug)]
pub(crate) struct Range {
    /// The first code point of the range.
    pub(crate) first: u32,
    /// The last code point of the range, inclusive.
    pub(crate) last: u32,
}

impl Range {
    /// One row of the table below.
    const fn new(first: u32, last: u32) -> Self {
        Self { first, last }
    }
}

/// Disjoint ranges in ascending order.
///
/// The table in A.19 lists only the non-ideographic members of cl-19.
/// `Unified_Ideograph` supplies the ideographs.
/// `Ideographic` also includes Tangut, Nushu, and Khitan.
/// `Script=Han` includes `U+3005`, which belongs to cl-09.
///
/// JLReq: §A.19
pub(crate) const RANGES: &[Range] = &[
    Range::new(0x0000_3400, 0x0000_4DBF),
    Range::new(0x0000_4E00, 0x0000_9FFF),
    Range::new(0x0000_FA0E, 0x0000_FA0F),
    Range::new(0x0000_FA11, 0x0000_FA11),
    Range::new(0x0000_FA13, 0x0000_FA14),
    Range::new(0x0000_FA1F, 0x0000_FA1F),
    Range::new(0x0000_FA21, 0x0000_FA21),
    Range::new(0x0000_FA23, 0x0000_FA24),
    Range::new(0x0000_FA27, 0x0000_FA29),
    Range::new(0x0002_0000, 0x0002_A6DF),
    Range::new(0x0002_A700, 0x0002_B81D),
    Range::new(0x0002_B820, 0x0002_CEAD),
    Range::new(0x0002_CEB0, 0x0002_EBE0),
    Range::new(0x0002_EBF0, 0x0002_EE5D),
    Range::new(0x0003_0000, 0x0003_134A),
    Range::new(0x0003_1350, 0x0003_3479),
];
