// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What every hand-written lexer of this gate shares: a position in the source, and the one way a source fails to lex.
//!
//! Every character a lexer here decides on is ASCII — a quote, a bracket, a comment marker — and no byte of a multi-byte UTF-8 sequence is ever ASCII, so a lexer looks at bytes and steps over whole characters.
//! A position is therefore always a character boundary, and every range a lexer reports can be sliced out of the source it was read from.

use std::ops::Range;

#[cfg(kani)]
mod kani_laws;

/// Why a source did not lex: where, and what was left open or could not be read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Error {
    /// The byte offset of what was left open.
    pub(super) at: usize,
    /// What it is, as a phrase: `an unterminated string`.
    pub(super) what: &'static str,
}

/// A lexer's position in the source it reads.
#[derive(Debug, Clone)]
pub(super) struct Cursor<'source> {
    /// The source.
    source: &'source str,
    /// The byte offset of the next character to read.
    at: usize,
}

impl<'source> Cursor<'source> {
    /// A cursor at the first byte of `source`.
    pub(super) const fn new(source: &'source str) -> Self {
        Self { source, at: 0 }
    }

    /// The byte offset of the next character.
    pub(super) const fn at(&self) -> usize {
        self.at
    }

    /// Whether every character has been read.
    pub(super) const fn done(&self) -> bool {
        self.at >= self.source.len()
    }

    /// The byte `offset` bytes past the next character, if the source is that long.
    pub(super) fn peek(&self, offset: usize) -> Option<u8> {
        self.source
            .as_bytes()
            .get(self.at.checked_add(offset)?)
            .copied()
    }

    /// The character `offset` bytes past the next one, if one starts exactly there.
    pub(super) fn char_at(&self, offset: usize) -> Option<char> {
        self.source
            .get(self.at.checked_add(offset)?..)
            .and_then(|rest| rest.chars().next())
    }

    /// Whether the source continues with `pattern` from the next character.
    pub(super) fn looking_at(&self, pattern: &str) -> bool {
        self.source
            .get(self.at..)
            .is_some_and(|rest| rest.starts_with(pattern))
    }

    /// The character before the next one, if there is one.
    pub(super) fn previous(&self) -> Option<char> {
        self.source
            .get(..self.at)
            .and_then(|before| before.chars().next_back())
    }

    /// Whether the next character is the first of its line.
    pub(super) fn line_start(&self) -> bool {
        self.at == 0 || self.previous() == Some('\n')
    }

    /// Whether everything on this line before the next character is a space or a tab.
    pub(super) fn blank_before(&self) -> bool {
        let before = self.source.get(..self.at).unwrap_or_default();
        let line = before.rsplit('\n').next().unwrap_or_default();
        line.bytes().all(|byte| byte == b' ' || byte == b'\t')
    }

    /// The source after the consumed prefix.
    pub(super) fn remaining(&self) -> &'source str {
        self.source.get(self.at..).unwrap_or_default()
    }

    /// Measure a quoted scalar or escape in bytes under the source language's rules.
    pub(super) fn character_width(
        &self,
        limit: usize,
        plain: impl Fn(char) -> bool,
        suffix: impl Fn(char) -> bool,
    ) -> usize {
        let mut input = self.remaining().chars();
        if input.next() != Some('\'') {
            return 0;
        }
        match input.next() {
            Some('\\') => {
                if input.next().is_none() {
                    return 0;
                }
                for _ in 0..limit {
                    match input.next() {
                        Some('\'') => return self.remaining().len().abs_diff(input.as_str().len()),
                        Some(c) if suffix(c) => {},
                        _ => break,
                    }
                }
                0
            },
            Some(character) if plain(character) && input.next() == Some('\'') => {
                self.remaining().len().abs_diff(input.as_str().len())
            },
            _ => 0,
        }
    }

    /// Read past the next character, whatever its width.
    pub(super) fn bump(&mut self) {
        if let Some(character) = self.char_at(0) {
            self.skip(character.len_utf8());
        }
    }

    /// Consume a known prefix and stop at the end of the source.
    pub(super) const fn skip(&mut self, count: usize) {
        self.at = match self.at.checked_add(count) {
            Some(end) if end <= self.source.len() => end,
            _ => self.source.len(),
        };
    }

    /// Read up to the end of this line, leaving the line feed itself unread.
    pub(super) fn skip_to_line_end(&mut self) {
        let rest = self.source.get(self.at..).unwrap_or_default();
        self.skip(rest.find('\n').unwrap_or(rest.len()));
    }

    /// The range from `start` to the next character.
    pub(super) const fn since(&self, start: usize) -> Range<usize> {
        start..self.at
    }

    /// The text from `start` to the next character.
    pub(super) fn text_since(&self, start: usize) -> &'source str {
        self.source.get(start..self.at).unwrap_or_default()
    }

    /// An error about what opened at `at`.
    pub(super) const fn error(at: usize, what: &'static str) -> Error {
        Error { at, what }
    }

    /// Read a quoted literal whose opening quote has been read, up to and past `close`, where a backslash escapes the character after it.
    ///
    /// # Errors
    ///
    /// When the source ends before `close`, naming `start`, where the literal opened, as `what`.
    pub(super) fn escaped_until(
        &mut self,
        close: u8,
        start: usize,
        what: &'static str,
    ) -> Result<(), Error> {
        loop {
            match self.peek(0) {
                None => return Err(Self::error(start, what)),
                Some(b'\\') => {
                    self.skip(1);
                    self.bump();
                },
                Some(byte) if byte == close => {
                    self.skip(1);
                    return Ok(());
                },
                Some(_) => self.bump(),
            }
        }
    }

    /// Read a nesting block comment whose opener has been read, up to and past the closer that ends it.
    ///
    /// # Errors
    ///
    /// When the source ends first, naming `start`, where the comment opened.
    pub(super) fn nested_until(
        &mut self,
        open: &str,
        close: &str,
        start: usize,
    ) -> Result<(), Error> {
        let mut delimiters = vec![()];
        loop {
            if self.done() {
                return Err(Self::error(start, "an unterminated block comment"));
            }
            if self.looking_at(open) {
                delimiters.push(());
                self.skip(open.len());
            } else if self.looking_at(close) {
                delimiters.pop();
                self.skip(close.len());
                if delimiters.is_empty() {
                    return Ok(());
                }
            } else {
                self.bump();
            }
        }
    }
}

