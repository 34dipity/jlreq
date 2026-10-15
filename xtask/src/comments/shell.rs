// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! POSIX shell, read the way the shell's own tokenizer reads it.
//!
//! A comment is a `#` that begins a word, up to the end of its line: `$#`, `${#name}`, `${name#prefix}` and `a#b` hold a `#` that begins none.
//! Single quotes, double quotes, a backslash, `$'…'`, backquotes, parameter expansion and arithmetic expansion are read past, and so is the body of a here-document, so none of them opens a comment.
//! A command substitution, `$(…)`, is shell again, and a comment inside it is a comment.
//!
//! Shell has no documentation comment, so a script says what it does in the names of its functions and in `docs/`, and only four kinds of comment line are kept: the `#!` line, the SPDX header, a `# shellcheck` directive, which `shellcheck` reads, and `# REUSE-IgnoreStart` and `# REUSE-IgnoreEnd`, which `reuse lint` reads.
//! A directive stands on a line of its own, where `shellcheck` requires one, and says nothing but itself: `# shellcheck` followed by one or more `key=value` items, each key one `shellcheck` reads, and nothing after them.
//! A reason after a directive, or a sentence that only begins with the word `shellcheck`, is a comment like any other.

use std::ops::Range;

use super::scan::{Cursor, Error};

const HERE_STRING_OPERATOR_BYTES: usize = "<<<".len();
const HERE_DOCUMENT_OPERATOR_BYTES: usize = "<<".len();
const ARITHMETIC_OPEN_BYTES: usize = "$((".len();
const ARITHMETIC_CLOSE_BYTES: usize = "))".len();
const COMMAND_SUBSTITUTION_OPEN_BYTES: usize = "$(".len();
const PARAMETER_OPEN_BYTES: usize = "${".len();
const ESCAPED_STRING_OPEN_BYTES: usize = "$'".len();

/// The range of every comment in `source` other than the `#!` line and the directives a tool reads.
///
/// # Errors
///
/// Where a quote, an expansion, a substitution or a here-document opens and is never closed.
pub(super) fn refused(source: &str) -> Result<Vec<Range<usize>>, Error> {
    let mut lexer = Lexer {
        cursor: Cursor::new(source),
        found: Vec::new(),
        pending: Vec::new(),
    };
    lexer.code(false)?;
    Ok(lexer.found)
}

/// A here-document whose operator has been read and whose body starts after the current line.
#[derive(Debug)]
struct HereDocument {
    /// The line that ends it, with its quotes removed.
    delimiter: String,
    /// Whether leading tabs are stripped before a line is compared, as `<<-` asks.
    strip_tabs: bool,
    /// Where its operator is.
    at: usize,
}

/// The lexer's state.
#[derive(Debug)]
struct Lexer<'source> {
    /// The position in the source.
    cursor: Cursor<'source>,
    /// Every comment refused.
    found: Vec<Range<usize>>,
    /// Here-documents whose bodies begin on the next line.
    pending: Vec<HereDocument>,
}

