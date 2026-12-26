// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Haskell, read the way GHC's lexer reads it.
//!
//! A line comment is a run of two or more dashes that is a lexeme of its own: `-->` and `|--` are operators, so neither opens one.
//! A block comment is `{-` to its matching `-}`, and block comments nest; unlike OCaml's, they do not read string literals, so a `"-}"` inside one closes it.
//! `{-# … #-}` is a pragma and `{-@ … @-}` a Liquid Haskell annotation, which are code to the compiler and to the verifier, and neither is a comment here.
//! A string, a multiline string and a character literal are read past; a quote after an identifier is part of it, `foldl'`, and a quote that opens no whole character literal is Template Haskell's or a promoted constructor's.
//!
//! Documentation is what Haddock reads: `-- |` and `-- ^`, with every whole-line comment on the lines right after them, and `{- |` and `{- ^` blocks.
//! A `-- *` heading is documentation inside the module's export list, where Haddock reads it as a section, and a comment anywhere else.
//! Where documentation may stand is the compiler's to say under `-haddock`, so this reader counts every other comment and none of those.

use std::ops::Range;

use super::scan::{Cursor, Error, continues_identifier};

const BLOCK_COMMENT_OPEN_BYTES: usize = "{-".len();
const LINE_COMMENT_OPEN_BYTES: usize = "--".len();
const MULTILINE_STRING_DELIMITER_BYTES: usize = 3;
const MAX_ESCAPE_SUFFIX_BYTES: usize = 8;

/// The range of every comment in `source` that is not documentation.
///
/// # Errors
///
/// Where a block comment, a pragma, an annotation or a string opens and is never closed.
pub(super) fn refused(source: &str) -> Result<Vec<Range<usize>>, Error> {
    let Lexer {
        lines, mut found, ..
    } = Lexer::read(source)?;
    found.extend(undocumented(source, &lines));
    found.sort_by_key(|range| range.start);
    Ok(found)
}

/// The range of every comment in `source`, documentation included.
///
/// # Errors
///
/// Where a block comment, a pragma, an annotation or a string opens and is never closed.
pub(super) fn comments(source: &str) -> Result<Vec<Range<usize>>, Error> {
    let lexer = Lexer::read(source)?;
    let lines = lexer.lines.into_iter().map(|line| line.range);
    let blocks = lexer.documentation.into_iter().chain(lexer.found);
    Ok(lines.chain(blocks).collect())
}

/// Where the lexer is relative to the module header's export list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Exports {
    /// Before the `module` keyword.
    Before,
    /// After `module` and its name, before the list opens.
    Named,
    /// Inside the list, this many parentheses deep.
    Inside(usize),
    /// Past the list, or past a header that had none.
    After,
}

/// What a line comment is to Haddock.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Line {
    /// `-- |` or `-- ^`, which opens documentation.
    Opens,
    /// `-- *`, a section heading, and whether it stands inside the export list.
    Heading(bool),
    /// Any other line comment.
    Plain,
}

/// One line comment: where it is, what it is, and whether it is all its line holds.
#[derive(Debug, Clone)]
struct LineComment {
    /// Its range, to the end of its line.
    range: Range<usize>,
    /// What Haddock makes of it.
    kind: Line,
    /// Whether only blanks come before it on its line.
    whole_line: bool,
}

/// The lexer's state.
#[derive(Debug)]
struct Lexer<'source> {
    /// The position in the source.
    cursor: Cursor<'source>,
    /// Where the export list is.
    exports: Exports,
    /// Every line comment, sorted later.
    lines: Vec<LineComment>,
    /// Every block comment that is not documentation.
    found: Vec<Range<usize>>,
    /// Every block comment that Haddock reads.
    documentation: Vec<Range<usize>>,
}

impl<'source> Lexer<'source> {
    /// Read the whole of `source`.
    fn read(source: &'source str) -> Result<Self, Error> {
        let mut lexer = Self {
            cursor: Cursor::new(source),
            exports: Exports::Before,
            lines: Vec::new(),
            found: Vec::new(),
            documentation: Vec::new(),
        };
        while !lexer.cursor.done() {
            lexer.step()?;
        }
        Ok(lexer)
    }

