// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Check the solid boundaries, spaces and whole cells of section 3.7.3.

mod composition_support;

use composition_support::FixtureError;
use jlreq_core::{
    Alignment, Cluster, Construct, Frame, InlineExtent, InputErrorCode, Paragraph, ShapedText,
    Size, Style, WritingMode, compose, style::Remainder,
};
use std::ops::Range;

#[derive(Debug)]
struct Run<'a> {
    text: &'a str,
    em: u8,
    cells: u16,
    delta: i32,
    mode: WritingMode,
    remainder: Remainder,
}

#[derive(Debug, PartialEq, Eq)]
enum Outcome {
    Invalid(InputErrorCode, Option<Range<usize>>),
    Line {
        extent: i32,
        placements: Vec<(Range<usize>, i32, i32)>,
        warnings: Vec<(&'static str, Option<Range<usize>>)>,
    },
}

fn glyph(character: char, em: u8) -> (Frame, i32) {
    match character {
        '0' => (Frame::HalfEm, i32::from(em.div_ceil(2))),
        'A' => (Frame::Proportional, i32::from(em.div_ceil(2))),
        ' ' => (Frame::Proportional, i32::from(em.div_ceil(4))),
        _ => (Frame::FullEm, i32::from(em)),
    }
}

const fn slot(left: char, right: char) -> bool {
    !matches!((left, right), ('0', '0') | ('A', 'A') | ('…', '…'))
}

impl Run<'_> {
    fn natural(&self) -> Option<i32> {
        self.text
            .chars()
            .try_fold(0_i32, |sum, c| sum.checked_add(glyph(c, self.em).1))
    }

    fn extent(&self) -> Option<i32> {
        Some(
            i32::from(self.cells)
                .checked_mul(i32::from(self.em))?
                .max(self.natural()?),
        )
    }

    fn advances(&self, extent: i32) -> Option<Vec<i32>> {
        let mut advances = self
            .text
            .chars()
            .map(|c| glyph(c, self.em).1)
            .collect::<Vec<_>>();
        let mut slots = self
            .text
            .chars()
            .zip(self.text.chars().skip(1))
            .enumerate()
            .filter_map(|(i, (a, b))| slot(a, b).then_some(i))
            .collect::<Vec<_>>();
        if slots.is_empty() {
            slots.push(advances.len().checked_sub(1)?);
        }
        if self.remainder == Remainder::Trailing {
            slots.reverse();
        }
        // Give the first remaining opening its rounded-up share of the room left.
        let Ok(mut room) = u32::try_from(extent.checked_sub(self.natural()?)?) else {
            return None;
        };
        let Ok(openings) = u32::try_from(slots.len()) else {
            return None;
        };
        for (slot, count) in slots.into_iter().zip((1..=openings).rev()) {
            let share = room.div_ceil(count);
            let value = advances.get_mut(slot)?;
            let Ok(amount) = i32::try_from(share) else {
                return None;
            };
            *value = value.checked_add(amount)?;
            room = room.checked_sub(share)?;
        }
        Some(advances)
    }

    fn expected(&self) -> Option<Outcome> {
        if self.cells == 0 {
            return Some(Outcome::Invalid(
                InputErrorCode::InvalidJidoriCells,
                Some(0..self.text.len()),
            ));
        }
        let extent = self.extent()?;
        let advances = self.advances(extent)?;
        let mut inline = 0_i32;
        let mut placements = Vec::new();
        for ((start, character), advance) in self.text.char_indices().zip(advances) {
            placements.push((
                start..start.checked_add(character.len_utf8())?,
                inline,
                advance,
            ));
            inline = inline.checked_add(advance)?;
        }
        let warnings = (self.delta < 0)
            .then_some(("layout.overfull", Some(0..self.text.len())))
            .into_iter()
            .collect();
        Some(Outcome::Line {
            extent,
            placements,
            warnings,
        })
    }

    fn observed(&self, style: &Style) -> Result<Outcome, FixtureError> {
        let mut clusters = Vec::new();
        for (start, c) in self.text.char_indices() {
            let (frame, advance) = glyph(c, self.em);
            let end = start
                .checked_add(c.len_utf8())
                .ok_or_else(|| "byte offset".to_owned())?;
            clusters.push(
                Cluster::new(start..end, InlineExtent::from_units(advance)).with_frame(frame),
            );
        }
        let text = ShapedText::new(
            self.text,
            Size::square(i32::from(self.em))?,
            Frame::FullEm,
            clusters,
        )?;
        let width = self
            .extent()
            .and_then(|e| e.checked_add(self.delta))
            .ok_or_else(|| "line extent".to_owned())?;
        let result = Paragraph::builder(text, InlineExtent::from_units(width))
            .writing_mode(self.mode)
            .alignment(Alignment::Start)
            .constructs([Construct::jidori(0..self.text.len(), self.cells)])
            .build();
        let input = match result {
            Ok(input) => input,
            Err(error) => return Ok(Outcome::Invalid(error.code(), error.range())),
        };
        let layout = compose(&input, style)?;
        let [line] = layout.lines() else {
            return Err(format!("expected one line, got {layout:?}").into());
        };
        if line.range() != (0..self.text.len()) || line.inline_origin().units() != 0 {
            return Err(format!("wrong range or origin {line:?}").into());
        }
        let placements = line
            .clusters()
            .iter()
            .map(|cell| (cell.range(), cell.inline().units(), cell.advance().units()))
            .collect();
        let warnings = layout
            .diagnostics()
            .iter()
            .map(|warning| (warning.code(), warning.range()))
            .collect();
        Ok(Outcome::Line {
            extent: line.inline_extent().units(),
            placements,
            warnings,
        })
    }

