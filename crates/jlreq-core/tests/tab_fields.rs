// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Check sections 3.6.1 to 3.6.3 with two letters after a tab.

mod composition_support;

use composition_support::FixtureError;
use jlreq_core::{
    Alignment, Cluster, Frame, InlineExtent, Paragraph, ShapedText, Size, Style, TabAlignment,
    TabStop, WritingMode, compose,
};

#[derive(Clone, Copy, Debug)]
struct Field {
    mode: WritingMode,
    alignment: TabAlignment,
    text: &'static str,
    left: u8,
    right: u8,
    prefix: u8,
    first: u8,
    extra: u8,
}

#[derive(Debug, PartialEq, Eq)]
struct Line {
    advances: Vec<i32>,
    extent: i32,
}

impl Line {
    fn new(advances: Vec<i32>) -> Option<Self> {
        let extent = advances.iter().copied().try_fold(0_i32, i32::checked_add)?;
        Some(Self { advances, extent })
    }
}

impl Field {
    fn expected(self, width: i32) -> Option<Vec<Line>> {
        let prefix = i32::from(self.prefix);
        let left = i32::from(self.left);
        let right = i32::from(self.right);
        let extent = left.checked_add(right)?;
        let offset = match self.alignment {
            TabAlignment::Start => 0,
            TabAlignment::Center => extent.checked_div(2)?,
            TabAlignment::End => extent,
            TabAlignment::Character(c) => match self.text.find(c) {
                Some(0) => 0,
                Some(1) => left,
                None => extent,
                _ => return None,
            },
            _ => return None,
        };
        let first = i32::from(self.first);
        let last = first.checked_add(i32::from(self.extra))?;
        let head = first.checked_sub(offset)?.max(0);
        let moved = Line::new(vec![head, left, right])?;
        let stop = if prefix < first { first } else { last };
        let gap = stop.checked_sub(offset)?.checked_sub(prefix)?.max(0);
        let kept = Line::new(vec![prefix, gap, left, right])?;
        // The prefix always fits, so only the field can run past the measure.
        if prefix >= last || kept.extent > width && moved.extent < kept.extent {
            Some(vec![Line::new(vec![prefix])?, moved])
        } else {
            Some(vec![kept])
        }
    }

    fn input(self, width: i32) -> Result<Paragraph, FixtureError> {
        let source = format!("A\t{}", self.text);
        let clusters = [self.prefix, 4, self.left, self.right]
            .into_iter()
            .enumerate()
            .map(|(at, advance)| {
                let end = at.checked_add(1).ok_or_else(|| "end".to_owned())?;
                Ok::<_, FixtureError>(Cluster::new(
                    at..end,
                    InlineExtent::from_units(i32::from(advance)),
                ))
            })
            .collect::<Result<Vec<_>, _>>()?;
        let text = ShapedText::new(source, Size::square(8)?, Frame::Proportional, clusters)?;
        let first = i32::from(self.first);
        let stop = |position| TabStop::new(InlineExtent::from_units(position), self.alignment);
        let mut stops = vec![stop(first)?];
        if self.extra > 0 {
            let last = first
                .checked_add(i32::from(self.extra))
                .ok_or_else(|| "position".to_owned())?;
            stops.push(stop(last)?);
        }
        Ok(Paragraph::builder(text, InlineExtent::from_units(width))
            .tab_stops(stops)
            .writing_mode(self.mode)
            .alignment(Alignment::Start)
            .build()?)
    }

