// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Read source coverage, advances and line extents for unindented start alignment.

use crate::composition_support::FixtureError;
use jlreq_core::{Paragraph, Style, compose};

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Line {
    advances: Vec<i32>,
    pub(crate) extent: i32,
}

impl Line {
    pub(crate) fn new(advances: Vec<i32>) -> Option<Self> {
        let extent = advances.iter().copied().try_fold(0_i32, i32::checked_add)?;
        Some(Self { advances, extent })
    }
}

pub(crate) fn observed(input: &Paragraph, style: &Style) -> Result<Vec<Line>, FixtureError> {
    let layout = compose(input, style)?;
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
                return Err(
                    format!("expected {:?} at {inline}, got {glyph:?}", source.range()).into(),
                );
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
