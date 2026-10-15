// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The SPDX header every source file opens with, in the one form each comment syntax spells it.
//!
//! It is three lines: the copyright holder, an empty comment, and the license expression, which is the block most of the tree was already written with.
//! Each line is a comment of its own, so the syntax that has only block comments closes one on every line and spells the empty one `(* *)`.
//! A shell script and a Racket module may put one line before it, because theirs has to come first: the `#!` line and the `#lang` line.
//!
//! The two tags are spelled in two pieces below, so that `reuse lint`, which reads every tag in a file as a statement about that file, does not read these as statements about this one.

use std::ops::Range;

use super::Language;

/// What the copyright line says after its comment marker.
const COPYRIGHT: &str = concat!("SPDX-", "FileCopyrightText: 2026 jlreq contributors");

/// What the license line says after its comment marker.
const LICENSE: &str = concat!("SPDX-", "License-Identifier: MIT OR Apache-2.0");

/// How one comment syntax writes a line of the header.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Marker {
    /// `// text`, and `//` alone for the empty line.
    Slashes,
    /// `# text`, and `#` alone.
    Hash,
    /// `;; text`, and `;;` alone.
    Semicolons,
    /// `-- text`, and `--` alone.
    Dashes,
    /// `(* text *)`, and `(* *)` for the empty comment.
    Parenthesized,
}

impl Marker {
    /// One line of the header, without its line feed: `text` inside this syntax's comment, or the empty comment when `text` is empty.
    fn line(self, text: &str) -> String {
        let (open, close) = match self {
            Self::Slashes => ("//", ""),
            Self::Hash => ("#", ""),
            Self::Semicolons => (";;", ""),
            Self::Dashes => ("--", ""),
            Self::Parenthesized => ("(*", " *)"),
        };
        if text.is_empty() {
            format!("{open}{close}")
        } else {
            format!("{open} {text}{close}")
        }
    }

    /// The whole header in this syntax, each of its three lines ended by a line feed.
    pub(super) fn header(self) -> String {
        let mut header = String::new();
        for text in [COPYRIGHT, "", LICENSE] {
            header.push_str(&self.line(text));
            header.push('\n');
        }
        header
    }
}

impl Language {
    /// How this language's header lines are written.
    const fn marker(self) -> Marker {
        match self {
            Self::Rust => Marker::Slashes,
            Self::OCaml => Marker::Parenthesized,
            Self::Racket => Marker::Semicolons,
            Self::Haskell | Self::Lean => Marker::Dashes,
            Self::Shell => Marker::Hash,
        }
    }

    /// How the one line that may come before the header begins, in the languages that have one.
    const fn prelude(self) -> Option<&'static str> {
        match self {
            Self::Racket => Some("#lang "),
            Self::Shell => Some("#!"),
            Self::Rust | Self::OCaml | Self::Haskell | Self::Lean => None,
        }
    }
}

/// The byte range of the header in `source`, line feeds included, when the file opens with it.
///
/// It opens the file, or follows the file's first line where that line is the language's prelude.
/// A header in any other form, or in any other place, is not one: the gate reports the file, and counts the lines it wrote instead as the comments they then are.
pub(super) fn span(language: Language, source: &str) -> Option<Range<usize>> {
    let start = match language.prelude() {
        Some(prelude) if source.starts_with(prelude) => source
            .find('\n')
            .map_or(source.len(), |at| at.saturating_add(1)),
        _ => 0,
    };
    let header = language.marker().header();
    source
        .get(start..)?
        .starts_with(&header)
        .then(|| start..start.saturating_add(header.len()))
}

#[cfg(test)]
mod tests {
    use super::{COPYRIGHT, LICENSE, Marker, span};
    use crate::comments::Language;

    #[test]
    fn every_syntax_writes_the_same_three_lines() {
        assert_eq!(
            Marker::Slashes.header(),
            format!("// {COPYRIGHT}\n//\n// {LICENSE}\n")
        );
        assert_eq!(
            Marker::Hash.header(),
            format!("# {COPYRIGHT}\n#\n# {LICENSE}\n")
        );
        assert_eq!(
            Marker::Semicolons.header(),
            format!(";; {COPYRIGHT}\n;;\n;; {LICENSE}\n")
        );
        assert_eq!(
            Marker::Dashes.header(),
            format!("-- {COPYRIGHT}\n--\n-- {LICENSE}\n")
        );
        assert_eq!(
            Marker::Parenthesized.header(),
            format!("(* {COPYRIGHT} *)\n(* *)\n(* {LICENSE} *)\n")
        );
    }

    #[test]
    fn the_header_opens_the_file_or_follows_its_prelude() {
        let rust = format!("{}\nfn f() {{}}\n", Marker::Slashes.header());
        assert_eq!(
            span(Language::Rust, &rust),
            Some(0..Marker::Slashes.header().len())
        );
        let script = format!("#!/bin/sh\n{}\nset -eu\n", Marker::Hash.header());
        let found = span(Language::Shell, &script).expect("the header follows the #! line");
        assert_eq!(found.start, 10);
        assert_eq!(script.get(found), Some(Marker::Hash.header().as_str()));
        let module = format!("#lang racket/base\n{}", Marker::Semicolons.header());
        assert_eq!(
            span(Language::Racket, &module).map(|header| header.start),
            Some(18)
        );
        let bare = Marker::Hash.header();
        assert_eq!(span(Language::Shell, &bare), Some(0..bare.len()));
    }

    #[test]
    fn a_header_in_another_form_or_place_is_not_the_header() {
        let two_lines = format!("// {COPYRIGHT}\n// {LICENSE}\n");
        assert_eq!(span(Language::Rust, &two_lines), None);
        let late = format!("\n{}", Marker::Slashes.header());
        assert_eq!(span(Language::Rust, &late), None);
        let foreign = Marker::Slashes.header();
        assert_eq!(span(Language::OCaml, &foreign), None);
        let prelude_elsewhere = format!("#!/bin/sh\n{}", Marker::Slashes.header());
        assert_eq!(span(Language::Rust, &prelude_elsewhere), None);
        let unterminated = Marker::Dashes.header();
        let cut = unterminated.trim_end();
        assert_eq!(span(Language::Lean, cut), None);
        assert_eq!(
            span(Language::Haskell, &unterminated),
            Some(0..unterminated.len())
        );
    }
}
