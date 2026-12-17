// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Check D.2 notes 1, 2, 3, and 5 after composing every two-mark line in the stated domain.

mod composition_support;

use composition_support::FixtureError;
use jlreq_core::{
    Alignment, Cluster, ClusterRole, Frame, InlineExtent, Paragraph, ShapedText, Size, Style,
    WritingMode, compose, style::ReductionTable,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mark {
    Dot,
    Decimal,
    Stop,
    Comma,
    Group,
}

impl Mark {
    const fn source(self) -> &'static str {
        match self {
            Self::Dot | Self::Decimal => "・・",
            Self::Stop => "。・",
            Self::Comma | Self::Group => "、・",
        }
    }

    fn solid(self, mode: WritingMode) -> bool {
        mode == WritingMode::VerticalRl && matches!(self, Self::Decimal | Self::Group)
    }
}

#[derive(Clone, Copy, Debug)]
struct Glyph {
    mark: Mark,
    em: u8,
    frame: Frame,
}

impl Glyph {
    fn cluster(self, range: core::ops::Range<usize>) -> Result<Cluster, FixtureError> {
        let advance = match self.frame {
            Frame::FullEm => self.em,
            Frame::HalfEm => self.em.div_ceil(2),
            Frame::Proportional => self.em.checked_add(1).ok_or_else(|| "advance".to_owned())?,
            unsupported => return Err(format!("unlisted frame {unsupported:?}").into()),
        };
        let cluster = Cluster::new(range, InlineExtent::from_units(i32::from(advance)))
            .with_size(Size::square(i32::from(self.em))?)
            .with_frame(self.frame);
        Ok(match self.mark {
            Mark::Decimal => cluster.with_role(ClusterRole::DecimalPoint),
            Mark::Group => cluster.with_role(ClusterRole::DigitGroupSeparator),
            Mark::Stop | Mark::Dot | Mark::Comma => cluster,
        })
    }

    fn body(self) -> Option<i32> {
        if self.frame == Frame::Proportional {
            i32::from(self.em).checked_add(1)
        } else {
            Some(i32::from(self.em.div_ceil(2)))
        }
    }

    fn quarter(self) -> i32 {
        i32::from(self.em.div_ceil(4))
    }
}

#[derive(Clone, Copy, Debug)]
struct Pair {
    first: Glyph,
    last: Glyph,
    mode: WritingMode,
    order: ReductionTable,
}

impl Pair {
    /// Table 1 assigns separate spaces to the two adjacent marks.
    fn following_space(self) -> i32 {
        let leading = self.first;
        if leading.mark.solid(self.mode) {
            return 0;
        }
        match leading.mark {
            Mark::Dot | Mark::Decimal => leading.quarter(),
            Mark::Comma | Mark::Group if self.order == ReductionTable::Table4 => 0,
            Mark::Comma | Mark::Group | Mark::Stop => i32::from(leading.em.div_ceil(2)),
        }
    }

    /// The expected pair records the final dot's position and the line extent.
    /// D.2 note 5 removes both quarters together at stage three.
    fn expected(self, width: i32) -> Option<[i32; 2]> {
        let left = self.following_space();
        let right = if self.last.mark.solid(self.mode) {
            0
        } else {
            self.last.quarter()
        };
        let mut gap = left.checked_add(right)?;
        let mut tail = if self.order == ReductionTable::Table4 {
            0
        } else {
            right
        };
        let first = self.first.body()?;
        let bodies = first.checked_add(self.last.body()?)?;
        let full = bodies.checked_add(gap)?.checked_add(tail)?;

        if self.order == ReductionTable::Table3 && width < full {
            gap = left;
            tail = 0;
        }
        let minimum = match (self.order, self.first.mark) {
            (ReductionTable::Table5, Mark::Comma | Mark::Group) => {
                left.min(self.first.quarter()).checked_add(right)?
            },
            (ReductionTable::Table5, _) => gap,
            (_, Mark::Stop) => left,
            _ => 0,
        };
        let room = width.checked_sub(bodies)?.checked_sub(tail)?;
        let advance = room.clamp(minimum, gap);
        Some([
            first.checked_add(advance)?,
            bodies.checked_add(advance)?.checked_add(tail)?,
        ])
    }

    fn measure(self, width: i32, style: &Style) -> Result<[i32; 2], FixtureError> {
        let clusters = [self.first.cluster(0..3)?, self.last.cluster(3..6)?];
        let text = ShapedText::new(
            self.first.mark.source(),
            Size::square(8)?,
            Frame::HalfEm,
            clusters,
        )?;
        let paragraph = Paragraph::builder(text, InlineExtent::from_units(width))
            .writing_mode(self.mode)
            .alignment(Alignment::Start)
            .build()?;
        let layout = compose(&paragraph, style)?;
        let [line] = layout.lines() else {
            return Err(format!("expected one line, got {:?}", layout.lines()).into());
        };
        let [first, last] = line.clusters() else {
            return Err(format!("expected two marks, got {:?}", line.clusters()).into());
        };
        if first.range() != (0..3) || last.range() != (3..6) || first.inline().units() != 0 {
            return Err(format!("expected ordered marks at the origin, got {line:?}").into());
        }
        Ok([last.inline().units(), line.inline_extent().units()])
    }
}

