// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Check both spacing methods in section 3.3.6 from the length of the longer string.

mod composition_support;

use composition_support::FixtureError;
use jlreq_core::{
    Alignment, Break, Cluster, Construct, Frame, InlineExtent, InputErrorCode, Paragraph, Ruby,
    RubyKind, RubyRun, ShapedText, Size, Style, WritingMode, compose,
    style::{GroupRubyDistribution, Remainder, RubyAlignment},
};

#[derive(Debug, Clone, Copy)]
struct Policy {
    distribution: GroupRubyDistribution,
    remainder: Remainder,
    alignment: RubyAlignment,
}

#[derive(Debug, Clone, Copy)]
struct Run {
    count: u8,
    size: u8,
}

impl Run {
    fn extent(self) -> Option<i32> {
        i32::from(self.count).checked_mul(i32::from(self.size))
    }

    fn text(self, character: char) -> Result<ShapedText, jlreq_core::InputError> {
        let mut source = String::new();
        let advance = InlineExtent::from_units(i32::from(self.size));
        let mut cells = Vec::new();
        for _ in 0..self.count {
            let start = source.len();
            source.push(character);
            cells.push(Cluster::new(start..source.len(), advance));
        }
        ShapedText::new(
            source,
            Size::square(i32::from(self.size))?,
            Frame::FullEm,
            cells,
        )
    }

    /// With n cells the balanced method gives each edge 1/(2n) and each gap 1/n.
    fn positions(self, policy: Policy, target: i32) -> Option<Vec<i32>> {
        let n = i32::from(self.count);
        let gaps = n.checked_sub(1)?;
        let space = target.checked_sub(self.extent()?)?;
        let flush = policy.distribution == GroupRubyDistribution::Flush;
        if flush && gaps == 0 {
            return Some(vec![0]);
        }
        let (edge, gap) = if flush {
            (0, space.checked_div(gaps)?)
        } else {
            (space.checked_div(n.checked_mul(2)?)?, space.checked_div(n)?)
        };
        let whole = edge.checked_mul(2)?.checked_add(gap.checked_mul(gaps)?)?;
        let extra = space.checked_sub(whole)?;
        let step = i32::from(self.size).checked_add(gap)?;
        let reflect = policy.remainder == Remainder::Trailing;
        (0..n)
            .map(|index| {
                let i = if reflect {
                    gaps.checked_sub(index)?
                } else {
                    index
                };
                let sites = i.checked_add(i32::from(!flush))?;
                let start = edge
                    .checked_add(i.checked_mul(step)?)?
                    .checked_add(extra.min(sites))?;
                if reflect {
                    target.checked_sub(start)?.checked_sub(i32::from(self.size))
                } else {
                    Some(start)
                }
            })
            .collect()
    }
}

#[derive(Clone, Copy, Debug)]
struct Group {
    mode: WritingMode,
    base: Run,
    reading: Run,
}

#[derive(Debug, PartialEq, Eq)]
struct Placement {
    extent: i32,
    bases: Vec<(i32, i32)>,
    marks: Vec<i32>,
}

impl Group {
    fn expected(self, policy: Policy) -> Option<Placement> {
        let extent = self.base.extent()?.max(self.reading.extent()?);
        let marks = self.reading.positions(policy, extent)?;
        let starts = self.base.positions(policy, extent)?;
        let ends = starts.iter().copied().skip(1).chain([extent]);
        let bases = starts
            .iter()
            .copied()
            .zip(ends)
            .map(|(start, end)| Some((start, end.checked_sub(start)?)))
            .collect::<Option<_>>()?;
        Some(Placement {
            extent,
            bases,
            marks,
        })
    }

    fn input(self, width: i32, split: Option<Break>) -> Result<Paragraph, jlreq_core::InputError> {
        let text = self.base.text('漢')?;
        let annotation = self.reading.text('に')?;
        let base = 0..text.source().len();
        let run = RubyRun::new(base.clone(), 0..annotation.source().len());
        let ruby = Ruby::new(RubyKind::Group, base, annotation, [run])?;
        Paragraph::builder(text, InlineExtent::from_units(width))
            .writing_mode(self.mode)
            .alignment(Alignment::Start)
            .breaks(split)
            .constructs([Construct::ruby(ruby)])
            .build()
    }

    fn observe(self, style: &Style, width: i32) -> Result<Placement, FixtureError> {
        let input = self.input(width, None)?;
        let layout = compose(&input, style)?;
        let [line] = layout.lines() else {
            return Err(format!("expected one group, got {:?}", layout.lines()).into());
        };
        let band = i32::from(self.reading.size);
        let body = i32::from(self.base.size);
        let sign = if self.mode == WritingMode::VerticalRl {
            -1_i32
        } else {
            1
        };
        let range = 0..input.text().source().len();
        if line.range() != range
            || line.inline_origin().units() != 0
            || line.block_origin().units() != 0
            || Some(line.block_extent().units()) != body.checked_add(band)
        {
            return Err(format!("unexpected line geometry for {range:?} in {line:?}").into());
        }
        let extent = line.inline_extent().units();
        let overrun = match layout.diagnostics() {
            [] => false,
            [one] if one.code() == "layout.overfull" && one.range() == Some(range.clone()) => true,
            other => return Err(format!("unexpected diagnostics {other:?}").into()),
        };
        if overrun != (width < extent) {
            return Err(format!(
                "unexpected overrun {overrun} at width {width} and extent {extent}"
            )
            .into());
        }
        let mut bases = Vec::new();
        for (i, cell) in line.clusters().iter().enumerate() {
            if bytes(i) != Some(cell.range())
                || cell.writing_mode() != self.mode
                || Some(cell.block().units()) != sign.checked_mul(band)
            {
                return Err(format!("unexpected base {i} in {cell:?}").into());
            }
            bases.push((cell.inline().units(), cell.advance().units()));
        }
        let mut marks = Vec::new();
        for (i, mark) in line.attachments().iter().enumerate() {
            if bytes(i) != Some(mark.range())
                || mark.base_range() != range
                || mark.advance().units() != band
                || mark.block().units() != 0
                || mark.writing_mode() != self.mode
            {
                return Err(format!("unexpected reading {i} in {mark:?}").into());
            }
            marks.push(mark.inline().units());
        }
        Ok(Placement {
            extent,
            bases,
            marks,
        })
    }

