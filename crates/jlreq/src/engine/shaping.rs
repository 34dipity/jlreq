// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::ops::Range;
use std::sync::Arc;

use harfrust::Direction;
use icu_segmenter::SentenceSegmenter;
use icu_segmenter::options::SentenceBreakInvariantOptions;
use jlreq_core::InlineExtent;
use unicode_bidi::Level;

use super::preparation::{EffectiveStyle, PreparedCluster, RawGlyph, ScriptClass};
use crate::document::TextRole;
use crate::{FontVariation, LayoutError, WritingMode};

/// The text a run was shaped out of, with what UAX #29 says about its sentences.
///
/// The two travel together because `classify_role` reads them together: §3.1.6 states one rule for a dividing punctuation mark at the end of a sentence and another for one in the middle of one, and neither the character nor the run says which an occurrence is (`docs/decisions/sentence-terminator-inference.md`).
#[derive(Debug, Clone, Copy)]
pub(super) struct SpanText<'a> {
    /// The whole text the offsets in a cluster range are offsets into.
    pub(super) source: &'a str,
    /// Every UAX #29 sentence boundary in that text, ascending.
    pub(super) sentences: &'a [usize],
}

pub(super) struct ShapedRun<'a> {
    pub(super) range: Range<usize>,
    pub(super) glyphs: Vec<RawGlyph>,
    pub(super) style: &'a EffectiveStyle,
    pub(super) direction: Direction,
    pub(super) variations: &'a Arc<[FontVariation]>,
}

pub(super) fn aggregate_run(
    text: SpanText<'_>,
    run: ShapedRun<'_>,
) -> Result<Vec<PreparedCluster>, LayoutError> {
    let ShapedRun {
        range,
        glyphs,
        style,
        direction,
        variations,
    } = run;
    let source = text.source;
    let mut starts: Vec<_> = glyphs
        .iter()
        .map(|glyph| glyph.cluster)
        .filter(|start| range.contains(start))
        .collect();
    starts.push(range.start);
    starts.sort_unstable();
    starts.dedup();
    let mut result = Vec::with_capacity(starts.len());
    let ends = starts.iter().copied().skip(1).chain([range.end]);
    for (&start, end) in starts.iter().zip(ends) {
        let piece = source
            .get(start..end)
            .ok_or_else(|| super::bidi::invalid_state(start..end))?;
        result.push(PreparedCluster {
            range: start..end,
            advance: InlineExtent::zero(),
            size: style.size,
            inline_size: style.inline_em,
            frame: resolve_frame(style.frame, piece),
            role: classify_role(source, start..end, style.role, text.sentences),
            variations: Arc::clone(variations),
            glyphs: Vec::new(),
        });
    }
    for glyph in glyphs {
        let Ok(bucket) = starts.binary_search(&glyph.cluster) else {
            continue;
        };
        if let Some(cluster) = result.get_mut(bucket) {
            cluster.advance = cluster.advance.clamped_add(glyph.inline_advance(direction));
            cluster.glyphs.push(glyph);
        }
    }
    Ok(result)
}

fn resolve_frame(asserted: crate::MetricsFrame, piece: &str) -> jlreq_core::Frame {
    match asserted {
        crate::MetricsFrame::FullEm => jlreq_core::Frame::FullEm,
        crate::MetricsFrame::Proportional => jlreq_core::Frame::Proportional,
        crate::MetricsFrame::HalfEm => jlreq_core::Frame::HalfEm,
        crate::MetricsFrame::Auto => frame_for(piece),
    }
}

fn frame_for(piece: &str) -> jlreq_core::Frame {
    if piece.chars().count() == 1
        && piece
            .chars()
            .next()
            .is_some_and(|character| is_japanese(character) || is_emoji(character))
    {
        jlreq_core::Frame::FullEm
    } else {
        jlreq_core::Frame::Proportional
    }
}

/// The dividing punctuation marks (cl-04) Appendix A lists, in both of the two widths `spec/derived/folding.tsv` folds together.
///
/// Appendix A's own cl-04 keys are U+0021, U+003F, U+203C, U+2047, U+2048 and U+2049; the fullwidth forms fold onto the first two, and the facade reads the text a caller wrote rather than the folded form, so both spellings are named here.
const DIVIDING_PUNCTUATION_MARKS: [char; 8] = ['!', '?', '！', '？', '‼', '⁇', '⁈', '⁉'];

