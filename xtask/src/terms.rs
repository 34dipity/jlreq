// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The terminology table: one derivation of the `derive` gate.
//!
//! `crate::derive` is stage 1 of the specification data pipeline and this module is one entry in its registry, reading Appendix G — the glossary — of the ReSpec-rendered snapshot vendored at `spec/snapshot/index.html` into `spec/derived/terms.tsv`.
//!
//! Everything else about a derived file — that it is not to be edited, which sources it was read from and their digests, byte identity on a second run — is the frame's, so this module is the reading and nothing else.
//!
//! # Why this table exists
//!
//! `CONTRIBUTING.md` requires Japanese terms of art to be used as loanwords with the kanji beside them, and `typos.toml`'s allowlist states of its own entries that "every entry is a term the specification chose, not a word this project misspelled".
//! Both were sentences no gate could read.
//! The glossary is the document's own answer to the same question — it publishes, for every term it defines, the English name, the Japanese, the romanization and the kana — so deriving it turns those two sentences into a table `vocabulary` can hold the repository against.
//!
//! It was not a hypothetical gap.
//! §3.7.2 is "Furiwake Processing", `term.furiwake` romanizes 振分け as `furiwake`, and `spec/derived/anchors.tsv` and `spec/derived/rules.tsv` — both generated from this same snapshot — carried `furiwake_processing` and `FURIWAKE_PROCESSING` while the handwritten implementation,
//! its public API, its error codes, its published protocol schema and both reference engines all spelled the construct `furawake`.
//! The generated half of the repository and the handwritten half disagreed about a word for the whole of 0.1.0's development, in one case two consecutive lines of one file apart, and nothing compared them.
//!
//! # The shape this reads
//!
//! Appendix G renders each term as one table row of four cells, and all 182 of them have the same shape:
//!
//! ```text
//! <tr id="term.furiwake">
//!   <td>furiwake</td>          the English term
//!   <td>振分け</td>             the Japanese
//!   <td>furiwake<br>ふりわけ</td> the romanization, then the kana
//!   <td> … the definition in both locales … </td>
//! </tr>
//! ```
//!
//! The definition cell is deliberately not read.
//! It is prose in two locales and `rules.tsv` already carries the document's sentences; what this table is for is the *spelling* of a term, and a definition would only make the rows long enough to stop being scannable.
//!
//! # The folded key, and why the table carries one
//!
//! The glossary romanizes with macrons — 割注 is `warichū`, 縦中横 is `tate chū yoko`,
//! 行取り is `gyōdori` — and no identifier in this workspace can hold one.
//! A comparison that comes down to "is this identifier the specification's spelling" therefore needs a form both sides can be written in, so every row carries the romanization twice: once exactly as the document prints it, and once folded to the ASCII a Rust identifier, an error code, a JSON enumerator or a file name can actually be spelled in.
//!
//! Folding is the whole of: a macron vowel becomes its bare vowel, the text is lowercased,
//! and the separators the document uses between the words of a romanization — spaces —
//! are removed.
//! `warichū` folds to `warichu`, `tate chū yoko` to `tatechuyoko`, and `gurūpu rubi` to `gurupurubi`.
//! Nothing else is normalized, because anything more would start deciding that two spellings are the same word, which is the judgment this table exists to take away from the reader.
//!
//! The words of a romanization are emitted too, in their own column.
//! A term of art is routinely used as the head of a compound the glossary lists but not on its own — ぶら下げ appears only inside `burasage gumi`, 禁則 only inside `gyōmatsu kinsoku` and `gyōtō kinsoku` — and `burasage` and `kinsoku` are the spellings this workspace writes.
//! A gate matching whole keys alone would report both as inventions.
//!
//! # Hand-rolled, on purpose
//!
//! A hand-rolled reader, like `inventory`'s scanner and `generate`'s: the only dependencies `xtask` has are the Rust reader in `crate::syntax`, and Appendix G is not Rust.
//! It understands the one shape Appendix G is written in and refuses everything else, because a scanner that skipped what it did not recognize would be exactly the silent drop this gate exists to prevent.
//!
//! See `docs/design/generation.md`, `docs/adr/0009` and `docs/vocabulary.toml`.

use std::collections::BTreeSet;

use crate::derive::Derivation;
use crate::specification::SpecificationError;

/// The vendored rendering of the published document.
const SNAPSHOT: &str = "spec/snapshot/index.html";

