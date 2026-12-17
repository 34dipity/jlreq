// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Place all four expansion opportunities on one line in both directions.

mod composition_support;

use composition_support::FixtureError;
use jlreq_core::{
    Alignment, Break, Cluster, Frame, InlineExtent, Paragraph, ShapedText, Size, Style,
    WritingMode, compose,
    style::{ExpansionOrder, JapaneseLatinExpansionCeiling as Ceiling, ReductionTable, Remainder},
};

#[derive(Clone, Copy, Debug)]
struct Policy {
    table: ReductionTable,
    limit: Ceiling,
    order: ExpansionOrder,
    end: Remainder,
}

impl Policy {
    fn style(self) -> Result<Style, jlreq_core::StyleError> {
        Style::builder()
            .reduction_table(self.table)
            .japanese_latin_expansion_ceiling(self.limit)
            .expansion_order(self.order)
            .remainder(self.end)
            .build()
    }
}

#[derive(Clone, Copy, Debug)]
struct Row {
    policy: Policy,
    mode: WritingMode,
    reverse: bool,
    adjacent: char,
    other: char,
    em: u8,
    space: u8,
}

const fn rank(c: char) -> Option<usize> {
    match c {
        'あ' => Some(0),
        'ア' => Some(1),
        '日' => Some(2),
        _ => None,
    }
}

impl Row {
    fn key(self, extra: u8) -> Option<usize> {
        let table = match self.policy.table {
            ReductionTable::Table3 => 0,
            ReductionTable::Table4 => 1,
            ReductionTable::Table5 => 2,
            _ => return None,
        };
        let limit = match self.policy.limit {
            Ceiling::HalfEm => 0,
            Ceiling::ThirdEm => 1,
            Ceiling::Rigid => 2,
            _ => return None,
        };
        let order = match self.policy.order {
            ExpansionOrder::Jis => 0,
            ExpansionOrder::Implementation => 1,
            _ => return None,
        };
        let end = match self.policy.end {
            Remainder::Leading => 0,
            Remainder::Trailing => 1,
            _ => return None,
        };
        let mode = match self.mode {
            WritingMode::HorizontalTb => 0,
            WritingMode::VerticalRl => 1,
            _ => return None,
        };
        [
            (3, limit),
            (2, order),
            (2, end),
            (2, mode),
            (2, usize::from(self.reverse)),
            (3, rank(self.adjacent)?),
            (3, rank(self.other)?),
            (12, usize::from(self.em.checked_sub(1)?)),
            (8, usize::from(self.space)),
            (25, usize::from(extra)),
        ]
        .into_iter()
        .try_fold(table, |key: usize, (base, digit)| {
            if digit >= base {
                return None;
            }
            key.checked_mul(base)?.checked_add(digit)
        })
    }

    const fn boundary_room(self) -> Option<u8> {
        let quarter = self.em.div_ceil(4);
        let ceiling = match (self.policy.table, self.adjacent, self.policy.limit) {
            (ReductionTable::Table5, _, _) | (_, '日', Ceiling::Rigid) => quarter,
            (_, '日', Ceiling::ThirdEm) => self.em.div_ceil(3),
            _ => self.em.div_ceil(2),
        };
        ceiling.checked_sub(quarter)
    }

