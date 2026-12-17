// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Check section 3.1.6 and C.2 note 4 on both sides of a line break.

mod composition_support;

use composition_support::FixtureError;
use jlreq_core::{
    Alignment, Break, Cluster, ClusterRole, Frame, InlineExtent, Paragraph, ShapedText, Size,
    Style, WritingMode, compose, style::SentenceMedialDividingMark,
};

#[derive(Clone, Copy, Debug)]
enum Offer {
    None,
    Allowed,
    Mandatory,
}

impl Offer {
    const ALL: [Self; 3] = {
        match Self::None {
            Self::None | Self::Allowed | Self::Mandatory => {},
        }
        [Self::None, Self::Allowed, Self::Mandatory]
    };
}

#[derive(Clone, Copy, Debug)]
struct Sentence {
    mode: WritingMode,
    spacing: SentenceMedialDividingMark,
    role: Option<ClusterRole>,
    mark: char,
    space: bool,
    before: bool,
    after: Offer,
    em: u8,
}

#[derive(Debug, PartialEq, Eq)]
struct Line {
    advances: Vec<i32>,
    extent: i32,
}

impl Line {
    fn new(advances: Vec<i32>) -> Option<Self> {
        let extent = advances.iter().copied().try_fold(0_i32, i32::checked_add)?;
        Some(Self { advances, extent })
    }
}

impl Sentence {
    fn expected(self, width: i32) -> Option<Vec<Line>> {
        let end = self.role == Some(ClusterRole::SentenceTerminator);
        let medial = self.role == Some(ClusterRole::SentenceMedial)
            && self.spacing == SentenceMedialDividingMark::QuarterEm;
        let em = i32::from(self.em);
        let side = if medial {
            i32::from(self.em.div_ceil(4))
        } else {
            0
        };
        let first = 8_i32.checked_add(side)?;
        let following = if end && !self.space { em } else { side };
        let mut whole = vec![first, em.checked_add(following)?];
        if self.space {
            whole.push(em);
        }
        whole.push(8);
        let line = Line::new(whole)?;
        let split = match self.after {
            Offer::None => false,
            Offer::Allowed => line.extent > width,
            Offer::Mandatory => true,
        };
        if !split {
            return Some(vec![line]);
        }

        // A full em fits after the mark or disappears in full.
        let double = em.checked_mul(2)?;
        let advance = if end && first.checked_add(double)? <= width {
            double
        } else {
            em
        };
        // At a new line head the author's space still consumes its own source bytes.
        let last = if self.space {
            vec![if end { 0 } else { em }, 8]
        } else {
            vec![8]
        };
        Some(vec![Line::new(vec![first, advance])?, Line::new(last)?])
    }

    fn input(self, width: i32) -> Result<Paragraph, FixtureError> {
        let after = 3_usize
            .checked_add(self.mark.len_utf8())
            .ok_or_else(|| "mark".to_owned())?;
        let source = format!("日{}{}日", self.mark, if self.space { "　" } else { "" });
        let mut clusters = Vec::new();
        for (start, character) in source.char_indices() {
            let stop = start
                .checked_add(character.len_utf8())
                .ok_or_else(|| "end".to_owned())?;
            let em = if character == '日' {
                8
            } else {
                i32::from(self.em)
            };
            let mut cluster = Cluster::new(start..stop, InlineExtent::from_units(em))
                .with_size(Size::square(em)?);
            if let (true, Some(role)) = (character == self.mark, self.role) {
                cluster = cluster.with_role(role);
            }
            clusters.push(cluster);
        }
        let text = ShapedText::new(source, Size::square(8)?, Frame::FullEm, clusters)?;
        let mut offers = Vec::new();
        if self.before {
            offers.push(Break::allowed(3));
        }
        match self.after {
            Offer::Allowed => offers.push(Break::allowed(after)),
            Offer::Mandatory => offers.push(Break::mandatory(after)),
            Offer::None => {},
        }
        Ok(Paragraph::builder(text, InlineExtent::from_units(width))
            .alignment(Alignment::Start)
            .writing_mode(self.mode)
            .breaks(offers)
            .build()?)
    }

