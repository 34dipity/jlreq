// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Check short readings before and after a break through sections 3.3.4, 3.3.5, 3.3.7 and F.1.

mod composition_support;

use composition_support::FixtureError;
use jlreq_core::{
    Alignment, Break, Cluster, Construct, CoordinateTransform, Frame, InlineExtent, Paragraph,
    Ruby, RubyKind, RubyRun, ShapedText, Size, Style, WritingMode, compose,
    style::{JukugoRubyLayout, Remainder, RubyAlignment},
};
use std::ops::Range;

#[derive(Clone, Copy, Debug)]
struct Policy {
    alignment: RubyAlignment,
    method: JukugoRubyLayout,
    remainder: Remainder,
}

impl Policy {
    fn style(self) -> Result<Style, jlreq_core::StyleError> {
        Style::builder()
            .ruby_alignment(self.alignment)
            .jukugo_ruby_layout(self.method)
            .remainder(self.remainder)
            .build()
    }
}

#[derive(Clone, Copy, Debug)]
struct Reading {
    count: u8,
    size: u8,
}

impl Reading {
    fn offset(self, em: i32, mode: WritingMode, alignment: RubyAlignment) -> Option<i32> {
        if mode == WritingMode::VerticalRl && alignment == RubyAlignment::Katatsuki {
            return Some(0);
        }
        let extent = i32::from(self.size).checked_mul(i32::from(self.count))?;
        em.checked_sub(extent)?.checked_div(2)
    }
}

#[derive(Clone, Copy, Debug)]
enum Offer {
    None,
    Allowed,
    Discretionary,
    Mandatory,
}

impl Offer {
    const ALL: [Self; 4] = {
        match Self::None {
            Self::None | Self::Allowed | Self::Discretionary | Self::Mandatory => {},
        }
        [
            Self::None,
            Self::Allowed,
            Self::Discretionary,
            Self::Mandatory,
        ]
    };

