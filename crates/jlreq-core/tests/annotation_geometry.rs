// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Check the cells for emphasis dots, scripts and reference marks in horizontal and vertical text.

mod composition_support;

use composition_support::FixtureError;
use jlreq_core::{
    Alignment, Cluster, Construct, CoordinateTransform, Frame, InlineExtent, Paragraph,
    ScriptPosition, ShapedText, Size, Style, WritingMode, compose,
};

const FRAMES: [Frame; 3] = [Frame::FullEm, Frame::HalfEm, Frame::Proportional];
const MODES: [WritingMode; 2] = [WritingMode::HorizontalTb, WritingMode::VerticalRl];

#[derive(Debug, Clone, Copy)]
struct Metrics {
    frame: Frame,
    local: Option<Frame>,
    size: u8,
    advance: u8,
}

impl Metrics {
    fn text(self, source: &str) -> Result<ShapedText, FixtureError> {
        let mut cluster = Cluster::new(
            0..source.len(),
            InlineExtent::from_units(i32::from(self.advance)),
        );
        if let Some(frame) = self.local {
            cluster = cluster.with_frame(frame);
        }
        Ok(ShapedText::new(
            source,
            Size::square(i32::from(self.size))?,
            self.frame,
            [cluster],
        )?)
    }

    fn key(self, advances: usize) -> Option<usize> {
        let global = frame_index(self.frame)?;
        let local = match self.local {
            None => 0,
            Some(frame) => frame_index(frame)?.checked_add(1)?,
        };
        let size = usize::from(self.size).checked_sub(1)?;
        index(
            size,
            &[
                (advances, usize::from(self.advance)),
                (3, global),
                (4, local),
            ],
        )
    }

    fn effective(self) -> Frame {
        self.local.unwrap_or(self.frame)
    }
}

const fn frame_index(frame: Frame) -> Option<usize> {
    match frame {
        Frame::FullEm => Some(0),
        Frame::HalfEm => Some(1),
        Frame::Proportional => Some(2),
        _ => None,
    }
}

