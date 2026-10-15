// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::ops::Range;

use unicode_bidi::{BidiClass, Level, ParagraphBidiInfo};

use crate::LayoutError;
use jlreq_core::InlineOffset;

#[cfg(kani)]
mod kani_laws;

#[derive(Debug, Clone)]
pub(super) struct ParagraphLevels {
    source: String,
    classes: Vec<BidiClass>,
    levels: Vec<Level>,
    base: Level,
    pure_ltr: bool,
}

impl ParagraphLevels {
    pub(super) fn from_native(info: ParagraphBidiInfo<'_>) -> Self {
        Self {
            source: info.text.to_owned(),
            classes: info.original_classes,
            levels: info.levels,
            base: info.paragraph_level,
            pure_ltr: info.is_pure_ltr,
        }
    }

    pub(super) fn empty() -> Self {
        Self::from_native(ParagraphBidiInfo::new("", Some(Level::ltr())))
    }

    pub(super) fn matches_source(&self, source: &str) -> bool {
        self.source == source
    }

    pub(super) const fn source_len(&self) -> usize {
        self.source.len()
    }

    pub(super) fn checked_range(&self, range: Range<usize>) -> Result<Range<usize>, LayoutError> {
        let source = self.source.as_str();
        checked_line_range(
            range.clone(),
            StorageLengths {
                source: source.len(),
                classes: self.classes.len(),
                levels: self.levels.len(),
            },
            Utf8Boundaries {
                start: source.is_char_boundary(range.start),
                end: source.is_char_boundary(range.end),
            },
        )
        .ok_or_else(|| invalid_state(range))
    }

    pub(super) fn line(&self, range: Range<usize>) -> Result<LineLevels, LayoutError> {
        let range = self.checked_range(range)?;
        let source = self.source.as_str();
        let text = source
            .get(range.clone())
            .ok_or_else(|| invalid_state(range.clone()))?;
        let classes = self
            .classes
            .get(range.clone())
            .ok_or_else(|| invalid_state(range.clone()))?;
        let paragraph_levels = self
            .levels
            .get(range.clone())
            .ok_or_else(|| invalid_state(range.clone()))?;
        let local = ParagraphBidiInfo {
            text,
            original_classes: classes.to_vec(),
            levels: paragraph_levels.to_vec(),
            paragraph_level: self.base,
            is_pure_ltr: self.pure_ltr,
        };
        let line_levels = local.reordered_levels(0..text.len());
        if line_levels.len() != text.len() {
            return Err(invalid_state(range));
        }
        Ok(LineLevels {
            range,
            levels: line_levels,
        })
    }
}

#[derive(Debug)]
pub(super) struct LineLevels {
    range: Range<usize>,
    levels: Vec<Level>,
}

impl LineLevels {
    pub(super) fn cluster_level(&self, cluster: &Range<usize>) -> Result<Level, LayoutError> {
        cluster_offset(&self.range, cluster)
            .and_then(|local| self.levels.get(local).copied())
            .ok_or_else(|| invalid_state(self.range.clone()))
    }

    #[cfg(test)]
    fn at(&self, offset: usize) -> Result<Level, LayoutError> {
        line_offset(&self.range, offset)
            .and_then(|local| self.levels.get(local).copied())
            .ok_or_else(|| invalid_state(self.range.clone()))
    }
}

#[derive(Clone, Copy)]
struct StorageLengths {
    source: usize,
    classes: usize,
    levels: usize,
}

#[derive(Clone, Copy)]
struct Utf8Boundaries {
    start: bool,
    end: bool,
}

fn checked_line_range(
    range: Range<usize>,
    lengths: StorageLengths,
    boundaries: Utf8Boundaries,
) -> Option<Range<usize>> {
    let storage_matches = lengths.source == lengths.classes && lengths.source == lengths.levels;
    if range.start > range.end {
        return None;
    }
    if range.end > lengths.source {
        return None;
    }
    (storage_matches && boundaries.start && boundaries.end).then_some(range)
}

fn line_offset(range: &Range<usize>, offset: usize) -> Option<usize> {
    range
        .contains(&offset)
        .then(|| offset.checked_sub(range.start))
        .flatten()
}

fn cluster_offset(line: &Range<usize>, cluster: &Range<usize>) -> Option<usize> {
    if cluster.start >= cluster.end || cluster.end > line.end {
        return None;
    }
    line_offset(line, cluster.start)
}

