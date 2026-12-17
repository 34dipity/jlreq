// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Exercise equal reductions and proportional expansion of two Western word spaces.

mod composition_support;

use composition_support::FixtureError;
use jlreq_core::{
    Alignment, Break, Cluster, Frame, InlineExtent, Paragraph, ShapedText, Size, Style,
    WritingMode, compose,
    style::{ReductionTable, Remainder},
};

#[derive(Clone, Copy, Debug)]
struct Space {
    em: u8,
    advance: u8,
}

impl Space {
    fn cluster(self, range: core::ops::Range<usize>) -> Result<Cluster, FixtureError> {
        Ok(
            Cluster::new(range, InlineExtent::from_units(i32::from(self.advance)))
                .with_size(Size::square(i32::from(self.em))?),
        )
    }

    fn room(self, grow: bool) -> Option<i32> {
        let initial = i32::from(self.advance);
        let limit = self.em.div_ceil(if grow { 2 } else { 4 });
        let difference = i32::from(limit).checked_sub(initial)?;
        Some(if grow {
            difference.max(0)
        } else {
            difference.min(0).checked_neg()?
        })
    }

    fn ordinal(self) -> Option<usize> {
        usize::from(self.em.checked_sub(4)?)
            .checked_mul(7)?
            .checked_add(usize::from(self.advance.checked_sub(1)?))
    }
}

#[derive(Clone, Copy, Debug)]
struct Row {
    left: Space,
    right: Space,
    mode: WritingMode,
    order: ReductionTable,
    remainder: Remainder,
}

impl Row {
    fn key(self, width: i32) -> Option<usize> {
        let family = match self.order {
            ReductionTable::Table3 => 0,
            ReductionTable::Table4 => 1,
            ReductionTable::Table5 => 2,
            _ => return None,
        };
        let end = match self.remainder {
            Remainder::Leading => 0,
            Remainder::Trailing => 1,
            _ => return None,
        };
        let vertical = match self.mode {
            WritingMode::HorizontalTb => 0,
            WritingMode::VerticalRl => 1,
            _ => return None,
        };
        let Ok(units) = usize::try_from(width) else {
            return None;
        };
        [
            (2, end),
            (2, vertical),
            (63, self.left.ordinal()?),
            (63, self.right.ordinal()?),
            (21, units.checked_sub(1)?),
        ]
        .into_iter()
        .try_fold(family, |key: usize, (base, index)| {
            if index >= base {
                return None;
            }
            key.checked_mul(base)?.checked_add(index)
        })
    }

    /// With two spaces, the exact first share lies in an interval fixed by both limits.
    fn split(self, change: i32) -> Option<[i32; 3]> {
        let grow = change > 0;
        let left = self.left.room(grow)?;
        let right = self.right.room(grow)?;
        let total = change.checked_abs()?.min(left.checked_add(right)?);
        let (x, y) = if grow {
            (i32::from(self.left.em), i32::from(self.right.em))
        } else {
            (1, 1)
        };
        let denominator = x.checked_add(y)?;
        let rounding = if self.remainder == Remainder::Leading {
            denominator.checked_sub(1)?
        } else {
            0
        };
        let ideal = total
            .checked_mul(x)?
            .checked_add(rounding)?
            .checked_div(denominator)?;
        let first = ideal.clamp(total.checked_sub(right)?.max(0), left.min(total));
        let sign = change.signum();
        Some([
            first.checked_mul(sign)?,
            total.checked_sub(first)?.checked_mul(sign)?,
            change.checked_sub(total)?.max(0),
        ])
    }

    /// Table 6 gives all four gaps the last stage at cl-27 and cl-26 boundaries.
    fn residual(self, amount: i32) -> Option<[i32; 4]> {
        let weights = [4, i32::from(self.left.em), 4, i32::from(self.right.em)];
        let total = weights.into_iter().try_fold(0_i32, i32::checked_add)?;
        let mut result = [0_i32; 4];
        let mut left = amount;
        for (slot, weight) in result.iter_mut().zip(weights) {
            *slot = amount.checked_mul(weight)?.checked_div(total)?;
            left = left.checked_sub(*slot)?;
        }
        let mut eligible = result.iter_mut().zip(weights);
        while left > 0 {
            let (slot, weight) = if self.remainder == Remainder::Leading {
                eligible.next()?
            } else {
                eligible.next_back()?
            };
            if amount.checked_mul(weight)?.checked_rem(total)? != 0 {
                *slot = slot.checked_add(1)?;
                left = left.checked_sub(1)?;
            }
        }
        Some(result)
    }