fn index(start: usize, digits: &[(usize, usize)]) -> Option<usize> {
    digits.iter().try_fold(start, |key, &(radix, digit)| {
        (digit < radix)
            .then_some(key)?
            .checked_mul(radix)?
            .checked_add(digit)
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Position {
    Above,
    Below,
    Reference,
}

const POSITIONS: [Position; 3] = {
    match Position::Above {
        Position::Above | Position::Below | Position::Reference => {},
    }
    [Position::Above, Position::Below, Position::Reference]
};

#[derive(Debug, Clone, Copy)]
enum Mark {
    Dot,
    Reading(Position, Metrics),
}

impl Mark {
    fn metrics(self, em: i32, mode: WritingMode, group: Group) -> Option<(i32, i32, bool)> {
        let vertical = mode == WritingMode::VerticalRl;
        Some(match self {
            Self::Dot => {
                let half = em.checked_add(1)?.checked_div(2)?;
                (half, half, false)
            },
            Self::Reading(position, metrics) => {
                let rotate = match position {
                    Position::Above | Position::Below => vertical && group == Group::Absent,
                    Position::Reference => vertical && metrics.effective() == Frame::Proportional,
                };
                (i32::from(metrics.size), i32::from(metrics.advance), rotate)
            },
        })
    }

    fn key(self) -> Option<usize> {
        match self {
            Self::Dot => Some(0),
            Self::Reading(position, metrics) => {
                let kind = match position {
                    Position::Above => 0,
                    Position::Below => 1,
                    Position::Reference => 2,
                };
                index(kind, &[(180, metrics.key(5)?)])?.checked_add(1)
            },
        }
    }

    fn construct(self) -> Result<Construct, FixtureError> {
        Ok(match self {
            Self::Dot => Construct::emphasis_dots(0..3, '•'),
            Self::Reading(position, metrics) => {
                let text = metrics.text("注")?;
                match position {
                    Position::Above => {
                        Construct::script_at(0..3, text, ScriptPosition::Superscript)
                    },
                    Position::Below => Construct::script_at(0..3, text, ScriptPosition::Subscript),
                    Position::Reference => Construct::reference_mark(0..3, text),
                }
            },
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Group {
    Absent,
    First,
    Last,
}

const GROUPS: [Group; 3] = {
    match Group::Absent {
        Group::Absent | Group::First | Group::Last => {},
    }
    [Group::Absent, Group::First, Group::Last]
};

#[derive(Debug, Clone, Copy)]
struct Example {
    mode: WritingMode,
    group: Group,
    base: Metrics,
    mark: Mark,
}

#[derive(Debug, PartialEq, Eq)]
struct Geometry {
    along: i32,
    depth: i32,
    base_block: i32,
    base_mode: WritingMode,
    base_turn: CoordinateTransform,
    inline: i32,
    block: i32,
    size: i32,
    advance: i32,
    turn: CoordinateTransform,
}

const fn turn(rotate: bool) -> CoordinateTransform {
    if rotate {
        CoordinateTransform::RotateClockwise
    } else {
        CoordinateTransform::Identity
    }
}

impl Example {
    fn key(self, width: u8) -> Option<usize> {
        let mode = match self.mode {
            WritingMode::HorizontalTb => 0,
            WritingMode::VerticalRl => 1,
            _ => return None,
        };
        let group = match self.group {
            Group::Absent => 0,
            Group::First => 1,
            Group::Last => 2,
        };
        index(
            mode,
            &[
                (3, group),
                (420, self.base.key(7)?),
                (541, self.mark.key()?),
                (7, usize::from(width).checked_sub(1)?),
            ],
        )
    }

    fn base_orientation(self) -> (WritingMode, CoordinateTransform) {
        let vertical = self.mode == WritingMode::VerticalRl;
        let is_script = matches!(
            self.mark,
            Mark::Reading(Position::Above | Position::Below, _)
        );
        if vertical && self.group != Group::Absent {
            (WritingMode::HorizontalTb, CoordinateTransform::TateChuYoko)
        } else {
            let horizontal = is_script || self.base.effective() == Frame::Proportional;
            (self.mode, turn(vertical && horizontal))
        }
    }

    fn expected(self) -> Option<Geometry> {
        let vertical = self.mode == WritingMode::VerticalRl;
        let grouped = vertical && self.group != Group::Absent;
        let em = i32::from(self.base.size);
        let advance = i32::from(self.base.advance);
        let along = if grouped { em } else { advance };
        let depth = if grouped { em.max(advance) } else { em };
        let base_block = if grouped {
            let spare = depth.checked_sub(advance)?;
            spare.checked_div(2)?.checked_sub(spare)?
        } else {
            0
        };
        let (base_mode, base_turn) = self.base_orientation();
        let (size, width, rotated) = self.mark.metrics(em, self.mode, self.group)?;
        let sign = if vertical { -1_i32 } else { 1_i32 };
        let below = matches!(self.mark, Mark::Reading(Position::Below, _));
        let shift = if below { 0 } else { sign.checked_mul(size)? };
        Some(Geometry {
            along,
            depth: depth.checked_add(size)?,
            base_block: base_block.checked_add(shift)?,
            base_mode,
            base_turn,
            inline: along.checked_sub(width)?.checked_div(2)?,
            block: if below { sign.checked_mul(depth)? } else { 0 },
            size,
            advance: if matches!(self.mark, Mark::Dot) {
                0
            } else {
                width
            },
            turn: turn(rotated),
        })
    }

    fn paragraph(self, width: u8) -> Result<Paragraph, FixtureError> {
        let mark = self.mark.construct()?;
        let group = Construct::tate_chu_yoko(0..3);
        let constructs = match self.group {
            Group::Absent => vec![mark],
            Group::First => vec![group, mark],
            Group::Last => vec![mark, group],
        };
        Ok(Paragraph::builder(
            self.base.text("甲")?,
            InlineExtent::from_units(i32::from(width)),
        )
        .constructs(constructs)
        .writing_mode(self.mode)
        .alignment(Alignment::Start)
        .build()?)
    }

    fn observe(self, style: &Style, width: u8) -> Result<Geometry, FixtureError> {
        let input = self.paragraph(width)?;
        let layout = compose(&input, style)?;
        let [line] = layout.lines() else {
            return Err(format!("expected one line, got {:?}", layout.lines()).into());
        };
        let ([base], [mark]) = (line.clusters(), line.attachments()) else {
            return Err(format!("expected one base and one mark, got {line:?}").into());
        };
        let along = line.inline_extent().units();
        let overfull = match layout.diagnostics() {
            [] => false,
            [one] if one.code() == "layout.overfull" && one.range() == Some(0..3) => true,
            found => return Err(format!("unexpected diagnostics {found:?}").into()),
        };
        if overfull != (along > i32::from(width))
            || line.range() != (0..3)
            || line.inline_origin().units() != 0
            || line.block_origin().units() != 0
        {
            return Err(
                format!("expected a line at the origin for width {width}, got {layout:?}").into(),
            );
        }
        if base.range() != (0..3)
            || base.frame() != self.base.effective()
            || base.size() != input.text().size()
            || base.inline().units() != 0
            || base.advance().units() != i32::from(self.base.advance)
        {
            return Err(format!("expected {:?} at the origin, got {base:?}", self.base).into());
        }
        let dot = matches!(self.mark, Mark::Dot);
        let size = mark.size().inline().units();
        let length = if dot { 0 } else { 3 };
        if mark.construct() != usize::from(self.group == Group::First)
            || mark.base_range() != (0..3)
            || mark.range() != (0..length)
            || mark.symbol() != dot.then_some('•')
            || mark.writing_mode() != self.mode
            || mark.size().block().units() != size
        {
            return Err(format!("expected a square mark on 0..3, got {mark:?}").into());
        }
        Ok(Geometry {
            along,
            depth: line.block_extent().units(),
            base_block: base.block().units(),
            base_mode: base.writing_mode(),
            base_turn: base.transform(),
            inline: mark.inline().units(),
            block: mark.block().units(),
            size,
            advance: mark.advance().units(),
            turn: mark.transform(),
        })
    }
}

fn metrics(sizes: u8, max_advance: u8) -> impl Iterator<Item = Metrics> {
    (1..=sizes).flat_map(move |size| {
        (0..=max_advance).flat_map(move |advance| {
            FRAMES.into_iter().flat_map(move |frame| {
                std::iter::once(None)
                    .chain(FRAMES.map(Some))
                    .map(move |local| Metrics {
                        frame,
                        local,
                        size,
                        advance,
                    })
            })
        })
    })
}

fn marks() -> impl Iterator<Item = Mark> {
    std::iter::once(Mark::Dot).chain(
        POSITIONS
            .into_iter()
            .flat_map(|kind| metrics(3, 4).map(move |reading| Mark::Reading(kind, reading))),
    )
}

fn examples() -> impl Iterator<Item = Example> {
    MODES.into_iter().flat_map(|mode| {
        GROUPS.into_iter().flat_map(move |group| {
            metrics(5, 6).flat_map(move |base| {
                marks().map(move |mark| Example {
                    mode,
                    group,
                    base,
                    mark,
                })
            })
        })
    })
}

#[test]
fn the_cell_checks_visit_every_placement_side_and_declaration_order() {
    let style = Style::jlreq_2020();
    for mode in MODES {
        for group in GROUPS {
            let base = Metrics {
                frame: Frame::Proportional,
                local: Some(Frame::FullEm),
                size: 3,
                advance: 5,
            };
            for mark in marks().step_by(90) {
                let input = Example {
                    mode,
                    group,
                    base,
                    mark,
                };
                let observed = input.observe(&style, 2).expect("valid annotation");
                assert_eq!(Some(observed), input.expected(), "{input:?}");
            }
        }
    }
}

#[test]
#[ignore = "just conform-marks checks all 9,543,240 cells"]
fn all_annotation_cells() {
    let style = Style::jlreq_2020();
    let mut count = 0_usize;
    for example in examples() {
        let rule = match example.mark {
            Mark::Dot => "3.3.9",
            Mark::Reading(Position::Reference, _) => "3.9.2",
            Mark::Reading(Position::Above | Position::Below, _) => "3.7.1",
        };
        let expected = example.expected().expect("finite annotation geometry");
        for width in 1..=7 {
            assert_eq!(
                example.key(width),
                Some(count),
                "{rule} {example:?} at {width}"
            );
            let actual = example.observe(&style, width);
            assert!(
                actual.as_ref().is_ok_and(|observed| *observed == expected),
                "{rule} #{count} {example:?} width {width} expected {expected:?} got {actual:?}, rerun just conform-exhaustive {rule}"
            );
            count = count.checked_add(1).expect("finite cell count");
        }
    }
    assert_eq!(count, 9_543_240);
}