/// Where UAX #29 puts a sentence boundary in `source`, in order.
///
/// The segmenter is the one the public `TextLayout` already answers sentence selection with, asked here for a second purpose: §3.1.6 states two different rules for a dividing punctuation mark depending on whether it ends a sentence, and the shaped text does not say which an occurrence is.
pub(super) fn sentence_boundaries(source: &str) -> Vec<usize> {
    SentenceSegmenter::new(SentenceBreakInvariantOptions::default())
        .segment_str(source)
        .collect()
}

/// Whether the dividing punctuation mark ending at `at` is the one that ends its sentence.
///
/// UAX #29 puts the boundary after the whole terminating run — after a closing bracket that follows the mark, after a space that follows that — which is the same shape §3.1.6's own main body describes when it says a closing bracket (cl-02) may come "right after the dividing punctuation mark".
/// So the mark ends its sentence when nothing of the sentence's own text stands between it and that boundary, and two things count as text: a character a caller would read as a word, and another dividing punctuation mark, which would be the one the boundary actually belongs to (`！？` ends after the `？`, not after the `！`).
///
/// `docs/decisions/sentence-terminator-inference.md` records what this is and is not.
fn sentence_ends_at(source: &str, at: usize, sentences: &[usize]) -> bool {
    let boundary = sentences
        .iter()
        .copied()
        .find(|offset| *offset >= at)
        .unwrap_or(source.len());
    source
        .get(at..boundary)
        .unwrap_or_default()
        .chars()
        .all(|character| {
            !character.is_alphanumeric() && !DIVIDING_PUNCTUATION_MARKS.contains(&character)
        })
}

fn classify_role(
    source: &str,
    range: Range<usize>,
    asserted: TextRole,
    sentences: &[usize],
) -> Option<jlreq_core::ClusterRole> {
    if asserted != TextRole::Text {
        return Some(asserted.core());
    }
    let mut characters = source.get(range.clone())?.chars();
    let character = characters.next()?;
    if characters.next().is_some() {
        return None;
    }
    let previous = source.get(..range.start)?.chars().next_back();
    let next = source.get(range.end..)?.chars().next();
    if matches!(character, '.' | '．' | '・')
        && previous.is_some_and(char::is_numeric)
        && next.is_some_and(char::is_numeric)
    {
        return Some(jlreq_core::ClusterRole::DecimalPoint);
    }
    if matches!(character, ',' | '，' | '、')
        && previous.is_some_and(char::is_numeric)
        && next.is_some_and(char::is_numeric)
    {
        return Some(jlreq_core::ClusterRole::DigitGroupSeparator);
    }
    if DIVIDING_PUNCTUATION_MARKS.contains(&character) {
        return Some(if sentence_ends_at(source, range.end, sentences) {
            jlreq_core::ClusterRole::SentenceTerminator
        } else {
            jlreq_core::ClusterRole::SentenceMedial
        });
    }
    None
}

pub(super) fn script_class(text: &str) -> ScriptClass {
    for character in text.chars() {
        let value = u32::from(character);
        if is_japanese(character) {
            return ScriptClass::Japanese;
        }
        if is_emoji(character) {
            return ScriptClass::Emoji;
        }
        if matches!(value, 0x0590..=0x08ff | 0xfb1d..=0xfdff | 0xfe70..=0xfeff) {
            return ScriptClass::Rtl;
        }
        if character.is_ascii_alphanumeric() || matches!(value, 0x00c0..=0x024f | 0x1e00..=0x1eff) {
            return ScriptClass::Latin;
        }
    }
    ScriptClass::Other
}

fn is_japanese(character: char) -> bool {
    matches!(
        u32::from(character),
        0x2e80..=0x2fff
            | 0x3000..=0x30ff
            | 0x31f0..=0x31ff
            | 0x3400..=0x4dbf
            | 0x4e00..=0x9fff
            | 0xf900..=0xfaff
            | 0xff01..=0xff60
            | 0x20000..=0x323af
    )
}

fn is_emoji(character: char) -> bool {
    matches!(u32::from(character), 0x1f000..=0x1faff | 0x2600..=0x27bf)
}