    const fn input(self) -> Option<Break> {
        match self {
            Self::None => None,
            Self::Allowed => Some(Break::allowed(3)),
            Self::Discretionary => Some(Break::discretionary(3)),
            Self::Mandatory => Some(Break::mandatory(3)),
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct Pair {
    kind: RubyKind,
    mode: WritingMode,
    offer: Offer,
    em: u8,
    first: Reading,
    last: Reading,
}

#[derive(Debug, PartialEq, Eq)]
struct Mark {
    base: Range<usize>,
    range: Range<usize>,
    inline: i32,
    block: i32,
    size: i32,
}

#[derive(Debug, PartialEq, Eq)]
struct Line {
    range: Range<usize>,
    extent: i32,
    origin: i32,
    height: i32,
    bases: Vec<(Range<usize>, i32, i32)>,
    marks: Vec<Mark>,
}

impl Pair {
    fn expected(self, width: i32, alignment: RubyAlignment) -> Option<Vec<Line>> {
        let em = i32::from(self.em);
        let total = em.checked_mul(2)?;
        let split = match self.offer {
            Offer::None => false,
            Offer::Allowed | Offer::Discretionary => total > width,
            Offer::Mandatory => true,
        };
        let first = [self.first];
        let last = [self.last];
        let both = [self.first, self.last];
        let rows = if split {
            vec![&first[..], &last[..]]
        } else {
            vec![&both[..]]
        };
        let vertical = self.mode == WritingMode::VerticalRl;
        let sign = if vertical { -1_i32 } else { 1 };
        let mut origin = 0_i32;
        let mut base = 0_usize;
        let mut annotation = 0_usize;
        let mut lines = Vec::new();
        for row in rows {
            let start = base;
            let band = i32::from(row.iter().map(|reading| reading.size).max()?);
            let height = band.checked_add(em)?;
            let baseline = origin.checked_add(sign.checked_mul(band)?)?;
            let mut extent = 0_i32;
            let mut bases = Vec::new();
            let mut marks = Vec::new();
            for reading in row {
                let end = base.checked_add(3)?;
                bases.push((base..end, extent, baseline));
                let size = i32::from(reading.size);
                let shift = reading.offset(em, self.mode, alignment)?;
                let mut inline = extent.checked_add(shift)?;
                let block = baseline.checked_sub(sign.checked_mul(size)?)?;
                for _ in 0..reading.count {
                    let stop = annotation.checked_add(3)?;
                    marks.push(Mark {
                        base: base..end,
                        range: annotation..stop,
                        inline,
                        block,
                        size,
                    });
                    inline = inline.checked_add(size)?;
                    annotation = stop;
                }
                base = end;
                extent = extent.checked_add(em)?;
            }
            lines.push(Line {
                range: start..base,
                extent,
                origin,
                height,
                bases,
                marks,
            });
            origin = origin.checked_add(sign.checked_mul(height)?)?;
        }
        Some(lines)
    }

    fn input(self, width: i32) -> Result<Paragraph, FixtureError> {
        let em = i32::from(self.em);
        let mut source = String::new();
        let mut clusters = Vec::new();
        let mut runs = Vec::new();
        let mut bases = Vec::new();
        for (base, reading) in [(0..3, self.first), (3..6, self.last)] {
            let start = source.len();
            let size = i32::from(reading.size);
            for _ in 0..reading.count {
                let byte = source.len();
                source.push('に');
                clusters.push(
                    Cluster::new(byte..source.len(), InlineExtent::from_units(size))
                        .with_size(Size::square(size)?),
                );
            }
            runs.push(RubyRun::new(base.clone(), start..source.len()));
            bases.push(Cluster::new(base, InlineExtent::from_units(em)));
        }
        let text = ShapedText::new("日本", Size::square(em)?, Frame::FullEm, bases)?;
        let annotation = ShapedText::new(
            source,
            Size::square(i32::from(self.first.size))?,
            Frame::FullEm,
            clusters,
        )?;
        let ruby = Ruby::new(self.kind, 0..6, annotation, runs)?;
        Ok(Paragraph::builder(text, InlineExtent::from_units(width))
            .writing_mode(self.mode)
            .alignment(Alignment::Start)
            .constructs([Construct::ruby(ruby)])
            .breaks(self.offer.input())
            .build()?)
    }

    fn observe(self, width: i32, style: &Style) -> Result<Vec<Line>, FixtureError> {
        let input = self.input(width)?;
        let layout = compose(&input, style)?;
        let mut lines = Vec::new();
        for line in layout.lines() {
            let mut bases = Vec::new();
            for glyph in line.clusters() {
                if glyph.advance().units() != i32::from(self.em)
                    || glyph.writing_mode() != self.mode
                {
                    return Err(format!(
                        "expected base in {:?} at {} units, got {glyph:?}",
                        self.mode, self.em
                    )
                    .into());
                }
                bases.push((glyph.range(), glyph.inline().units(), glyph.block().units()));
            }
            let mut marks = Vec::new();
            for mark in line.attachments() {
                let size = mark.advance().units();
                if mark.construct() != 0
                    || mark.writing_mode() != self.mode
                    || mark.transform() != CoordinateTransform::Identity
                    || mark.size() != Size::square(size)?
                    || mark.symbol().is_some()
                {
                    return Err(format!(
                        "expected upright square reading for construct zero, got {mark:?}"
                    )
                    .into());
                }
                marks.push(Mark {
                    base: mark.base_range(),
                    range: mark.range(),
                    inline: mark.inline().units(),
                    block: mark.block().units(),
                    size,
                });
            }
            lines.push(Line {
                range: line.range(),
                extent: line.inline_extent().units(),
                origin: line.block_origin().units(),
                height: line.block_extent().units(),
                bases,
                marks,
            });
        }
        Ok(lines)
    }

    fn rank(self, policy: Policy, width: u8) -> Option<usize> {
        let offer = match self.offer {
            Offer::None => 0,
            Offer::Allowed => 1,
            Offer::Discretionary => 2,
            Offer::Mandatory => 3,
        };
        [
            (2, usize::from(policy.method == JukugoRubyLayout::Phonetic)),
            (2, usize::from(policy.remainder == Remainder::Trailing)),
            (2, usize::from(self.mode == WritingMode::VerticalRl)),
            (2, usize::from(self.kind == RubyKind::Jukugo)),
            (4, offer),
            (5, usize::from(self.em.checked_sub(8)?)),
            (2, usize::from(self.first.count.checked_sub(1)?)),
            (4, usize::from(self.first.size.checked_sub(1)?)),
            (2, usize::from(self.last.count.checked_sub(1)?)),
            (4, usize::from(self.last.size.checked_sub(1)?)),
            (18, usize::from(width.checked_sub(8)?)),
        ]
        .into_iter()
        .try_fold(
            usize::from(policy.alignment == RubyAlignment::Katatsuki),
            |key, (base, digit)| {
                if digit >= base {
                    return None;
                }
                key.checked_mul(base)?.checked_add(digit)
            },
        )
    }
}

fn policies() -> impl Iterator<Item = Policy> {
    [RubyAlignment::Nakatsuki, RubyAlignment::Katatsuki]
        .into_iter()
        .flat_map(|alignment| {
            [JukugoRubyLayout::Group, JukugoRubyLayout::Phonetic]
                .into_iter()
                .flat_map(move |method| {
                    [Remainder::Leading, Remainder::Trailing]
                        .into_iter()
                        .map(move |remainder| Policy {
                            alignment,
                            method,
                            remainder,
                        })
                })
        })
}

fn readings() -> impl Iterator<Item = Reading> {
    (1..=2).flat_map(|count| (1..=4).map(move |size| Reading { count, size }))
}

fn pairs() -> impl Iterator<Item = Pair> {
    [WritingMode::HorizontalTb, WritingMode::VerticalRl]
        .into_iter()
        .flat_map(move |mode| {
            [RubyKind::Mono, RubyKind::Jukugo]
                .into_iter()
                .flat_map(move |kind| {
                    Offer::ALL.into_iter().flat_map(move |offer| {
                        (8..=12).flat_map(move |em| {
                            readings().flat_map(move |first| {
                                readings().map(move |last| Pair {
                                    kind,
                                    mode,
                                    offer,
                                    em,
                                    first,
                                    last,
                                })
                            })
                        })
                    })
                })
        })
}

#[test]
fn mixed_readings_follow_their_bases_across_a_wrap() {
    for policy in policies() {
        let style = policy.style().expect("valid policy");
        for mode in [WritingMode::HorizontalTb, WritingMode::VerticalRl] {
            for offer in Offer::ALL {
                let pair = Pair {
                    mode,
                    offer,
                    kind: RubyKind::Jukugo,
                    em: 9,
                    first: Reading { count: 2, size: 3 },
                    last: Reading { count: 1, size: 4 },
                };
                for width in [9, 17, 18, 19] {
                    let expected = pair
                        .expected(width, policy.alignment)
                        .expect("bounded reading");
                    assert_eq!(
                        pair.observe(width, &style).expect("valid reading"),
                        expected,
                        "3.3.7 {pair:?} {policy:?} width {width}"
                    );
                }
            }
        }
    }
}

#[test]
#[ignore = "just conform-ruby checks 737,280 pairs of short readings"]
fn all_ruby_runs() {
    let mut seen = 0_usize;
    for policy in policies() {
        let style = policy.style().expect("valid policy");
        for pair in pairs() {
            for width in 8..=25 {
                assert_eq!(
                    pair.rank(policy, width),
                    Some(seen),
                    "3.3.7 {pair:?} {policy:?} width {width}"
                );
                let expected = pair
                    .expected(i32::from(width), policy.alignment)
                    .expect("bounded reading");
                let actual = pair.observe(i32::from(width), &style);
                assert!(
                    actual.as_ref().is_ok_and(|lines| *lines == expected),
                    "3.3.4, 3.3.5, 3.3.7, F.1 #{seen} {pair:?} {policy:?} width {width} expected {expected:?} got {actual:?}, rerun just conform-exhaustive 3.3.7"
                );
                seen = seen.checked_add(1).expect("input count");
            }
        }
    }
    assert_eq!(seen, 737_280);
}
