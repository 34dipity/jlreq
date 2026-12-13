// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The members of cl-19 that §A.19's table deliberately does not list.
//!
//! Source: `spec/derived/ideographs.tsv` (`8d09c0f4241bec6cceac1fdd8ce67b914dce431f20c9d1eceb44566de5b2ef65`).
//! Generator: `xtask/src/classes.rs`, `xtask/src/generate.rs` (`c2f7d9761d60356ff2c1c09a4b893a32520a30ba223d59e2aa96ebc6c3621807`).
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

/// Every such range, sorted and disjoint.
///
/// The table in A.19 lists only the non-ideographic members of cl-19.
/// `Unified_Ideograph` supplies the ideographs.
/// `Ideographic` also includes Tangut, Nushu and Khitan.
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
