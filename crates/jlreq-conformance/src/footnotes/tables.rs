// SPDX-FileCopyrightText: 2026 jlreq contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Keep the row measurements alive while the page plan borrows the table.

use super::{BlockExtent, InlineExtent, TableInput};

pub(super) struct PageTable<'a> {
    pub(super) mark: &'a crate::protocol::AnchorInput<'a>,
    inline: InlineExtent,
    rows: Vec<BlockExtent>,
    caption: Vec<BlockExtent>,
    header: Vec<BlockExtent>,
    gap: Option<BlockExtent>,
    every: bool,
    both: bool,
}

impl<'a> From<&'a TableInput<'_>> for PageTable<'a> {
    fn from(input: &'a TableInput<'_>) -> Self {
        let depths = |items: &[i32]| items.iter().copied().map(BlockExtent::from_units).collect();
        Self {
            mark: &input.mark,
            inline: InlineExtent::from_units(input.inline),
            rows: depths(&input.rows),
            caption: depths(&input.caption),
            header: depths(&input.header),
            gap: input.gap.map(BlockExtent::from_units),
            every: input.repeat_header == Some(crate::protocol::RepeatHeader::Every),
            both: input.split_rule == Some(crate::protocol::SplitRule::Both),
        }
    }
}

impl<'a> From<&'a PageTable<'_>> for jlreq_core::DividableTable<'a> {
    fn from(input: &'a PageTable<'_>) -> Self {
        let mut table = jlreq_core::DividableTable::new(input.inline, &input.rows)
            .with_header(&input.header)
            .with_caption(&input.caption);
        if let Some(gap) = input.gap {
            table = table.with_gap(gap);
        }
        if input.every {
            table = table.repeat_every_header();
        }
        if input.both {
            table = table.show_both_rules();
        }
        table
    }
}
