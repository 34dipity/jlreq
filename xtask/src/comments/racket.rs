// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Racket, read the way its reader reads it.
//!
//! Racket has three comments: `;` to the end of the line, `#|` to its matching `|#`, which nest, and `#;`, which comments out the datum after it however many lines that datum spans.
//! A string, a character literal such as `#\;` or `#\"`, a symbol quoted with bars such as `|a;b|`, and a here string are read past, so none of them opens a comment.
//!
//! Racket has no documentation comment of its own, so this gate names one: a block of whole lines at the top level, each opening at the first column with `;;;` and a space or nothing after it.
//! Such a block documents the form that begins on the line right after it, at the first column; the module's own block is the first one, standing before any form, after the `#lang` line and the SPDX header, and it needs no form after it.
//! A block with a blank line before its form, an indented `;;;`, a `;;;;` and every other comment are refused.

use std::ops::Range;

use super::scan::{Cursor, Error};

const DATUM_COMMENT: &str = "#;";
const BLOCK_COMMENT_START: &str = "#|";
const BLOCK_COMMENT_END: &str = "|#";
const DOCUMENTATION_COMMENT: &str = ";;;";
const BANG_LINE_COMMENT: &str = "#!";
const CHARACTER_LITERAL_PREFIX: &str = "#\\";
const HERE_STRING_PREFIX: &str = "#<<";
const UNQUOTE_SPLICING: &str = ",@";
const SYNTAX_UNQUOTE_SPLICING: &str = "#,@";
const SYNTAX_PREFIX_BYTES: usize = 2;

/// The range of every comment in `source` that is not a documentation block.
///
/// # Errors
///
/// Where a string, a block comment, a here string or a quoted symbol opens and is never closed, or where a datum comment comments out nothing.
pub(super) fn refused(source: &str) -> Result<Vec<Range<usize>>, Error> {
    let Reader {
        mut found,
        documentation,
        ..
    } = Reader::read(source)?;
    for (index, (block, before_any_form)) in blocks(source, &documentation).into_iter().enumerate()
    {
        let documents_a_form = block.end < source.len() && begins_a_form(source, block.end);
        let is_the_module_block = index == 0 && before_any_form;
        if !documents_a_form && !is_the_module_block {
            found.push(block);
        }
    }
    found.sort_by_key(|range| range.start);
    Ok(found)
}

/// The range of every comment in `source`, documentation included.
///
/// # Errors
///
/// Where `refused` finds one.
pub(super) fn comments(source: &str) -> Result<Vec<Range<usize>>, Error> {
    let mut reader = Reader::read(source)?;
    let documentation = reader.documentation.into_iter().map(|(line, _)| line);
    reader.found.extend(documentation);
    Ok(reader.found)
}

pub(super) fn tokens(source: &str) -> Result<Vec<Range<usize>>, Error> {
    let mut cursor = Cursor::new(source);
    let mut found = Vec::new();
    while !cursor.done() {
        if let Some(token) = token(&mut cursor)? {
            found.push(token);
        }
    }
    Ok(found)
}

fn token(cursor: &mut Cursor<'_>) -> Result<Option<Range<usize>>, Error> {
    let start = cursor.at();
    if start == 0 && cursor.looking_at("#lang ") {
        cursor.skip_to_line_end();
        return Ok(None);
    }
    if cursor
        .peek(0)
        .is_some_and(|byte| byte.is_ascii_whitespace())
    {
        cursor.skip(1);
        return Ok(None);
    }
    if cursor.peek(0) == Some(b';') {
        cursor.skip_to_line_end();
        return Ok(None);
    }
    if cursor.looking_at(DATUM_COMMENT) {
        cursor.skip(DATUM_COMMENT.len());
        atmosphere(cursor)?;
        datum(cursor, start)?;
        return Ok(None);
    }
    if cursor.looking_at(BLOCK_COMMENT_START) {
        cursor.skip(BLOCK_COMMENT_START.len());
        cursor.nested_until(BLOCK_COMMENT_START, BLOCK_COMMENT_END, start)?;
        return Ok(None);
    }
    if line_comment_bang(cursor) {
        bang_line(cursor);
        return Ok(None);
    }
    if literal(cursor)? {
        return Ok(None);
    }
    if matches!(
        cursor.peek(0),
        Some(b'(' | b'[' | b'{' | b')' | b']' | b'}')
    ) {
        cursor.skip(1);
        return Ok(Some(cursor.since(start)));
    }
    if matches!(cursor.peek(0), Some(b'\'' | b'`' | b',')) {
        cursor.skip(if cursor.looking_at(UNQUOTE_SPLICING) {
            UNQUOTE_SPLICING.len()
        } else {
            1
        });
        return Ok(None);
    }
    token_atom(cursor)?;
    Ok(Some(cursor.since(start)))
}

