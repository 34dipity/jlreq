// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

use super::{ChunkCounts, ChunkLimit, LineLimits, account_chunk, blank_line, decode_line};
use crate::strict_json::number_syntax;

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
fn a_measured_dimension_is_a_strictly_positive_protocol_integer() {
    use crate::validation::positive_unit;
    use serde_json::Value;

    let n: i64 = kani::any();
    let value = serde_json::Number::from(n);
    let actual = positive_unit(value.as_i64());
    let admitted = n >= 1 && n <= i64::from(i32::MAX);
    kani::assert(
        actual.is_ok() == admitted,
        "jlreq-law-assertion:measured-range",
    );
    kani::assert(
        actual.is_ok_and(|v| i64::from(v) == n) == admitted,
        "jlreq-law-assertion:retained-measure",
    );
    kani::assert(
        positive_unit(None).is_err() && positive_unit(Value::Null.as_i64()).is_err(),
        "jlreq-law-assertion:missing-or-null",
    );
    kani::cover!(n == i64::MIN, "jlreq-law-branch:least");
    kani::cover!(n == 0, "jlreq-law-branch:empty");
    kani::cover!(n == 1, "jlreq-law-branch:first");
    kani::cover!(n == i64::from(i32::MAX), "jlreq-law-branch:greatest");
    kani::cover!(n == i64::MAX, "jlreq-law-branch:excess");
    kani::cover!(true, "jlreq-law-reached");
}

#[kani::proof]
#[kani::unwind(6)]
fn recorded_pages_follow_both_the_spread_and_the_preceding_side() {
    let index: usize = kani::any();
    let next: usize = kani::any();
    let number: usize = kani::any();
    let name = |left| if left { "left" } else { "right" };
    let prior_left: bool = kani::any();
    let previous = kani::any::<bool>().then_some(name(prior_left));
    let left: bool = kani::any();
    let side = name(left);
    let accepted = !crate::validation::page_out_of_order(index, next, previous, (number, side));
    let spread = (number >> 1) == index;
    let alternates = previous.is_none() || prior_left != left;
    kani::assert(
        accepted == (number == next && spread && alternates),
        "jlreq-law-assertion:page-sequence",
    );
    kani::cover!(
        accepted && previous.is_none() && number == 1,
        "jlreq-law-branch:first"
    );
    kani::cover!(
        accepted && previous.is_some() && number == usize::MAX,
        "jlreq-law-branch:last"
    );
    kani::cover!(
        number == next && !accepted && !spread && alternates,
        "jlreq-law-branch:spread"
    );
    kani::cover!(
        number == next && !accepted && spread && !alternates,
        "jlreq-law-branch:side"
    );
    kani::cover!(
        number != next && !accepted && spread && alternates,
        "jlreq-law-branch:number"
    );
    kani::cover!(true, "jlreq-law-reached");
}

#[kani::proof]
#[kani::unwind(40)]
fn engine_identity_checks_the_version_before_the_revision_and_identifier() {
    use crate::validation::{IdentityError, SPEC, envelope_identity};
    let version: u8 = kani::any();
    let revision: u8 = kani::any();
    let identifier: u8 = kani::any();
    let protocol = match version {
        0 => None,
        1 => Some("jlreq.conformance.paragraph/1"),
        2 => Some("jlreq.conformance.document/1"),
        3 => Some("jlreq.conformance/1"),
        4 => Some("jlreq.conformance/2"),
        5 => Some("jlreq.conformance.paragraph/2"),
        _ => Some("jlreq.conformance.document/2"),
    };
    let spec = match revision {
        0 => None,
        1 => Some(SPEC),
        _ => Some("jlreq"),
    };
    let id = match identifier {
        0 => None,
        1 => Some(""),
        2 => Some("あ"),
        _ => Some("\0"),
    };
    let result = envelope_identity(protocol, spec, id);
    let correct = match result {
        Err(IdentityError::Protocol) => version != 1 && version != 2,
        Err(IdentityError::Specification) => matches!(version, 1 | 2) && revision != 1,
        Err(IdentityError::Identifier) => {
            matches!(version, 1 | 2) && revision == 1 && identifier < 2
        },
        Ok((v, name)) => {
            matches!(version, 1 | 2)
                && revision == 1
                && identifier >= 2
                && Some(v) == protocol
                && Some(name) == id
        },
    };
    kani::assert(correct, "jlreq-law-assertion:identity-priority");
    kani::cover!(
        result == Err(IdentityError::Protocol),
        "jlreq-law-branch:protocol"
    );
    kani::cover!(
        result == Err(IdentityError::Specification),
        "jlreq-law-branch:specification"
    );
    kani::cover!(
        result == Err(IdentityError::Identifier),
        "jlreq-law-branch:identifier"
    );
    kani::cover!(version == 1 && result.is_ok(), "jlreq-law-branch:paragraph");
    kani::cover!(version == 2 && result.is_ok(), "jlreq-law-branch:document");
    kani::cover!(true, "jlreq-law-reached");
}