    fn observed(self, width: i32, style: &Style) -> Result<Vec<Line>, FixtureError> {
        let input = self.input(width)?;
        let layout = compose(&input, style)?;
        let mut remaining = input.text().clusters().iter();
        let mut lines = Vec::new();
        let mut at = 0;
        for line in layout.lines() {
            let start = at;
            let mut inline = 0_i32;
            let mut advances = Vec::new();
            for glyph in line.clusters() {
                let source = remaining.next().ok_or_else(|| "extra cluster".to_owned())?;
                if glyph.range() != source.range() || glyph.inline().units() != inline {
                    return Err(format!(
                        "expected {:?} at {inline}, got {glyph:?}",
                        source.range()
                    )
                    .into());
                }
                at = glyph.range().end;
                let advance = glyph.advance().units();
                inline = inline
                    .checked_add(advance)
                    .ok_or_else(|| "position".to_owned())?;
                advances.push(advance);
            }
            if line.range() != (start..at) || line.inline_origin().units() != 0 {
                return Err(format!("expected {start}..{at} at the origin, got {line:?}").into());
            }
            lines.push(Line {
                advances,
                extent: line.inline_extent().units(),
            });
        }
        if remaining.next().is_some() {
            return Err("missing source cluster".to_owned().into());
        }
        Ok(lines)
    }

    fn index(self, width: u8) -> Option<usize> {
        let target = match self.alignment {
            TabAlignment::Start => 0,
            TabAlignment::Center => 1,
            TabAlignment::End => 2,
            TabAlignment::Character(c) => match c {
                'B' => 3,
                'C' => 4,
                _ => return None,
            },
            _ => return None,
        };
        let letters = match self.text {
            "BB" => 0,
            "BC" => 1,
            "CB" => 2,
            "CC" => 3,
            _ => return None,
        };
        [
            (5, target),
            (4, letters),
            (4, usize::from(self.left)),
            (4, usize::from(self.right)),
            (9, usize::from(self.prefix)),
            (9, usize::from(self.first.checked_sub(1)?)),
            (4, usize::from(self.extra)),
            (3, usize::from(width.checked_sub(13)?)),
        ]
        .into_iter()
        .try_fold(
            usize::from(self.mode == WritingMode::VerticalRl),
            |key, (base, digit)| {
                if digit >= base {
                    return None;
                }
                key.checked_mul(base)?.checked_add(digit)
            },
        )
    }
}

const TARGETS: [TabAlignment; 5] = [
    TabAlignment::Start,
    TabAlignment::Center,
    TabAlignment::End,
    TabAlignment::Character('B'),
    TabAlignment::Character('C'),
];

#[test]
fn the_last_stop_skips_an_equal_cursor_and_a_missing_character_aligns_the_end() {
    for alignment in TARGETS {
        for text in ["BB", "BC", "CB", "CC"] {
            for prefix in [2, 3, 4, 5, 6] {
                let field = Field {
                    mode: WritingMode::HorizontalTb,
                    alignment,
                    text,
                    left: 3,
                    right: 2,
                    prefix,
                    first: 3,
                    extra: 2,
                };
                assert_eq!(
                    field.observed(13, &Style::default()).expect("field"),
                    field.expected(13).expect("position"),
                    "3.6.2 {field:?}"
                );
            }
        }
    }
}

#[test]
#[ignore = "just conform-tabs checks all 622,080 tab fields"]
fn all_tab_fields() {
    let mut seen = 0_usize;
    let style = Style::default();
    for mode in [WritingMode::HorizontalTb, WritingMode::VerticalRl] {
        for alignment in TARGETS {
            for text in ["BB", "BC", "CB", "CC"] {
                for left in 0..=3 {
                    for right in 0..=3 {
                        for prefix in 0..=8 {
                            for first in 1..=9 {
                                for extra in 0..=3 {
                                    let row = Field {
                                        mode,
                                        alignment,
                                        text,
                                        left,
                                        right,
                                        prefix,
                                        first,
                                        extra,
                                    };
                                    for width in 13..=15 {
                                        assert_eq!(
                                            row.index(width),
                                            Some(seen),
                                            "3.6.2 {row:?} width {width}"
                                        );
                                        let expected =
                                            row.expected(i32::from(width)).expect("bounded field");
                                        let actual = row.observed(i32::from(width), &style);
                                        assert!(
                                            actual.as_ref().is_ok_and(|lines| *lines == expected),
                                            "3.6.1 to 3.6.3 #{seen} {row:?} width {width} expected {expected:?} got {actual:?}, rerun just conform-exhaustive 3.6.2"
                                        );
                                        seen = seen.checked_add(1).expect("input count");
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    assert_eq!(seen, 622_080);
}
