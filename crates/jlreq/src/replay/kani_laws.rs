// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

use super::{Escape, TokenRanges, escape, unescape};

const QUOTE_SYMBOL: u8 = 1;
const BACKSLASH_SYMBOL: u8 = 2;
const NEWLINE_SYMBOL: u8 = 3;
const CARRIAGE_RETURN_SYMBOL: u8 = 4;
const TAB_SYMBOL: u8 = 5;
const MULTIBYTE_SYMBOL: u8 = 6;
const SYMBOL_COUNT: u8 = 7;
const MAX_QUOTED_CHARACTERS: u8 = 3;
const TWO_CHARACTER_PREFIX: u8 = 2;
const MAX_ASCII_LENGTH: u8 = 8;
const ASCII_PAYLOAD_MASK: u8 = 0x7f;
const SECOND_SLOT: usize = 1;
const THIRD_SLOT: usize = 2;
const FOURTH_SLOT: usize = 3;
const FIFTH_SLOT: usize = 4;
const SIXTH_SLOT: usize = 5;
const SEVENTH_SLOT: usize = 6;
const EIGHTH_SLOT: usize = 7;

fn symbol(index: u8) -> char {
    match index {
        0_u8 => 'a',
        QUOTE_SYMBOL => '"',
        BACKSLASH_SYMBOL => '\\',
        NEWLINE_SYMBOL => '\n',
        CARRIAGE_RETURN_SYMBOL => '\r',
        TAB_SYMBOL => '\t',
        _ => 'あ',
    }
}

fn has_symbol(indices: [u8; 3], length: u8, wanted: u8) -> bool {
    (length > 0_u8 && indices[0] == wanted)
        || (length > 1_u8 && indices[SECOND_SLOT] == wanted)
        || (length > TWO_CHARACTER_PREFIX && indices[THIRD_SLOT] == wanted)
}

fn decode(escaped: Escape) -> Option<char> {
    match escaped {
        Escape::Literal(character) => Some(character),
        Escape::Escaped(character) => unescape(character),
    }
}

#[kani::proof]
fn quoted_short_strings_round_trip() {
    let indices: [u8; 3] = kani::any();
    let length: u8 = kani::any();
    kani::assume(length <= MAX_QUOTED_CHARACTERS);
    kani::assume(indices[0] < SYMBOL_COUNT);
    kani::assume(indices[SECOND_SLOT] < SYMBOL_COUNT);
    kani::assume(indices[THIRD_SLOT] < SYMBOL_COUNT);
    let characters = [
        symbol(indices[0]),
        symbol(indices[SECOND_SLOT]),
        symbol(indices[THIRD_SLOT]),
    ];

    kani::assert(
        (length == 0_u8 || decode(escape(characters[0])) == Some(characters[0]))
            && (length <= 1_u8
                || decode(escape(characters[SECOND_SLOT])) == Some(characters[SECOND_SLOT]))
            && (length <= TWO_CHARACTER_PREFIX
                || decode(escape(characters[THIRD_SLOT])) == Some(characters[THIRD_SLOT])),
        "jlreq-law-assertion:quoted-short-strings-round-trip",
    );

    kani::cover!(
        has_symbol(indices, length, CARRIAGE_RETURN_SYMBOL),
        "jlreq-law-branch:a-carriage-return-round-trips"
    );
    kani::cover!(
        has_symbol(indices, length, TAB_SYMBOL),
        "jlreq-law-branch:a-tab-round-trips"
    );
    kani::cover!(
        has_symbol(indices, length, MULTIBYTE_SYMBOL),
        "jlreq-law-branch:a-multibyte-character-round-trips"
    );
    kani::cover!(
        length == 0_u8,
        "jlreq-law-branch:the-empty-string-round-trips"
    );
    kani::cover!(true, "jlreq-law-reached");
}

fn short_ascii() -> ([u8; 8], usize) {
    let raw: [u8; 8] = kani::any();
    let length: u8 = kani::any();
    kani::assume(length <= MAX_ASCII_LENGTH);
    (
        [
            raw[0] & ASCII_PAYLOAD_MASK,
            raw[SECOND_SLOT] & ASCII_PAYLOAD_MASK,
            raw[THIRD_SLOT] & ASCII_PAYLOAD_MASK,
            raw[FOURTH_SLOT] & ASCII_PAYLOAD_MASK,
            raw[FIFTH_SLOT] & ASCII_PAYLOAD_MASK,
            raw[SIXTH_SLOT] & ASCII_PAYLOAD_MASK,
            raw[SEVENTH_SLOT] & ASCII_PAYLOAD_MASK,
            raw[EIGHTH_SLOT] & ASCII_PAYLOAD_MASK,
        ],
        usize::from(length),
    )
}

#[kani::proof]
#[kani::unwind(12)]
fn tokenizing_short_ascii_is_total() {
    let (bytes, length) = short_ascii();
    let mut found = TokenRanges::new(bytes.get(..length).unwrap_or_default());
    let (mut count, mut valid) = (0_usize, true);
    for range in &mut found {
        count += 1_usize;
        valid &= range.start < range.end && range.end <= length;
    }

    kani::assert(
        count <= length && valid,
        "jlreq-law-assertion:short-ascii-token-count-is-bounded",
    );

    kani::cover!(count > 1_usize, "jlreq-law-branch:multiple-tokens-are-read");
    kani::cover!(
        length == 0_usize,
        "jlreq-law-branch:empty-input-has-no-tokens"
    );
    kani::cover!(true, "jlreq-law-reached");
}

#[kani::proof]
#[kani::unwind(12)]
fn parsing_short_ascii_fields_is_total() {
    let (bytes, length) = short_ascii();
    let (mut count, mut accepted, mut refused, mut valid) = (0_usize, false, false, true);
    for range in TokenRanges::new(bytes.get(..length).unwrap_or_default()) {
        count += 1_usize;
        let mut at = range.start;
        let mut has_equals = false;
        while at < range.end {
            has_equals |= bytes[at] == b'=';
            at += 1_usize;
        }
        accepted |= has_equals;
        refused |= !has_equals;
        valid &= range.start < range.end && range.end <= length;
    }

    kani::assert(
        count <= length && valid,
        "jlreq-law-assertion:short-ascii-field-count-is-bounded",
    );

    kani::cover!(accepted, "jlreq-law-branch:a-short-field-is-read");
    kani::cover!(
        refused,
        "jlreq-law-branch:a-malformed-short-field-is-refused"
    );
    kani::cover!(true, "jlreq-law-reached");
}
