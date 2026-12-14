// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Preserve the caller's source and native AST, then print and reparse that AST.

#![no_main]

mod entry;

use quote::ToTokens as _;
use xtask::lints::Source;

const PATH: &str = "fuzz/source.rs";

fn check_style_helpers(style_helpers: [String; 2], printed_text: &str) {
    for (expanded, printed) in style_helpers
        .into_iter()
        .zip(xtask::expand_style_answer_helpers(printed_text))
    {
        let expanded_parse = xtask::syntax::parse_file(&expanded);
        let printed = xtask::syntax::parse_file(&printed);
        assert!(
            expanded_parse.is_ok(),
            "Style helper expansion made valid Rust unparsable: {expanded_parse:?}\n{expanded}"
        );
        assert!(
            printed.is_ok(),
            "printed Style helper expansion is unparsable: {printed:?}"
        );
        let (Ok(expanded_parse), Ok(printed)) = (expanded_parse, printed) else {
            return;
        };
        assert_eq!(
            expanded_parse, printed,
            "printing changed the source-bound Style helper projection"
        );
    }
}

fn exercise(data: &[u8]) {
    let Ok(raw_source) = std::str::from_utf8(data) else {
        return;
    };
    let marked = xtask::syntax::shebang_with_byte_order_mark(raw_source);
    'source: for text in std::iter::once(raw_source).chain(marked.as_deref()) {
        let native = xtask::syntax::parse_file(text);
        let parsed = Source::parse(PATH, text.to_owned());
        let translated = xtask::native_sum::translation::translate(text);
        let denominator = xtask::native_sum::translation::translate_denominator(text);
        let comparison = xtask::native_sum::comparison::translate(text);
        let step = xtask::native_sum::step::translate(text);
        let style_helpers = xtask::expand_style_answer_helpers(text);
        assert_eq!(
            parsed.is_ok(),
            native.is_ok(),
            "the source wrapper changed acceptance"
        );
        let (Ok(source), Ok(native)) = (parsed, native) else {
            continue 'source;
        };
        assert_eq!(source.path, PATH, "the source wrapper changed the path");
        assert_eq!(source.text, text, "the source wrapper changed source bytes");
        assert_eq!(
            source.syntax, native,
            "the source wrapper changed the native AST"
        );
        let tokens = source.syntax.to_token_stream().to_string();
        let rendered = source
            .syntax
            .shebang
            .as_ref()
            .map_or_else(|| tokens.clone(), |shebang| format!("{shebang}\n{tokens}"));
        let round_trip = Source::parse(PATH, rendered);
        assert!(round_trip.is_ok(), "a printed native AST was refused");
        let Ok(round_trip) = round_trip else {
            continue 'source;
        };
        assert_eq!(
            source.syntax, round_trip.syntax,
            "printing changed the native AST"
        );
        assert_eq!(
            translated,
            xtask::native_sum::translation::translate(&round_trip.text),
            "printing changed the typed capacity sum translation"
        );
        assert_eq!(
            denominator,
            xtask::native_sum::translation::translate_denominator(&round_trip.text),
            "printing changed the typed initial denominator translation"
        );
        assert_eq!(
            comparison,
            xtask::native_sum::comparison::translate(&round_trip.text),
            "printing changed the typed ceiling comparison translation"
        );
        assert_eq!(
            step,
            xtask::native_sum::step::translate(&round_trip.text),
            "printing changed the typed allocator transition translation"
        );
        check_style_helpers(style_helpers, &round_trip.text);
        let ranges = xtask::syntax::token_ranges(&tokens);
        assert!(ranges.is_ok(), "native AST tokens did not lex");
        let Ok(ranges) = ranges else {
            continue 'source;
        };
        assert!(
            ranges
                .iter()
                .all(|range| tokens.get(range.clone()).is_some()),
            "a token range is outside UTF-8 boundaries"
        );
    }
}