/// How many terms Appendix G defines.
///
/// Measured against the vendored snapshot.
/// A revision that adds or drops a term fails this derivation rather than regenerating quietly, which is the same refusal every other reading of this document makes.
const TERM_COUNT: usize = 182;

/// The glossary: every term the specification defines, with its own spelling of it.
pub(crate) const TERMS: Derivation = Derivation {
    sources: &[SNAPSHOT],
    reader: &["xtask/src/terms.rs"],
    output: "spec/derived/terms.tsv",
    caption: "Every term Appendix G defines, in document order, with the English name, the \
              Japanese, the romanization the document prints, that romanization folded to \
              ASCII, and the kana.",
    read: read_terms,
};

/// One glossary row.
#[derive(Debug)]
struct Term {
    /// The anchor id, without the `term.` prefix the document gives every one of them.
    anchor: String,
    /// The English name, from the first cell.
    english: String,
    /// The Japanese, from the second cell.
    japanese: String,
    /// The romanization exactly as the document prints it, macrons included.
    romaji: String,
    /// That romanization folded to ASCII and stripped of separators.
    key: String,
    /// The folded words of that romanization, space separated, when it has more than one.
    words: String,
    /// The kana, from the second half of the third cell.
    kana: String,
}

/// Read the glossary out of the published rendering.
fn read_terms(sources: &[String]) -> Result<String, SpecificationError> {
    let terms = terms(only(sources)?)?;
    let mut out = String::from("anchor\tenglish\tjapanese\tromaji\tkey\twords\tkana\n");
    out.push_str(&explanation(&[
        "`romaji` is the document's own romanization, macrons and all. `key` is that",
        "romanization folded to the ASCII an identifier, an error code, a JSON enumerator",
        "or a file name can be spelled in: a macron vowel becomes its bare vowel, the text",
        "is lowercased, and the spaces between words are removed.",
        "",
        "`words` holds the folded words of a multi-word romanization, because a term of art",
        "is routinely written on its own where the glossary lists it only as the head of a",
        "compound: ぶら下げ appears here only inside `burasage gumi`, and 禁則 only inside",
        "`gyōmatsu kinsoku` and `gyōtō kinsoku`.",
        "",
        "The definition cell is deliberately not read. spec/derived/rules.tsv already",
        "carries the document's sentences; this table carries its spellings.",
    ]));
    for term in &terms {
        out.push_str(&row(&[
            &term.anchor,
            &term.english,
            &term.japanese,
            &term.romaji,
            &term.key,
            &term.words,
            &term.kana,
        ])?);
    }
    Ok(out)
}

/// Every glossary row of the document, in document order.
fn terms(html: &str) -> Result<Vec<Term>, SpecificationError> {
    let mut terms = Vec::new();
    let mut violations = Vec::new();
    let mut seen = BTreeSet::new();
    let mut rest = html;

    while let Some(start) = rest.find(ROW_MARKER) {
        let after = &rest[start.saturating_add(ROW_MARKER.len())..];
        let Some(quote) = after.find('"') else {
            violations.push("a term row opens an anchor it never closes".to_owned());
            break;
        };
        let anchor = &after[..quote];
        let Some(end) = after[quote..].find(ROW_END) else {
            violations.push(format!("the row of `term.{anchor}` is never closed"));
            break;
        };
        let body = &after[quote..quote.saturating_add(end)];
        match term(anchor, body) {
            Ok(term) => {
                if !seen.insert(term.anchor.clone()) {
                    violations.push(format!("`term.{anchor}` is defined twice"));
                }
                terms.push(term);
            },
            Err(finding) => violations.push(finding.to_string()),
        }
        rest = after;
    }

    if terms.len() != TERM_COUNT {
        violations.push(format!(
            "Appendix G defines {found} term(s); this reading is written against {TERM_COUNT}. \
             A revision that adds or drops a term is a change to the vocabulary this \
             repository is held to, so it is reported rather than absorbed",
            found = terms.len()
        ));
    }

    if violations.is_empty() {
        Ok(terms)
    } else {
        Err(violations.join("\n  ").into())
    }
}

/// What opens a glossary row, and what closes one.
const ROW_MARKER: &str = "<tr id=\"term.";
/// The end of a table row.
const ROW_END: &str = "</tr>";

