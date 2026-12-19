// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Rust source, read the way rustc reads it.
//!
//! A lint over Rust needs two things a scan over lines cannot give it.
//! One is the syntax tree, which [`parse_file`] builds with `syn` and a lint walks with `syn::visit`.
//! The other is which bytes are code.
//! `proc-macro2` lexes by rustc's own rules, so a `//` inside a string literal or a `*/` inside a raw string ends nothing, and [`token_ranges`] gives every token it reads the byte range it was read from.
//! A byte no token covers is whitespace or a comment that is not documentation: a doc comment is lexed as the `#[doc = "..."]` attribute it means, and the tokens of that attribute cover the whole comment and nothing outside it.
//!
//! A lint reads a source file only through [`parse_file`] and [`token_ranges`], so how `xtask` reads Rust for a lint is decided here once.
//! `kani` and `lints` are the two modules that lint the tree, and each names `syn` only for what is inside it: its node types, the `syn::visit` walk over it, and the arguments of a macro or an attribute, which the tree holds as tokens.
//! `lean` names `syn` on the same terms, for the functions a Rust source declares and for the file a vector test reads with `include_str!`.
//! `smt` reads the supported production cost expressions and their signatures and constants to construct its solver input.
//! `lints` also names `proc-macro2`, for those tokens as it walks them one at a time and for the span a finding is reported at.
//! `comments` lints what [`token_ranges`] leaves uncovered, and names `proc-macro2` in one call, to drop the spans of a file it has finished reading.
use std::ops::Range;
use std::str::FromStr as _;

use proc_macro2::{LexError, TokenStream, TokenTree};

/// Parse `source` as the whole of one Rust file: its inner attributes and its items.
///
/// A leading byte order mark and a leading shebang line are set aside first, as rustc sets them aside, and the spans in the tree count bytes from the first byte after them.
///
/// # Errors
///
/// The error `syn` reports when `source` does not lex, or is not a Rust file.
pub fn parse_file(source: &str) -> syn::Result<syn::File> {
    syn::parse_file(source)
}

fn ungrouped(mut expr: &syn::Expr) -> &syn::Expr {
    while let syn::Expr::Paren(group) = expr {
        expr = &group.expr;
    }
    expr
}

pub(crate) fn same_binding(left: &syn::Expr, right: &syn::Expr) -> bool {
    let left = ungrouped(left);
    matches!(left, syn::Expr::Path(_)) && left == ungrouped(right)
}

pub(crate) fn constant(expr: &syn::Expr, value: bool) -> bool {
    if let syn::Expr::Lit(syn::ExprLit {
        lit: syn::Lit::Bool(literal),
        ..
    }) = expr
    {
        return literal.value == value;
    }
    if let syn::Expr::Paren(paren) = expr {
        return constant(&paren.expr, value);
    }
    if let syn::Expr::Unary(unary) = expr {
        return matches!(unary.op, syn::UnOp::Not(_)) && constant(&unary.expr, !value);
    }
    let syn::Expr::Binary(binary) = expr else {
        return false;
    };
    match (&binary.op, value) {
        (syn::BinOp::And(_), true) | (syn::BinOp::Or(_), false) => {
            constant(&binary.left, value) && constant(&binary.right, value)
        },
        (syn::BinOp::And(_), false) | (syn::BinOp::Or(_), true) => {
            constant(&binary.left, value) || constant(&binary.right, value)
        },
        _ => false,
    }
}

/// Add a UTF-8 byte order mark to a shebang source.
///
/// Return `None` for other sources, including crate attributes and sources that already start with a mark.
#[must_use]
pub fn shebang_with_byte_order_mark(source: &str) -> Option<String> {
    let after = source.strip_prefix("#!")?;
    if after.trim_start().starts_with('[') {
        None
    } else {
        Some(format!("\u{feff}{source}"))
    }
}

/// The byte range in `source` of every token rustc would read from it, in source order.
///
/// A delimited group contributes its opening delimiter, then the tokens inside it, then its closing delimiter, each delimiter one byte wide.
/// A doc comment contributes one range for each token of the attribute it is lexed as, all of them inside the comment: the attribute's brackets are its first and last byte and every other token is the whole comment, so a range can repeat.
/// A leading byte order mark is read past and covered by no range; unlike [`parse_file`], every range counts from the first byte of `source` itself.
///
/// # Errors
///
/// The error `proc-macro2` reports when `source` does not lex: an unterminated string or block comment, say, or a character rustc does not accept.
pub fn token_ranges(source: &str) -> Result<Vec<Range<usize>>, LexError> {
    let mut ranges = Vec::new();
    collect(TokenStream::from_str(source)?, &mut ranges);
    Ok(ranges)
}

/// Append the ranges of every token in `tokens`, descending into each group.
fn collect(tokens: TokenStream, ranges: &mut Vec<Range<usize>>) {
    for token in tokens {
        match token {
            TokenTree::Group(group) => {
                ranges.push(group.span_open().byte_range());
                collect(group.stream(), ranges);
                ranges.push(group.span_close().byte_range());
            },
            TokenTree::Ident(ident) => ranges.push(ident.span().byte_range()),
            TokenTree::Punct(punct) => ranges.push(punct.span().byte_range()),
            TokenTree::Literal(literal) => ranges.push(literal.span().byte_range()),
        }
    }
}