    fn index(&self) -> Option<usize> {
        let base = self.text.chars().next()?;
        let class = match base {
            '甲' => 0_usize,
            'A' => 1,
            '0' => 2,
            '…' => 3,
            _ => return None,
        };
        let length = self.text.chars().count();
        let mut shape = 0_usize;
        let mut interior = self.text.chars();
        interior.next()?;
        if length > 1 && interior.next_back()? != base {
            return None;
        }
        for ch in interior {
            let digit = match ch {
                ' ' => 1,
                '\u{3000}' => 2,
                _ if ch == base => 0,
                _ => return None,
            };
            shape = shape.checked_mul(3)?.checked_add(digit)?;
        }
        let offset = [0, 1, 2, 5, 14, 41, 122].get(length.checked_sub(1)?)?;
        let cells = match self.cells {
            0..=8 => usize::from(self.cells),
            65534 => 9,
            65535 => 10,
            _ => return None,
        };
        let mut rank = class;
        for (radix, digit) in [
            (365, shape.checked_add(*offset)?),
            (9, usize::from(self.em.checked_sub(4)?)),
            (11, cells),
            (
                3,
                match self.delta {
                    -1 => 0,
                    0 => 1,
                    1 => 2,
                    _ => return None,
                },
            ),
            (2, usize::from(self.mode == WritingMode::VerticalRl)),
            (2, usize::from(self.remainder == Remainder::Trailing)),
        ] {
            if digit >= radix {
                return None;
            }
            rank = rank.checked_mul(radix)?.checked_add(digit)?;
        }
        Some(rank)
    }
}

fn texts(base: char) -> Vec<String> {
    let mut runs = vec![base.to_string()];
    let mut prefixes = runs.clone();
    for _ in 2..=7 {
        runs.extend(prefixes.iter().map(|prefix| format!("{prefix}{base}")));
        prefixes = prefixes
            .into_iter()
            .flat_map(|prefix| {
                [base, ' ', '\u{3000}']
                    .into_iter()
                    .map(move |c| format!("{prefix}{c}"))
            })
            .collect();
    }
    runs
}

fn cases(text: &str) -> impl Iterator<Item = Run<'_>> {
    (4..=12).flat_map(move |em| {
        (0..=8).chain([65534, 65535]).flat_map(move |cells| {
            (-1..=1).flat_map(move |delta| {
                [WritingMode::HorizontalTb, WritingMode::VerticalRl]
                    .into_iter()
                    .flat_map(move |mode| {
                        [Remainder::Leading, Remainder::Trailing].into_iter().map(
                            move |remainder| Run {
                                text,
                                em,
                                cells,
                                delta,
                                mode,
                                remainder,
                            },
                        )
                    })
            })
        })
    })
}

#[test]
fn a_space_receives_room_on_each_side_and_solid_pairs_stay_together() {
    for text in ["甲 甲", "甲\u{3000}甲", "00", "AA", "……", "甲", "甲 甲甲"] {
        let run = Run {
            text,
            em: 8,
            cells: 5,
            delta: 0,
            mode: WritingMode::HorizontalTb,
            remainder: Remainder::Leading,
        };
        let actual = run.observed(&Style::default()).expect("one line");
        assert_eq!(Some(actual), run.expected(), "{run:?}");
    }
}

#[test]
#[ignore = "just conform-jidori checks all 1,734,480 settings"]
fn all_jidori_runs() {
    let mut seen = 0_usize;
    let leading = Style::builder()
        .remainder(Remainder::Leading)
        .build()
        .expect("leading");
    let trailing = Style::builder()
        .remainder(Remainder::Trailing)
        .build()
        .expect("trailing");
    for text in ['甲', 'A', '0', '…'].into_iter().flat_map(texts) {
        for run in cases(&text) {
            assert_eq!(run.index(), Some(seen), "3.7.3 {run:?}");
            let style = if run.remainder == Remainder::Leading {
                &leading
            } else {
                &trailing
            };
            let expected = run.expected().expect("bounded spacing");
            let actual = run.observed(style);
            assert!(
                actual.as_ref().is_ok_and(|outcome| *outcome == expected),
                "3.7.3 #{seen} {run:?} expected {expected:?} got {actual:?}, rerun just conform-exhaustive 3.7.3"
            );
            seen = seen.checked_add(1).expect("run count");
        }
    }
    assert_eq!(seen, 1_734_480);
}
