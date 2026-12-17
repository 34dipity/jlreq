// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Check the digit and unit boundary in Figure 84 in both orders and writing modes.

mod composition_support;

use composition_support::FixtureError;
use jlreq_core::{
    Alignment, Break, Cluster, ClusterRole, Frame, InlineExtent, Paragraph, ShapedText, Size,
    Style, WritingMode, compose,
    style::{AmbiguousContext, GroupedNumeralQualification, ReductionTable},
};

#[derive(Clone, Copy, Debug)]
struct Policy {
    table: ReductionTable,
    qualify: GroupedNumeralQualification,
    tie: AmbiguousContext,
}

impl Policy {
    fn style(self) -> Result<Style, jlreq_core::StyleError> {
        Style::builder()
            .reduction_table(self.table)
            .grouped_numeral_qualification(self.qualify)
            .ambiguous_context(self.tie)
            .build()
    }
}

#[derive(Clone, Copy, Debug)]
struct Pair {
    mode: WritingMode,
    alignment: Alignment,
    frame: Frame,
    role: Option<ClusterRole>,
    unit_first: bool,
    digit: u8,
    left: u8,
    right: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Class {
    Grouped,
    Unit,
    Western,
}

#[derive(Debug, PartialEq, Eq)]
enum Lines {
    Together { second: i32, extent: i32 },
    Apart { first: i32, second: i32 },
}

impl Pair {
    /// Appendix A.25 lists only the four digits U+0031 through U+0034.
    fn class(self, policy: Policy) -> Class {
        let in_unit = (1..=4).contains(&self.digit);
        if in_unit && self.role == Some(ClusterRole::UnitSymbol) {
            Class::Unit
        } else if self.frame == Frame::Proportional {
            Class::Western
        } else if self.role.is_some() {
            Class::Grouped
        } else if policy.qualify == GroupedNumeralQualification::ByRole {
            Class::Western
        } else if in_unit && policy.tie == AmbiguousContext::HighestClass {
            Class::Unit
        } else {
            Class::Grouped
        }
    }

    /// Table 1 bills the quarter em to the preceding character.
    /// Only two of the four ordered boundaries can shrink in Tables 3 and 4.
    /// Tables 2 and 6 permit a break and residual expansion only beside cl-24.
    fn expected(self, policy: Policy, width: i32) -> Option<Lines> {
        let first = i32::from(self.left.div_ceil(2));
        let second = i32::from(self.right.div_ceil(2));
        let bodies = first.checked_add(second)?;
        let class = self.class(policy);
        let natural = match class {
            Class::Grouped => i32::from(self.left.div_ceil(4)),
            Class::Western if !self.unit_first => i32::from(self.left.div_ceil(4)),
            Class::Western | Class::Unit => 0,
        };
        let reducible = matches!(
            (class, self.unit_first),
            (Class::Grouped, true) | (Class::Western, false)
        );
        let floor = if reducible && policy.table != ReductionTable::Table5 {
            i32::from(self.left.div_ceil(8))
        } else {
            natural
        };
        let room = width.checked_sub(bodies)?;
        if room < floor && class == Class::Grouped {
            return Some(Lines::Apart { first, second });
        }
        let gap = if class == Class::Grouped && self.alignment == Alignment::Justify {
            room
        } else {
            room.clamp(floor, natural)
        };
        Some(Lines::Together {
            second: first.checked_add(gap)?,
            extent: bodies.checked_add(gap)?,
        })
    }

    fn text(self) -> Result<ShapedText, FixtureError> {
        let digit = char::from(
            b'0'.checked_add(self.digit)
                .ok_or_else(|| "digit".to_owned())?,
        );
        let source = if self.unit_first {
            format!("k{digit}X")
        } else {
            format!("{digit}kX")
        };
        let glyph = |range, em: u8, unit: bool| -> Result<Cluster, FixtureError> {
            let cluster = Cluster::new(range, InlineExtent::from_units(i32::from(em.div_ceil(2))))
                .with_size(Size::square(i32::from(em))?);
            if unit {
                return Ok(cluster
                    .with_frame(Frame::Proportional)
                    .with_role(ClusterRole::UnitSymbol));
            }
            let cluster = cluster.with_frame(self.frame);
            Ok(if let Some(role) = self.role {
                cluster.with_role(role)
            } else {
                cluster
            })
        };
        Ok(ShapedText::new(
            source,
            Size::square(8)?,
            Frame::Proportional,
            [
                glyph(0..1, self.left, self.unit_first)?,
                glyph(1..2, self.right, !self.unit_first)?,
                Cluster::new(2..3, InlineExtent::from_units(4)),
            ],
        )?)
    }

    fn observe(self, width: i32, style: &Style) -> Result<Lines, FixtureError> {
        let paragraph = Paragraph::builder(self.text()?, InlineExtent::from_units(width))
            .writing_mode(self.mode)
            .alignment(self.alignment)
            .breaks([Break::allowed(1), Break::mandatory(2)])
            .build()?;
        let layout = compose(&paragraph, style)?;
        let Some((tail, lines)) = layout.lines().split_last() else {
            return Err("no last line".to_owned().into());
        };
        if tail.range() != (2..3)
            || !layout
                .lines()
                .iter()
                .flat_map(jlreq_core::Line::clusters)
                .map(jlreq_core::ClusterPlacement::range)
                .eq([0..1, 1..2, 2..3])
        {
            return Err(format!("source ranges changed {layout:?}").into());
        }
        match lines {
            [one] if one.range() == (0..2) => {
                let [first, second] = one.clusters() else {
                    return Err(format!("expected two clusters {one:?}").into());
                };
                if first.inline().units() != 0 {
                    return Err(format!("displaced first cluster {first:?}").into());
                }
                Ok(Lines::Together {
                    second: second.inline().units(),
                    extent: one.inline_extent().units(),
                })
            },
            [one, two]
                if one.range() == (0..1)
                    && two.range() == (1..2)
                    && lines.iter().all(
                        |line| matches!(line.clusters(), [glyph] if glyph.inline().units() == 0),
                    ) =>
            {
                Ok(Lines::Apart {
                    first: one.inline_extent().units(),
                    second: two.inline_extent().units(),
                })
            },
            _ => Err(format!("wrong breaks {layout:?}").into()),
        }
    }