fn token_atom(cursor: &mut Cursor<'_>) -> Result<(), Error> {
    while !cursor.done()
        && !cursor.peek(0).is_some_and(delimits)
        && !matches!(cursor.peek(0), Some(b'(' | b'[' | b'{'))
    {
        if matches!(cursor.peek(0), Some(b'"' | b'|')) {
            literal(cursor)?;
        } else if cursor.peek(0) == Some(b'\\') {
            cursor.skip(1);
            cursor.bump();
        } else {
            cursor.bump();
        }
    }
    Ok(())
}

/// The reader's state: where it is, how deep in brackets, and the comments it has sorted so far.
#[derive(Debug)]
struct Reader<'source> {
    /// The position in the source.
    cursor: Cursor<'source>,
    /// How many brackets are open.
    delimiters: Vec<()>,
    /// Whether anything but the `#lang` line, comments and whitespace has been read.
    form_seen: bool,
    /// Every comment that cannot be documentation.
    found: Vec<Range<usize>>,
    /// Every `;;;` line at the top level, which is documentation if its block documents something, and whether it stands before any form.
    documentation: Vec<(Range<usize>, bool)>,
}

impl<'source> Reader<'source> {
    /// Read the whole of `source`.
    fn read(source: &'source str) -> Result<Self, Error> {
        let mut reader = Self {
            cursor: Cursor::new(source),
            delimiters: Vec::new(),
            form_seen: false,
            found: Vec::new(),
            documentation: Vec::new(),
        };
        while !reader.cursor.done() {
            reader.step()?;
        }
        Ok(reader)
    }

    /// Read one lexeme, or one character of anything that is not a comment or a literal.
    fn step(&mut self) -> Result<(), Error> {
        let start = self.cursor.at();
        if start == 0 && self.cursor.looking_at("#lang ") {
            self.cursor.skip_to_line_end();
            return Ok(());
        }
        if self.cursor.peek(0) == Some(b';') {
            let candidate =
                self.delimiters.is_empty() && self.cursor.line_start() && triple(&self.cursor);
            self.cursor.skip_to_line_end();
            let line = self.cursor.since(start);
            if candidate {
                self.documentation.push((line, !self.form_seen));
            } else {
                self.found.push(line);
            }
            return Ok(());
        }
        if self.cursor.looking_at(DATUM_COMMENT) {
            self.cursor.skip(DATUM_COMMENT.len());
            atmosphere(&mut self.cursor)?;
            datum(&mut self.cursor, start)?;
            self.found.push(self.cursor.since(start));
            return Ok(());
        }
        if self.cursor.looking_at(BLOCK_COMMENT_START) {
            self.cursor.skip(BLOCK_COMMENT_START.len());
            self.cursor
                .nested_until(BLOCK_COMMENT_START, BLOCK_COMMENT_END, start)?;
            self.found.push(self.cursor.since(start));
            return Ok(());
        }
        if line_comment_bang(&self.cursor) {
            bang_line(&mut self.cursor);
            self.found.push(self.cursor.since(start));
            return Ok(());
        }
        match self.cursor.peek(0) {
            Some(byte) if byte.is_ascii_whitespace() => {
                self.cursor.skip(1);
                return Ok(());
            },
            Some(b'(' | b'[' | b'{') => {
                self.delimiters.push(());
                self.cursor.skip(1);
            },
            Some(b')' | b']' | b'}') => {
                self.delimiters.pop();
                self.cursor.skip(1);
            },
            _ => {
                if !literal(&mut self.cursor)? {
                    self.cursor.bump();
                }
            },
        }
        self.form_seen = true;
        Ok(())
    }
}

/// Whether the `;` at the cursor opens `;;;` followed by a space or the end of the line.
fn triple(cursor: &Cursor<'_>) -> bool {
    cursor.looking_at(DOCUMENTATION_COMMENT)
        && matches!(
            cursor.peek(DOCUMENTATION_COMMENT.len()),
            None | Some(b' ' | b'\n')
        )
}

