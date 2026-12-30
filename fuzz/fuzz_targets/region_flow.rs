// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The block axis has no second implementation, on purpose.
//!
//! [ADR 0034](https://github.com/34dipity/jlreq/blob/main/docs/adr/0034-the-block-axis-is-a-search-with-no-specification.md) says why: `flow` answers no sentence of JLReq, so a second engine could only be handed this project's own cost function, and three transcriptions of one invention agreeing is not evidence.
//! What stands in its place is `inspect_flow` — every structural claim a caller may make about a `Flow` — run here over runs and plans nobody wrote a test for.

#![no_main]

mod entry;
#[path = "../../crates/jlreq/tests/behavior_support/flow_input.rs"]
mod flow_input;

use std::hint::black_box;

use jlreq::core::flow;
use jlreq::core::verify::inspect_flow;

fn exercise(data: &[u8]) {
    let Some(Ok(plan)) = flow_input::plan(data) else {
        return;
    };
    let Some(run) = flow_input::lines(data, |_| {}) else {
        return;
    };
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
}
