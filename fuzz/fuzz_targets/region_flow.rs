// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The block axis has no second implementation, on purpose.
//!
//! [ADR 0034](https://github.com/P4suta/jlreq/blob/main/docs/adr/0034-the-block-axis-is-a-search-with-no-specification.md) says why: `flow` answers no sentence of JLReq, so a second engine could only be handed this project's own cost function, and three transcriptions of one invention agreeing is not evidence.
//! What stands in its place is `inspect_flow` — every structural claim a caller may make about a `Flow` — run here over runs and plans nobody wrote a test for.

#![no_main]

use std::hint::black_box;

use jlreq::core::verify::inspect_flow;
use jlreq::core::{FlowLine, RegionPlan, flow};
use libfuzzer_sys::fuzz_target;

/// The most lines one run holds, so that the quadratic search stays a fuzz target rather than a timeout.
const MAX_LINES: usize = 512;
const REGION_EXTENT_INDEX: usize = 0;
const LINE_GAP_INDEX: usize = 1;
const ORPHAN_INDEX: usize = 2;
const WIDOW_INDEX: usize = 3;
const EXTENT_COUNT_INDEX: usize = 4;
const EXTENT_LIST_START: usize = 4;
const REGION_COUNT_FLAG_INDEX: usize = 5;
const REGION_COUNT_INDEX: usize = 6;
const LINE_DATA_START: usize = 8;
const REGION_EXTENT_SCALE: i32 = 16;
const LINE_GAP_VARIANTS: u8 = 32;
const PARAGRAPH_MINIMUM_VARIANTS: u8 = 5;
const EXTENT_COUNT_VARIANTS: u8 = 4;
const REGION_COUNT_FLAG: u8 = 1;
const LINE_CHUNK_BYTES: usize = 2;
const LINE_EXTENT_SCALE: i32 = 8;
const LINE_CONTROL_INDEX: usize = 1;
const PARAGRAPH_START_FLAG: u8 = 0x40;
const SOURCE_RANGE_STRIDE: usize = 3;
const REGION_BREAK_FLAG: u8 = 0x80;

fuzz_target!(|data: &[u8]| {
    let byte = |index: usize| data.get(index).copied().unwrap_or_default();
    let plan = RegionPlan::builder(jlreq_core::BlockExtent::from_units(
        i32::from(byte(REGION_EXTENT_INDEX))
            .saturating_mul(REGION_EXTENT_SCALE)
            .saturating_add(1),
    ))
    .line_gap(jlreq_core::BlockExtent::from_units(i32::from(
        byte(LINE_GAP_INDEX) % LINE_GAP_VARIANTS,
    )))
    .orphan(u16::from(byte(ORPHAN_INDEX) % PARAGRAPH_MINIMUM_VARIANTS))
    .widow(u16::from(byte(WIDOW_INDEX) % PARAGRAPH_MINIMUM_VARIANTS))
    .extents(
        data.get(
            EXTENT_LIST_START
                ..EXTENT_LIST_START.saturating_add(usize::from(
                    byte(EXTENT_COUNT_INDEX) % EXTENT_COUNT_VARIANTS,
                )),
        )
        .unwrap_or_default()
        .iter()
        .map(|each| {
            jlreq_core::BlockExtent::from_units(
                i32::from(*each)
                    .saturating_mul(REGION_EXTENT_SCALE)
                    .saturating_add(1),
            )
        }),
    );
    let plan = if byte(REGION_COUNT_FLAG_INDEX) & REGION_COUNT_FLAG == 0 {
        plan
    } else {
        plan.count(usize::from(byte(REGION_COUNT_INDEX)).saturating_add(1))
    };
    let Ok(plan) = plan.build() else {
        return;
    };

    let body = data.get(LINE_DATA_START..).unwrap_or_default();
    let mut run = Vec::new();
    let mut paragraph = 0_usize;
    for (at, chunk) in body.chunks(LINE_CHUNK_BYTES).take(MAX_LINES).enumerate() {
        let extent =
            i32::from(chunk.first().copied().unwrap_or_default()).saturating_mul(LINE_EXTENT_SCALE);
        let control = chunk.get(LINE_CONTROL_INDEX).copied().unwrap_or_default();
        if control & PARAGRAPH_START_FLAG != 0 {
            paragraph = paragraph.saturating_add(1);
        }
        let start = at.saturating_mul(SOURCE_RANGE_STRIDE);
        let Ok(line) = FlowLine::new(
            start..start.saturating_add(SOURCE_RANGE_STRIDE),
            jlreq_core::BlockExtent::from_units(extent),
            paragraph,
        ) else {
            continue;
        };
        run.push(if control & REGION_BREAK_FLAG == 0 {
            line
        } else {
            line.starting_a_region()
        });
    }

    let Ok(flowed) = black_box(flow(&run, &plan)) else {
        return;
    };
    let report = inspect_flow(&flowed, &run, &plan);
    assert!(report.is_sound(), "{report}\n{plan:?}\n{run:?}");

    if let Some(count) = plan.count() {
        assert!(flowed.regions().len() <= count, "{flowed:?}");
    }
    assert!(
        flowed.placed().end <= run.len(),
        "a flow placed lines the run does not have: {flowed:?}"
    );
});
