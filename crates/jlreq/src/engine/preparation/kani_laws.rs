// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

use super::emphasis_size;
use crate::units::Positive26_6;
use jlreq_core::{BlockExtent, InlineExtent, InputErrorCode, Size};

#[kani::proof]
fn emphasis_metrics_preserve_the_reserved_ceil_half_on_both_axes() {
    const HALF_DENOMINATOR: i64 = 2;
    let inline = kani::any::<i32>();
    let block = kani::any::<i32>();
    let sized = Size::new(
        InlineExtent::from_units(inline),
        BlockExtent::from_units(block),
    )
    .and_then(emphasis_size);
    kani::assert(
        sized.is_ok() == (inline > 0 && block > 0),
        "jlreq-law-assertion:emphasis-size-domain-is-exact",
    );
    match sized {
        Ok(mark) => {
            kani::assert(
                i64::from(mark.inline().units()) == (i64::from(inline) + 1) / HALF_DENOMINATOR
                    && i64::from(mark.block().units()) == (i64::from(block) + 1) / HALF_DENOMINATOR,
                "jlreq-law-assertion:emphasis-size-is-ceil-half-on-each-axis",
            );
            kani::assert(
                Positive26_6::from_core_block(mark.block()).is_some(),
                "jlreq-law-assertion:reserved-emphasis-size-is-a-valid-native-shaping-size",
            );
        },
        Err(error) => kani::assert(
            error.code() == InputErrorCode::InvalidSize,
            "jlreq-law-assertion:invalid-emphasis-base-has-the-size-error",
        ),
    }
    kani::cover!(
        inline == 1 && block == 1,
        "jlreq-law-branch:minimum-emphasis-size"
    );
    kani::cover!(
        inline == i32::MAX && block == i32::MAX,
        "jlreq-law-branch:maximum-emphasis-size"
    );
    kani::cover!(
        inline > 0 && block > 0 && inline != block,
        "jlreq-law-branch:anisotropic-emphasis-size"
    );
    kani::cover!(
        inline > 0 && block > 0 && inline % 2 != 0 && block % 2 != 0,
        "jlreq-law-branch:odd-emphasis-size"
    );
    kani::cover!(
        inline <= 0 || block <= 0,
        "jlreq-law-branch:invalid-base-size"
    );
    kani::cover!(true, "jlreq-law-reached");
}