/// Whether `character` can continue an identifier in the languages this gate reads, where a quote after one is part of the name rather than a literal: `x'`, `foldl'`.
pub(super) fn continues_identifier(character: char) -> bool {
    character.is_alphanumeric() || character == '_' || character == '\''
}

#[cfg(test)]
mod tests {
    use super::{Cursor, Error, continues_identifier};

    #[test]
    fn a_final_escape_never_moves_the_cursor_past_eof() {
        let source = "印\\";
        let mut cursor = Cursor::new(source);
        cursor.bump();
        cursor.skip(1);
        cursor.bump();
        assert_eq!(cursor.at(), source.len());
        assert_eq!(cursor.text_since(0), source);
    }

    #[test]
    fn a_cursor_steps_over_whole_characters_and_knows_its_line() {
        let mut cursor = Cursor::new("字 a\n  b");
        assert!(cursor.line_start() && cursor.blank_before());
        assert_eq!(cursor.char_at(0), Some('字'));
        assert_eq!(cursor.previous(), None);
        cursor.bump();
        assert_eq!(cursor.at(), 3);
        assert_eq!(cursor.previous(), Some('字'));
        assert!(!cursor.line_start() && !cursor.blank_before());
        cursor.skip_to_line_end();
        assert_eq!(cursor.peek(0), Some(b'\n'));
        cursor.skip(3);
        assert!(!cursor.line_start() && cursor.blank_before());
        assert!(cursor.looking_at("b"));
        assert_eq!(cursor.since(1), 1..8);
        cursor.skip_to_line_end();
        assert!(cursor.done());
        assert_eq!(cursor.peek(0), None);
        assert_eq!(cursor.char_at(0), None);
    }

    #[test]
    fn an_escaped_literal_ends_at_its_unescaped_close_and_not_before() {
        let mut cursor = Cursor::new(r#"a\"b" tail"#);
        assert_eq!(cursor.escaped_until(b'"', 0, "a string"), Ok(()));
        assert!(cursor.looking_at(" tail"));
        let mut open = Cursor::new(r#"a\""#);
        assert_eq!(
            open.escaped_until(b'"', 7, "a string"),
            Err(Error {
                at: 7,
                what: "a string"
            })
        );
    }

    #[test]
    fn a_nested_comment_ends_at_the_closer_that_matches_its_opener() {
        let mut cursor = Cursor::new("a (* b *) c *) d");
        assert_eq!(cursor.nested_until("(*", "*)", 0), Ok(()));
        assert!(cursor.looking_at(" d"));
        let mut open = Cursor::new("a (* b *)");
        assert!(open.nested_until("(*", "*)", 0).is_err());
    }

    #[test]
    fn a_quote_after_a_name_belongs_to_the_name() {
        assert!(continues_identifier('x'));
        assert!(continues_identifier('\''));
        assert!(continues_identifier('_'));
        assert!(continues_identifier('字'));
        assert!(!continues_identifier(' '));
        assert!(!continues_identifier('('));
    }
}
