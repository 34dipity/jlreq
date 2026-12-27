// SPDX-FileCopyrightText: 2026 jlreq contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Combining marks added in different Unicode releases distinguish the data each operation uses.

mod boundary_support;
mod equality_support;
mod options_support;

use boundary_support::FixtureError;
use equality_support::ensure_eq;

use icu_segmenter::options::{
    LineBreakOptions, SentenceBreakInvariantOptions, WordBreakInvariantOptions,
};
use icu_segmenter::{GraphemeClusterSegmenter, LineSegmenter, SentenceSegmenter, WordSegmenter};
use options_support::layout_options;
use unicode_bidi::{BidiClass, UNICODE_VERSION, bidi_class};

const MARKS: [(char, u8, BidiClass); 5] = [
    ('\u{0301}', 230, BidiClass::NSM),
    ('\u{10efd}', 220, BidiClass::NSM),
    ('\u{10efc}', 0, BidiClass::NSM),
    ('\u{1acf}', 230, BidiClass::L),
    ('\u{1ade}', 230, BidiClass::L),
];

#[test]
fn text_operations_recognize_marks_from_different_unicode_releases() {
    assert_eq!(UNICODE_VERSION, (16, 0, 0));
    let graphemes = GraphemeClusterSegmenter::new();
    let lines = LineSegmenter::new_auto(LineBreakOptions::default());
    let words = WordSegmenter::new_auto(WordBreakInvariantOptions::default());
    let sentences = SentenceSegmenter::new(SentenceBreakInvariantOptions::default());
    for (mark, combining, bidi) in MARKS {
        assert_eq!(bidi_class(mark), bidi);
        assert_eq!(
            harfrust::unicode::combining_class(u32::from(mark)),
            combining
        );
        let word = format!("a{mark}b");
        let sentence = format!("A. {mark}B");
        let ideographs = format!("月{mark}日");
        let added_in_eighteen = mark == '\u{1ade}';
        assert_eq!(
            graphemes.segment_str(&word).nth(1) == Some(1),
            added_in_eighteen
        );
        assert_eq!(
            words.segment_str(&word).nth(1) == Some(1),
            added_in_eighteen
        );
        assert_eq!(
            sentences.segment_str(&sentence).nth(1) == Some(3),
            added_in_eighteen
        );
        assert_eq!(
            lines.segment_str(&ideographs).nth(1) == Some('月'.len_utf8()),
            !matches!(mark, '\u{0301}' | '\u{10efd}')
        );
    }
}

fn interval(bounds: &[usize], byte: usize) -> Option<std::ops::Range<usize>> {
    bounds
        .iter()
        .zip(bounds.iter().skip(1))
        .map(|(&start, &end)| start..end)
        .find(|range| range.contains(&byte))
}

#[test]
fn editing_ranges_use_unicode_seventeen_at_every_byte() -> Result<(), FixtureError> {
    let mut fonts = jlreq::FontLibrary::new();
    fonts.register_font(font_test_data::NOTO_SANS_JP_CFF)?;
    for (mark, graphemes, words, sentences) in [
        ('\u{0301}', &[0, 3, 4][..], &[0, 4][..], &[0, 5, 6][..]),
        ('\u{10efd}', &[0, 5, 6], &[0, 6], &[0, 7, 8]),
        ('\u{10efc}', &[0, 5, 6], &[0, 6], &[0, 7, 8]),
        ('\u{1acf}', &[0, 4, 5], &[0, 5], &[0, 6, 7]),
        ('\u{1ade}', &[0, 1, 4, 5], &[0, 1, 4, 5], &[0, 3, 7]),
    ] {
        let word = format!("a{mark}b");
        let sentence = format!("A. {mark}B");
        let options = layout_options(240.0, 16.0)?;
        let editing = jlreq::layout(&word, &fonts, options.clone())?;
        let prose = jlreq::layout(&sentence, &fonts, options)?;
        for byte in 0..=word.len() {
            let next = graphemes.iter().copied().find(|&n| n > byte);
            let previous = graphemes.iter().rev().copied().find(|&n| n < byte);
            ensure_eq!(editing.next_grapheme_boundary(byte), next);
            ensure_eq!(editing.prev_grapheme_boundary(byte), previous);
            ensure_eq!(editing.word_range_at(byte), interval(words, byte));
        }
        for byte in 0..=sentence.len() {
            ensure_eq!(prose.sentence_range_at(byte), interval(sentences, byte));
        }
    }
    Ok(())
}