pub(super) fn prefer_outer_range(
    candidate: &Range<usize>,
    current: Option<&Range<usize>>,
    child: &Range<usize>,
) -> bool {
    candidate.start <= child.start
        && child.start <= child.end
        && child.end <= candidate.end
        && current.is_none_or(|held| candidate.len() > held.len())
}

pub(super) fn include_anchor(
    current: Option<(InlineOffset, InlineOffset)>,
    logical: InlineOffset,
    visual: InlineOffset,
) -> (InlineOffset, InlineOffset) {
    match current {
        Some((held_logical, held_visual)) => (held_logical.min(logical), held_visual.min(visual)),
        None => (logical, visual),
    }
}

pub(super) fn extend_reading_range(held: &Range<usize>, candidate: &Range<usize>) -> Range<usize> {
    held.start.min(candidate.start)..held.end.max(candidate.end)
}

pub(super) const fn invalid_state(range: Range<usize>) -> LayoutError {
    LayoutError::invalid_document(
        "bidi.invalid-state",
        Some(range),
        "bidi data must cover the requested UTF-8 line",
    )
}

#[cfg(test)]
mod tests {
    use unicode_bidi::{Level, ParagraphBidiInfo};

    use super::ParagraphLevels;

    #[test]
    fn line_views_match_native_resets_without_copying_the_paragraph() {
        for source in [
            "\u{05d0}\u{05d1} \u{05d2}\u{05d3}",
            "AB CD",
            "\u{05d0}\u{05d1} \t\u{05d2}\u{05d3}",
            "\u{05d0}\u{05d1}\u{2066} \u{2069}\u{05d2}\u{05d3}",
            "\u{05d0}\u{05d1}\u{202a} \u{202c}\u{05d2}\u{05d3}",
        ] {
            for base in [Level::ltr(), Level::rtl()] {
                let native = ParagraphBidiInfo::new(source, Some(base));
                let paragraph =
                    ParagraphLevels::from_native(ParagraphBidiInfo::new(source, Some(base)));
                for start in source
                    .char_indices()
                    .map(|(at, _)| at)
                    .chain([source.len()])
                {
                    for end in source
                        .char_indices()
                        .map(|(at, _)| at)
                        .chain([source.len()])
                    {
                        if start > end {
                            continue;
                        }
                        let line = paragraph.line(start..end).unwrap();
                        let expected = native.reordered_levels(start..end);
                        assert_eq!(line.levels.as_slice(), &expected[start..end]);
                        assert_eq!(line.levels.len(), end - start);
                    }
                }
            }
        }
    }

    #[test]
    fn malformed_bidi_data_and_line_ranges_are_refused() {
        let source = "日本";
        let paragraph = ParagraphLevels::from_native(ParagraphBidiInfo::new(source, None));
        for range in [0..7, 1..3, 0..2, std::ops::Range { start: 4, end: 3 }] {
            let error = paragraph.line(range.clone()).unwrap_err();
            assert_eq!(error.code(), "bidi.invalid-state");
            assert_eq!(error.range(), Some(range));
        }
        let mut short_classes = paragraph.clone();
        assert!(short_classes.classes.pop().is_some());
        assert_eq!(
            short_classes.line(0..source.len()).unwrap_err().code(),
            "bidi.invalid-state"
        );
        let mut short_levels = paragraph;
        assert!(short_levels.levels.pop().is_some());
        assert_eq!(
            short_levels.line(0..source.len()).unwrap_err().code(),
            "bidi.invalid-state"
        );
        assert!(!short_levels.matches_source("本日"));
    }

    #[test]
    fn level_selection_refuses_offsets_outside_its_line() {
        let source = "\u{05d0}\u{05d1} \u{05d2}\u{05d3}";
        let paragraph =
            ParagraphLevels::from_native(ParagraphBidiInfo::new(source, Some(Level::ltr())));
        let line = paragraph.line(4..source.len()).unwrap();
        for offset in [0, 3, source.len(), usize::MAX] {
            assert_eq!(line.at(offset).unwrap_err().code(), "bidi.invalid-state");
        }
        for offset in 4..source.len() {
            assert_eq!(line.at(offset).unwrap(), Level::rtl());
        }
        for cluster in [0..4, 4..4, 4..source.len() + 1] {
            assert_eq!(
                line.cluster_level(&cluster).unwrap_err().code(),
                "bidi.invalid-state"
            );
        }
    }
}
