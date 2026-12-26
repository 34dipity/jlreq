// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Rust, read by rustc's own rules rather than by a lexer of this gate's.
//!
//! [`token_ranges`] gives the byte range of every token `proc-macro2` reads from a file, and a doc comment is read as the attribute it means, whose tokens cover the whole comment.
//! What no token covers is whitespace, a leading byte order mark, or a comment that is not documentation, so every line holding an uncovered byte that is not whitespace holds such a comment.
//! A comment marker inside a string, a raw string or a character literal is inside a token, and a `//` inside a doc comment is inside that comment's tokens, so neither is ever mistaken for a comment: the line between code and comment is where rustc draws it, because rustc's rules are what drew it.
//!
//! `proc-macro2` keeps the text of every file it has lexed on a thread for as long as the thread lives, and counts positions in 32 bits across all of them.
//! A file's spans are dropped as soon as its ranges are read, so a gate reading the whole tree holds one file at a time and never wraps.

use std::ops::Range;

use super::scan::{Cursor, Error};
use crate::syntax::token_ranges;

/// The byte order mark rustc reads past, which no token covers.
const BYTE_ORDER_MARK: char = '\u{feff}';

/// The range of every token of `source`, among them the tokens that each doc comment stands for.
fn tokens(source: &str) -> Result<Vec<Range<usize>>, Error> {
    let lexed = token_ranges(source).map_err(|error| error.span().byte_range().start);
    proc_macro2::extra::invalidate_current_thread_spans();
    lexed.map_err(|at| {
        Cursor::error(
            at,
            "text rustc does not lex, such as an unterminated literal or block comment",
        )
    })
}

/// The range between each pair of code tokens in `source`, which holds comments and whitespace.
///
/// # Errors
///
/// Where `source` stops lexing as Rust.
pub(super) fn comments(source: &str) -> Result<Vec<Range<usize>>, Error> {
    let mut found = Vec::new();
    let (mut code, mut read) = (0, 0);
    for token in tokens(source)? {
        if token.start < read {
            continue;
        }
        read = token.end;
        let text = source.get(token.clone()).unwrap_or_default();
        if !text.starts_with("//") && !text.starts_with("/*") {
            found.push(code..token.start);
            code = token.end;
        }
    }
    found.push(code..source.len());
    Ok(found)
}

/// The range of every line of `source` holding a comment that is not documentation, without its line feed.
///
/// # Errors
///
/// Where `source` stops lexing as Rust: an unterminated string or block comment, or a character rustc does not accept.
pub(super) fn refused(source: &str) -> Result<Vec<Range<usize>>, Error> {
    let mut covered = vec![false; source.len()];
    for range in tokens(source)? {
        if let Some(bytes) = covered.get_mut(range) {
            bytes.fill(true);
        }
    }
    if source.starts_with(BYTE_ORDER_MARK)
        && let Some(bytes) = covered.get_mut(..BYTE_ORDER_MARK.len_utf8())
    {
        bytes.fill(true);
    }
    let mut lines = Vec::new();
    let mut start = 0_usize;
    for line in source.split_inclusive('\n') {
        let text = line.strip_suffix('\n').unwrap_or(line);
        let end = start
            .checked_add(text.len())
            .ok_or_else(|| Cursor::error(start, "line range overflow"))?;
        let line_tokens = covered
            .get(start..end)
            .ok_or_else(|| Cursor::error(start, "line outside source"))?;
        let uncovered = text.char_indices().any(|(offset, character)| {
            !character.is_whitespace() && !line_tokens.get(offset).copied().unwrap_or(true)
        });
        if uncovered {
            lines.push(start..end);
        }
        start = start
            .checked_add(line.len())
            .ok_or_else(|| Cursor::error(start, "line offset overflow"))?;
    }
    Ok(lines)
}

#[cfg(test)]
mod tests {
    use super::refused;

    /// The text of every line reported.
    fn lines(source: &str) -> Vec<&str> {
        refused(source)
            .expect("the source lexes")
            .into_iter()
            .map(|range| source.get(range).expect("a line"))
            .collect()
    }

    #[test]
    fn a_comment_that_is_not_documentation_is_reported_by_its_line() {
        assert_eq!(
            lines("fn f() {} // a\n/* b\n\n c */\nfn g() {}\n"),
            ["fn f() {} // a", "/* b", " c */"]
        );
    }

    #[test]
    fn documentation_and_literals_are_tokens() {
        let source = "//! Crate.\n/// Item, see http://example.com // not a comment.\n/** Block. */\nconst S: &str = \"// no\";\nconst C: char = '\"';\nconst R: &str = r#\"/* no \"# ;\n";
        assert!(lines(source).is_empty(), "{:?}", lines(source));
    }

    #[test]
    fn four_slashes_and_three_stars_are_not_documentation() {
        assert_eq!(
            lines("//// a\n/*** b */\n/**/\nfn f() {}\n"),
            ["//// a", "/*** b */", "/**/"]
        );
    }

    #[test]
    fn a_byte_order_mark_is_not_a_comment() {
        assert_eq!(lines("\u{feff}fn f() {}\n"), Vec::<&str>::new());
    }

    #[test]
    fn what_does_not_lex_is_an_error_at_the_place_it_stops() {
        let error = refused("fn f() {}\nconst S: &str = \"open;\n").expect_err("an open string");
        assert!(error.at >= 10, "{error:?}");
        refused("/* open").unwrap_err();
        assert_eq!(lines("fn f() {}\n"), Vec::<&str>::new());
    }
}
