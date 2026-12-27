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

#[test]
fn a_percent_sign_after_thai_follows_the_selected_line_segmenter() -> Result<(), FixtureError> {
    let source = "\u{0e44}\u{0e17}\u{0e22}%";
    let breaks: Vec<_> = LineSegmenter::new_auto(LineBreakOptions::default())
        .segment_str(source)
        .collect();
    if !matches!(breaks.as_slice(), [0, 9, 10] | [0, 10]) {
        return Err(FixtureError::Mismatch(format!(
            "unexpected Thai line boundaries {breaks:?}"
        )));
    }
    let mut fonts = jlreq::FontLibrary::new();
    fonts.register_font(font_test_data::NOTO_SANS_JP_CFF)?;
    let layout = jlreq::layout(source, &fonts, layout_options(8.0, 16.0)?)?;
    let actual: Vec<_> = layout
        .lines_in_source_order()
        .map(jlreq::TextLine::range)
        .collect();
    let expected: Vec<_> = breaks
        .iter()
        .zip(breaks.iter().skip(1))
        .map(|(&start, &end)| start..end)
        .collect();
    ensure_eq!(actual, expected);
    Ok(())
}

#[test]
fn line_breaks_stay_outside_graphemes_in_both_writing_modes() -> Result<(), FixtureError> {
    let mut fonts = jlreq::FontLibrary::new();
    fonts.register_font(font_test_data::NOTO_SANS_JP_CFF)?;
    for (mark, _, _) in MARKS {
        let sample = format!("月{mark}日");
        let start = '月'.len_utf8();
        let after = format!("月{mark}").len();
        let separate = mark == '\u{1ade}';
        for mode in jlreq::WritingMode::ALL {
            for extent in [4.0, 8.0, 16.0, 24.0, 32.0, 40.0, 48.0, 96.0] {
                let options = layout_options(extent, 16.0)?.with_writing_mode(mode);
                let layout = jlreq::layout(&sample, &fonts, options)?;
                let mut offset = 0;
                for line in layout.lines_in_source_order() {
                    let range = line.range();
                    ensure_eq!(range.start, offset);
                    if range.end <= offset
                        || !(range.end == after
                            || range.end == sample.len()
                            || (separate && range.end == start))
                    {
                        return Err(FixtureError::Mismatch(format!(
                            "{sample:?} {mode:?} {extent} splits a grapheme at {range:?}"
                        )));
                    }
                    offset = range.end;
                }
                ensure_eq!(offset, sample.len());
            }
            for offset in [start, after] {
                let mut builder = jlreq::DocumentBuilder::new(&sample);
                builder.mandatory_break(offset)?;
                let options = layout_options(96.0, 16.0)?.with_writing_mode(mode);
                let result = jlreq::layout_document(&builder.build()?, &fonts, options);
                if !separate && offset == start {
                    let Err(error) = result else {
                        return Err(FixtureError::Mismatch(format!(
                            "{sample:?} {mode:?} accepted a break inside a grapheme"
                        )));
                    };
                    ensure_eq!(error.code(), "document.invalid-break");
                    ensure_eq!(error.range(), Some(start..start));
                } else {
                    let layout = result?;
                    let lines: Vec<_> = layout
                        .lines_in_source_order()
                        .map(jlreq::TextLine::range)
                        .collect();
                    ensure_eq!(lines, [0..offset, offset..sample.len()]);
                }
            }
        }
    }
    Ok(())
}
