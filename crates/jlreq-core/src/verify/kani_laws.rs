// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

use super::{ClusterBoundaries, attachment_base_is_covered};

#[kani::proof]
fn attachment_base_validation_rejects_each_uncovered_or_split_range() {
    let start: usize = kani::any();
    let end: usize = kani::any();
    let line_start: usize = kani::any();
    let line_end: usize = kani::any();
    let construct_start: usize = kani::any();
    let construct_end: usize = kani::any();
    let start_boundary: bool = kani::any();
    let end_boundary: bool = kani::any();
    let base = start..end;
    let line = line_start..line_end;
    let construct = construct_start..construct_end;
    let admitted = attachment_base_is_covered(
        &base,
        &line,
        &construct,
        ClusterBoundaries {
            start: start_boundary,
            end: end_boundary,
        },
    );
    let specified = start < end
        && line_start <= start
        && end <= line_end
        && construct_start <= start
        && end <= construct_end
        && start_boundary
        && end_boundary;
    kani::assert(
        admitted == specified,
        "jlreq-law-assertion:attachment-base-validation-is-exact",
    );
    kani::assert(
        !admitted || line_start <= start && end <= line_end,
        "jlreq-law-assertion:an-admitted-attachment-base-stays-on-its-line",
    );
    kani::assert(
        !admitted || construct_start <= start && end <= construct_end,
        "jlreq-law-assertion:an-admitted-attachment-base-stays-in-its-construct",
    );
    kani::cover!(
        admitted,
        "jlreq-law-branch:a-covered-attachment-base-is-admitted"
    );
    kani::cover!(
        !admitted && start == end,
        "jlreq-law-branch:an-empty-attachment-base-is-rejected"
    );
    kani::cover!(
        !admitted && start < line_start,
        "jlreq-law-branch:an-attachment-base-before-its-line-is-rejected"
    );
    kani::cover!(
        !admitted && end > construct_end,
        "jlreq-law-branch:an-attachment-base-after-its-construct-is-rejected"
    );
    kani::cover!(
        !admitted && !start_boundary,
        "jlreq-law-branch:a-split-start-is-rejected"
    );
    kani::cover!(
        !admitted && !end_boundary,
        "jlreq-law-branch:a-split-end-is-rejected"
    );
    kani::cover!(
        admitted && end == usize::MAX,
        "jlreq-law-branch:largest-attachment-base-end-is-reachable"
    );
    kani::cover!(true, "jlreq-law-reached");
}