impl Lexer<'_> {
    /// Read shell up to the end of the source or, inside a command substitution, past the parenthesis that closes it.
    fn code(&mut self, substitution: bool) -> Result<(), Error> {
        let opened = self.cursor.at();
        let mut depth = 0_usize;
        loop {
            let start = self.cursor.at();
            match self.cursor.peek(0) {
                None if substitution => {
                    return Err(Cursor::error(
                        opened,
                        "an unterminated command substitution",
                    ));
                },
                None => return Ok(()),
                Some(b'\n') => {
                    self.cursor.skip(1);
                    self.bodies()?;
                },
                Some(b'#') if begins_a_word(&self.cursor) => {
                    let alone = self.cursor.blank_before();
                    self.cursor.skip_to_line_end();
                    if !kept(self.cursor.text_since(start), start, alone) {
                        self.found.push(self.cursor.since(start));
                    }
                },
                Some(b'(') => {
                    depth = depth.saturating_add(1);
                    self.cursor.skip(1);
                },
                Some(b')') if substitution && depth == 0 => {
                    self.cursor.skip(1);
                    return Ok(());
                },
                Some(b')') => {
                    depth = depth.saturating_sub(1);
                    self.cursor.skip(1);
                },
                Some(b'<') if self.cursor.looking_at("<<<") => {
                    self.cursor.skip(HERE_STRING_OPERATOR_BYTES);
                },
                Some(b'<') if self.cursor.looking_at("<<") => self.operator()?,
                Some(_) => self.word_part()?,
            }
        }
    }

    /// Read one quoted or expanded part of a word, or one character of it.
    fn word_part(&mut self) -> Result<(), Error> {
        let start = self.cursor.at();
        match self.cursor.peek(0) {
            Some(b'\\') => {
                self.cursor.skip(1);
                self.cursor.bump();
                Ok(())
            },
            Some(b'\'') => {
                self.cursor.skip(1);
                self.single_quoted(start)
            },
            Some(b'"') => self.double_quoted(start),
            Some(b'`') => self.backquoted(start),
            Some(b'$') => self.dollar(start),
            _ => {
                self.cursor.bump();
                Ok(())
            },
        }
    }

    /// Read the rest of a single-quoted string, in which nothing is special.
    fn single_quoted(&mut self, start: usize) -> Result<(), Error> {
        loop {
            match self.cursor.peek(0) {
                None => return Err(Cursor::error(start, "an unterminated single-quoted string")),
                Some(b'\'') => {
                    self.cursor.skip(1);
                    return Ok(());
                },
                Some(_) => self.cursor.bump(),
            }
        }
    }

    /// Read a double-quoted string, in which a backslash, a `$` and a backquote are still special.
    fn double_quoted(&mut self, start: usize) -> Result<(), Error> {
        self.cursor.skip(1);
        loop {
            let at = self.cursor.at();
            match self.cursor.peek(0) {
                None => return Err(Cursor::error(start, "an unterminated double-quoted string")),
                Some(b'"') => {
                    self.cursor.skip(1);
                    return Ok(());
                },
                Some(b'\\') => {
                    self.cursor.skip(1);
                    self.cursor.bump();
                },
                Some(b'$') => self.dollar(at)?,
                Some(b'`') => self.backquoted(at)?,
                Some(_) => self.cursor.bump(),
            }
        }
    }

    /// Read a backquoted command substitution, whose text this reader does not look inside.
    fn backquoted(&mut self, start: usize) -> Result<(), Error> {
        self.cursor.skip(1);
        loop {
            match self.cursor.peek(0) {
                None => return Err(Cursor::error(start, "an unterminated backquote")),
                Some(b'`') => {
                    self.cursor.skip(1);
                    return Ok(());
                },
                Some(b'\\') => {
                    self.cursor.skip(1);
                    self.cursor.bump();
                },
                Some(_) => self.cursor.bump(),
            }
        }
    }

    /// Read what a `$` begins: an arithmetic expansion, a command substitution, a parameter expansion, a `$'…'` string, or nothing more than itself.
    fn dollar(&mut self, start: usize) -> Result<(), Error> {
        if self.cursor.looking_at("$((") {
            self.cursor.skip(ARITHMETIC_OPEN_BYTES);
            return self.arithmetic(start);
        }
        if self.cursor.looking_at("$(") {
            self.cursor.skip(COMMAND_SUBSTITUTION_OPEN_BYTES);
            return self.code(true);
        }
        if self.cursor.looking_at("${") {
            self.cursor.skip(PARAMETER_OPEN_BYTES);
            return self.parameter(start);
        }
        if self.cursor.looking_at("$'") {
            self.cursor.skip(ESCAPED_STRING_OPEN_BYTES);
            return self
                .cursor
                .escaped_until(b'\'', start, "an unterminated single-quoted string");
        }
        self.cursor.skip(1);
        Ok(())
    }

    /// Read an arithmetic expansion whose `$((` has been read, up to and past the `))` that closes it.
    fn arithmetic(&mut self, start: usize) -> Result<(), Error> {
        let mut depth = 0_usize;
        loop {
            match self.cursor.peek(0) {
                None => return Err(Cursor::error(start, "an unterminated arithmetic expansion")),
                Some(b'(') => {
                    depth = depth.saturating_add(1);
                    self.cursor.skip(1);
                },
                Some(b')') if depth == 0 && self.cursor.peek(1) == Some(b')') => {
                    self.cursor.skip(ARITHMETIC_CLOSE_BYTES);
                    return Ok(());
                },
                Some(b')') => {
                    depth = depth.saturating_sub(1);
                    self.cursor.skip(1);
                },
                Some(_) => self.word_part()?,
            }
        }
    }

    /// Read a parameter expansion whose `${` has been read, up to and past the `}` that closes it.
    fn parameter(&mut self, start: usize) -> Result<(), Error> {
        let mut depth = 1_usize;
        loop {
            match self.cursor.peek(0) {
                None => return Err(Cursor::error(start, "an unterminated parameter expansion")),
                Some(b'{') => {
                    depth = depth.saturating_add(1);
                    self.cursor.skip(1);
                },
                Some(b'}') => {
                    depth = depth.saturating_sub(1);
                    self.cursor.skip(1);
                    if depth == 0 {
                        return Ok(());
                    }
                },
                Some(_) => self.word_part()?,
            }
        }
    }

    /// Read a here-document operator and the word after it, and hold the delimiter until the line ends.
    fn operator(&mut self) -> Result<(), Error> {
        let at = self.cursor.at();
        self.cursor.skip(HERE_DOCUMENT_OPERATOR_BYTES);
        let strip_tabs = self.cursor.peek(0) == Some(b'-');
        if strip_tabs {
            self.cursor.skip(1);
        }
        while matches!(self.cursor.peek(0), Some(b' ' | b'\t')) {
            self.cursor.skip(1);
        }
        let mut delimiter = String::new();
        while let Some(character) = self.cursor.char_at(0) {
            match character {
                ' ' | '\t' | '\n' | ';' | '&' | '|' | '<' | '>' | '(' | ')' => break,
                '\'' | '"' => {
                    self.cursor.skip(1);
                    while let Some(inside) = self.cursor.char_at(0) {
                        self.cursor.bump();
                        if inside == character {
                            break;
                        }
                        delimiter.push(inside);
                    }
                },
                '\\' => {
                    self.cursor.skip(1);
                    if let Some(escaped) = self.cursor.char_at(0) {
                        delimiter.push(escaped);
                        self.cursor.bump();
                    }
                },
                _ => {
                    delimiter.push(character);
                    self.cursor.bump();
                },
            }
        }
        if delimiter.is_empty() {
            return Err(Cursor::error(at, "a here-document with no delimiter"));
        }
        self.pending.push(HereDocument {
            delimiter,
            strip_tabs,
            at,
        });
        Ok(())
    }

    /// Read the bodies of the here-documents opened on the line just ended, each up to and past its delimiter line.
    fn bodies(&mut self) -> Result<(), Error> {
        for document in std::mem::take(&mut self.pending) {
            loop {
                if self.cursor.done() {
                    return Err(Cursor::error(document.at, "an unterminated here-document"));
                }
                let line = self.cursor.at();
                self.cursor.skip_to_line_end();
                let text = self.cursor.text_since(line);
                let text = if document.strip_tabs {
                    text.trim_start_matches('\t')
                } else {
                    text
                };
                let ended = text == document.delimiter;
                if !self.cursor.done() {
                    self.cursor.skip(1);
                }
                if ended {
                    break;
                }
            }
        }
        Ok(())
    }
}

