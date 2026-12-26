// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Check the sublines of a warichu and a furiwake in sections 3.4.2 and 3.7.2.

mod composition_support;
mod text_support;

use composition_support::FixtureError;
use jlreq_core::{
    Alignment, BlockExtent, Break, Cluster, ClusterRole, Construct, Frame, InlineExtent, Layout,
    Paragraph, Ruby, RubyKind, RubyRun, ShapedText, Size, Style, WritingMode, compose,
    style::SentenceMedialDividingMark,
};
use std::ops::Range;

#[derive(Debug, Eq, PartialEq)]
struct Geometry {
    extent: i32,
    depth: i32,
    cells: Vec<(Range<usize>, i32, i32, i32)>,
}

#[derive(Debug)]
struct Rows<'a> {
    mode: WritingMode,
    em: u8,
    size: u8,
    advances: &'a [u8],
    divisions: &'a [u8],
    gap: u8,
}

fn width(slice: &[u8]) -> Option<i32> {
    slice
        .iter()
        .copied()
        .map(i32::from)
        .try_fold(0_i32, i32::checked_add)
}

impl Rows<'_> {
    fn automatic(&self) -> bool {
        self.divisions.iter().all(|&code| code == 0)
    }

    /// Every interior boundary between the ideographs permits a split.
    fn ends(&self) -> Option<Vec<usize>> {
        let mut ends = Vec::new();
        if self.automatic() {
            let mut choices = Vec::new();
            for end in 1..self.advances.len() {
                let first = width(self.advances.get(..end)?)?;
                let last = width(self.advances.get(end..)?)?;
                choices.push((last > first, first.abs_diff(last), end));
            }
            ends.push(choices.into_iter().min()?.2);
        } else {
            for (before, &code) in self.divisions.iter().enumerate() {
                if code != 0 {
                    ends.push(before.checked_add(1)?);
                }
            }
        }
        ends.push(self.advances.len());
        Some(ends)
    }

    fn expected(&self) -> Option<Geometry> {
        let ends = self.ends()?;
        let size = i32::from(self.size);
        let gap = i32::from(self.gap);
        let step = size.checked_add(gap)?;
        let Ok(count) = i32::try_from(ends.len()) else {
            return None;
        };
        let occupied = step.checked_mul(count)?.checked_sub(gap)?;
        let em = i32::from(self.em);
        let depth = if self.automatic() {
            em
        } else {
            em.max(occupied)
        };
        let low = depth.checked_sub(occupied)?.checked_div(2)?;
        let vertical = self.mode == WritingMode::VerticalRl;
        let mut block = if vertical {
            occupied.checked_add(low)?.checked_sub(depth)?
        } else {
            low
        };
        let mut cells = Vec::new();
        let mut start = 0;
        let mut extent = 0;
        let mut byte = 0_usize;
        for end in ends {
            let mut inline = 0_i32;
            for &one in self.advances.get(start..end)? {
                let next = byte.checked_add('日'.len_utf8())?;
                cells.push((byte..next, inline, block, i32::from(one)));
                inline = inline.checked_add(i32::from(one))?;
                byte = next;
            }
            extent = extent.max(inline);
            start = end;
            block = if vertical {
                block.checked_sub(step)?
            } else {
                block.checked_add(step)?
            };
        }
        Some(Geometry {
            extent,
            depth,
            cells,
        })
    }

    fn input(&self, measure: i32) -> Result<Paragraph, FixtureError> {
        let source = "日".repeat(self.advances.len());
        let size = Size::square(i32::from(self.size))?;
        let clusters = text_support::characters(&source)
            .zip(self.advances)
            .map(|((range, _), &one)| {
                Cluster::new(range, InlineExtent::from_units(i32::from(one))).with_size(size)
            })
            .collect::<Vec<_>>();
        let mut offers = Vec::new();
        for ((at, _), &kind) in source.char_indices().skip(1).zip(self.divisions) {
            offers.push(match kind {
                0 => continue,
                1 => Break::allowed(at),
                2 => Break::discretionary(at),
                3 => Break::mandatory(at),
                _ => return Err(format!("invalid break {kind}").into()),
            });
        }
        let span = 0..source.len();
        let construct = if offers.is_empty() {
            Construct::warichu(span)
        } else {
            let columns = u16::try_from(offers.len())
                .map_err(|error| error.to_string())?
                .checked_add(1)
                .ok_or_else(|| "column count".to_owned())?;
            Construct::furiwake(span, columns, BlockExtent::from_units(i32::from(self.gap)))
        };
        let text = ShapedText::new(
            source,
            Size::square(i32::from(self.em))?,
            Frame::FullEm,
            clusters,
        )?;
        Ok(Paragraph::builder(text, InlineExtent::from_units(measure))
            .writing_mode(self.mode)
            .alignment(Alignment::Start)
            .constructs([construct])
            .breaks(offers)
            .build()?)
    }

    fn observe(&self, measure: u8) -> Result<Geometry, FixtureError> {
        let input = self.input(i32::from(measure))?;
        let layout = compose(&input, &Style::default())?;
        let [line] = layout.lines() else {
            return Err(format!("expected one line, got {:?}", layout.lines()).into());
        };
        if line.range() != (0..input.text().source().len())
            || line.inline_origin().units() != 0
            || line.block_origin().units() != 0
        {
            return Err(format!("expected all bytes at the origin, got {line:?}").into());
        }
        Ok(Geometry {
            extent: line.inline_extent().units(),
            depth: line.block_extent().units(),
            cells: line
                .clusters()
                .iter()
                .map(|c| {
                    (
                        c.range(),
                        c.inline().units(),
                        c.block().units(),
                        c.advance().units(),
                    )
                })
                .collect(),
        })
    }

    /// Only the automatic split has no choice of gap.
    fn rank(&self, measure: u8) -> Option<usize> {
        let Ok(count @ 2..=4) = u32::try_from(self.advances.len()) else {
            return None;
        };
        let groups = |length: u32| {
            4_usize
                .checked_pow(length.checked_sub(1)?)?
                .checked_mul(2)?
                .checked_sub(1)
        };
        let preceding = (2..count).try_fold(0_usize, |total, length| {
            total.checked_add(4_usize.checked_pow(length)?.checked_mul(groups(length)?)?)
        })?;
        let word = |digits: &[u8]| {
            digits.iter().try_fold(0_usize, |rank, &digit| {
                if digit >= 4 {
                    return None;
                }
                rank.checked_mul(4)?.checked_add(usize::from(digit))
            })
        };
        if self.divisions.len().checked_add(1)? != self.advances.len() {
            return None;
        }
        let group = match (word(self.divisions)?, self.gap) {
            (0, 0) => 0,
            (0, _) => return None,
            (code, gap @ 0..=1) => code
                .checked_mul(2)?
                .checked_sub(1)?
                .checked_add(usize::from(gap))?,
            _ => return None,
        };
        let prefix = preceding
            .checked_add(word(self.advances)?.checked_mul(groups(count)?)?)?
            .checked_add(group)?;
        [
            (2, usize::from(self.mode == WritingMode::VerticalRl)),
            (3, usize::from(self.em.checked_sub(3)?)),
            (3, usize::from(self.size.checked_sub(1)?)),
            (10, usize::from(measure.checked_sub(1)?)),
        ]
        .into_iter()
        .try_fold(prefix, |rank, (base, digit)| {
            if digit >= base {
                return None;
            }
            rank.checked_mul(base)?.checked_add(digit)
        })
    }

    fn check(&self, measure: u8) -> Result<(), FixtureError> {
        let expected = self
            .expected()
            .ok_or_else(|| "subline geometry".to_owned())?;
        let found = self.observe(measure);
        if found.as_ref().is_ok_and(|actual| *actual == expected) {
            return Ok(());
        }
        let rule = if self.automatic() { "3.4.2" } else { "3.7.2" };
        Err(format!("{rule} {self:?} at {measure}, expected {expected:?} got {found:?}, rerun just conform-exhaustive {rule}").into())
    }
}