fn glyphs(marks: &[Mark]) -> impl Iterator<Item = Glyph> {
    marks.iter().flat_map(|&mark| {
        (4..=12).flat_map(move |em| {
            [Frame::HalfEm, Frame::FullEm, Frame::Proportional]
                .into_iter()
                .map(move |frame| Glyph { mark, em, frame })
        })
    })
}

fn glyph_number(glyph: Glyph) -> Option<usize> {
    let mark: usize = match glyph.mark {
        Mark::Dot => 0,
        Mark::Decimal => 1,
        Mark::Stop => 2,
        Mark::Comma => 3,
        Mark::Group => 4,
    };
    let frame = match glyph.frame {
        Frame::HalfEm => 0,
        Frame::FullEm => 1,
        Frame::Proportional => 2,
        _ => return None,
    };
    mark.checked_mul(9)?
        .checked_add(usize::from(glyph.em.checked_sub(4)?))?
        .checked_mul(3)?
        .checked_add(frame)
}

fn ordinal(pair: Pair, width: i32) -> Option<usize> {
    let table = match pair.order {
        ReductionTable::Table3 => 0,
        ReductionTable::Table4 => 1,
        ReductionTable::Table5 => 2,
        _ => return None,
    };
    let mode = match pair.mode {
        WritingMode::HorizontalTb => 0,
        WritingMode::VerticalRl => 1,
        _ => return None,
    };
    let Ok(extent) = usize::try_from(width) else {
        return None;
    };
    [
        (2, mode),
        (135, glyph_number(pair.first)?),
        (54, glyph_number(pair.last)?),
        (40, extent.checked_sub(1)?),
    ]
    .into_iter()
    .try_fold(table, |key: usize, (base, index)| {
        if index >= base {
            return None;
        }
        key.checked_mul(base)?.checked_add(index)
    })
}
fn pairs(order: ReductionTable) -> impl Iterator<Item = (Pair, &'static str)> {
    [WritingMode::HorizontalTb, WritingMode::VerticalRl]
        .into_iter()
        .flat_map(move |mode| {
            glyphs(&[
                Mark::Dot,
                Mark::Decimal,
                Mark::Stop,
                Mark::Comma,
                Mark::Group,
            ])
            .flat_map(move |first| {
                let rule = match first.mark {
                    Mark::Dot | Mark::Decimal => "D.2#1",
                    Mark::Stop => "D.2#2",
                    Mark::Comma | Mark::Group => "D.2#3",
                };
                glyphs(&[Mark::Dot, Mark::Decimal]).map(move |last| {
                    (
                        Pair {
                            first,
                            last,
                            mode,
                            order,
                        },
                        rule,
                    )
                })
            })
        })
}

#[test]
fn the_last_dot_loses_both_quarters_at_the_third_stage() {
    for order in [ReductionTable::Table3, ReductionTable::Table5] {
        let pair = Pair {
            first: Glyph {
                mark: Mark::Comma,
                em: 8,
                frame: Frame::HalfEm,
            },
            last: Glyph {
                mark: Mark::Dot,
                em: 8,
                frame: Frame::HalfEm,
            },
            mode: WritingMode::HorizontalTb,
            order,
        };
        let style = Style::builder()
            .reduction_table(order)
            .build()
            .expect("style");
        let narrow = if order == ReductionTable::Table3 {
            [8, 12]
        } else {
            [9, 15]
        };
        for (width, expected) in [(15, narrow), (16, [10, 16])] {
            assert_eq!(pair.expected(width), Some(expected));
            assert_eq!(pair.measure(width, &style).expect("line"), expected);
        }
    }
}

#[test]
#[ignore = "just conform-tables checks all 1,749,600 two-mark lines"]
fn all_final_dot_pairs() {
    let mut next = 0_usize;
    for order in [
        ReductionTable::Table3,
        ReductionTable::Table4,
        ReductionTable::Table5,
    ] {
        let style = Style::builder()
            .reduction_table(order)
            .build()
            .expect("reduction order");
        for (pair, rule) in pairs(order) {
            for width in 1..=40 {
                assert_eq!(
                    ordinal(pair, width),
                    Some(next),
                    "missing input before {pair:?}, width {width}"
                );
                let expected = pair.expected(width).expect("small integer geometry");
                let observed = pair.measure(width, &style);
                assert!(
                    matches!(&observed, Ok(value) if *value == expected),
                    "{rule} and D.2#5 input #{next}: {pair:?}, width {width}, expected {expected:?}, got {observed:?}, rerun just conform-exhaustive '{rule}'"
                );
                next = next.checked_add(1).expect("finite domain");
            }
        }
    }
    assert_eq!(next, 1_749_600);
}
