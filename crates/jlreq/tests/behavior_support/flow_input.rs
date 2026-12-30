// SPDX-FileCopyrightText: 2026 jlreq contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! A region plan and its input lines for both the harness and the behavior lock.

use jlreq_core::{InputError, RegionPlan};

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
