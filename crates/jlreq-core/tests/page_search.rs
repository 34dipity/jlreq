// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Compare the joint page search with every division of a short measured paragraph.

mod text_support;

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
fn candidate(mut choices: usize, count: usize, mut forced: usize) -> Option<Cuts> {
    let mut cuts = Vec::new();
    let mut col = 0_usize;
    for end in 1..count {
        let split = choices.checked_rem(3)?;
        choices = choices.checked_div(3)?;
        if forced & 1 != 0 && split == 0 {
            return None;
        }
        forced >>= 1;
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

fn score(choices: usize, count: usize, cells: [usize; 3], forced: usize) -> Option<Rank> {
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

fn required_breaks(source: &str) -> BTreeSet<(bool, Vec<usize>)> {
    let mut inputs = BTreeSet::from([(false, Vec::new()), (true, Vec::new())]);
    for (at, _) in source.char_indices().skip(1) {
        for (vertical, mut offsets) in inputs.clone() {
            offsets.push(at);
            assert!(inputs.insert((vertical, offsets)));
        }
    }
    inputs
}

fn mandatory_offsets(paragraph: &Paragraph, end: usize) -> Vec<usize> {
    paragraph
        .breaks()
        .iter()
        .filter(|edge| edge.is_mandatory() && edge.offset() < end)
        .map(|edge| edge.offset())
        .collect()
}

fn short_text(source: &str) -> Result<ShapedText, jlreq_core::InputError> {
    let clusters = text_support::characters(source)
        .map(|(range, _)| Cluster::new(range, InlineExtent::from_units(1000)));
    ShapedText::new(source, Size::square(1000)?, Frame::FullEm, clusters)
}

fn measured_plan(
    grid: PageGrid,
    widths: [InlineExtent; 3],
) -> Result<PagePlan, jlreq_core::InputError> {
    let mut plan = PagePlan::new(grid).with_minima(2, 2);
    for (slot, measure) in [0..1, 1..2, 2..3].into_iter().zip(widths) {
        plan = plan.with_measure(0, slot, measure)?;
    }
    Ok(plan)
}

#[test]
fn every_short_page_prefers_the_minimal_score_then_the_earliest_cuts() {
    let grid = PageGrid::new(1000, 4, 3, 1).expect("grid");
    let mut bands = BTreeSet::new();
    for band in 0..64_usize {
        let cells =
            [0, 2, 4].map(|shift| ((band >> shift) & 3_usize).checked_add(1).expect("1 to 4"));
        assert!(bands.insert(cells), "duplicate measures {cells:?}");
        let widths = cells.map(|count| {
            let em = i32::try_from(count).expect("one to four cells");
            InlineExtent::from_units(em.checked_mul(1000).expect("up to four em"))
        });
        let plan = measured_plan(grid, widths).expect("bounded page measures");
        for count in 1..=7_usize {
            let source = "あ".repeat(count);
            let text = short_text(&source).expect("text");
            let mut missing = required_breaks(&source);
            let seams = u32::try_from(count.checked_sub(1).expect("nonempty")).expect("short");
            let n = 3_usize.checked_pow(seams).expect("bounded");
            for forced in 0..2_usize.checked_pow(seams).expect("bounded") {
                let oracle = (0..n)
                    .filter_map(|code| score(code, count, cells, forced))
                    .min()
                    .expect("a legal path");
                for mode in [WritingMode::HorizontalTb, WritingMode::VerticalRl] {
                    let breaks = (1..count).enumerate().map(|(bit, i)| {
                        let at = i.checked_mul(3).expect("short");
                        if forced & (1 << bit) != 0 {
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
                    assert_eq!(
                        cuts, oracle.cuts,
                        "JLReq 3.8.1 {cells:?} {mode:?} {count} mandatory={forced:b}, rerun: cargo test -p jlreq-core --test page_search"
                    );
                    let mandatory = mandatory_offsets(&paragraph, source.len());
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
    require_all_measures(bands);
}

fn require_all_measures(mut bands: BTreeSet<[usize; 3]>) {
    for first in 1..=4 {
        for second in 1..=4 {
            for third in 1..=4 {
                let cells = [first, second, third];
                assert!(bands.remove(&cells), "unexamined page measures {cells:?}");
            }
        }
    }
    assert!(bands.is_empty(), "unexpected measures {bands:?}");
}