pub(super) fn shape_direction(mode: WritingMode, level: Level, script: ScriptClass) -> Direction {
    if mode == WritingMode::VerticalRl
        && matches!(script, ScriptClass::Japanese | ScriptClass::Emoji)
    {
        Direction::TopToBottom
    } else if level.is_rtl() {
        Direction::RightToLeft
    } else {
        Direction::LeftToRight
    }
}

#[cfg(test)]
mod tests {
    use harfrust::Direction;
    use unicode_bidi::Level;

    use super::{
        classify_role, frame_for, is_emoji, is_japanese, resolve_frame, script_class,
        sentence_boundaries, shape_direction,
    };
    use crate::WritingMode;
    use crate::document::TextRole;
    use crate::engine::preparation::ScriptClass;

    #[test]
    fn frames_and_numeric_roles_cover_the_closed_tables() {
        assert_eq!(frame_for("日"), jlreq_core::Frame::FullEm);
        assert_eq!(frame_for("😀"), jlreq_core::Frame::FullEm);
        assert_eq!(frame_for("！"), jlreq_core::Frame::FullEm);
        assert_eq!(frame_for("｠"), jlreq_core::Frame::FullEm);
        assert_eq!(frame_for("｡"), jlreq_core::Frame::Proportional);
        assert_eq!(frame_for("A"), jlreq_core::Frame::Proportional);
        assert_eq!(frame_for("日本"), jlreq_core::Frame::Proportional);

        assert_eq!(
            classify_role("A", 0..1, TextRole::Formula, &[]),
            Some(jlreq_core::ClusterRole::Formula)
        );
        for text in ["1.2", "1．2", "1・2"] {
            let mut boundaries = text.char_indices().skip(1);
            let (start, _) = boundaries.next().unwrap();
            let (end, _) = boundaries.next().unwrap();
            assert_eq!(
                classify_role(text, start..end, TextRole::Text, &[]),
                Some(jlreq_core::ClusterRole::DecimalPoint)
            );
        }
        for text in ["1,2", "1，2", "1、2"] {
            let mut boundaries = text.char_indices().skip(1);
            let (start, _) = boundaries.next().unwrap();
            let (end, _) = boundaries.next().unwrap();
            assert_eq!(
                classify_role(text, start..end, TextRole::Text, &[]),
                Some(jlreq_core::ClusterRole::DigitGroupSeparator)
            );
        }
    }

    #[test]
    fn sentence_roles_cover_the_closed_tables() {
        for (text, at) in [
            ("!", 0..1),
            ("! A", 0..1),
            ("本当ですか？そうです。", 15..18),
            ("「本当？」と彼は言った。", 9..12),
            ("え？　まさか。", 3..6),
        ] {
            assert_eq!(
                classify_role(text, at.clone(), TextRole::Text, &sentence_boundaries(text)),
                Some(jlreq_core::ClusterRole::SentenceTerminator),
                "{text:?} at {at:?}"
            );
        }
        for (text, at) in [
            ("本当！？そうです。", 6..9),
            ("すごい！、と思った。", 9..12),
            ("あれ？—そして。", 6..9),
        ] {
            assert_eq!(
                classify_role(text, at.clone(), TextRole::Text, &sentence_boundaries(text)),
                Some(jlreq_core::ClusterRole::SentenceMedial),
                "{text:?} at {at:?}"
            );
        }
        assert_eq!(classify_role(".2", 0..1, TextRole::Text, &[]), None);
        assert_eq!(classify_role("1.", 1..2, TextRole::Text, &[]), None);
        assert_eq!(classify_role("1A2", 1..2, TextRole::Text, &[]), None);
        assert_eq!(classify_role("A,2", 1..2, TextRole::Text, &[]), None);
        assert_eq!(classify_role("12", 0..2, TextRole::Text, &[]), None);
        assert_eq!(classify_role("", 0..0, TextRole::Text, &[]), None);
    }

