// SPDX-FileCopyrightText: 2026 jlreq contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Combining marks added in different Unicode releases distinguish the data each operation uses.

use icu_segmenter::options::{
    LineBreakOptions, SentenceBreakInvariantOptions, WordBreakInvariantOptions,
};
use icu_segmenter::{GraphemeClusterSegmenter, LineSegmenter, SentenceSegmenter, WordSegmenter};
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
