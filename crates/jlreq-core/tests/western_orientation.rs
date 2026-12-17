// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Check the three Western text orientations in sections 3.2.3 through 3.2.5.

mod composition_support;

use composition_support::FixtureError;
use jlreq_core::{
    Alignment, Cluster, Construct, CoordinateTransform, Frame, InlineExtent, Paragraph, ShapedText,
    Size, Style, WritingMode, compose,
};

#[derive(Debug)]
struct Run<'a> {
    character: char,
    frame: Frame,
    mode: WritingMode,
    grouped: bool,
    em: u8,
    advances: &'a [u8],
}

#[derive(Debug, PartialEq, Eq)]
struct Cell {
    inline: i32,
    block: i32,
    advance: i32,
    mode: WritingMode,
    transform: CoordinateTransform,
}

#[derive(Debug, PartialEq, Eq)]
struct Line {
    inline: i32,
    block: i32,
    cells: Vec<Cell>,
}

impl Run<'_> {
    fn expected(&self) -> Option<Line> {
        let em = i32::from(self.em);
        let total = self
            .advances
            .iter()
            .map(|value| i32::from(*value))
            .try_fold(0_i32, i32::checked_add)?;
        let across = self.mode == WritingMode::VerticalRl && self.grouped;
        let rotate = self.mode == WritingMode::VerticalRl && self.frame == Frame::Proportional;
        let block = if across { em.max(total) } else { em };
        let inline = if across { em } else { total };
        let mut cells = Vec::new();
        // Block positions count back from the right edge in vertical writing.
        let margin = block.checked_sub(total)?.checked_div(2)?;
        let mut cursor = 0_i32;
        for &value in self.advances {
            let advance = i32::from(value);
            let start = cursor;
            cursor = cursor.checked_add(advance)?;
            cells.push(if across {
                Cell {
                    inline: 0,
                    block: margin.checked_add(cursor)?.checked_sub(block)?,
                    advance,
                    mode: WritingMode::HorizontalTb,
                    transform: CoordinateTransform::TateChuYoko,
                }
            } else {
                Cell {
                    inline: start,
                    block: 0,
                    advance,
                    mode: self.mode,
                    transform: if rotate {
                        CoordinateTransform::RotateClockwise
                    } else {
                        CoordinateTransform::Identity
                    },
                }
            });
        }
        Some(Line {
            inline,
            block,
            cells,
        })
    }

    fn input(&self, width: i32) -> Result<Paragraph, FixtureError> {
        let mut source = String::new();
        let mut clusters = Vec::new();
        for &advance in self.advances {
            let start = source.len();
            source.push(self.character);
            clusters.push(Cluster::new(
                start..source.len(),
                InlineExtent::from_units(i32::from(advance)),
            ));
        }
        let group = self
            .grouped
            .then(|| Construct::tate_chu_yoko(0..source.len()));
        let text = ShapedText::new(
            source,
            Size::square(i32::from(self.em))?,
            self.frame,
            clusters,
        )?;
        Ok(Paragraph::builder(text, InlineExtent::from_units(width))
            .constructs(group)
            .writing_mode(self.mode)
            .alignment(Alignment::Start)
            .build()?)
    }

    fn observed(&self, width: i32, style: &Style) -> Result<Line, FixtureError> {
        let input = self.input(width)?;
        let layout = compose(&input, style)?;
        let [line] = layout.lines() else {
            return Err(format!("expected one line, got {:?}", layout.lines()).into());
        };
        let mut remaining = input.text().clusters().iter();
        let mut cells = Vec::new();
        let mut stop = 0;
        for glyph in line.clusters() {
            let source = remaining.next().ok_or_else(|| "extra cluster".to_owned())?;
            if glyph.range() != source.range()
                || glyph.frame() != self.frame
                || glyph.size() != input.text().size()
            {
                return Err(
                    format!("expected {source:?} in {:?}, got {glyph:?}", self.frame).into(),
                );
            }
            stop = glyph.range().end;
            cells.push(Cell {
                inline: glyph.inline().units(),
                block: glyph.block().units(),
                advance: glyph.advance().units(),
                mode: glyph.writing_mode(),
                transform: glyph.transform(),
            });
        }
        if remaining.next().is_some()
            || line.range() != (0..stop)
            || line.inline_origin().units() != 0
            || line.block_origin().units() != 0
        {
            return Err(format!("expected the whole source at the origin, got {line:?}").into());
        }
        Ok(Line {
            inline: line.inline_extent().units(),
            block: line.block_extent().units(),
            cells,
        })
    }

    fn key(&self, width: u8) -> Option<usize> {
        let character = match self.character {
            'A' => 0,
            '4' => 1,
            'Ａ' => 2,
            '４' => 3,
            _ => return None,
        };
        let frame = match self.frame {
            Frame::FullEm => 0,
            Frame::HalfEm => 1,
            Frame::Proportional => 2,
            _ => return None,
        };
        let shorter = match self.advances.len() {
            1 => 0_usize,
            2 => 9,
            3 => 90,
            _ => return None,
        };
        let sizes = self.advances.iter().try_fold(0_usize, |n, &advance| {
            if advance > 8 {
                return None;
            }
            n.checked_mul(9)?.checked_add(usize::from(advance))
        })?;
        let width = width.checked_add(1)?.checked_sub(self.em)?;
        [
            (3, frame),
            (2, usize::from(self.mode == WritingMode::VerticalRl)),
            (2, usize::from(self.grouped)),
            (9, usize::from(self.em.checked_sub(4)?)),
            (819, shorter.checked_add(sizes)?),
            (3, usize::from(width)),
        ]
        .into_iter()
        .try_fold(character, |n: usize, (base, value)| {
            if value >= base {
                return None;
            }
            n.checked_mul(base)?.checked_add(value)
        })
    }
}

