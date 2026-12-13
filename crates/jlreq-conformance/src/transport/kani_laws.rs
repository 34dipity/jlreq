// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

use super::{ChunkCounts, ChunkLimit, LineLimits, account_chunk, blank_line};

#[kani::proof]
#[kani::unwind(3)]
fn blank_lines_accept_only_rfc_whitespace() {
    let a: u8 = kani::any();
    let b: u8 = kani::any();
    let space = |byte| byte == 32 || byte == 9 || byte == 10 || byte == 13;
    kani::assert(blank_line(&[]), "jlreq-law-assertion:empty-line");
    kani::assert(
        blank_line(&[a]) == space(a),
        "jlreq-law-assertion:every-byte",
    );
    kani::assert(
        blank_line(&[a, b]) == (space(a) && space(b)),
        "jlreq-law-assertion:both-bytes",
    );
    kani::cover!(blank_line(&[a, b]), "jlreq-law-branch:blank");
    kani::cover!(space(a) && !space(b), "jlreq-law-branch:nonblank-suffix");
    kani::cover!(true, "jlreq-law-reached");
}

#[kani::proof]
fn chunk_accounting_accepts_exactly_representable_in_limit_sums() {
    let line: usize = kani::any();
    let total: usize = kani::any();
    let content: usize = kani::any();
    let consumed: usize = kani::any();
    let message_limit: usize = kani::any();
    let total_limit: usize = kani::any();
    let result = account_chunk(
        ChunkCounts {
            line,
            total,
            content,
            consumed,
        },
        LineLimits {
            message_bytes: message_limit,
            total_bytes: total_limit,
        },
    );
    let exact_total = u128::try_from(total).expect("usize fits u128")
        + u128::try_from(consumed).expect("usize fits u128");
    let exact_line = u128::try_from(line).expect("usize fits u128")
        + u128::try_from(content).expect("usize fits u128");
    let wide_total_limit = u128::try_from(total_limit).expect("usize fits u128");
    let wide_message_limit = u128::try_from(message_limit).expect("usize fits u128");
    let wide_maximum = u128::try_from(usize::MAX).expect("usize fits u128");
    let expected = if exact_total > wide_total_limit {
        Err(ChunkLimit::Total)
    } else if exact_line > wide_message_limit {
        Err(ChunkLimit::Message)
    } else {
        Ok(usize::try_from(exact_total).expect("the accepted total is bounded by usize"))
    };
    kani::assert(
        result == expected,
        "jlreq-law-assertion:chunk-limits-match-exact-sums",
    );
    match result {
        Ok(accounted) => kani::assert(
            accounted >= total && accounted <= total_limit,
            "jlreq-law-assertion:accepted-total-is-monotone-and-bounded",
        ),
        Err(_) => {},
    }
    kani::cover!(result.is_ok(), "jlreq-law-branch:within-both-limits");
    kani::cover!(
        result == Err(ChunkLimit::Message),
        "jlreq-law-branch:message-limit"
    );
    kani::cover!(
        result == Err(ChunkLimit::Total),
        "jlreq-law-branch:total-limit"
    );
    kani::cover!(
        exact_total > wide_maximum && total_limit == usize::MAX,
        "jlreq-law-branch:total-overflow-at-maximum-limit"
    );
    kani::cover!(
        exact_line > wide_maximum && message_limit == usize::MAX && exact_total <= wide_total_limit,
        "jlreq-law-branch:message-overflow-at-maximum-limit"
    );
    kani::cover!(true, "jlreq-law-reached");
}
