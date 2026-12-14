// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Measured tables, their original row numbers, and their positions on pages.

use super::{Anchor, Anchored};
use crate::units::{block_extent, non_negative, positive, raw_block_extent, raw_inline_extent};
use crate::{LayoutError, OptionKind, Rect, WritingMode};
use jlreq_core::{BlockExtent, DividableTable, InlineExtent};
use std::ops::Range;
use std::sync::Arc;

/// A measured table with indivisible data rows.
/// Measurements include the rules and padding inside a row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Table {
    pub(crate) inline: InlineExtent,
    pub(crate) rows: Vec<BlockExtent>,
    pub(crate) caption: Vec<BlockExtent>,
    pub(crate) header: Vec<BlockExtent>,
    pub(crate) gap: Option<BlockExtent>,
    pub(crate) repeat: bool,
    pub(crate) both: bool,
}

fn depths(rows: &[f32]) -> Result<Vec<BlockExtent>, LayoutError> {
    rows.iter()
        .map(|&v| {
            positive(v, OptionKind::ConstructGeometry).map(crate::units::Positive26_6::block_extent)
        })
        .collect()
}

impl Table {
    /// Specify the inline measure and each data row's block extent.
    ///
    /// # Errors
    ///
    /// All measurements must be positive and the table must have a data row.
    pub fn try_new(inline: f32, rows: &[f32]) -> Result<Self, LayoutError> {
        let inline = positive(inline, OptionKind::ConstructGeometry)?.inline_extent();
        Self::from_dimensions(inline, depths(rows)?)
    }

    pub(crate) fn from_dimensions(
        inline: InlineExtent,
        rows: Vec<BlockExtent>,
    ) -> Result<Self, LayoutError> {
        if rows.is_empty() {
            return Err(LayoutError::invalid_option(
                OptionKind::ConstructGeometry,
                "a table needs at least one data row",
            ));
        }
        Ok(Self {
            inline,
            rows,
            caption: Vec::new(),
            header: Vec::new(),
            gap: None,
            repeat: false,
            both: false,
        })
    }

    /// Place a caption on the first fragment.
    ///
    /// # Errors
    ///
    /// Every caption line must have positive depth.
    pub fn with_caption(mut self, lines: &[f32]) -> Result<Self, LayoutError> {
        self.caption = depths(lines)?;
        Ok(self)
    }

    /// Keep the header group with the first row of each applicable fragment.
    ///
    /// # Errors
    ///
    /// Every header row must have positive depth.
    pub fn with_header(mut self, rows: &[f32]) -> Result<Self, LayoutError> {
        self.header = depths(rows)?;
        Ok(self)
    }

    /// Choose a gap after the anchor line.
    ///
    /// # Errors
    ///
    /// The gap must be a finite nonnegative measurement.
    pub fn with_gap(mut self, gap: f32) -> Result<Self, LayoutError> {
        self.gap = Some(block_extent(non_negative(
            gap,
            OptionKind::ConstructGeometry,
        )?));
        Ok(self)
    }

    /// Repeat headers even on odd vertical continuation pages.
    #[must_use]
    pub const fn repeat_every_header(mut self) -> Self {
        self.repeat = true;
        self
    }

    /// Draw both edges of a split.
    #[must_use]
    pub const fn show_both_rules(mut self) -> Self {
        self.both = true;
        self
    }

    pub(crate) fn core(&self) -> DividableTable<'_> {
        let mut table = DividableTable::new(self.inline, &self.rows)
            .with_header(&self.header)
            .with_caption(&self.caption);
        if let Some(gap) = self.gap {
            table = table.with_gap(gap);
        }
        if self.repeat {
            table = table.repeat_every_header();
        }
        if self.both {
            table = table.show_both_rules();
        }
        table
    }
}

/// One nonempty range of the original table rows.
/// Links refer to indices in [`crate::TextLayout::tables`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TableFragment {
    source: Arc<(String, Anchor)>,
    reference: usize,
    pub(crate) part: jlreq_core::TableFragment,
    bounds: Rect,
    previous: Option<usize>,
    next: Option<usize>,
}

impl TableFragment {
    pub(crate) fn record(
        all: &mut Vec<Self>,
        table: &(Anchored<Table>, usize),
        part: &jlreq_core::TableFragment,
        mode: WritingMode,
    ) -> Option<()> {
        let (item, reference) = table;
        let next = all.len();
        let (source, previous) = if part.rows().start == 0 {
            (Arc::new((item.id.clone(), item.anchor.clone())), None)
        } else {
            let prior = all.last_mut()?;
            if prior.id() != item.id || prior.rows().end != part.rows().start {
                return None;
            }
            prior.next = Some(next);
            (Arc::clone(&prior.source), next.checked_sub(1))
        };
        let (x, y) = part.position().origin().coordinates();
        let inline = raw_inline_extent(item.item.inline);
        let depth = raw_block_extent(part.depth());
        let bounds = match mode {
            WritingMode::HorizontalTb => Rect::from_fixed(x, y, inline, depth),
            WritingMode::VerticalRl => Rect::from_fixed(x, y, depth, inline),
        };
        all.push(Self {
            source,
            reference: *reference,
            part: part.clone(),
            bounds,
            previous,
            next: None,
        });
        Some(())
    }

    /// Original table name.
    #[must_use]
    pub fn id(&self) -> &str {
        &self.source.0
    }

    /// Body block and relative byte offset.
    #[must_use]
    pub fn anchor(&self) -> &Anchor {
        &self.source.1
    }

    /// Global byte offset of the mark in the source text.
    #[must_use]
    pub const fn reference(&self) -> usize {
        self.reference
    }

    /// One-based page number.
    #[must_use]
    pub const fn page(&self) -> usize {
        self.part.position().page()
    }

    /// Zero-based column in reading order.
    #[must_use]
    pub const fn column(&self) -> i32 {
        self.part.position().column()
    }

    /// Measured rectangle in physical page coordinates.
    #[must_use]
    pub const fn bounds(&self) -> Rect {
        self.bounds
    }

    /// Data rows in the original table, excluding headings and captions.
    #[must_use]
    pub const fn rows(&self) -> Range<usize> {
        self.part.rows()
    }

    /// Whether the fragment begins with the caption.
    #[must_use]
    pub const fn has_caption(&self) -> bool {
        self.part.has_caption()
    }

    /// Whether the fragment includes the header rows.
    #[must_use]
    pub const fn has_header(&self) -> bool {
        self.part.has_header()
    }

    /// Whether to draw the leading edge.
    #[must_use]
    pub const fn leading_rule(&self) -> bool {
        self.part.leading_rule()
    }

    /// Whether to draw the trailing edge.
    #[must_use]
    pub const fn trailing_rule(&self) -> bool {
        self.part.trailing_rule()
    }

    /// Previous fragment of the same table.
    #[must_use]
    pub const fn previous(&self) -> Option<usize> {
        self.previous
    }

    /// Following fragment of the same table.
    #[must_use]
    pub const fn next(&self) -> Option<usize> {
        self.next
    }
}