fn lengths() -> impl Iterator<Item = Vec<u8>> {
    let single = (0..=8).map(|a| vec![a]);
    let pairs = (0..=8).flat_map(|a| (0..=8).map(move |b| vec![a, b]));
    let triples =
        (0..=8).flat_map(|a| (0..=8).flat_map(move |b| (0..=8).map(move |c| vec![a, b, c])));
    single.chain(pairs).chain(triples)
}

#[test]
fn a_column_grows_for_a_wide_group_and_keeps_the_odd_margin_on_the_right() {
    for advances in [&[3, 4][..], &[0, 0, 0], &[2, 4, 6], &[1]] {
        for grouped in [false, true] {
            for frame in [Frame::FullEm, Frame::HalfEm, Frame::Proportional] {
                let row = Run {
                    character: '4',
                    frame,
                    mode: WritingMode::VerticalRl,
                    grouped,
                    em: 8,
                    advances,
                };
                assert_eq!(
                    row.observed(8, &Style::default()).expect("run"),
                    row.expected().expect("bounded run"),
                    "3.2.5 {row:?}"
                );
            }
        }
    }
}

fn runs(lengths: &[Vec<u8>]) -> impl Iterator<Item = Run<'_>> {
    ['A', '4', 'Ａ', '４']
        .into_iter()
        .flat_map(move |character| {
            [Frame::FullEm, Frame::HalfEm, Frame::Proportional]
                .into_iter()
                .flat_map(move |frame| {
                    [WritingMode::HorizontalTb, WritingMode::VerticalRl]
                        .into_iter()
                        .flat_map(move |mode| {
                            [false, true].into_iter().flat_map(move |grouped| {
                                (4..=12).flat_map(move |em| {
                                    lengths.iter().map(move |advances| Run {
                                        character,
                                        frame,
                                        mode,
                                        grouped,
                                        em,
                                        advances,
                                    })
                                })
                            })
                        })
                })
        })
}

#[test]
#[ignore = "just conform-orientation checks all 1,061,424 Western runs"]
fn all_western_runs() {
    let mut seen = 0_usize;
    let style = Style::default();
    let lengths = lengths().collect::<Vec<_>>();
    for row in runs(&lengths) {
        let expected = row.expected().expect("bounded run");
        for width in row.em.checked_sub(1).expect("low")..=row.em.checked_add(1).expect("high") {
            assert_eq!(row.key(width), Some(seen), "3.2.5 {row:?} width {width}");
            let actual = row.observed(i32::from(width), &style);
            assert!(
                actual.as_ref().is_ok_and(|line| *line == expected),
                "3.2.3 to 3.2.5 #{seen} {row:?} width {width} expected {expected:?} got {actual:?}, rerun just conform-exhaustive 3.2.5"
            );
            seen = seen.checked_add(1).expect("run count");
        }
    }
    assert_eq!(seen, 1_061_424);
}