/// Read one glossary row's four cells.
fn term(anchor: &str, body: &str) -> Result<Term, SpecificationError> {
    let cells = cells(body);
    let [english, japanese, reading, ..] = cells.as_slice() else {
        return Err(format!(
            "`term.{anchor}` has {count} cell(s); every glossary row has four",
            count = cells.len()
        )
        .into());
    };
    let (romaji, kana) = match reading.split_once("<br>") {
        Some((romaji, kana)) => (text(romaji), text(kana)),
        None => (text(reading), String::new()),
    };
    if english.is_empty() || japanese.is_empty() || romaji.is_empty() {
        return Err(format!(
            "`term.{anchor}` leaves its English name, its Japanese or its romanization empty"
        )
        .into());
    }
    let key = fold(&romaji);
    let words = words(&romaji);
    Ok(Term {
        anchor: anchor.to_owned(),
        english: text(english),
        japanese: text(japanese),
        romaji,
        key,
        words,
        kana,
    })
}

/// The text of every top-level `<td>` of one row, in order.
fn cells(body: &str) -> Vec<String> {
    let mut cells = Vec::new();
    let mut rest = body;
    while let Some(start) = rest.find("<td>") {
        let after = &rest[start.saturating_add("<td>".len())..];
        let Some(end) = after.find("</td>") else {
            break;
        };
        cells.push(after[..end].to_owned());
        rest = &after[end..];
    }
    cells
}

