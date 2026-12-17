// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Compare the joint page search with every division of a short measured paragraph.

use core::cmp::Reverse;
use jlreq_core::{
    Break, Cluster, Composer, Frame, InlineExtent, PageGrid, PagePlan, Paragraph, ShapedText, Size,
    Style, WritingMode,
};
use std::collections::BTreeSet;

type Cuts = Vec<(usize, Reverse<usize>)>;

#[derive(Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Rank {
    overrun: usize,
    charge: usize,
    region: usize,
    cuts: Cuts,
}

/// A ternary digit at each seam joins characters, breaks a line, or breaks a column.
fn candidate(mut choices: usize, count: usize, forced: Option<usize>) -> Option<Cuts> {
    let mut cuts = Vec::new();
    let mut col = 0_usize;
    for end in 1..count {
        let split = choices.checked_rem(3)?;
        choices = choices.checked_div(3)?;
        if forced == Some(end) && split == 0 {
            return None;
        }
        if split > 0 {
            cuts.push((end, Reverse(col)));
        }
        if split == 2 {
            col = col.checked_add(1)?;
        }
    }
    cuts.push((count, Reverse(col)));
    Some(cuts)
}

fn penalty(slot: usize, head: usize, tail: usize) -> Option<usize> {
    let slack = 3_usize.checked_sub(slot)?.checked_mul(1000)?;
    let charges = usize::from(head < 2).checked_add(usize::from(tail < 2))?;
    slack
        .checked_pow(2)?
        .checked_add(charges.checked_mul(1_000_000_000)?)
}

fn score(choices: usize, count: usize, cells: [usize; 3], forced: Option<usize>) -> Option<Rank> {
    let cuts = candidate(choices, count, forced)?;
    let mut overrun = 0_usize;
    let mut charge = 0_usize;
    let mut region = 0_usize;
    let mut start = 0_usize;
    let mut slot = 0_usize;
    let mut prior = 0_usize;
    for (i, &(end, Reverse(current))) in cuts.iter().enumerate() {
        if prior != current {
            region = region.checked_add(penalty(slot, i, cuts.len().checked_sub(i)?)?)?;
            slot = 0;
            prior = current;
        }
        if slot >= 3 {
            return None;
        }
        let available = if current == 0 { *cells.get(slot)? } else { 4 };
        let used = end.checked_sub(start)?;
        if used > available {
            overrun = overrun.checked_add(used.checked_sub(available)?)?;
        } else {
            let weight = if end == count { 1 } else { 100 };
            let short = available.checked_sub(used)?;
            charge = charge.checked_add(short.checked_pow(2)?.checked_mul(weight)?)?;
        }
        slot = slot.checked_add(1)?;
        start = end;
    }
    Some(Rank {
        overrun,
        charge,
        region,
        cuts,
    })
}

#[test]
fn every_short_page_prefers_the_minimal_score_then_the_earliest_cuts() {
    let grid = PageGrid::new(1000, 4, 3, 1).expect("grid");
    for cells in [[4, 2, 2], [3, 1, 2], [1, 3, 2], [2, 2, 2], [4, 4, 4]] {
        let mut plan = PagePlan::new(grid).with_minima(2, 2);
        for (slot, n) in (0_i32..).zip(cells) {
            let units = i32::try_from(n)
                .expect("small")
                .checked_mul(1000)
                .expect("bounded");
            plan = plan
                .with_measure(
                    0,
                    slot..slot.checked_add(1).expect("bounded"),
                    InlineExtent::from_units(units),
                )
                .expect("band");
        }
        for count in 1..=7_usize {
            let source = "あ".repeat(count);
            let clusters = source.char_indices().map(|(at, ch)| {
                Cluster::new(
                    at..at.checked_add(ch.len_utf8()).expect("short"),
                    InlineExtent::from_units(1000),
                )
            });
            let text = ShapedText::new(
                &source,
                Size::square(1000).expect("em"),
                Frame::FullEm,
                clusters,
            )
            .expect("text");
            let mut missing = BTreeSet::from([(false, Vec::new()), (true, Vec::new())]);
            for seam in 1..count {
                for (vertical, mut offsets) in missing.clone() {
                    offsets.push(seam.checked_mul(3).expect("short"));
                    assert!(missing.insert((vertical, offsets)));
                }
            }
            for forced in [None, Some(2).filter(|n| *n < count)] {
                let seams = count.checked_sub(1).expect("nonempty");
                let n = 3_usize
                    .checked_pow(u32::try_from(seams).expect("short"))
                    .expect("bounded");
                let oracle = (0..n)
                    .filter_map(|code| score(code, count, cells, forced))
                    .min()
                    .expect("a legal path");
                for mode in [WritingMode::HorizontalTb, WritingMode::VerticalRl] {
                    let breaks = (1..count).map(|i| {
                        let at = i.checked_mul(3).expect("short");
                        if forced == Some(i) {
                            Break::mandatory(at)
                        } else {
                            Break::allowed(at)
                        }
                    });
                    let paragraph = Paragraph::builder(text.clone(), grid.line_extent())
                        .writing_mode(mode)
                        .breaks(breaks)
                        .build()
                        .expect("paragraph");
                    let placed = Composer::new()
                        .compose_pages(&paragraph, &Style::default(), &plan)
                        .expect("layout");
                    let cuts = placed
                        .layout()
                        .lines()
                        .iter()
                        .zip(placed.positions())
                        .map(|(line, pos)| {
                            (
                                line.range().end.div_euclid(3),
                                Reverse(pos.page().checked_sub(1).expect("one-based")),
                            )
                        })
                        .collect::<Cuts>();
                    assert_eq!(cuts, oracle.cuts, "{cells:?} {mode:?} {count} {forced:?}");
                    let mandatory = paragraph
                        .breaks()
                        .iter()
                        .filter(|edge| edge.is_mandatory() && edge.offset() < source.len())
                        .map(|edge| edge.offset())
                        .collect();
                    let input = (mode == WritingMode::VerticalRl, mandatory);
                    assert!(
                        missing.remove(&input),
                        "repeated or unknown input {cells:?} {count} {input:?}"
                    );
                }
            }
            assert!(
                missing.is_empty(),
                "unexamined {cells:?} {count} {missing:?}"
            );
        }
    }
}
