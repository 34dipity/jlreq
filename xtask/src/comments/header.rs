// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The SPDX header every source file opens with, as each comment syntax spells it.
//!
//! It is the copyright holder and the license expression, with or without an empty comment between them.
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

    /// One comment for each text, each ended by a line feed.
    fn lines<const COUNT: usize>(self, texts: [&str; COUNT]) -> String {
        texts.map(|text| format!("{}\n", self.line(text))).concat()
    }

    /// The whole header in this syntax, with an empty comment between its two tags.
    pub(super) fn header(self) -> String {
        self.lines([COPYRIGHT, "", LICENSE])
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
        Some(prelude) if source.starts_with(prelude) => source.split_inclusive('\n').next()?.len(),
        _ => 0,
    };
    let marker = language.marker();
    let rest = source.get(start..)?;
    let separated = marker.header();
    let adjoining = marker.lines([COPYRIGHT, LICENSE]);
    let found = [separated, adjoining]
        .into_iter()
        .find(|header| rest.starts_with(header))?;
    Some(start..start.checked_add(found.len())?)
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
    fn the_empty_comment_of_a_header_is_optional() {
        let rust = format!("// {COPYRIGHT}\n// {LICENSE}\n");
        assert_eq!(span(Language::Rust, &rust), Some(0..rust.len()));
        let module = format!("#lang racket/base\n;; {COPYRIGHT}\n;; {LICENSE}\n");
        assert_eq!(span(Language::Racket, &module), Some(18..module.len()));
        let reversed = format!("// {LICENSE}\n// {COPYRIGHT}\n");
        assert_eq!(span(Language::Rust, &reversed), None);
    }

    #[test]
    fn a_header_in_another_form_or_place_is_not_the_header() {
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