    /// Read one lexeme, or one character of anything that is not a comment, a literal or a name.
    fn step(&mut self) -> Result<(), Error> {
        let start = self.cursor.at();
        if self.cursor.looking_at("{-") {
            let code = matches!(
                self.cursor.peek(BLOCK_COMMENT_OPEN_BYTES),
                Some(b'#' | b'@')
            );
            let documentation = documentation_block(&self.cursor);
            self.cursor.skip(BLOCK_COMMENT_OPEN_BYTES);
            self.cursor.nested_until("{-", "-}", start)?;
            let block = self.cursor.since(start);
            if documentation {
                self.documentation.push(block);
            } else if !code {
                self.found.push(block);
            }
            return Ok(());
        }
        if let Some(dashes) = line_comment(&self.cursor) {
            let whole_line = self.cursor.blank_before();
            let kind = self.kind(dashes);
            self.cursor.skip_to_line_end();
            self.lines.push(LineComment {
                range: self.cursor.since(start),
                kind,
                whole_line,
            });
            return Ok(());
        }
        match self.cursor.char_at(0) {
            Some('"') => string(&mut self.cursor, start),
            Some('\'') => {
                let width = character(&self.cursor);
                self.cursor.skip(width.max(1));
                Ok(())
            },
            Some('(') => {
                self.exports = match self.exports {
                    Exports::Named => Exports::Inside(1),
                    Exports::Inside(depth) => Exports::Inside(
                        depth
                            .checked_add(1)
                            .ok_or_else(|| Cursor::error(start, "invalid export list depth"))?,
                    ),
                    other @ (Exports::Before | Exports::After) => other,
                };
                self.cursor.skip(1);
                Ok(())
            },
            Some(')') => {
                self.exports = match self.exports {
                    Exports::Inside(1) => Exports::After,
                    Exports::Inside(depth) => Exports::Inside(
                        depth
                            .checked_sub(1)
                            .ok_or_else(|| Cursor::error(start, "invalid export list depth"))?,
                    ),
                    other @ (Exports::Before | Exports::Named | Exports::After) => other,
                };
                self.cursor.skip(1);
                Ok(())
            },
            Some(character) if character.is_alphanumeric() || character == '_' => {
                self.name(start);
                Ok(())
            },
            _ => {
                self.cursor.bump();
                Ok(())
            },
        }
    }

    /// Read a name or a number whole, and follow the module header through `module` and `where`.
    fn name(&mut self, start: usize) {
        let first_column = self.cursor.line_start();
        while self.cursor.char_at(0).is_some_and(continues_identifier) {
            self.cursor.bump();
        }
        self.exports = match (self.exports, self.cursor.text_since(start)) {
            (Exports::Before, "module") if first_column => Exports::Named,
            (Exports::Named, "where") => Exports::After,
            (other, _) => other,
        };
    }

    /// What the line comment at the cursor, opening with `dashes` dashes, is to Haddock.
    fn kind(&self, dashes: usize) -> Line {
        if dashes != LINE_COMMENT_OPEN_BYTES {
            return Line::Plain;
        }
        let Some(after) = self.cursor.remaining().strip_prefix("--") else {
            return Line::Plain;
        };
        let marker = after.trim_start_matches([' ', '\t']);
        if marker.len() == after.len() {
            return Line::Plain;
        }
        match marker.as_bytes().first().copied() {
            Some(b'|' | b'^') => Line::Opens,
            Some(b'*') => Line::Heading(matches!(self.exports, Exports::Inside(_))),
            _ => Line::Plain,
        }
    }
}

/// Whether `character` is one of the symbols an operator is made of.
fn symbol(character: char) -> bool {
    "!#$%&*+./<=>?@\\^|-~:".contains(character)
}

/// How many dashes the line comment opening at the cursor starts with, if one opens there.
fn line_comment(cursor: &Cursor<'_>) -> Option<usize> {
    if !cursor.looking_at("--") || cursor.previous().is_some_and(symbol) {
        return None;
    }
    let dashes = cursor
        .remaining()
        .bytes()
        .take_while(|&b| b == b'-')
        .count();
    (!cursor.char_at(dashes).is_some_and(symbol)).then_some(dashes)
}

/// Whether the block comment opening at the cursor is Haddock's: `{-` then blanks, if any, then `|` or `^`.
fn documentation_block(cursor: &Cursor<'_>) -> bool {
    cursor
        .remaining()
        .strip_prefix("{-")
        .is_some_and(|tail| tail.trim_start_matches([' ', '\t']).starts_with(['|', '^']))
}

/// Read a string literal, or a multiline one between tripled quotes, up to and past its close.
fn string(cursor: &mut Cursor<'_>, start: usize) -> Result<(), Error> {
    if cursor.looking_at("\"\"\"") {
        cursor.skip(MULTILINE_STRING_DELIMITER_BYTES);
        while !cursor.looking_at("\"\"\"") {
            if cursor.done() {
                return Err(Cursor::error(start, "an unterminated multiline string"));
            }
            if cursor.peek(0) == Some(b'\\') {
                cursor.skip(1);
            }
            cursor.bump();
        }
        cursor.skip(MULTILINE_STRING_DELIMITER_BYTES);
        return Ok(());
    }
    cursor.skip(1);
    loop {
        match cursor.peek(0) {
            None | Some(b'\n') => return Err(Cursor::error(start, "an unterminated string")),
            Some(b'"') => {
                cursor.skip(1);
                return Ok(());
            },
            Some(b'\\') => {
                cursor.skip(1);
                if cursor
                    .peek(0)
                    .is_some_and(|byte| byte.is_ascii_whitespace())
                {
                    while cursor
                        .peek(0)
                        .is_some_and(|byte| byte.is_ascii_whitespace())
                    {
                        cursor.skip(1);
                    }
                    if cursor.peek(0) == Some(b'\\') {
                        cursor.skip(1);
                    }
                } else {
                    cursor.bump();
                }
            },
            Some(_) => cursor.bump(),
        }
    }
}