/// Whether the cursor is at `#!` followed by a space or a slash, which reads as a line comment.
fn line_comment_bang(cursor: &Cursor<'_>) -> bool {
    cursor.looking_at(BANG_LINE_COMMENT)
        && matches!(cursor.peek(BANG_LINE_COMMENT.len()), Some(b' ' | b'/'))
}

/// Read a string, character literal, here string or bar-quoted symbol at the cursor, and say whether there was one.
fn literal(cursor: &mut Cursor<'_>) -> Result<bool, Error> {
    let start = cursor.at();
    if cursor.peek(0) == Some(b'"') {
        cursor.skip(1);
        cursor.escaped_until(b'"', start, "an unterminated string")?;
        return Ok(true);
    }
    if cursor.peek(0) == Some(b'|') {
        cursor.skip(1);
        until_bar(cursor, start)?;
        return Ok(true);
    }
    if cursor.looking_at(CHARACTER_LITERAL_PREFIX) {
        cursor.skip(CHARACTER_LITERAL_PREFIX.len());
        let first = cursor.char_at(0);
        cursor.bump();
        if first.is_some_and(char::is_alphanumeric) {
            while cursor.char_at(0).is_some_and(char::is_alphanumeric) {
                cursor.bump();
            }
        }
        return Ok(true);
    }
    if cursor.looking_at(HERE_STRING_PREFIX) {
        here_string(cursor, start)?;
        return Ok(true);
    }
    Ok(false)
}

/// Read a bar-quoted part of a symbol whose opening bar has been read, up to and past its closing bar.
fn until_bar(cursor: &mut Cursor<'_>, start: usize) -> Result<(), Error> {
    loop {
        match cursor.peek(0) {
            None => return Err(Cursor::error(start, "an unterminated quoted symbol")),
            Some(b'|') => {
                cursor.skip(1);
                return Ok(());
            },
            Some(_) => cursor.bump(),
        }
    }
}

/// Read a here string, `#<<` and a terminator to the end of the line, then every line up to and including one that is exactly the terminator.
fn here_string(cursor: &mut Cursor<'_>, start: usize) -> Result<(), Error> {
    cursor.skip(HERE_STRING_PREFIX.len());
    let from = cursor.at();
    cursor.skip_to_line_end();
    let terminator = cursor.text_since(from);
    loop {
        if cursor.done() {
            return Err(Cursor::error(start, "an unterminated here string"));
        }
        cursor.skip(1);
        let line = cursor.at();
        cursor.skip_to_line_end();
        if cursor.text_since(line) == terminator {
            return Ok(());
        }
    }
}

/// Read a `#!` line comment, which a backslash at the end of a line continues onto the next.
fn bang_line(cursor: &mut Cursor<'_>) {
    loop {
        cursor.skip_to_line_end();
        if cursor.previous() != Some('\\') || cursor.done() {
            return;
        }
        cursor.skip(1);
    }
}

/// Read whitespace and comments of every kind, as the reader does before a datum.
fn atmosphere(cursor: &mut Cursor<'_>) -> Result<(), Error> {
    loop {
        let start = cursor.at();
        match cursor.peek(0) {
            Some(byte) if byte.is_ascii_whitespace() => cursor.skip(1),
            Some(b';') => cursor.skip_to_line_end(),
            Some(b'#') if cursor.peek(1) == Some(b'|') => {
                cursor.skip(BLOCK_COMMENT_START.len());
                cursor.nested_until(BLOCK_COMMENT_START, BLOCK_COMMENT_END, start)?;
            },
            Some(b'#') if cursor.peek(1) == Some(b';') => {
                cursor.skip(DATUM_COMMENT.len());
                atmosphere(cursor)?;
                datum(cursor, start)?;
            },
            Some(b'#') if line_comment_bang(cursor) => bang_line(cursor),
            _ => return Ok(()),
        }
    }
}

