// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

#[kani::proof]
#[kani::unwind(5)]
fn the_total_rejects_overflow_in_any_position() {
    let rows @ [a, b, c]: [usize; 3] = kani::any();
    let wide = u128::try_from(a).expect("usize fits u128")
        + u128::try_from(b).expect("usize fits u128")
        + u128::try_from(c).expect("usize fits u128");
    let total = super::checked_total(rows.into_iter());
    let exact = match total {
        Some(n) => u128::try_from(n).expect("usize fits u128") == wide,
        None => wide > u128::try_from(usize::MAX).expect("usize fits u128"),
    };
    kani::assert(exact, "jlreq-law-assertion:wide-count");
    kani::cover!(
        a.checked_add(b).is_none(),
        "jlreq-law-branch:first-overflow"
    );
    kani::cover!(
        a.checked_add(b).is_some() && total.is_none(),
        "jlreq-law-branch:last-overflow"
    );
    kani::cover!(total == Some(usize::MAX), "jlreq-law-branch:maximum");
    kani::cover!(true, "jlreq-law-reached");
}
