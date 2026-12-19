// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Check paragraph starts and line alignment in sections 3.5.1 through 3.5.3.

mod composition_support;

use composition_support::FixtureError;
use jlreq_core::{
    Alignment, Break, Cluster, Frame, InlineExtent, InputErrorCode, Paragraph, ShapedText, Size,
    Style, WritingMode, compose,
};
use std::ops::Range;

#[derive(Debug, Clone, Copy)]
struct Setting {
    mode: WritingMode,
    alignment: Alignment,
    split: bool,
    width: i32,
    indent: i32,
    first: i32,
    second: i32,
}

#[derive(Debug, PartialEq, Eq)]
struct Row {
    range: Range<usize>,
    origin: i32,
    width: i32,
    block: i32,
    cells: Vec<(Range<usize>, i32, i32)>,
}

#[derive(Debug, PartialEq, Eq)]
enum Outcome {
    Refused(InputErrorCode, Option<Range<usize>>),
    Placed(Vec<Row>, Vec<(&'static str, Option<Range<usize>>)>),
}

fn coordinate(units: i64) -> Option<i32> {
    let Ok(position) = i32::try_from(units.min(i64::from(i32::MAX))) else {
        return None;
    };
    Some(position)
}

impl Setting {
    fn expected(self) -> Option<Outcome> {
        if self.width <= 0 {
            return Some(Outcome::Refused(InputErrorCode::InvalidLineExtent, None));
        }
        if !(0..self.width).contains(&self.indent) {
            return Some(Outcome::Refused(InputErrorCode::InvalidIndent, None));
        }
        let mut rows = Vec::new();
        let mut warnings = Vec::new();
        let ranges = if self.split {
            vec![0..3, 3..6]
        } else {
            std::iter::once(0..6).collect()
        };
        for range in ranges {
            let indent = if range.start == 0 { self.indent } else { 0 };
            let mut cells = Vec::new();
            let mut occupied = i64::from(indent);
            for (bytes, advance) in [(0..3, self.first), (3..6, self.second)] {
                if range.contains(&bytes.start) {
                    cells.push((bytes, coordinate(occupied)?, advance));
                    occupied = occupied.checked_add(i64::from(advance))?;
                }
            }
            let balance = i64::from(self.width).checked_sub(occupied)?;
            if balance < 0 {
                warnings.push(("layout.overfull", Some(range.clone())));
            }
            let spare = coordinate(balance.max(0))?;
            let origin = match self.alignment {
                Alignment::Center => spare.checked_div(2)?,
                Alignment::End => spare,
                Alignment::Start | Alignment::Justify => 0,
                _ => return None,
            };
            for (_, position, _) in &mut cells {
                *position = position.checked_add(origin)?;
            }
            let block = if range.start == 0 {
                0
            } else if self.mode == WritingMode::VerticalRl {
                -8
            } else {
                8
            };
            rows.push(Row {
                range,
                origin,
                width: coordinate(occupied)?,
                block,
                cells,
            });
        }
        Some(Outcome::Placed(rows, warnings))
    }

    fn observed(self, style: &Style) -> Result<Outcome, FixtureError> {
        let text = ShapedText::new(
            "甲乙",
            Size::square(8)?,
            Frame::FullEm,
            [
                Cluster::new(0..3, InlineExtent::from_units(self.first)),
                Cluster::new(3..6, InlineExtent::from_units(self.second)),
            ],
        )?;
        let built = Paragraph::builder(text, InlineExtent::from_units(self.width))
            .writing_mode(self.mode)
            .first_line_indent(InlineExtent::from_units(self.indent))
            .alignment(self.alignment)
            .breaks(self.split.then(|| Break::mandatory(3)))
            .build();
        let input = match built {
            Ok(input) => input,
            Err(error) => return Ok(Outcome::Refused(error.code(), error.range())),
        };
        let layout = compose(&input, style)?;
        let mut rows = Vec::new();
        for line in layout.lines() {
            let mut cells = Vec::new();
            for cell in line.clusters() {
                if cell.writing_mode() != self.mode
                    || cell.block() != line.block_origin()
                    || line.block_extent().units() != 8
                {
                    return Err(format!("unexpected cell on the block axis in {line:?}").into());
                }
                cells.push((cell.range(), cell.inline().units(), cell.advance().units()));
            }
            rows.push(Row {
                range: line.range(),
                origin: line.inline_origin().units(),
                width: line.inline_extent().units(),
                block: line.block_origin().units(),
                cells,
            });
        }
        let warnings = layout
            .diagnostics()
            .iter()
            .map(|warning| (warning.code(), warning.range()))
            .collect();
        Ok(Outcome::Placed(rows, warnings))
    }

    fn index(self) -> Option<usize> {
        let mut index = usize::from(self.mode == WritingMode::VerticalRl);
        let align = match self.alignment {
            Alignment::Start => 0,
            Alignment::Center => 1,
            Alignment::End => 2,
            Alignment::Justify => 3,
            _ => return None,
        };
        for (radix, digit) in [
            (4, align),
            (2, usize::from(self.split)),
            (20, ordinal(self.width, 0, 17)?),
            (22, ordinal(self.indent, -1, 18)?),
            (11, ordinal(self.first, 0, 8)?),
            (11, ordinal(self.second, 0, 8)?),
        ] {
            index = index.checked_mul(radix)?.checked_add(digit)?;
        }
        Some(index)
    }
}

const BELOW_LIMIT: i32 = i32::MAX - 1;

fn ordinal(value: i32, low: i32, high: i32) -> Option<usize> {
    let rank = match value {
        i32::MAX => high.checked_add(2)?,
        BELOW_LIMIT => high.checked_add(1)?,
        _ if (low..=high).contains(&value) => value,
        _ => return None,
    };
    let Ok(digit) = usize::try_from(rank.checked_sub(low)?) else {
        return None;
    };
    Some(digit)
}

fn boundaries(low: i32, high: i32) -> impl Iterator<Item = i32> {
    (low..=high).chain([BELOW_LIMIT, i32::MAX])
}

fn pairs() -> impl Iterator<Item = (i32, i32)> {
    boundaries(0, 8).flat_map(|first| boundaries(0, 8).map(move |second| (first, second)))
}

fn settings() -> impl Iterator<Item = Setting> {
    [WritingMode::HorizontalTb, WritingMode::VerticalRl]
        .into_iter()
        .flat_map(|mode| {
            [
                Alignment::Start,
                Alignment::Center,
                Alignment::End,
                Alignment::Justify,
            ]
            .into_iter()
            .flat_map(move |alignment| {
                [false, true].into_iter().flat_map(move |split| {
                    boundaries(0, 17).flat_map(move |width| {
                        boundaries(-1, 18).flat_map(move |indent| {
                            pairs().map(move |(first, second)| Setting {
                                mode,
                                alignment,
                                split,
                                width,
                                indent,
                                first,
                                second,
                            })
                        })
                    })
                })
            })
        })
}

#[test]
fn an_overrun_never_moves_the_head_before_the_indent() {
    for alignment in [Alignment::Center, Alignment::End] {
        let setting = Setting {
            mode: WritingMode::HorizontalTb,
            alignment,
            split: true,
            width: 3,
            indent: 2,
            first: 3,
            second: 1,
        };
        let observed = setting.observed(&Style::default()).expect("two lines");
        assert_eq!(Some(observed), setting.expected(), "{setting:?}");
    }
}

#[test]
#[ignore = "just conform-alignment checks all 851,840 paragraph settings"]
fn all_indented_lines() {
    let mut seen = 0_usize;
    let style = Style::default();
    for setting in settings() {
        assert_eq!(setting.index(), Some(seen), "3.5.1 to 3.5.3 {setting:?}");
        let expected = setting.expected().expect("bounded setting");
        let actual = setting.observed(&style);
        assert!(
            actual.as_ref().is_ok_and(|outcome| *outcome == expected),
            "3.5.1 to 3.5.3 #{seen} {setting:?} expected {expected:?} got {actual:?}, rerun just conform-exhaustive 3.5.3"
        );
        seen = seen.checked_add(1).expect("setting count");
    }
    assert_eq!(seen, 851_840);
}