/// Preserve code, byte offsets, and line endings while blanking comments and quoted literals.
/// A documentation comment covers the spans of the attribute tokens it expands into.
///
/// # Errors
///
/// Return the byte position of a lexical error or an invalid span.
pub(crate) fn code_skeleton(source: &str) -> std::io::Result<String> {
    let lexed = token_ranges(source).map_err(|error| {
        let start = error.span().byte_range().start;
        std::io::Error::other(format!("invalid Rust token at byte {start}"))
    });
    proc_macro2::extra::invalidate_current_thread_spans();
    let mut bytes: Vec<u8> = source
        .bytes()
        .map(|byte| {
            if matches!(byte, b'\r' | b'\n') {
                byte
            } else {
                b' '
            }
        })
        .collect();
    let mut covered = 0;
    for range in lexed? {
        if range.start < covered {
            continue;
        }
        let token = source
            .get(range.clone())
            .ok_or_else(|| std::io::Error::other("invalid Rust token range"))?;
        covered = range.end;
        if token.starts_with("//")
            || token.starts_with("/*")
            || token.contains('"')
            || (token.len() > 1 && token.contains('\''))
        {
            continue;
        }
        let slot = bytes
            .get_mut(range)
            .ok_or_else(|| std::io::Error::other("invalid output token range"))?;
        slot.copy_from_slice(token.as_bytes());
    }
    String::from_utf8(bytes).map_err(std::io::Error::other)
}

#[cfg(test)]
pub(crate) fn fixture_code(source: &str) -> String {
    code_skeleton(source).expect("the fixture lexes")
}

#[cfg(test)]
mod tests {
    use super::{parse_file, shebang_with_byte_order_mark, token_ranges};

    /// The text each range covers, so an assertion reads as source rather than as numbers.
    fn covered(source: &str) -> Vec<&str> {
        token_ranges(source)
            .expect("the source lexes")
            .into_iter()
            .map(|range| {
                source
                    .get(range)
                    .expect("a range falls on character boundaries")
            })
            .collect()
    }

    #[test]
    fn a_delimiter_is_one_byte_and_a_group_holds_its_tokens_between_its_delimiters() {
        assert_eq!(
            covered("f(a, [b]);"),
            ["f", "(", "a", ",", "[", "b", "]", ")", ";"]
        );
    }

    #[test]
    fn a_comment_is_covered_by_no_token_and_a_doc_comment_by_the_tokens_of_its_attribute() {
        assert_eq!(covered("a /* b */ c // d\ne"), ["a", "c", "e"]);
        let ranges = token_ranges("/// d\nx").expect("the source lexes");
        let (last, doc) = ranges.split_last().expect("a token");
        assert_eq!(*last, 6..7);
        assert!(doc.iter().all(|range| range.end <= 5), "{doc:?}");
        assert!(doc.contains(&(0..5)), "{doc:?}");
        assert!(doc.contains(&(0..1)) && doc.contains(&(4..5)), "{doc:?}");
    }

    #[test]
    fn a_comment_marker_inside_a_literal_is_part_of_the_literal() {
        assert_eq!(
            covered(r##"let s = "// no"; let r = r#"*/"#;"##),
            [
                "let",
                "s",
                "=",
                "\"// no\"",
                ";",
                "let",
                "r",
                "=",
                "r#\"*/\"#",
                ";"
            ]
        );
    }

    #[test]
    fn a_byte_order_mark_is_read_past_and_ranges_still_count_from_the_start() {
        let source = "\u{feff}fn f() {}";
        let ranges = token_ranges(source).expect("the source lexes");
        assert_eq!(ranges.first(), Some(&(3..5)));
    }

    #[test]
    fn a_shebang_variant_keeps_actual_bom_bytes_and_the_native_ast() {
        let source = "#!/usr/bin/env rustx\n//! Crate.\npub fn from_shebang() {}\n";
        let marked = shebang_with_byte_order_mark(source).expect("a shebang gets a BOM variant");
        assert_eq!(marked.strip_prefix('\u{feff}'), Some(source));
        let original = parse_file(source).expect("the original source parses");
        let variant = parse_file(&marked).expect("the BOM source parses");
        assert_eq!(variant.shebang.as_deref(), Some("#!/usr/bin/env rustx"));
        assert_eq!(variant, original);
    }

    #[test]
    fn a_shebang_variant_preserves_refusal_and_does_not_rewrite_other_sources() {
        let malformed = "#!/usr/bin/env rustx\nfn (";
        let marked = shebang_with_byte_order_mark(malformed).expect("a shebang gets a BOM variant");
        parse_file(malformed).expect_err("malformed source is refused");
        parse_file(&marked).expect_err("BOM does not conceal malformed source");
        for source in [
            "fn f() {}",
            "#![allow(dead_code)]",
            "#! [allow(dead_code)]",
            "#!\n[allow(dead_code)]",
            "\u{feff}#!/usr/bin/env rustx\n",
        ] {
            assert_eq!(shebang_with_byte_order_mark(source), None);
        }
    }

    #[test]
    fn what_does_not_lex_is_an_error() {
        token_ranges("\"unterminated").unwrap_err();
        token_ranges("/* unterminated").unwrap_err();
        parse_file("fn (").unwrap_err();
    }

    #[test]
    fn a_file_parses_into_its_items() {
        let file =
            parse_file("//! Crate.\n\nuse std::io;\n\nfn f() -> io::Result<()> { Ok(()) }\n")
                .expect("the source parses");
        assert_eq!(file.attrs.len(), 1, "the inner doc comment is an attribute");
        assert_eq!(file.items.len(), 2);
    }
}