    #[test]
    fn script_classes_cover_the_closed_tables() {
        assert_eq!(script_class("日"), ScriptClass::Japanese);
        assert_eq!(script_class("😀"), ScriptClass::Emoji);
        assert_eq!(script_class("\u{0639}"), ScriptClass::Rtl);
        assert_eq!(script_class("A"), ScriptClass::Latin);
        assert_eq!(script_class("é"), ScriptClass::Latin);
        assert_eq!(script_class("\u{0301}"), ScriptClass::Other);
        assert!(is_japanese('日'));
        assert!(is_japanese('！'));
        assert!(is_japanese('｠'));
        assert!(!is_japanese('｡'));
        assert!(!is_japanese('A'));
        assert!(is_emoji('😀'));
        assert!(!is_emoji('A'));
    }

    #[test]
    fn shape_directions_cover_both_writing_modes() {
        assert_eq!(
            shape_direction(WritingMode::VerticalRl, Level::ltr(), ScriptClass::Japanese),
            Direction::TopToBottom
        );
        assert_eq!(
            shape_direction(WritingMode::VerticalRl, Level::ltr(), ScriptClass::Emoji),
            Direction::TopToBottom
        );
        assert_eq!(
            shape_direction(
                WritingMode::HorizontalTb,
                Level::rtl(),
                ScriptClass::Japanese
            ),
            Direction::RightToLeft
        );
        assert_eq!(
            shape_direction(WritingMode::VerticalRl, Level::rtl(), ScriptClass::Latin),
            Direction::RightToLeft
        );
        assert_eq!(
            shape_direction(WritingMode::HorizontalTb, Level::ltr(), ScriptClass::Latin),
            Direction::LeftToRight
        );
    }
    #[test]
    fn frames_resolve_assertions_before_heuristics() {
        assert_eq!(
            resolve_frame(crate::MetricsFrame::Auto, "日"),
            jlreq_core::Frame::FullEm
        );
        assert_eq!(
            resolve_frame(crate::MetricsFrame::Auto, "A"),
            jlreq_core::Frame::Proportional
        );
        assert_eq!(
            resolve_frame(crate::MetricsFrame::FullEm, "A"),
            jlreq_core::Frame::FullEm
        );
        assert_eq!(
            resolve_frame(crate::MetricsFrame::Proportional, "日"),
            jlreq_core::Frame::Proportional
        );
        assert_eq!(
            resolve_frame(crate::MetricsFrame::HalfEm, "\u{d55c}"),
            jlreq_core::Frame::HalfEm
        );
    }

    #[test]
    fn inferred_roles_follow_numeric_and_sentence_context() {
        let roled = |text: &str, at: std::ops::Range<usize>| {
            classify_role(text, at, TextRole::Text, &sentence_boundaries(text))
        };
        assert_eq!(
            roled("3.4", 1..2),
            Some(jlreq_core::ClusterRole::DecimalPoint)
        );
        assert_eq!(
            roled("1,000", 1..2),
            Some(jlreq_core::ClusterRole::DigitGroupSeparator)
        );
        assert_eq!(
            roled("あ！", 3..6),
            Some(jlreq_core::ClusterRole::SentenceTerminator)
        );
        assert_eq!(
            roled("あ！い", 3..6),
            Some(jlreq_core::ClusterRole::SentenceTerminator)
        );
        assert_eq!(
            roled("あ！、い", 3..6),
            Some(jlreq_core::ClusterRole::SentenceMedial)
        );
        assert_eq!(roled("ab", 0..1), None);
    }

    #[test]
    fn declared_roles_override_heuristics() {
        assert_eq!(
            classify_role("3.4", 1..2, TextRole::Plain, &[]),
            Some(jlreq_core::ClusterRole::Text)
        );
        assert_eq!(
            classify_role("あ！い", 3..6, TextRole::Plain, &[]),
            Some(jlreq_core::ClusterRole::Text)
        );
        assert_eq!(
            classify_role("あ！い", 3..6, TextRole::SentenceTerminator, &[]),
            Some(jlreq_core::ClusterRole::SentenceTerminator)
        );
        assert_eq!(
            classify_role("x", 0..1, TextRole::DecimalPoint, &[]),
            Some(jlreq_core::ClusterRole::DecimalPoint)
        );
        assert_eq!(
            classify_role("x", 0..1, TextRole::DigitGroupSeparator, &[]),
            Some(jlreq_core::ClusterRole::DigitGroupSeparator)
        );
        assert_eq!(
            classify_role("x", 0..1, TextRole::SentenceMedial, &[]),
            Some(jlreq_core::ClusterRole::SentenceMedial)
        );
    }
}
