// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Lean 4, read the way its tokenizer reads it.
//!
//! A line comment is `--` to the end of the line, and a block comment is `/-` to its matching `-/`; block comments nest and read no string literal inside them.
//! A string, an interpolated string such as `s!"…{x}…"`, a raw string such as `r#"…"#`, a character literal, and a name quoted in guillemets such as `«a -- b»` are read past, so none of them opens a comment.
//! A quote after an identifier is part of it, `h'`.
//!
//! Documentation is `/--`, which documents the declaration after it, and `/-!`, which documents the module or the section it stands in.
//!
//! The same reading tells the `lean` gate which bytes of a source are code, so that a word it refuses is found in code and never in a comment or a string.

use std::ops::Range;

use super::scan::{Cursor, Error, continues_identifier};

const COMMENT_OPEN_BYTES: usize = "/-".len();
const MAX_ESCAPE_SUFFIX_BYTES: usize = 5;

/// Where a Lean source's comments and literals lie.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Lexemes {
    /// Every documentation comment, `/-- -/` and `/-! -/`.
    pub(crate) documentation: Vec<Range<usize>>,
    /// Every comment that is not documentation.
    pub(crate) comments: Vec<Range<usize>>,
    /// Every string, raw string and character literal; of an interpolated string, the text around each braced expression and not the expression, which is code.
    pub(crate) literals: Vec<Range<usize>>,
}

/// The range of every comment in `source` that is not documentation.
///
/// # Errors
///
/// Where a block comment, a string or a quoted name opens and is never closed.
pub(super) fn refused(source: &str) -> Result<Vec<Range<usize>>, Error> {
    lexemes(source).map(|found| found.comments)
}

/// The range of every comment in `source`, documentation included.
///
/// # Errors
///
/// Where a block comment, a string or a quoted name opens and is never closed.
pub(super) fn comments(source: &str) -> Result<Vec<Range<usize>>, Error> {
    lexemes(source).map(|found| [found.documentation, found.comments].concat())
}

/// Every comment and literal in `source`, in source order within each kind.
///
/// # Errors
///
/// Where a block comment, a string or a quoted name opens and is never closed.
pub(super) fn lexemes(source: &str) -> Result<Lexemes, Error> {
    let mut cursor = Cursor::new(source);
    let mut found = Lexemes::default();
    while !cursor.done() {
        lexeme(&mut cursor, &mut found)?;
    }
    Ok(found)
}

/// Read one comment, one lexeme of code, or one character, adding the range of every comment and literal it holds to `found`.
fn lexeme(cursor: &mut Cursor<'_>, found: &mut Lexemes) -> Result<(), Error> {
    let start = cursor.at();
    if cursor.looking_at("/-") {
        let documentation = matches!(cursor.peek(COMMENT_OPEN_BYTES), Some(b'-' | b'!'));
        cursor.skip(COMMENT_OPEN_BYTES);
        cursor.nested_until("/-", "-/", start)?;
        let kind = if documentation {
            &mut found.documentation
        } else {
            &mut found.comments
        };
        kind.push(cursor.since(start));
        Ok(())
    } else if cursor.looking_at("--") {
        cursor.skip_to_line_end();
        found.comments.push(cursor.since(start));
        Ok(())
    } else {
        code(cursor, found)
    }
}

/// Read one lexeme that is not a comment, or one character.
fn code(cursor: &mut Cursor<'_>, found: &mut Lexemes) -> Result<(), Error> {
    let start = cursor.at();
    match cursor.char_at(0) {
        Some('"') => string(cursor, start, found),
        Some('\'') => {
            let width = character(cursor);
            cursor.skip(width.max(1));
            if width > 0 {
                found.literals.push(cursor.since(start));
            }
            Ok(())
        },
        Some('«') => {
            while cursor.char_at(0) != Some('»') {
                if cursor.done() {
                    return Err(Cursor::error(start, "an unterminated quoted name"));
                }
                cursor.bump();
            }
            cursor.bump();
            Ok(())
        },
        Some('r') if raw_string_opens(cursor) => {
            raw_string(cursor, start)?;
            found.literals.push(cursor.since(start));
            Ok(())
        },
        Some(character) if continues_identifier(character) => {
            while cursor.char_at(0).is_some_and(continues_identifier) {
                cursor.bump();
            }
            Ok(())
        },
        _ => {
            cursor.bump();
            Ok(())
        },
    }
}

/// Read a string literal up to and past its closing quote; after a `!`, as in `s!"…"` and `m!"…"`, a braced expression inside it is code, strings, comments and all.
///
/// Each run of the literal's own text, from a quote or a brace to the next, is added to `found` as one range, braces and quotes included.
fn string(cursor: &mut Cursor<'_>, start: usize, found: &mut Lexemes) -> Result<(), Error> {
    let interpolated = cursor.previous() == Some('!');
    let mut text = start;
    cursor.skip(1);
    loop {
        match cursor.peek(0) {
            None => return Err(Cursor::error(start, "an unterminated string")),
            Some(b'"') => {
                cursor.skip(1);
                found.literals.push(cursor.since(text));
                return Ok(());
            },
            Some(b'\\') => {
                cursor.skip(1);
                cursor.bump();
            },
            Some(b'{') if interpolated => {
                cursor.skip(1);
                found.literals.push(cursor.since(text));
                interpolation(cursor, start, found)?;
                text = cursor.at();
                cursor.skip(1);
            },
            Some(_) => cursor.bump(),
        }
    }
}