    /// Each of the first three stages has exactly one candidate.
    fn gaps(self, extra: u8) -> Option<[u8; 5]> {
        let half = self.em.div_ceil(2);
        let word = extra.min(half.checked_sub(self.space.min(half))?);
        let room = self.boundary_room()?;
        let boundary = extra.checked_sub(word)?.min(room);
        let rest = extra.checked_sub(word)?.checked_sub(boundary)?;
        let japanese = rest.min(self.em.div_ceil(4));
        let residual = rest.checked_sub(japanese)?;
        let western = self.policy.order == ExpansionOrder::Implementation;
        let mut open = [western, true, true, room > 0, true];
        let mut gaps = if self.reverse {
            open.reverse();
            [japanese, boundary, 0, word, 0]
        } else {
            [0, 0, word, boundary, japanese]
        };
        let Ok(count) = u8::try_from(open.iter().filter(|gap| **gap).count()) else {
            return None;
        };
        let share = residual.checked_div(count)?;
        let remainder = residual.checked_rem(count)?;
        let mut index = 0_u8;
        for (gap, eligible) in gaps.iter_mut().zip(open) {
            if eligible {
                let round_up = match self.policy.end {
                    Remainder::Leading => index < remainder,
                    Remainder::Trailing => index >= count.checked_sub(remainder)?,
                    _ => return None,
                };
                *gap = gap.checked_add(share)?.checked_add(u8::from(round_up))?;
                index = index.checked_add(1)?;
            }
        }
        Some(gaps)
    }

    fn line_width(self, extra: u8) -> Option<i32> {
        let letters = self.em.div_ceil(2).checked_mul(3)?;
        let pair = self.em.checked_mul(2)?;
        let width = letters
            .checked_add(pair)?
            .checked_add(self.space)?
            .checked_add(self.em.div_ceil(4))?
            .checked_add(extra)?;
        Some(i32::from(width))
    }

    fn expected(self, extra: u8) -> Option<Geometry> {
        let gaps = self.gaps(extra)?;
        let half = self.em.div_ceil(2);
        let quarter = self.em.div_ceil(4);
        let advances = if self.reverse {
            [
                self.em,
                self.em.checked_add(quarter)?,
                half,
                self.space,
                half,
                half,
            ]
        } else {
            [
                half,
                half,
                self.space,
                half.checked_add(quarter)?,
                self.em,
                self.em,
            ]
        };
        let mut width = 0_i32;
        let mut cells = [(0, 0); 6];
        for ((cell, advance), gap) in cells
            .iter_mut()
            .zip(advances)
            .zip(gaps.into_iter().chain([0]))
        {
            *cell = (width, i32::from(advance));
            width = width
                .checked_add(i32::from(advance))?
                .checked_add(i32::from(gap))?;
        }
        Some(Geometry { cells, width })
    }

    fn compose(self, width: i32, style: &Style) -> Result<Geometry, FixtureError> {
        let mut run = ['A', 'B', ' ', 'C', self.adjacent, self.other];
        if self.reverse {
            run.reverse();
        }
        let source = run.into_iter().chain(['末']).collect::<String>();
        let clusters = source
            .char_indices()
            .zip(
                source
                    .char_indices()
                    .skip(1)
                    .map(|(i, _)| i)
                    .chain([source.len()]),
            )
            .map(|((start, c), end)| {
                let (advance, frame) = match c {
                    ' ' => (self.space, Frame::Proportional),
                    'A' | 'B' | 'C' => (self.em.div_ceil(2), Frame::Proportional),
                    _ => (self.em, Frame::FullEm),
                };
                Cluster::new(start..end, InlineExtent::from_units(i32::from(advance)))
                    .with_frame(frame)
            });
        let text = ShapedText::new(
            &source,
            Size::square(i32::from(self.em))?,
            Frame::FullEm,
            clusters,
        )?;
        let paragraph = Paragraph::builder(text, InlineExtent::from_units(width))
            .writing_mode(self.mode)
            .alignment(Alignment::Justify)
            .breaks([Break::mandatory(10)])
            .build()?;
        let layout = compose(&paragraph, style)?;
        let [first, last] = layout.lines() else {
            return Err(format!("expected two lines, got {:?}", layout.lines()).into());
        };
        if first.range() != (0..10) || last.range() != (10..13) || first.clusters().len() != 6 {
            return Err(format!("unexpected ranges or clusters in {:?}", layout.lines()).into());
        }
        let mut cells = [(0, 0); 6];
        for (cell, cluster) in cells.iter_mut().zip(first.clusters()) {
            *cell = (cluster.inline().units(), cluster.advance().units());
        }
        Ok(Geometry {
            cells,
            width: first.inline_extent().units(),
        })
    }
}

