// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Convert a rendered line and its editing cells to a page coordinate system.

use super::{Fixed26_6, Point, Rect, TextLine};
use crate::{LayoutError, WritingMode};

use crate::error::page_overflow as overflow;

#[cfg(kani)]
mod kani_laws;

struct Translation {
    dx: i64,
    dy: i64,
}

impl Translation {
    fn add(value: i32, delta: i64) -> Result<i32, LayoutError> {
        let translated = i64::from(value).checked_add(delta).ok_or_else(overflow)?;
        let Ok(result) = i32::try_from(translated) else {
            return Err(overflow());
        };
        Ok(result)
    }

    fn point(&self, p: Point) -> Result<Point, LayoutError> {
        Ok(Point::from_fixed(
            Self::add(p.x.raw(), self.dx)?,
            Self::add(p.y.raw(), self.dy)?,
        ))
    }

    fn rect(&self, r: Rect) -> Result<Rect, LayoutError> {
        let Point { x, y } = self.point(Point::from_components(r.x, r.y))?;
        Ok(Rect::from_components(x, y, r.width, r.height))
    }

    fn interlinear(
        edge: i32,
        before: jlreq_core::BlockExtent,
        vertical: bool,
    ) -> Result<i32, LayoutError> {
        let distance = crate::units::raw_block_extent(before);
        if vertical {
            edge.checked_add(distance)
        } else {
            edge.checked_sub(distance)
        }
        .ok_or_else(overflow)
    }

    fn between(from: Fixed26_6, to: i32) -> Result<i64, LayoutError> {
        i64::from(to)
            .checked_sub(i64::from(from.raw()))
            .ok_or_else(overflow)
    }
}

impl TextLine {
    pub(crate) fn on_page(
        &mut self,
        position: jlreq_core::PagePosition,
    ) -> Result<(), LayoutError> {
        self.at_page_point(
            position.origin(),
            crate::units::raw_block_extent(position.line_depth()),
            position.interlinear_before(),
        )
    }

    pub(crate) fn at_page_point(
        &mut self,
        origin: jlreq_core::PagePoint,
        em: i32,
        before: jlreq_core::BlockExtent,
    ) -> Result<(), LayoutError> {
        let (x, y) = origin.coordinates();
        let delta = match self.writing_mode {
            WritingMode::HorizontalTb => {
                let y = Translation::interlinear(y, before, false)?;
                Translation {
                    dx: i64::from(x),
                    dy: Translation::between(self.origin.y, y)?,
                }
            },
            WritingMode::VerticalRl => {
                let x = Translation::interlinear(x, before, true)?;
                Translation {
                    dx: Translation::between(
                        self.origin.x,
                        x.checked_add(em).ok_or_else(overflow)?,
                    )?,
                    dy: i64::from(y),
                }
            },
        };
        self.origin = delta.point(self.origin)?;
        for glyph in &mut self.glyphs {
            glyph.x = Translation::add(glyph.x, delta.dx)?;
            glyph.y = Translation::add(glyph.y, delta.dy)?;
        }
        for gap in &mut self.glyphless_cells {
            gap.cell.bounds = delta.rect(gap.cell.bounds)?;
        }
        self.hit_bounds = Self::hit_bounds_for(&self.glyphs);
        Ok(())
    }
}
