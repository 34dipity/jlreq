// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! OCaml, read the way `ocamllex` reads the compiler's own lexer.
//!
//! A comment is `(*` to its matching `*)`, and comments nest.
//! Inside one, the compiler still reads string literals, quoted strings and character literals, so a `"*)"` in a comment closes nothing, and a comment holding an unterminated string does not compile; this reader follows it in both.
//! Outside comments it skips the same three literals, so `"(*"`, `{|(*|}` and `'"'` open nothing.
//! A quote after an identifier is part of the identifier, `x'`, and a quote before a name is a type variable, `'a`.
//!
//! A documentation comment is `(**` followed by anything but another star or the closing parenthesis: `(***` is a plain comment, and so is `(**)`.
//! Where one may stand is the compiler's to say, and warning 50 is how it says it, so this reader counts every other comment and none of those.

use std::ops::Range;

use super::scan::{Cursor, Error, continues_identifier};

const COMMENT_OPEN_BYTES: usize = "(*".len();
const COMMENT_CLOSE_BYTES: usize = "*)".len();
const DOCUMENTATION_OPEN_BYTES: usize = "(**".len();
const ESCAPED_CHARACTER_PREFIX_BYTES: usize = 2;
const MAX_ESCAPE_SUFFIX_BYTES: usize = 4;

/// The range of every comment in `source` that is not documentation.
///
/// # Errors
///
/// Where a comment, a string or a quoted string opens and is never closed.
pub(super) fn refused(source: &str) -> Result<Vec<Range<usize>>, Error> {
    let mut cursor = Cursor::new(source);
    let mut found = Vec::new();
    while !cursor.done() {
        let start = cursor.at();
        if cursor.looking_at("(*") {
            let documentation = cursor.peek(COMMENT_OPEN_BYTES) == Some(b'*')
                && !matches!(cursor.peek(DOCUMENTATION_OPEN_BYTES), Some(b'*' | b')'));
            cursor.skip(COMMENT_OPEN_BYTES);
            comment(&mut cursor, start)?;
            if !documentation {
                found.push(cursor.since(start));
            }
        } else if !literal(&mut cursor, true)? {
            cursor.bump();
        }
    }
    Ok(found)
}

/// Read the rest of a comment whose `(*` has been read, nested comments and the literals inside it included.
fn comment(cursor: &mut Cursor<'_>, start: usize) -> Result<(), Error> {
    let mut depth = 1_usize;
    while depth > 0 {
        if cursor.done() {
            return Err(Cursor::error(start, "an unterminated comment"));
        }
        if cursor.looking_at("(*") {
            depth = depth.saturating_add(1);
            cursor.skip(COMMENT_OPEN_BYTES);
        } else if cursor.looking_at("*)") {
            depth = depth.saturating_sub(1);
            cursor.skip(COMMENT_CLOSE_BYTES);
        } else if !literal(cursor, false)? {
            cursor.bump();
        }
    }
    Ok(())
}

/// Read a string, quoted string or character literal starting at the cursor, and say whether there was one.
///
/// A quote after an identifier is part of it outside comments; inside one, as in the compiler's reading, a quote only opens what reads as a whole character literal.
fn literal(cursor: &mut Cursor<'_>, code: bool) -> Result<bool, Error> {
    let start = cursor.at();
    match cursor.peek(0) {
        Some(b'"') => {
            cursor.skip(1);
            cursor.escaped_until(b'"', start, "an unterminated string")?;
            Ok(true)
        },
        Some(b'{') => quoted(cursor, start),
        Some(b'\'') if !(code && cursor.previous().is_some_and(continues_identifier)) => {
            let width = character(cursor);
            cursor.skip(width);
            Ok(width > 0)
        },
        _ => Ok(false),
    }
}

