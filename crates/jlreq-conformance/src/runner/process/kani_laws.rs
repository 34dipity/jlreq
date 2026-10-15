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
