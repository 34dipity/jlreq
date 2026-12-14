// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Byte ranges around a pair of input bytes or a Unicode separator.

use super::paragraph_ranges;

#[kani::proof]
#[kani::unwind(4)]
fn paragraph_ranges_exclude_complete_separators() {
    let bytes: [u8; 2] = kani::any();
    let [a, b] = bytes;
    let first = matches!(a, b'\r' | b'\n');
    let last = matches!(b, b'\r' | b'\n');
    let pair = bytes == *b"\r\n";
    let parsed = std::str::from_utf8(&bytes);
    let mut ranges = paragraph_ranges(parsed.unwrap_or_default());
    let end = if parsed.is_err() || first {
        0_usize
    } else if last {
        1_usize
    } else {
        2_usize
    };
    kani::assert(
        ranges.next() == Some(0..end),
        "jlreq-law-assertion:paragraph-pair-first-range",
    );
    let second = if pair || (!first && last && parsed.is_ok()) {
        Some(2..2)
    } else if first && parsed.is_ok() {
        Some(1..if last { 1 } else { 2 })
    } else {
        None
    };
    kani::assert(
        ranges.next() == second,
        "jlreq-law-assertion:paragraph-pair-after-separator",
    );
    kani::cover!(pair, "jlreq-law-branch:single-carriage-return-line-feed");
    kani::cover!(
        first && last && !pair,
        "jlreq-law-branch:two-adjacent-separators"
    );
    kani::cover!(
        a >= 0xc2 && !first && !last && parsed.is_ok(),
        "jlreq-law-branch:two-byte-source"
    );
    kani::cover!(true, "jlreq-law-reached");
}

#[kani::proof]
#[kani::unwind(4)]
fn a_reference_must_start_a_cluster_inside_the_named_paragraph() {
    let start: usize = kani::any();
    let mid: usize = kani::any();
    let end: usize = kani::any();
    let offset: usize = kani::any();
    kani::assume(start < mid && mid < end);
    let marked = super::References::resolve_in(&(start..end), &[start, mid, end], offset);
    let expected = if offset == 0 {
        Some(start)
    } else if offset == mid - start {
        Some(mid)
    } else {
        None
    };
    kani::assert(
        marked == expected,
        "jlreq-law-assertion:mark-selects-an-interior-cluster",
    );
    kani::cover!(offset == 0, "jlreq-law-branch:mark-at-paragraph-start");
    kani::cover!(
        offset == mid - start,
        "jlreq-law-branch:mark-at-second-cluster"
    );
    kani::cover!(
        offset > 0 && offset < mid - start,
        "jlreq-law-branch:mark-inside-a-cluster"
    );
    kani::cover!(
        offset == end - start,
        "jlreq-law-branch:mark-at-paragraph-end"
    );
    kani::cover!(
        offset > usize::MAX - start,
        "jlreq-law-branch:mark-offset-overflow"
    );
    kani::cover!(true, "jlreq-law-reached");
}

#[kani::proof]
#[kani::unwind(4)]
fn paragraphs_after_unicode_separators_keep_their_original_offsets() {
    let line: bool = kani::any();
    let mut wide = paragraph_ranges(if line {
        "日\u{2028}月"
    } else {
        "日\u{2029}月"
    });
    kani::assert(
        wide.next() == Some(0..3) && wide.next() == Some(6..9) && wide.next().is_none(),
        "jlreq-law-assertion:ideographs-retain-source-offsets",
    );
    kani::cover!(line, "jlreq-law-branch:unicode-line-separator");
    kani::cover!(!line, "jlreq-law-branch:unicode-paragraph-separator");
    kani::cover!(true, "jlreq-law-reached");
}