/// Whether the `#` at the cursor begins a word: it opens the source, or follows a blank, a line feed or an operator character.
fn begins_a_word(cursor: &Cursor<'_>) -> bool {
    cursor.previous().is_none_or(|before| {
        matches!(
            before,
            ' ' | '\t' | '\n' | ';' | '&' | '|' | '(' | ')' | '<' | '>'
        )
    })
}

/// The keys a `shellcheck` directive sets, as `shellcheck` names them.
const SHELLCHECK_KEYS: [&str; 6] = [
    "disable",
    "enable",
    "source",
    "source-path",
    "shell",
    "external-sources",
];

/// Whether a comment is one this gate keeps: the `#!` line at the start of the source, or, where the comment is `alone` on its line, a directive `shellcheck` or `reuse lint` reads.
fn kept(comment: &str, start: usize, alone: bool) -> bool {
    if start == 0 && comment.starts_with("#!") {
        return true;
    }
    let Some(text) = comment.strip_prefix('#').map(str::trim) else {
        return false;
    };
    alone && (matches!(text, "REUSE-IgnoreStart" | "REUSE-IgnoreEnd") || directive(text))
}

/// Whether `text`, a comment without its `#`, is a `shellcheck` directive and nothing else: the word `shellcheck`, then one or more `key=value` items whose keys are `SHELLCHECK_KEYS` and whose values are not empty.
fn directive(text: &str) -> bool {
    let mut words = text.split_whitespace();
    if words.next() != Some("shellcheck") {
        return false;
    }
    let mut items = words.peekable();
    items.peek().is_some()
        && items.all(|item| {
            item.split_once('=')
                .is_some_and(|(key, value)| SHELLCHECK_KEYS.contains(&key) && !value.is_empty())
        })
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
    fn a_comment_is_reported_and_the_directives_are_kept() {
        let source = "#!/bin/sh\n# a\nset -eu # b\n  # c\n# shellcheck disable=SC2016\n# REUSE-IgnoreStart\n# REUSE-IgnoreEnd\n#!/bin/sh again\n";
        assert_eq!(comments(source), ["# a", "# b", "# c", "#!/bin/sh again"]);
    }

    #[test]
    fn a_directive_is_its_items_alone_on_its_line() {
        let kept = "# shellcheck disable=SC2016,SC2086\n  #shellcheck source=/dev/null shell=sh\n# shellcheck enable=all source-path=SCRIPTDIR external-sources=true\n";
        assert!(comments(kept).is_empty(), "{:?}", comments(kept));
        for directive in [
            "# shellcheck is annoying, this works around it\n",
            "# shellcheck disable=SC2086 # the reason\n",
            "cmd # shellcheck disable=SC2086\n",
            "cmd # REUSE-IgnoreStart\n",
            "# shellcheck\n",
            "# shellcheck disable=\n",
            "# shellcheck severity=error\n",
            "## shellcheck disable=SC2086\n",
            "# shellcheckers disable=SC2086\n",
        ] {
            assert_eq!(comments(directive).len(), 1, "{directive}");
        }
    }

    #[test]
    fn a_hash_that_begins_no_word_opens_no_comment() {
        let source = "echo $# ${#x} ${x#y} ${x##*/} a#b \\# '# a' \"# b\" $'# \\' c' `echo #` $((1 << 2)) $(( (1) )) \"${x:-#}\" \"$(echo \"#\")\"\n";
        assert!(comments(source).is_empty(), "{:?}", comments(source));
    }

    #[test]
    fn a_comment_inside_a_command_substitution_is_a_comment() {
        assert_eq!(
            comments("x=$(echo a # inside\n(b)\n)\ny=\"$(c)\" # after\n"),
            ["# inside", "# after"]
        );
    }

    #[test]
    fn a_here_document_body_is_not_code() {
        let source = "cat <<EOF\n# a\nEOF\ncat <<-'END' <<\"X\"\n\t# b\n\tEND\n# c\nX\ncat <<\\Y; echo z # d\n# e\nY\ncat <<< '# f' # g\n";
        assert_eq!(comments(source), ["# d", "# g"]);
    }

    #[test]
    fn what_is_never_closed_is_an_error() {
        for (source, what) in [
            ("echo '", "an unterminated single-quoted string"),
            ("echo \"", "an unterminated double-quoted string"),
            ("echo `", "an unterminated backquote"),
            ("echo $(a", "an unterminated command substitution"),
            ("echo $((1", "an unterminated arithmetic expansion"),
            ("echo ${a", "an unterminated parameter expansion"),
            ("echo $'a", "an unterminated single-quoted string"),
            ("cat <<EOF\na\n", "an unterminated here-document"),
            ("cat << ;\n", "a here-document with no delimiter"),
        ] {
            assert_eq!(
                refused(source).map_err(|error| error.what),
                Err(what),
                "{source}"
            );
        }
    }
}
