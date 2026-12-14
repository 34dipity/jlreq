// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

use super::engine_work_pending;

#[kani::proof]
fn failed_or_completed_engine_work_is_terminal() {
    let failed: bool = kani::any();
    let writer: bool = kani::any();
    let reader: bool = kani::any();
    let status: bool = kani::any();
    let pending = engine_work_pending(failed, (writer, reader, status));
    kani::assert(
        pending == (!failed && (!writer || !reader || !status)),
        "jlreq-law-assertion:failure-or-all-completion-ends-work",
    );
    kani::cover!(failed && !pending, "jlreq-law-branch:failure-is-terminal");
    kani::cover!(
        !failed && writer && reader && status && !pending,
        "jlreq-law-branch:complete-is-terminal"
    );
    kani::cover!(
        !failed && !writer && reader && status && pending,
        "jlreq-law-branch:writer-pending"
    );
    kani::cover!(
        !failed && writer && !reader && status && pending,
        "jlreq-law-branch:reader-pending"
    );
    kani::cover!(
        !failed && writer && reader && !status && pending,
        "jlreq-law-branch:status-pending"
    );
    kani::cover!(true, "jlreq-law-reached");
}

#[kani::proof]
fn retained_and_discarded_bytes_partition_every_read() {
    let retained: usize = kani::any();
    let discarded: usize = kani::any();
    let read: usize = kani::any();
    let result = super::stderr_accounting(retained, discarded, read);
    let wide = |count: usize| u128::try_from(count).expect("usize fits u128");
    let limit = wide(crate::STDERR_RETAIN_BYTES);
    let total = wide(retained) + wide(read);
    let saved = total.min(limit);
    let lost = wide(discarded) + (total - saved);
    let fits = wide(retained) <= limit && lost <= wide(usize::MAX);
    kani::assert(
        result.is_some() == fits,
        "jlreq-law-assertion:stderr-requires-representable-counts",
    );
    if let Some((keep, overflow)) = result {
        kani::assert(
            wide(retained) + wide(keep) == saved && wide(overflow) == lost,
            "jlreq-law-assertion:stderr-exact-counts",
        );
        kani::cover!(keep == read && read > 0, "jlreq-law-branch:stderr-retained");
        kani::cover!(keep > 0 && keep < read, "jlreq-law-branch:stderr-split");
        kani::cover!(
            read > 0 && keep == 0 && overflow == usize::MAX,
            "jlreq-law-branch:stderr-at-limit"
        );
    }
    kani::cover!(
        wide(retained) > limit,
        "jlreq-law-branch:stderr-invalid-prefix"
    );
    kani::cover!(
        wide(retained) <= limit && lost > wide(usize::MAX),
        "jlreq-law-branch:stderr-count-overflow"
    );
    kani::cover!(true, "jlreq-law-reached");
}
