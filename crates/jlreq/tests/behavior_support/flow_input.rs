// SPDX-FileCopyrightText: 2026 jlreq contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! A region plan and its input lines for both the harness and the behavior lock.

use jlreq_core::{FlowLine, InputError, RegionPlan};

const REGION_EXTENT_INDEX: usize = 0;
const LINE_GAP_INDEX: usize = 1;
const ORPHAN_INDEX: usize = 2;
const WIDOW_INDEX: usize = 3;
const EXTENT_COUNT_INDEX: usize = 4;
const EXTENT_LIST_START: usize = 4;
const REGION_COUNT_FLAG_INDEX: usize = 5;
const REGION_COUNT_INDEX: usize = 6;
const REGION_EXTENT_SCALE: i32 = 16;
const LINE_GAP_VARIANTS: u8 = 32;
const PARAGRAPH_MINIMUM_VARIANTS: u8 = 5;
const EXTENT_COUNT_VARIANTS: u8 = 4;
const REGION_COUNT_FLAG: u8 = 1;

fn region_depth(value: u8) -> Option<jlreq_core::BlockExtent> {
    i32::from(value)
        .checked_mul(REGION_EXTENT_SCALE)?
        .checked_add(1)
        .map(jlreq_core::BlockExtent::from_units)
}

pub(crate) fn plan(data: &[u8]) -> Option<Result<RegionPlan, InputError>> {
    let byte = |index: usize| data.get(index).copied().unwrap_or_default();
    let depth = region_depth(byte(REGION_EXTENT_INDEX))?;
    let tags = data
        .get(EXTENT_LIST_START..)
        .and_then(|rest| rest.get(..usize::from(byte(EXTENT_COUNT_INDEX) % EXTENT_COUNT_VARIANTS)))
        .unwrap_or_default();
    let extents = tags
        .iter()
        .copied()
        .map(region_depth)
        .collect::<Option<Vec<_>>>()?;
    let plan = RegionPlan::builder(depth)
        .line_gap(jlreq_core::BlockExtent::from_units(i32::from(
            byte(LINE_GAP_INDEX) % LINE_GAP_VARIANTS,
        )))
        .orphan(u16::from(byte(ORPHAN_INDEX) % PARAGRAPH_MINIMUM_VARIANTS))
        .widow(u16::from(byte(WIDOW_INDEX) % PARAGRAPH_MINIMUM_VARIANTS))
        .extents(extents);
    let plan = if byte(REGION_COUNT_FLAG_INDEX) & REGION_COUNT_FLAG == 0 {
        plan
    } else {
        plan.count((0..=byte(REGION_COUNT_INDEX)).len())
    };
    Some(plan.build())
}

/// Bound the number of lines because the search takes quadratic time.
const MAX_LINES: usize = 512;
const LINE_DATA_START: usize = 8;
const LINE_CHUNK_BYTES: usize = 2;
const LINE_EXTENT_SCALE: i32 = 8;
const LINE_CONTROL_INDEX: usize = 1;
const PARAGRAPH_START_FLAG: u8 = 0x40;
const SOURCE_RANGE_STRIDE: usize = 3;
const REGION_BREAK_FLAG: u8 = 0x80;

pub(crate) fn lines(data: &[u8], mut rejected: impl FnMut(&InputError)) -> Option<Vec<FlowLine>> {
    let body = data.get(LINE_DATA_START..).unwrap_or_default();
    let mut run = Vec::new();
    let mut paragraph = 0_usize;
    for (at, chunk) in body.chunks(LINE_CHUNK_BYTES).take(MAX_LINES).enumerate() {
        let extent =
            i32::from(chunk.first().copied().unwrap_or_default()).checked_mul(LINE_EXTENT_SCALE)?;
        let control = chunk.get(LINE_CONTROL_INDEX).copied().unwrap_or_default();
        if control & PARAGRAPH_START_FLAG != 0 {
            paragraph = paragraph.checked_add(1)?;
        }
        let start = at.checked_mul(SOURCE_RANGE_STRIDE)?;
        let end = start.checked_add(SOURCE_RANGE_STRIDE)?;
        match FlowLine::new(
            start..end,
            jlreq_core::BlockExtent::from_units(extent),
            paragraph,
        ) {
            Ok(line) => run.push(if control & REGION_BREAK_FLAG == 0 {
                line
            } else {
                line.starting_a_region()
            }),
            Err(error) => rejected(&error),
        }
    }
    Some(run)
}

#[test]
fn the_region_header_overlaps_the_extent_list_and_uses_the_full_count() {
    let bytes = [1, 63, 4, 8, 3, 1, 255];
    let parsed = plan(&bytes).expect("in range").expect("valid plan");
    assert_eq!(parsed.extent().units(), 17);
    assert_eq!(parsed.line_gap().units(), 31);
    assert_eq!(parsed.orphan(), 4);
    assert_eq!(parsed.widow(), 3);
    assert_eq!(parsed.count(), Some(256));
    let extents: Vec<_> = parsed.extents().iter().map(|x| x.units()).collect();
    assert_eq!(extents, [49, 17, 4081]);
    let short = plan(&[0, 0, 0, 0, 3])
        .expect("in range")
        .expect("valid plan");
    assert_eq!(short.extents(), []);
    assert_eq!(short.count(), None);
}

#[test]
fn the_region_input_stops_at_512_lines_and_preserves_each_forced_break() {
    let mut bytes = vec![0; 8];
    bytes.extend([2, 0xc0, 3]);
    let partial = lines(&bytes, |_| panic!("valid line")).expect("in range");
    assert_eq!(partial.len(), 2);
    assert!(partial[0].starts_region());
    assert_eq!(partial[0].block_extent().units(), 16);
    assert_eq!(partial[1].paragraph(), 1);
    assert!(!partial[1].starts_region());
    bytes.resize(8 + 2 * 513, 0xff);
    let full = lines(&bytes, |_| panic!("valid line")).expect("in range");
    assert_eq!(full.len(), 512);
    assert_eq!(full[511].range(), 1533..1536);
    assert_eq!(full[511].paragraph(), 512);
    assert!(full[511].starts_region());
}