/// One cell's text: its markup removed, its entities resolved, collapsed to one line.
fn text(cell: &str) -> String {
    let mut out = String::new();
    let mut depth = 0_usize;
    for character in cell.chars() {
        match character {
            '<' => depth = depth.saturating_add(1),
            '>' => depth = depth.saturating_sub(1),
            _ if depth == 0 => out.push(character),
            _ => {},
        }
    }
    let out = out
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&nbsp;", " ");
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// A romanization folded to the ASCII an identifier can be spelled in.
///
/// A macron vowel becomes its bare vowel, the text is lowercased, and the spaces between words are removed.
/// Nothing else: a fold that did more would start deciding that two spellings are the same word, which is the judgment this table exists to take away.
fn fold(romaji: &str) -> String {
    romaji
        .chars()
        .filter_map(|character| match character {
            'ā' | 'Ā' => Some('a'),
            'ē' | 'Ē' => Some('e'),
            'ī' | 'Ī' => Some('i'),
            'ō' | 'Ō' => Some('o'),
            'ū' | 'Ū' => Some('u'),
            ' ' | '-' | '\'' | '’' => None,
            _ => Some(character.to_ascii_lowercase()),
        })
        .collect()
}

/// The folded words of a multi-word romanization, space separated.
///
/// Empty when the romanization is one word, because a column repeating `key` would say nothing and a reader would have to compare the two to learn that.
fn words(romaji: &str) -> String {
    const MULTIWORD_MINIMUM: usize = 2;
    let words: Vec<String> = romaji
        .split([' ', '-'])
        .filter(|word| !word.is_empty())
        .map(fold)
        .collect();
    if words.len() < MULTIWORD_MINIMUM {
        return String::new();
    }
    words.join(" ")
}

/// The one source this derivation reads.
fn only(sources: &[String]) -> Result<&str, SpecificationError> {
    match sources {
        [one] => Ok(one.as_str()),
        _ => Err(format!(
            "this derivation reads {SNAPSHOT} and nothing else; it was handed {count} \
             source(s)",
            count = sources.len()
        )
        .into()),
    }
}

/// A comment block, written under the column line rather than above it.
///
/// Every reader of a derived table skips a comment wherever it appears, and one of them takes the first line it does not skip as the header, so a comment block above the column line would hand it the column line itself as a row.
fn explanation(lines: &[&str]) -> String {
    let mut text = String::new();
    for line in lines {
        text.push('#');
        if !line.is_empty() {
            text.push(' ');
            text.push_str(line);
        }
        text.push('\n');
    }
    text
}

/// One row: the fields, tab separated.
///
/// A field holding a tab or a newline would silently become two rows or two fields, so it is refused.
/// Nothing this module extracts can hold either — every string is collapsed to one line first — which is why this is a check rather than an escape.
fn row(fields: &[&str]) -> Result<String, SpecificationError> {
    if let Some(broken) = fields
        .iter()
        .find(|field| field.contains('\t') || field.contains('\n'))
    {
        return Err(format!(
            "`{broken}` holds a tab or a newline, and a tab-separated field is one line"
        )
        .into());
    }
    let mut line = fields.join("\t");
    line.push('\n');
    Ok(line)
}

#[cfg(test)]
mod tests {
    use super::{TERM_COUNT, cells, fold, term, terms, text, words};
    use crate::shared;
    use std::fs;

    const ROW: &str = concat!(
        "<td>furiwake</td>\n",
        "<td>振分け</td>\n",
        "<td>furiwake<br>ふりわけ</td>\n",
        "<td><p its-locale-filter-list=\"en\" lang=\"en\">A method.</p></td>\n",
    );

    #[test]
    fn a_glossary_row_yields_five_facts_and_the_definition_is_left_alone() {
        let read = term("furiwake", ROW).expect("the row has the shape every row has");
        assert_eq!(read.anchor, "furiwake");
        assert_eq!(read.english, "furiwake");
        assert_eq!(read.japanese, "振分け");
        assert_eq!(read.romaji, "furiwake");
        assert_eq!(read.key, "furiwake");
        assert_eq!(read.kana, "ふりわけ");

        assert_eq!(read.words, "");
    }

    #[test]
    fn a_macron_romanization_folds_and_keeps_its_own_words() {
        let row = concat!(
            "<td>tate-chu-yoko</td><td>縦中横</td><td>tate chū yoko<br>たてちゅうよこ</td>",
            "<td><p>x</p></td>",
        );
        let read = term("tate-chu-yoko", row).expect("the row has the shape every row has");
        assert_eq!(read.romaji, "tate chū yoko");
        assert_eq!(read.key, "tatechuyoko");
        assert_eq!(read.words, "tate chu yoko");
    }

    #[test]
    fn a_row_missing_a_cell_is_reported_rather_than_read_half_way() {
        let row = "<td>x</td><td>y</td>";
        let found = term("x", row).expect_err("two cells is not a glossary row");
        assert!(found.contains("term.x"), "{found}");
    }

    #[test]
    fn a_row_with_an_empty_cell_is_reported() {
        let row = "<td>x</td><td></td><td>x<br>x</td><td><p>d</p></td>";
        let found = term("x", row).expect_err("an empty Japanese cell is not a term");
        assert!(found.contains("term.x"), "{found}");
    }

    #[test]
    fn cell_text_drops_markup_resolves_entities_and_collapses_to_one_line() {
        assert_eq!(text("<span class=\"i\">a</span>  b\nc"), "a b c");
        assert_eq!(text("a &amp; b"), "a & b");
        assert_eq!(cells(ROW).len(), 4);
    }

    #[test]
    fn folding_is_macrons_case_and_separators_and_nothing_else() {
        assert_eq!(fold("gurūpu rubi"), "gurupurubi");
        assert_eq!(fold("Kihon Hanmen"), "kihonhanmen");
        assert_eq!(fold("sō rubi"), "sorubi");
        assert_eq!(words("kihon hanmen"), "kihon hanmen");
        assert_eq!(words("jidori"), "");
    }

    #[test]
    fn the_vendored_snapshot_still_defines_the_terms_this_reading_is_written_against() {
        let root = shared::workspace_root().expect("the workspace root is locatable");
        let html = fs::read_to_string(root.join(SNAPSHOT)).expect("the snapshot is readable");
        let read = terms(&html).expect("Appendix G has the shape this module reads");
        assert_eq!(read.len(), TERM_COUNT);

        let furiwake = read
            .iter()
            .find(|term| term.anchor == "furiwake")
            .expect("Appendix G defines term.furiwake");
        assert_eq!(furiwake.japanese, "振分け");
        assert_eq!(furiwake.romaji, "furiwake");
        assert_eq!(furiwake.key, "furiwake");

        let warichu = read
            .iter()
            .find(|term| term.anchor == "warichu")
            .expect("Appendix G defines term.warichu");
        assert_eq!(warichu.romaji, "warichū");
        assert_eq!(warichu.key, "warichu");
    }

    #[test]
    fn every_anchor_is_defined_once() {
        let root = shared::workspace_root().expect("the workspace root is locatable");
        let html = fs::read_to_string(root.join(SNAPSHOT)).expect("the snapshot is readable");
        let read = terms(&html).expect("Appendix G has the shape this module reads");
        let mut anchors: Vec<&str> = read.iter().map(|term| term.anchor.as_str()).collect();
        anchors.sort_unstable();
        let count = anchors.len();
        anchors.dedup();
        assert_eq!(anchors.len(), count, "an anchor is defined twice");
    }

    use super::SNAPSHOT;
}