    fn observed(self, width: i32, style: &Style) -> Result<Vec<Line>, FixtureError> {
        let input = self.input(width)?;
        let layout = compose(&input, style)?;
        let mut remaining = input.text().clusters().iter();
        let mut lines = Vec::new();
        let mut at = 0;
        for line in layout.lines() {
            let start = at;
            let mut inline = 0_i32;
            let mut advances = Vec::new();
            for glyph in line.clusters() {
                let source = remaining.next().ok_or_else(|| "extra cluster".to_owned())?;
                if glyph.range() != source.range() || glyph.inline().units() != inline {
                    return Err(format!(
                        "expected {:?} at {inline}, got {glyph:?}",
                        source.range()
                    )
                    .into());
                }
                at = glyph.range().end;
                let advance = glyph.advance().units();
                inline = inline
                    .checked_add(advance)
                    .ok_or_else(|| "position".to_owned())?;
                advances.push(advance);
            }
            if line.range() != (start..at) || line.inline_origin().units() != 0 {
                return Err(format!("expected {start}..{at} at the origin, got {line:?}").into());
            }
            lines.push(Line {
                advances,
                extent: line.inline_extent().units(),
            });
        }
        if remaining.next().is_some() {
            return Err("missing source cluster".to_owned().into());
        }
        Ok(lines)
    }

    fn index(self, width: u8) -> Option<usize> {
        let role = match self.role {
            None => 0,
            Some(ClusterRole::SentenceMedial) => 1,
            Some(ClusterRole::SentenceTerminator) => 2,
            _ => return None,
        };
        let mark = match self.mark {
            '!' => 0,
            '?' => 1,
            '‼' => 2,
            '⁇' => 3,
            '⁈' => 4,
            '⁉' => 5,
            '！' => 6,
            '？' => 7,
            _ => return None,
        };
        let after = match self.after {
            Offer::None => 0,
            Offer::Allowed => 1,
            Offer::Mandatory => 2,
        };
        [
            (2, usize::from(self.mode == WritingMode::VerticalRl)),
            (3, role),
            (8, mark),
            (2, usize::from(self.space)),
            (2, usize::from(self.before)),
            (3, after),
            (9, usize::from(self.em.checked_sub(4)?)),
            (41, usize::from(width.checked_sub(1)?)),
        ]
        .into_iter()
        .try_fold(
            usize::from(self.spacing == SentenceMedialDividingMark::QuarterEm),
            |key, (base, value)| {
                if value >= base {
                    return None;
                }
                key.checked_mul(base)?.checked_add(value)
            },
        )
    }
}

#[test]
fn an_authored_em_follows_the_same_boundary_as_an_inserted_em() {
    for mode in [WritingMode::HorizontalTb, WritingMode::VerticalRl] {
        for space in [false, true] {
            let sentence = Sentence {
                mode,
                spacing: SentenceMedialDividingMark::Solid,
                role: Some(ClusterRole::SentenceTerminator),
                mark: '？',
                space,
                before: true,
                after: Offer::Allowed,
                em: 8,
            };
            for width in [16, 23, 24, 25, 31, 32, 33] {
                let expected = sentence.expected(width).expect("bounded sentence");
                let actual = sentence
                    .observed(width, &Style::default())
                    .expect("valid sentence");
                assert_eq!(
                    actual, expected,
                    "3.1.6 and C.2#4 {sentence:?} width {width}"
                );
            }
        }
    }
}

#[test]
#[ignore = "just conform-sentences checks all 425,088 sentence boundaries"]
fn all_sentence_boundaries() {
    let mut seen = 0_usize;
    for spacing in [
        SentenceMedialDividingMark::Solid,
        SentenceMedialDividingMark::QuarterEm,
    ] {
        let style = Style::builder()
            .sentence_medial_dividing_mark(spacing)
            .build()
            .expect("style");
        for mode in [WritingMode::HorizontalTb, WritingMode::VerticalRl] {
            for role in [
                None,
                Some(ClusterRole::SentenceMedial),
                Some(ClusterRole::SentenceTerminator),
            ] {
                for mark in "!?‼⁇⁈⁉！？".chars() {
                    for space in [false, true] {
                        for before in [false, true] {
                            for after in Offer::ALL {
                                for em in 4..=12 {
                                    let row = Sentence {
                                        mode,
                                        spacing,
                                        role,
                                        mark,
                                        space,
                                        before,
                                        after,
                                        em,
                                    };
                                    for width in 1..=41 {
                                        assert_eq!(
                                            row.index(width),
                                            Some(seen),
                                            "3.1.6 {row:?} width {width}"
                                        );
                                        let expected = row
                                            .expected(i32::from(width))
                                            .expect("bounded sentence");
                                        let actual = row.observed(i32::from(width), &style);
                                        assert!(
                                            actual.as_ref().is_ok_and(|lines| *lines == expected),
                                            "3.1.6 and C.2#4 #{seen} {row:?} width {width} expected {expected:?} got {actual:?}, rerun just conform-exhaustive 3.1.6"
                                        );
                                        seen = seen.checked_add(1).expect("input count");
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    assert_eq!(seen, 425_088);
}
