// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

#[kani::proof]
fn a_table_reference_is_exactly_one_above_the_caption() {
    let reference: u32 = kani::any();
    let caption: u32 = kani::any();
    let matches = super::one_above(reference, caption);
    kani::assert(
        matches == (u64::from(reference) == u64::from(caption) + 1),
        "jlreq-law-assertion:one-above-exact",
    );
    kani::cover!(
        matches && reference == u32::MAX,
        "jlreq-law-branch:last-reference"
    );
    kani::cover!(
        !matches && caption == u32::MAX && reference == caption,
        "jlreq-law-branch:no-higher-reference"
    );
    kani::cover!(
        !matches && reference < caption,
        "jlreq-law-branch:smaller-reference"
    );
    kani::cover!(true, "jlreq-law-reached");
}