    fn key(self, policy: Policy, width: u8) -> Option<usize> {
        let table = match policy.table {
            ReductionTable::Table3 => 0_usize,
            ReductionTable::Table4 => 1,
            ReductionTable::Table5 => 2,
            _ => return None,
        };
        let role = match self.role {
            None => 0,
            Some(ClusterRole::GroupedNumeral) => 1,
            Some(ClusterRole::UnitSymbol) => 2,
            _ => return None,
        };
        [
            (
                2,
                usize::from(policy.qualify == GroupedNumeralQualification::ByRole),
            ),
            (2, usize::from(policy.tie == AmbiguousContext::HighestClass)),
            (2, usize::from(self.mode == WritingMode::VerticalRl)),
            (2, usize::from(self.alignment == Alignment::Justify)),
            (2, usize::from(self.frame == Frame::Proportional)),
            (3, role),
            (2, usize::from(self.unit_first)),
            (10, usize::from(self.digit)),
            (9, usize::from(self.left.checked_sub(8)?)),
            (9, usize::from(self.right.checked_sub(8)?)),
            (14, usize::from(width.checked_sub(8)?)),
        ]
        .into_iter()
        .try_fold(table, |key, (base, index)| {
            if index >= base {
                return None;
            }
            key.checked_mul(base)?.checked_add(index)
        })
    }
}

fn policies() -> impl Iterator<Item = Policy> {
    [
        ReductionTable::Table3,
        ReductionTable::Table4,
        ReductionTable::Table5,
    ]
    .into_iter()
    .flat_map(|table| {
        [
            GroupedNumeralQualification::ByWidth,
            GroupedNumeralQualification::ByRole,
        ]
        .into_iter()
        .flat_map(move |qualify| {
            [
                AmbiguousContext::LowestClass,
                AmbiguousContext::HighestClass,
            ]
            .into_iter()
            .map(move |tie| Policy {
                table,
                qualify,
                tie,
            })
        })
    })
}

fn pairs() -> impl Iterator<Item = Pair> {
    let roles = [
        None,
        Some(ClusterRole::GroupedNumeral),
        Some(ClusterRole::UnitSymbol),
    ];
    [WritingMode::HorizontalTb, WritingMode::VerticalRl]
        .into_iter()
        .flat_map(move |mode| {
            [Alignment::Start, Alignment::Justify]
                .into_iter()
                .flat_map(move |alignment| {
                    [Frame::HalfEm, Frame::Proportional]
                        .into_iter()
                        .flat_map(move |frame| {
                            roles.into_iter().flat_map(move |role| {
                                [false, true].into_iter().flat_map(move |unit_first| {
                                    (0..=9).flat_map(move |digit| {
                                        (8..=16).flat_map(move |left| {
                                            (8..=16).map(move |right| Pair {
                                                mode,
                                                alignment,
                                                frame,
                                                role,
                                                unit_first,
                                                digit,
                                                left,
                                                right,
                                            })
                                        })
                                    })
                                })
                            })
                        })
                })
        })
}

#[test]
fn a_digit_before_a_unit_breaks_only_when_its_class_allows_it() {
    let pair = Pair {
        mode: WritingMode::HorizontalTb,
        alignment: Alignment::Start,
        frame: Frame::HalfEm,
        role: None,
        unit_first: false,
        digit: 0,
        left: 8,
        right: 8,
    };
    for (qualify, expected) in [
        (
            GroupedNumeralQualification::ByWidth,
            Lines::Apart {
                first: 4,
                second: 4,
            },
        ),
        (
            GroupedNumeralQualification::ByRole,
            Lines::Together {
                second: 5,
                extent: 9,
            },
        ),
    ] {
        let policy = Policy {
            table: ReductionTable::Table3,
            qualify,
            tie: AmbiguousContext::LowestClass,
        };
        let style = policy.style().expect("style");
        assert_eq!(pair.expected(policy, 8).as_ref(), Some(&expected));
        assert_eq!(pair.observe(8, &style).expect("digit and unit"), expected);
    }
}

#[test]
#[ignore = "just conform-tables checks all 6,531,840 boundaries in both orders"]
fn all_digit_unit_pairs() {
    let mut seen = 0_usize;
    for policy in policies() {
        let style = policy.style().expect("valid style");
        for pair in pairs() {
            for width in 8..=21 {
                assert_eq!(
                    pair.key(policy, width),
                    Some(seen),
                    "3.1.10 {pair:?} {policy:?} width {width}"
                );
                let expected = pair
                    .expected(policy, i32::from(width))
                    .expect("bounded widths");
                let actual = pair.observe(i32::from(width), &style);
                assert!(
                    actual.as_ref().is_ok_and(|value| *value == expected),
                    "3.1.10 and 3.2.6 #{seen} {pair:?} {policy:?} width {width} expected {expected:?} got {actual:?}, rerun just conform-exhaustive 3.1.10"
                );
                seen = seen.checked_add(1).expect("pair count");
            }
        }
    }
    assert_eq!(seen, 6_531_840);
}