#[kani::proof]
#[kani::unwind(4)]
fn short_number_tokens_require_a_digit_and_disallow_leading_zeroes() {
    let first: u8 = kani::any();
    let last: u8 = kani::any();
    let one = [first];
    let two = [first, last];
    let digit = |byte| (48..=57).contains(&byte);
    let both = number_syntax(&two);
    let pair = (first == 45 || (49..=57).contains(&first)) && digit(last);
    kani::assert(
        !number_syntax(b"") && number_syntax(&one) == digit(first),
        "jlreq-law-assertion:one-digit",
    );
    kani::assert(both == pair, "jlreq-law-assertion:paired-digits-or-sign");
    kani::cover!(
        both && first == 45 && last == 48,
        "jlreq-law-branch:signed-zero"
    );
    kani::cover!(
        !both && first == 48 && digit(last),
        "jlreq-law-branch:leading-zero"
    );
    kani::cover!(
        both && first == 57 && last == 57,
        "jlreq-law-branch:two-digits"
    );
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
    let first = |used: usize, limit: u128| {
        let used = u128::try_from(used).expect("usize fits u128");
        if used > limit { 0 } else { limit + 1 - used }
    };
    let stream_byte = first(total, wide_total_limit);
    let line_byte = first(line, wide_message_limit);
    let expected = if exact_total > wide_total_limit
        && (exact_line <= wide_message_limit || stream_byte <= line_byte)
    {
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
        result == Err(ChunkLimit::Message) && exact_total > wide_total_limit,
        "jlreq-law-branch:message-fails-first"
    );
    kani::cover!(
        result == Err(ChunkLimit::Total)
            && exact_line > wide_message_limit
            && stream_byte == line_byte
            && line_byte > 0,
        "jlreq-law-branch:both-fail-on-the-same-byte"
    );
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

/// RFC 3629 section 4 gives disjoint ranges for the leading and second bytes.
fn well_formed(mut bytes: &[u8]) -> bool {
    while !bytes.is_empty() {
        bytes = match bytes {
            [0..=0x7f, rest @ ..]
            | [0xc2..=0xdf, 0x80..=0xbf, rest @ ..]
            | [0xe0, 0xa0..=0xbf, 0x80..=0xbf, rest @ ..]
            | [
                0xe1..=0xec | 0xee..=0xef,
                0x80..=0xbf,
                0x80..=0xbf,
                rest @ ..,
            ]
            | [0xed, 0x80..=0x9f, 0x80..=0xbf, rest @ ..]
            | [0xf0, 0x90..=0xbf, 0x80..=0xbf, 0x80..=0xbf, rest @ ..]
            | [
                0xf1..=0xf3,
                0x80..=0xbf,
                0x80..=0xbf,
                0x80..=0xbf,
                rest @ ..,
            ]
            | [0xf4, 0x80..=0x8f, 0x80..=0xbf, 0x80..=0xbf, rest @ ..] => rest,
            _ => return false,
        };
    }
    true
}

#[kani::proof]
#[kani::unwind(6)]
fn decoding_agrees_with_rfc_3629_through_four_bytes() {
    let bytes: [u8; 4] = kani::any();
    let length: usize = kani::any();
    kani::assume(length <= bytes.len());
    let input = &bytes[..length];
    let decoded = decode_line(input);
    kani::assert(
        decoded.is_ok() == well_formed(input),
        "jlreq-law-assertion:utf8-language",
    );
    kani::assert(
        matches!(decoded, Ok(None)) == blank_line(input),
        "jlreq-law-assertion:skip-only-blank",
    );
    match decoded {
        Ok(Some(line)) => kani::assert(
            line.as_bytes() == input,
            "jlreq-law-assertion:no-substitution",
        ),
        Ok(None) => {
            kani::cover!(true, "jlreq-law-branch:blank");
        },
        Err(error) => kani::assert(
            error.valid_up_to() < input.len(),
            "jlreq-law-assertion:invalid-suffix",
        ),
    }
    kani::cover!(decoded.is_err(), "jlreq-law-branch:malformed");
    kani::cover!(
        bytes[0] == 0xf4 && matches!(decoded, Ok(Some(_))),
        "jlreq-law-branch:four-byte"
    );
    kani::cover!(true, "jlreq-law-reached");
}

#[kani::proof]
#[kani::unwind(6)]
fn a_pair_of_suite_rules_needs_two_distinct_nonempty_names() {
    use crate::validation::{RuleError, unique_rules};
    let field = |tag: u8| match tag {
        0 => None,
        1 => Some(""),
        2 => Some("a"),
        _ => Some("日"),
    };
    let a: u8 = kani::any();
    let b: u8 = kani::any();
    let mut previous = None;
    let result = unique_rules([field(a), field(b)].into_iter(), |rule| {
        previous.replace(rule) != Some(rule)
    });
    let invalid = a < 2 || b < 2;
    let repeated = a == 2 && b == 2 || a > 2 && b > 2;
    let agrees = match result {
        Err(RuleError::InvalidName) => invalid,
        Err(RuleError::Repeated(rule)) => repeated && Some(rule) == field(a),
        Ok(()) => !invalid && !repeated,
    };
    kani::assert(agrees, "jlreq-law-assertion:rule-pair");
    kani::cover!(
        result.is_err() && b == 0 && a > 1,
        "jlreq-law-branch:missing"
    );
    kani::cover!(result.is_err() && a == 1, "jlreq-law-branch:empty");
    kani::cover!(result.is_err() && repeated, "jlreq-law-branch:repeated");
    kani::cover!(result.is_ok(), "jlreq-law-branch:distinct");
    kani::cover!(true, "jlreq-law-reached");
}