/// Read one datum, the thing a datum comment comments out: a bracketed list, a literal, a quoted datum, or an atom.
fn datum(cursor: &mut Cursor<'_>, comment: usize) -> Result<(), Error> {
    let nothing = || Cursor::error(comment, "a datum comment with no datum after it");
    match cursor.peek(0) {
        None | Some(b')' | b']' | b'}') => Err(nothing()),
        Some(b'(' | b'[' | b'{') => list(cursor, comment),
        Some(b'\'' | b'`') => {
            cursor.skip(1);
            atmosphere(cursor)?;
            datum(cursor, comment)
        },
        Some(b',') => {
            cursor.skip(if cursor.peek(1) == Some(b'@') {
                UNQUOTE_SPLICING.len()
            } else {
                1
            });
            atmosphere(cursor)?;
            datum(cursor, comment)
        },
        Some(b'#') if matches!(cursor.peek(1), Some(b'\'' | b'`' | b',' | b'&')) => {
            cursor.skip(if cursor.looking_at(SYNTAX_UNQUOTE_SPLICING) {
                SYNTAX_UNQUOTE_SPLICING.len()
            } else {
                SYNTAX_PREFIX_BYTES
            });
            atmosphere(cursor)?;
            datum(cursor, comment)
        },
        _ => atom(cursor, comment),
    }
}

/// Read a bracketed list whose opening bracket is at the cursor, up to and past the bracket that closes it.
fn list(cursor: &mut Cursor<'_>, comment: usize) -> Result<(), Error> {
    let start = cursor.at();
    cursor.skip(1);
    loop {
        atmosphere(cursor)?;
        match cursor.peek(0) {
            None => return Err(Cursor::error(start, "an unclosed bracket")),
            Some(b')' | b']' | b'}') => {
                cursor.skip(1);
                return Ok(());
            },
            Some(_) => datum(cursor, comment)?,
        }
    }
}

/// Read an atom: a literal, or a run of characters up to a delimiter, where one opening with `#` may lead into a string or a bracketed list, as `#rx"…"`, `#(…)` and `#hash(…)` do.
fn atom(cursor: &mut Cursor<'_>, comment: usize) -> Result<(), Error> {
    if literal(cursor)? {
        return Ok(());
    }
    let prefixed = cursor.peek(0) == Some(b'#');
    loop {
        match cursor.peek(0) {
            None => return Ok(()),
            Some(b'(' | b'[' | b'{') => {
                return if prefixed {
                    list(cursor, comment)
                } else {
                    Ok(())
                };
            },
            Some(b'"' | b'|') => {
                literal(cursor)?;
            },
            Some(byte) if delimits(byte) => return Ok(()),
            Some(_) => cursor.bump(),
        }
    }
}

/// Whether `byte` ends an atom.
const fn delimits(byte: u8) -> bool {
    byte.is_ascii_whitespace() || matches!(byte, b')' | b']' | b'}' | b';' | b'\'' | b'`' | b',')
}

/// The documentation lines, gathered into blocks of consecutive lines, each block from the start of its first line to the line feed after its last, with whether its first line stands before any form.
fn blocks(source: &str, lines: &[(Range<usize>, bool)]) -> Vec<(Range<usize>, bool)> {
    let mut blocks: Vec<(Range<usize>, bool)> = Vec::new();
    for (line, before_any_form) in lines {
        let end = line
            .end
            .checked_add(1)
            .filter(|_| source.as_bytes().get(line.end) == Some(&b'\n'))
            .unwrap_or(line.end);
        match blocks.last_mut() {
            Some((block, _)) if block.end == line.start => block.end = end,
            _ => blocks.push((line.start..end, *before_any_form)),
        }
    }
    blocks
}

/// Whether the line starting at `at` begins with a form at its first column: anything but whitespace, a comment, or a closing bracket.
fn begins_a_form(source: &str, at: usize) -> bool {
    let rest = source.get(at..).unwrap_or_default();
    !(rest.is_empty()
        || rest.starts_with(|character: char| {
            character.is_whitespace() || matches!(character, ';' | ')' | ']' | '}')
        })
        || rest.starts_with("#|")
        || rest.starts_with("#;")
        || rest.starts_with("#! ")
        || rest.starts_with("#!/"))
}

#[cfg(test)]
mod tests {
    use super::refused;

    /// The text of every comment reported.
    fn comments(source: &str) -> Vec<&str> {
        refused(source)
            .expect("the source reads")
            .into_iter()
            .map(|range| source.get(range).expect("a comment"))
            .collect()
    }

    #[test]
    fn every_line_comment_is_reported() {
        assert_eq!(
            comments("(define x 1) ; a\n;; b\n; c\n(define y 2)\n"),
            ["; a", ";; b", "; c"]
        );
    }

