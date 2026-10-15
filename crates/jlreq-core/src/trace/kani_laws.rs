// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

use super::{Fact, Site, Trace};

#[derive(Clone, Copy)]
struct Model {
    stored: usize,
    limit: usize,
    dropped: bool,
}

impl Model {
    fn new(limit: usize) -> Self {
        Self {
            stored: 0,
            limit,
            dropped: false,
        }
    }

    fn set_limit(&mut self, limit: usize) {
        self.limit = limit;
        if self.stored > limit {
            self.stored = limit;
            self.dropped = true;
        }
    }

    fn push(&mut self) {
        if self.stored >= self.limit {
            self.dropped = true;
        } else {
            self.stored += 1;
        }
    }

    fn clear(&mut self) {
        self.stored = 0;
        self.dropped = false;
    }
}

fn push(trace: &mut Trace, model: &mut Model, candidate: usize) {
    trace.push(
        Site::paragraph(0..0, 0..0),
        Fact::SearchCandidateRefused { candidate },
    );
    model.push();
}

fn bounded(trace: &Trace) -> bool {
    trace.events.len() <= trace.limit
}

fn agrees(trace: &Trace, model: Model) -> bool {
    trace.events.len() == model.stored
        && trace.limit == model.limit
        && trace.truncated == model.dropped
}

#[kani::proof]
#[kani::unwind(7)]
fn trace_ceiling_bounds_storage_and_records_exactly_when_events_drop() {
    let initial_limit = usize::from(kani::any::<u8>() & 7);
    let later_limit = usize::from(kani::any::<u8>() & 7);
    let mut trace = Trace::new();
    trace.set_max_events(initial_limit);
    let mut model = Model::new(initial_limit);
    let mut always_bounded = bounded(&trace);
    let mut always_agrees = agrees(&trace, model);

    push(&mut trace, &mut model, 0);
    push(&mut trace, &mut model, 1);
    push(&mut trace, &mut model, 2);
    always_bounded &= bounded(&trace);
    always_agrees &= agrees(&trace, model);
    let stored_before_change = model.stored;
    let dropped_before_change = model.dropped;

    trace.set_max_events(later_limit);
    model.set_limit(later_limit);
    always_bounded &= bounded(&trace);
    always_agrees &= agrees(&trace, model);
    let stored_after_change = model.stored;

    push(&mut trace, &mut model, 3);
    push(&mut trace, &mut model, 4);
    always_bounded &= bounded(&trace);
    always_agrees &= agrees(&trace, model);
    let dropped = model.dropped;

    trace.clear();
    model.clear();
    always_bounded &= bounded(&trace);
    always_agrees &= agrees(&trace, model);

    kani::assert(
        always_bounded,
        "jlreq-law-assertion:trace-storage-never-exceeds-current-ceiling",
    );
    kani::assert(
        always_agrees,
        "jlreq-law-assertion:trace-truncation-means-an-event-was-dropped",
    );
    kani::cover!(
        dropped_before_change,
        "jlreq-law-branch:trace-push-crosses-ceiling"
    );
    kani::cover!(
        stored_before_change > later_limit,
        "jlreq-law-branch:lowering-trace-ceiling-drops-stored-events"
    );
    kani::cover!(
        stored_after_change + 2 > later_limit,
        "jlreq-law-branch:later-trace-push-crosses-ceiling"
    );
    kani::cover!(!dropped, "jlreq-law-branch:trace-drops-no-events");
    kani::cover!(
        dropped_before_change && later_limit > initial_limit && dropped,
        "jlreq-law-branch:raising-trace-ceiling-keeps-truncation-history"
    );
    kani::cover!(true, "jlreq-law-reached");
}