/// How many bytes the character literal opening at the cursor spans, or zero when the quote opens none.
///
/// An escape is a backslash and up to eight more characters before the closing quote, which covers `'\n'`, `'\''`, `'\1114111'`, `'\x10FFFF'`, `'\SOH'` and `'\^['`.
fn character(cursor: &Cursor<'_>) -> usize {
    if cursor.previous().is_some_and(continues_identifier) {
        return 0;
    }
    cursor.character_width(
        MAX_ESCAPE_SUFFIX_BYTES,
        |c| !matches!(c, '\'' | '\\' | '\n'),
        |byte| byte.is_ascii_alphanumeric() || matches!(byte, '@' | '[' | '\\' | ']' | '^' | '_'),
    )
}

/// Every line comment that is not documentation, where documentation continues over the whole-line comments on the lines right after a `-- |` or a `-- ^`.
fn undocumented(source: &str, lines: &[LineComment]) -> Vec<Range<usize>> {
    let line_of = |at: usize| {
        source.get(..at).map_or(0, |before| {
            before.bytes().filter(|byte| *byte == b'\n').count()
        })
    };
    let mut found = Vec::new();
    let mut continues_on: Option<usize> = None;
    for comment in lines {
        let line = line_of(comment.range.start);
        let continued = comment.whole_line && continues_on == Some(line);
        match comment.kind {
            Line::Opens => continues_on = line.checked_add(1),
            Line::Plain if continued => continues_on = line.checked_add(1),
            Line::Heading(true) => continues_on = None,
            Line::Heading(false) | Line::Plain => {
                continues_on = None;
                found.push(comment.range.clone());
            },
        }
    }
    found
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
    fn a_plain_comment_is_reported_and_haddock_is_not() {
        let source = "-- | Doc.\n-- More doc.\nf = 1 -- ^ Doc.\n-- More doc.\ng = 2\n-- a\n\n-- b\n{- | Doc. -}\n{-^ Doc. -}\n{- c -}\n";
        assert_eq!(comments(source), ["-- a", "-- b", "{- c -}"]);
    }

    #[test]
    fn documentation_continues_only_over_whole_lines_right_after_it() {
        assert_eq!(comments("-- | Doc.\nf = 1 -- a\n-- b\n"), ["-- a", "-- b"]);
        assert_eq!(comments("-- |Doc.\n--| x\n--- | y\n"), ["--- | y"]);
    }

    #[test]
    fn a_heading_is_documentation_only_inside_the_export_list() {
        let source = "module M\n  ( -- * Section\n    f,\n    -- * Another\n    T (..),\n  )\nwhere\n-- * Outside\nf = 1\n";
        assert_eq!(comments(source), ["-- * Outside"]);
        assert_eq!(comments("module M where\n-- * Outside\n"), ["-- * Outside"]);
        assert_eq!(
            comments(" module M (\n-- * Indented\n) where\n"),
            ["-- * Indented"]
        );
    }

    #[test]
    fn operators_made_of_dashes_open_no_comment() {
        let source = "a --> b\nc |-- d\ne --| f\n(-->) = g\n";
        assert!(comments(source).is_empty(), "{:?}", comments(source));
        assert_eq!(comments("x--y\n---\n"), ["--y", "---"]);
    }

    #[test]
    fn pragmas_and_annotations_are_code_and_block_comments_nest() {
        assert_eq!(
            comments("{-# LANGUAGE Safe #-}\n{-@ f :: {v:Int | v > 0} @-}\n{- a {- b -} c -}\n"),
            ["{- a {- b -} c -}"]
        );
    }

    #[test]
    fn literals_open_no_comment() {
        let source = "s = \"-- {- \\\" -}\"\nc = '\"'\nd = '\\''\ne = '\\SOH'\nf' = foldl' g\nt = ''Int\nu = 'True\nv = \"a\\   \\b\"\nw = \"\"\"\n-- not a comment \\\"\n\"\"\"\nx = '\\^['\n";
        assert!(comments(source).is_empty(), "{:?}", comments(source));
    }

    #[test]
    fn a_quote_that_opens_no_character_literal_is_read_past() {
        assert_eq!(comments("a = '\\q\nb = '\n"), Vec::<&str>::new());
        assert_eq!(comments("c = '\\123456789'\n"), Vec::<&str>::new());
    }

    #[test]
    fn what_is_never_closed_is_an_error() {
        for (source, what) in [
            ("{- a", "an unterminated block comment"),
            ("s = \"a\n", "an unterminated string"),
            ("s = \"\"\"a", "an unterminated multiline string"),
        ] {
            assert_eq!(
                refused(source).map_err(|error| error.what),
                Err(what),
                "{source}"
            );
        }
    }
}