#[derive(Debug, PartialEq)]
struct Geometry {
    cells: [(i32, i32); 6],
    width: i32,
}

fn policies() -> impl Iterator<Item = Policy> {
    [
        ReductionTable::Table3,
        ReductionTable::Table4,
        ReductionTable::Table5,
    ]
    .into_iter()
    .flat_map(|table| {
        [Ceiling::HalfEm, Ceiling::ThirdEm, Ceiling::Rigid]
            .into_iter()
            .flat_map(move |limit| {
                [ExpansionOrder::Jis, ExpansionOrder::Implementation]
                    .into_iter()
                    .flat_map(move |order| {
                        [Remainder::Leading, Remainder::Trailing]
                            .into_iter()
                            .map(move |end| Policy {
                                table,
                                limit,
                                order,
                                end,
                            })
                    })
            })
    })
}

fn rows(policy: Policy) -> impl Iterator<Item = Row> {
    const PAIR: [char; 3] = ['あ', 'ア', '日'];
    [WritingMode::HorizontalTb, WritingMode::VerticalRl]
        .into_iter()
        .flat_map(move |mode| {
            [false, true].into_iter().flat_map(move |reverse| {
                PAIR.into_iter().flat_map(move |adjacent| {
                    PAIR.into_iter().flat_map(move |other| {
                        (1..=12).flat_map(move |em| {
                            (0..=7).map(move |space| Row {
                                policy,
                                mode,
                                reverse,
                                adjacent,
                                other,
                                em,
                                space,
                            })
                        })
                    })
                })
            })
        })
}

#[test]
fn the_fourth_stage_can_open_the_western_pair() {
    let row = Row {
        policy: Policy {
            table: ReductionTable::Table3,
            limit: Ceiling::HalfEm,
            order: ExpansionOrder::Jis,
            end: Remainder::Leading,
        },
        mode: WritingMode::HorizontalTb,
        reverse: false,
        adjacent: '日',
        other: '日',
        em: 12,
        space: 4,
    };
    assert_eq!(row.line_width(11), Some(60));
    let mut alternate = row;
    alternate.policy.order = ExpansionOrder::Implementation;
    for (input, cells) in [
        (row, [(0, 6), (6, 6), (13, 4), (20, 9), (33, 12), (48, 12)]),
        (
            alternate,
            [(0, 6), (7, 6), (14, 4), (21, 9), (33, 12), (48, 12)],
        ),
    ] {
        let style = input.policy.style().expect("style");
        let observed = input.compose(60, &style).expect("mixed line");
        assert_eq!(observed, Geometry { cells, width: 60 });
        assert_eq!(input.expected(11), Some(observed));
    }
}

#[test]
#[ignore = "just conform-expansion checks all 3,110,400 lines"]
fn all_expansion_stages() {
    let mut index = 0_usize;
    for policy in policies() {
        let style = policy.style().expect("style");
        for row in rows(policy) {
            for extra in 0..=24 {
                assert_eq!(
                    row.key(extra),
                    Some(index),
                    "3.8.4 input {row:?} extra {extra}"
                );
                let expected = row.expected(extra).expect("bounded geometry");
                let width = row.line_width(extra).expect("bounded line width");
                assert_eq!(expected.width, width, "3.8.4 input {row:?} extra {extra}");
                let observed = row.compose(width, &style);
                assert!(
                    observed.as_ref().is_ok_and(|actual| actual == &expected),
                    "3.8.4 input #{index} {row:?} extra {extra}, expected {expected:?}, got {observed:?}, rerun just conform-exhaustive 3.8.4"
                );
                index = index.checked_add(1).expect("input count");
            }
        }
    }
    assert_eq!(index, 3_110_400);
}