    #[test]
    fn a_documentation_block_documents_the_form_right_after_it() {
        let source = "(provide f)\n;;; Doc.\n;;;\n;;; More.\n(define (f) 1)\n";
        assert!(comments(source).is_empty(), "{:?}", comments(source));
    }

    #[test]
    fn a_documentation_block_with_nothing_right_after_it_is_refused() {
        assert_eq!(
            comments("(provide f)\n;;; Doc.\n\n(define (f) 1)\n;;; Last.\n"),
            [";;; Doc.\n", ";;; Last.\n"]
        );
        assert_eq!(
            comments("(provide f)\n;;; Doc.\n  (define (f) 1)\n;;; Doc.\n; next\n"),
            [";;; Doc.\n", ";;; Doc.\n", "; next"]
        );
        assert_eq!(comments("(provide f)\n;;; Doc."), [";;; Doc."]);
    }

    #[test]
    fn the_module_block_needs_no_form_after_it() {
        let source = "#lang racket/base\n;; header\n\n;;; The module.\n\n(provide f)\n";
        assert_eq!(comments(source), [";; header"]);
        assert_eq!(
            comments("#lang racket/base\n(provide f)\n;;; Late.\n\n(define x 1)\n"),
            [";;; Late.\n"]
        );
        assert_eq!(
            comments(";;; First.\n\n;;; Second.\n\n(f)\n"),
            [";;; Second.\n"]
        );
        assert_eq!(
            comments(" #lang racket/base\n;;; Doc.\n\n(f)\n"),
            [";;; Doc.\n"]
        );
    }

    #[test]
    fn a_triple_semicolon_inside_a_form_or_indented_or_quadrupled_is_refused() {
        assert_eq!(
            comments(
                "(define (f)\n;;; inside\n  1)\n  ;;; indented\n(g)\n;;;; four\n(h)\n;;;x\n(i)\n"
            ),
            [";;; inside", ";;; indented", ";;;; four", ";;;x"]
        );
    }

    #[test]
    fn block_and_datum_comments_are_reported_whole() {
        assert_eq!(
            comments("#| a #| b |# c |#\n(f #;(g\n h) i)\n#;\n; x\n[j]\n#; #| y |# k\n"),
            [
                "#| a #| b |# c |#",
                "#;(g\n h)",
                "#;\n; x\n[j]",
                "#; #| y |# k"
            ]
        );
    }

    #[test]
    fn a_datum_comment_reads_every_kind_of_datum() {
        let source = "#;'(a) #;`b #;,@c #;#'d #;#hash((a . 1)) #;#rx\"a;\" #;\"s\" #;#\\; #;|a b| #;#<<END\n;\nEND\n(z)\n";
        assert_eq!(comments(source).len(), 10, "{:?}", comments(source));
        assert!(
            comments(source)
                .iter()
                .all(|comment| comment.starts_with("#;"))
        );
        assert_eq!(comments("#;#,@x y\n"), ["#;#,@x"]);
        assert_eq!(comments("#;#&x y\n"), ["#;#&x"]);
    }

    #[test]
    fn literals_open_no_comment() {
        let source = "(list \"; \\\" ;\" #\\; #\\\" #\\space #\\( |a;b| 'x #rx\"#|\")\n(define s #<<EOF\n; not a comment\nEOF\n)\n";
        assert!(comments(source).is_empty(), "{:?}", comments(source));
    }

    #[test]
    fn a_bang_line_comment_is_a_comment_and_continues_past_a_backslash() {
        assert_eq!(comments("#! a \\\nb\n(c)\n"), ["#! a \\\nb"]);
        assert_eq!(
            comments("#!/usr/bin/env racket\n(c)\n"),
            ["#!/usr/bin/env racket"]
        );
        assert_eq!(comments("#!r6rs\n"), Vec::<&str>::new());
    }

    #[test]
    fn what_is_never_closed_is_an_error() {
        for (source, what) in [
            ("\"a", "an unterminated string"),
            ("#| a", "an unterminated block comment"),
            ("|a", "an unterminated quoted symbol"),
            ("#<<END\na\n", "an unterminated here string"),
            ("(a) #;", "a datum comment with no datum after it"),
            ("(a #;)", "a datum comment with no datum after it"),
            ("#;(a", "an unclosed bracket"),
        ] {
            assert_eq!(
                refused(source).map_err(|error| error.what),
                Err(what),
                "{source}"
            );
        }
    }
}