/// Read a braced expression of an interpolated string whose `{` has been read, up to the `}` that closes it, which is left unread.
fn interpolation(cursor: &mut Cursor<'_>, start: usize, found: &mut Lexemes) -> Result<(), Error> {
    let mut delimiters = vec![()];
    loop {
        match cursor.peek(0) {
            None => return Err(Cursor::error(start, "an unterminated string")),
            Some(b'{') => {
                delimiters.push(());
                cursor.skip(1);
            },
            Some(b'}') => {
                delimiters.pop();
                if delimiters.is_empty() {
                    return Ok(());
                }
                cursor.skip(1);
            },
            Some(_) => lexeme(cursor, found)?,
        }
    }
}

/// Whether the `r` at the cursor opens a raw string: it starts no longer name, and hashes, if any, then a quote come after it.
fn raw_string_opens(cursor: &Cursor<'_>) -> bool {
    if cursor.previous().is_some_and(continues_identifier) {
        return false;
    }
    cursor
        .remaining()
        .strip_prefix('r')
        .is_some_and(|rest| rest.trim_start_matches('#').starts_with('"'))
}

/// Read a raw string, `r`, some hashes and a quote, up to and past a quote followed by as many hashes.
fn raw_string(cursor: &mut Cursor<'_>, start: usize) -> Result<(), Error> {
    cursor.skip(1);
    let hashes = cursor
        .remaining()
        .bytes()
        .take_while(|&b| b == b'#')
        .count();
    cursor.skip(hashes);
    cursor.skip(1);
    let close = format!("\"{}", "#".repeat(hashes));
    while !cursor.looking_at(&close) {
        if cursor.done() {
            return Err(Cursor::error(start, "an unterminated raw string"));
        }
        cursor.bump();
    }
    cursor.skip(close.len());
    Ok(())
}

/// How many bytes the character literal opening at the cursor spans, or zero when the quote opens none.
///
/// An escape is a backslash and up to five more characters before the closing quote, which covers `'\n'`, `'\''`, `'\x41'` and `'\u03bb'`.
fn character(cursor: &Cursor<'_>) -> usize {
    if cursor.previous().is_some_and(continues_identifier) {
        return 0;
    }
    cursor.character_width(
        MAX_ESCAPE_SUFFIX_BYTES,
        |c| !matches!(c, '\'' | '\\' | '\n'),
        |byte| byte.is_ascii_alphanumeric(),
    )
}

#[cfg(test)]
mod tests {
    use std::ops::Range;

    use super::{lexemes, refused};

    /// The text of every comment reported.
    fn comments(source: &str) -> Vec<&str> {
        refused(source)
            .expect("the source lexes")
            .into_iter()
            .map(|range| source.get(range).expect("a comment"))
            .collect()
    }

    #[test]
    fn a_plain_comment_is_reported_and_documentation_is_not() {
        assert_eq!(
            comments("/-! Module. -/\n/-- Doc. -/\ndef x := 1 -- a\n/- b /- c -/ d -/\n"),
            ["-- a", "/- b /- c -/ d -/"]
        );
    }

    #[test]
    fn literals_and_quoted_names_open_no_comment() {
        let source = "def s := \"-- /- \\\" -/\"\ndef c := '\"'\ndef d := '\\''\ndef e := '\\x41'\ndef h' := h'\ndef «a -- b» := 1\ndef r := r#\"a \"-- b\"# ++ r\"/-\"\ndef i := s!\"a {f \"-- b\"} c\"\ndef j := s!\"{ {x with y := 1} }\"\ndef for := 2\n";
        assert!(comments(source).is_empty(), "{:?}", comments(source));
    }

    /// The text of each of `ranges`.
    fn texts<'source>(source: &'source str, ranges: &[Range<usize>]) -> Vec<&'source str> {
        ranges
            .iter()
            .map(|range| source.get(range.clone()).expect("a range of the source"))
            .collect()
    }

    #[test]
    fn every_literal_is_reported_and_the_code_inside_an_interpolated_string_is_not() {
        let source = "def s := \"a -- b\" ++ s!\"x {f \"y\"} z\" ++ r#\"q\"# ++ toString 'c'\n/-- Doc. -/\ndef t := «t -- u» -- note\n";
        let found = lexemes(source).expect("the source lexes");
        assert_eq!(
            texts(source, &found.literals),
            ["\"a -- b\"", "\"x {", "\"y\"", "} z\"", "r#\"q\"#", "'c'"],
            "a braced expression is code and a quoted name is a name"
        );
        assert_eq!(texts(source, &found.documentation), ["/-- Doc. -/"]);
        assert_eq!(texts(source, &found.comments), ["-- note"]);
    }

    #[test]
    fn a_comment_inside_an_interpolated_expression_is_reported() {
        let source = "def s := s!\"x {1 /- } \" -/ + 2 -- }\n} /- z -/\"\n";
        let found = lexemes(source).map_err(|error| error.what).map(|found| {
            let comments = texts(source, &found.comments);
            (texts(source, &found.literals), comments)
        });
        let literals = vec!["\"x {", "} /- z -/\""];
        assert_eq!(found, Ok((literals, vec!["/- } \" -/", "-- }"])));
    }

    #[test]
    fn a_quote_that_opens_no_character_literal_is_read_past() {
        assert_eq!(comments("def a := '\\q\ndef b := '\n"), Vec::<&str>::new());
        assert_eq!(comments("def c := '\\u12345'\n"), Vec::<&str>::new());
    }

    #[test]
    fn what_is_never_closed_is_an_error() {
        for (source, what) in [
            ("/- a", "an unterminated block comment"),
            ("def s := \"a", "an unterminated string"),
            ("def s := s!\"{a", "an unterminated string"),
            ("def «a", "an unterminated quoted name"),
            ("def r := r#\"a\"", "an unterminated raw string"),
        ] {
            assert_eq!(
                refused(source).map_err(|error| error.what),
                Err(what),
                "{source}"
            );
        }
    }
}