    fn key(self, policy: Policy, width: i32) -> Option<usize> {
        let Ok(measure) = usize::try_from(width) else {
            return None;
        };
        [
            (
                2,
                usize::from(policy.distribution == GroupRubyDistribution::Flush),
            ),
            (2, usize::from(policy.remainder == Remainder::Trailing)),
            (2, usize::from(policy.alignment == RubyAlignment::Katatsuki)),
            (2, usize::from(self.mode == WritingMode::VerticalRl)),
            (3, usize::from(self.base.count.checked_sub(2)?)),
            (7, usize::from(self.base.size.checked_sub(4)?)),
            (8, usize::from(self.reading.count.checked_sub(1)?)),
            (6, usize::from(self.reading.size.checked_sub(1)?)),
            (49, measure.checked_sub(1)?),
        ]
        .into_iter()
        .try_fold(0_usize, |key, (radix, digit)| {
            if digit >= radix {
                return None;
            }
            key.checked_mul(radix)?.checked_add(digit)
        })
    }
}

fn bytes(i: usize) -> Option<std::ops::Range<usize>> {
    let start = i.checked_mul(3)?;
    Some(start..start.checked_add(3)?)
}

fn policies() -> impl Iterator<Item = Policy> {
    [GroupRubyDistribution::Jis, GroupRubyDistribution::Flush]
        .into_iter()
        .flat_map(|distribution| {
            [Remainder::Leading, Remainder::Trailing]
                .into_iter()
                .flat_map(move |remainder| {
                    [RubyAlignment::Nakatsuki, RubyAlignment::Katatsuki]
                        .into_iter()
                        .map(move |alignment| Policy {
                            distribution,
                            remainder,
                            alignment,
                        })
                })
        })
}

fn runs(
    counts: std::ops::RangeInclusive<u8>,
    sizes: std::ops::RangeInclusive<u8>,
) -> impl Iterator<Item = Run> {
    counts.flat_map(move |count| sizes.clone().map(move |size| Run { count, size }))
}

fn groups() -> impl Iterator<Item = Group> {
    [WritingMode::HorizontalTb, WritingMode::VerticalRl]
        .into_iter()
        .flat_map(|mode| {
            runs(2..=4, 4..=10).flat_map(move |base| {
                runs(1..=8, 1..=6).map(move |reading| Group {
                    mode,
                    base,
                    reading,
                })
            })
        })
}

#[test]
fn no_interior_break_can_split_a_group() {
    let mut seen = std::collections::BTreeSet::new();
    for group in groups() {
        for boundary in 1..usize::from(group.base.count) {
            let at = boundary.checked_mul(3).expect("three-byte ideograph");
            for (name, split) in [
                ("allowed", Break::allowed(at)),
                ("discretionary", Break::discretionary(at)),
                ("mandatory", Break::mandatory(at)),
            ] {
                let key = (
                    group.mode == WritingMode::VerticalRl,
                    group.base.count,
                    group.base.size,
                    group.reading.count,
                    group.reading.size,
                    at,
                    name,
                );
                assert!(seen.insert(key), "repeated 3.3.6 break {key:?}");
                let error = group
                    .input(8, Some(split))
                    .expect_err("3.3.6 indivisible group");
                assert_eq!(
                    error.code(),
                    InputErrorCode::BreakInsideConstruct,
                    "{group:?} {split:?}"
                );
                assert_eq!(error.range(), Some(at..at), "{group:?} {split:?}");
            }
        }
    }
    assert_eq!(seen.len(), 12_096);
}

#[test]
#[ignore = "just conform-ruby checks all 790,272 group layouts"]
fn all_group_positions() {
    let mut seen = 0_usize;
    for policy in policies() {
        let style = Style::builder()
            .group_ruby_distribution(policy.distribution)
            .remainder(policy.remainder)
            .ruby_alignment(policy.alignment)
            .build()
            .expect("ruby style");
        for group in groups() {
            let expected = group.expected(policy).expect("bounded ruby");
            for width in 1..=49 {
                assert_eq!(
                    group.key(policy, width),
                    Some(seen),
                    "3.3.6 {group:?} {policy:?} at {width}"
                );
                let actual = group.observe(&style, width);
                assert!(
                    actual
                        .as_ref()
                        .is_ok_and(|placement| placement == &expected),
                    "3.3.6 #{seen} {group:?} {policy:?} width {width} expected {expected:?} got {actual:?}, rerun just conform-exhaustive 3.3.6"
                );
                seen = seen.checked_add(1).expect("group count");
            }
        }
    }
    assert_eq!(seen, 790_272);
}