/// Read a quoted string, `{|…|}` or `{id|…|id}` with a lowercase `id`, if one opens at the cursor.
fn quoted(cursor: &mut Cursor<'_>, start: usize) -> Result<bool, Error> {
    let mut width = 1_usize;
    while cursor
        .peek(width)
        .is_some_and(|byte| byte.is_ascii_lowercase() || byte == b'_')
    {
        width = width.saturating_add(1);
    }
    if cursor.peek(width) != Some(b'|') {
        return Ok(false);
    }
    let close = format!(
        "|{}}}",
        (1..width)
            .filter_map(|offset| cursor.peek(offset).map(char::from))
            .collect::<String>()
    );
    cursor.skip(width.saturating_add(1));
    while !cursor.looking_at(&close) {
        if cursor.done() {
            return Err(Cursor::error(start, "an unterminated quoted string"));
        }
        cursor.bump();
    }
    cursor.skip(close.len());
    Ok(true)
}

/// How many bytes the character literal opening at the cursor spans, or zero when the quote opens none.
///
/// An escape is a backslash and up to four more characters before the closing quote, which covers `'\n'`, `'\''`, `'\123'`, `'\xff'` and `'\o377'`.
fn character(cursor: &Cursor<'_>) -> usize {
    if cursor.peek(1) == Some(b'\\') {
        let escaped = cursor
            .char_at(ESCAPED_CHARACTER_PREFIX_BYTES)
            .map_or(1, char::len_utf8);
        let mut width = ESCAPED_CHARACTER_PREFIX_BYTES.saturating_add(escaped);
        for _ in 0..MAX_ESCAPE_SUFFIX_BYTES {
            match cursor.peek(width) {
                Some(b'\'') => return width.saturating_add(1),
                Some(byte) if byte.is_ascii_alphanumeric() => width = width.saturating_add(1),
                _ => return 0,
            }
        }
        return 0;
    }
    match cursor.char_at(1) {
        Some(character) if character != '\\' && character != '\n' => {
            let width = 1_usize.saturating_add(character.len_utf8());
            if cursor.peek(width) == Some(b'\'') {
                width.saturating_add(1)
            } else {
                0
            }
        },
        _ => 0,
    }
}

#[cfg(test)]
mod tests {
    use super::refused;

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
            comments("(** Doc. *)\nlet x = 1 (* a *)\n(** {1 Heading} *)\n"),
            ["(* a *)"]
        );
    }

    #[test]
    fn three_stars_and_the_empty_comment_are_not_documentation() {
        assert_eq!(
            comments("(*** a *)\n(**)\n(* *)\n"),
            ["(*** a *)", "(**)", "(* *)"]
        );
    }

    #[test]
    fn comments_nest_and_a_string_inside_one_closes_nothing() {
        assert_eq!(
            comments("(* a (* b *) c *)\n(* \"*)\" d *)\n(* '\"' e *)\n"),
            ["(* a (* b *) c *)", "(* \"*)\" d *)", "(* '\"' e *)"]
        );
    }

    #[test]
    fn literals_outside_comments_open_nothing() {
        let source = "let a = \"(* \\\" *)\"\nlet b = {|(*|}\nlet c = {id|(* |} *)|id}\nlet d = '\"'\nlet e = '\\''\nlet f = '\\123'\nlet g x' = x'\ntype 'a t = 'a list\nlet h = {x with y = 1}\n";
        assert!(comments(source).is_empty(), "{:?}", comments(source));
    }

    #[test]
    fn an_apostrophe_in_a_comment_is_prose() {
        assert_eq!(comments("(* don't *)\n"), ["(* don't *)"]);
    }

    #[test]
    fn what_is_never_closed_is_an_error_where_it_opened() {
        let open_comment = refused("let x = 1\n(* a").expect_err("an open comment");
        assert_eq!(open_comment.at, 10);
        assert_eq!(open_comment.what, "an unterminated comment");
        let open_string = refused("(* \" *)").expect_err("an open string in a comment");
        assert_eq!(open_string.at, 3);
        refused("let s = {|a").unwrap_err();
        refused("let s = \"a").unwrap_err();
    }

    #[test]
    fn a_quote_that_starts_no_literal_is_read_past() {
        assert!(comments("let c = '\\q\nlet d = '\n").is_empty());
        assert!(comments("let e = '\\xffff'\n").is_empty());
    }
}