fn words(length: usize) -> Vec<Vec<u8>> {
    let mut words = vec![Vec::new()];
    for _ in 0..length {
        words = words
            .into_iter()
            .flat_map(|prefix| {
                (0..=3).map(move |value| {
                    let mut word = prefix.clone();
                    word.push(value);
                    word
                })
            })
            .collect();
    }
    words
}

fn rows(advances: &[u8], divisions: &[u8], mut check: impl FnMut(Rows<'_>)) {
    let gaps = u8::from(divisions.iter().any(|&code| code > 0));
    for gap in 0..=gaps {
        for mode in [WritingMode::HorizontalTb, WritingMode::VerticalRl] {
            for em in 3..=5 {
                for size in 1..=3 {
                    check(Rows {
                        mode,
                        em,
                        size,
                        advances,
                        divisions,
                        gap,
                    });
                }
            }
        }
    }
}

#[test]
fn unequal_advances_choose_the_measured_middle_and_declared_rows_keep_their_edges() {
    for divisions in [[0, 0], [1, 0], [0, 2], [3, 1]] {
        rows(&[3, 1, 1], &divisions, |input| {
            input.check(3).expect("sublines");
        });
    }
}

/// Full-width text in which `！` ends a sentence and `？` stands inside one.
fn sentences(source: &str, em: i32) -> Result<ShapedText, FixtureError> {
    let clusters = text_support::characters(source).map(|(range, character)| {
        let cluster = Cluster::new(range, InlineExtent::from_units(em));
        match character {
            '！' => cluster.with_role(ClusterRole::SentenceTerminator),
            '？' => cluster.with_role(ClusterRole::SentenceMedial),
            _ => cluster,
        }
    });
    let size = Size::square(em)?;
    Ok(ShapedText::new(source, size, Frame::FullEm, clusters)?)
}

/// Compose a line whose second to seventh characters stand in two sublines, with a half-em reading over its `漢`.
fn line_with_reading(
    sublines: Construct,
    source: &str,
    reading: &str,
) -> Result<Layout, FixtureError> {
    let mut characters = text_support::characters(source);
    let base = characters.find(|(_, character)| *character == '漢');
    let base = base.map(|(range, _)| range).unwrap_or_default();
    let run = RubyRun::new(base.clone(), 0..reading.len());
    let ruby = Ruby::new(RubyKind::Mono, base, sentences(reading, 500)?, [run])?;
    let line = Paragraph::builder(sentences(source, 1_000)?, InlineExtent::from_units(9_000))
        .alignment(Alignment::Start)
        .breaks([Break::allowed(12)])
        .constructs([sublines, Construct::ruby(ruby)])
        .build()?;
    let style = Style::builder()
        .sentence_medial_dividing_mark(SentenceMedialDividingMark::QuarterEm)
        .build()
        .map_err(|error| error.to_string())?;
    Ok(compose(&line, &style)?)
}

/// The space after a sentence mark moves the next character of a subline together with its reading.
#[test]
fn a_reading_stands_over_the_character_after_a_sentence_mark() {
    for sublines in [
        Construct::warichu(3..21),
        Construct::furiwake(3..21, 2, BlockExtent::zero()),
    ] {
        for (mark, base, reading) in [('！', 4_000, 4_250), ('？', 3_500, 3_750)] {
            let source = format!("文ア{mark}漢ウエオ文");
            let layout = line_with_reading(sublines.clone(), &source, "か").expect("one line");
            let line = &layout.lines()[0];
            let placed = (line.clusters()[3].inline(), line.attachments()[0].inline());
            assert_eq!(
                (placed.0.units(), placed.1.units()),
                (base, reading),
                "{source} in {sublines:?}"
            );
        }
    }
}

/// A wide reading in the shorter subline needs no room after a construct that the longer subline widens.
#[test]
fn a_reading_adds_no_room_after_the_longer_subline() {
    for sublines in [
        Construct::warichu(3..21),
        Construct::furiwake(3..21, 2, BlockExtent::zero()),
    ] {
        for (mark, extent) in [('！', 6_000), ('？', 5_500)] {
            let source = format!("文ア{mark}イウエ漢文");
            let layout = line_with_reading(sublines.clone(), &source, "かなかな").expect("a line");
            let found = layout.lines()[0].inline_extent().units();
            assert_eq!(found, extent, "{source} in {sublines:?}");
        }
    }
}

#[test]
#[ignore = "just conform-sublines"]
fn all_sublines() {
    let mut seen = 0_usize;
    for boundaries in 1_usize..=3 {
        let splits = words(boundaries);
        for advances in words(boundaries.checked_add(1).expect("source length")) {
            for divisions in &splits {
                rows(&advances, divisions, |input| {
                    for measure in 1..=10 {
                        assert_eq!(input.rank(measure), Some(seen), "{input:?} at {measure}");
                        input.check(measure).expect("sublines");
                        seen = seen.checked_add(1).expect("input count");
                    }
                });
            }
        }
    }
    assert_eq!(seen, 6_229_440);
}