    fn positions(self, width: i32) -> Option<[i32; 6]> {
        let left = i32::from(self.left.advance);
        let right = i32::from(self.right.advance);
        let natural = 6_i32.checked_add(left)?.checked_add(right)?;
        let [left_delta, right_delta, rest] = self.split(width.checked_sub(natural)?)?;
        let [a, b, c, d] = self.residual(rest)?;
        let first = 2_i32.checked_add(a)?;
        let middle = first
            .checked_add(left)?
            .checked_add(left_delta)?
            .checked_add(b)?;
        let second = middle.checked_add(2)?.checked_add(c)?;
        let last = second
            .checked_add(right)?
            .checked_add(right_delta)?
            .checked_add(d)?;
        Some([0, first, middle, second, last, last.checked_add(2)?])
    }

    fn compose(self, width: i32, style: &Style) -> Result<[i32; 6], FixtureError> {
        let letter = |range| Cluster::new(range, InlineExtent::from_units(2));
        let text = ShapedText::new(
            "A B CX",
            Size::square(4)?,
            Frame::Proportional,
            [
                letter(0..1),
                self.left.cluster(1..2)?,
                letter(2..3),
                self.right.cluster(3..4)?,
                letter(4..5),
                letter(5..6),
            ],
        )?;
        let paragraph = Paragraph::builder(text, InlineExtent::from_units(width))
            .writing_mode(self.mode)
            .alignment(Alignment::Justify)
            .breaks([Break::mandatory(5)])
            .build()?;
        let layout = compose(&paragraph, style)?;
        let [first, last] = layout.lines() else {
            return Err(format!("expected two lines, got {:?}", layout.lines()).into());
        };
        let [a, left, b, right, c] = first.clusters() else {
            return Err(format!("expected five clusters, got {first:?}").into());
        };
        if first.range() != (0..5) || last.range() != (5..6) {
            return Err(format!("wrong forced break {first:?} {last:?}").into());
        }
        Ok([
            a.inline().units(),
            left.inline().units(),
            b.inline().units(),
            right.inline().units(),
            c.inline().units(),
            first.inline_extent().units(),
        ])
    }
}

fn spaces() -> impl Iterator<Item = Space> {
    (4..=12).flat_map(|em| (1..=7).map(move |advance| Space { em, advance }))
}

fn rows(order: ReductionTable, remainder: Remainder) -> impl Iterator<Item = Row> {
    [WritingMode::HorizontalTb, WritingMode::VerticalRl]
        .into_iter()
        .flat_map(move |mode| {
            spaces().flat_map(move |left| {
                spaces().map(move |right| Row {
                    left,
                    right,
                    mode,
                    order,
                    remainder,
                })
            })
        })
}

#[test]
fn unequal_em_sizes_take_equal_reductions_before_rounding() {
    for remainder in [Remainder::Leading, Remainder::Trailing] {
        let row = Row {
            left: Space { em: 4, advance: 4 },
            right: Space { em: 12, advance: 6 },
            mode: WritingMode::HorizontalTb,
            order: ReductionTable::Table3,
            remainder,
        };
        let style = Style::builder()
            .reduction_table(row.order)
            .remainder(remainder)
            .build()
            .expect("style");
        let odd = if remainder == Remainder::Leading {
            [0, 2, 4, 6, 11, 13]
        } else {
            [0, 2, 5, 7, 11, 13]
        };
        for (width, expected) in [(12, [0, 2, 4, 6, 10, 12]), (13, odd)] {
            assert_eq!(row.positions(width), Some(expected));
            assert_eq!(row.compose(width, &style).expect("word spaces"), expected);
        }
    }
}

#[test]
#[ignore = "just conform-tables checks all 1,000,188 two-space lines"]
fn all_two_space_lines() {
    let mut index = 0_usize;
    for order in [
        ReductionTable::Table3,
        ReductionTable::Table4,
        ReductionTable::Table5,
    ] {
        for remainder in [Remainder::Leading, Remainder::Trailing] {
            let style = Style::builder()
                .reduction_table(order)
                .remainder(remainder)
                .build()
                .expect("style");
            for row in rows(order, remainder) {
                for width in 1..=21 {
                    assert_eq!(
                        row.key(width),
                        Some(index),
                        "3.8.3 and 3.8.4 input {row:?} width {width}"
                    );
                    let expected = row.positions(width).expect("bounded widths");
                    let observed = row.compose(width, &style);
                    assert!(
                        observed.as_ref().is_ok_and(|actual| actual == &expected),
                        "3.8.3 and 3.8.4 input #{index} {row:?} width {width}, expected {expected:?}, got {observed:?}, rerun just conform-exhaustive 3.8.3"
                    );
                    index = index.checked_add(1).expect("input count");
                }
            }
        }
    }
    assert_eq!(index, 1_000_188);
}
