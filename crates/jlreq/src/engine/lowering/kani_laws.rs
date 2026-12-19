// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

use super::{document_bytes, paragraph_bytes};

#[kani::proof]
fn paragraph_offsets_round_trip_each_representable_endpoint() {
    let offset = kani::any::<usize>();
    let start = kani::any::<usize>();
    let end = kani::any::<usize>();
    let range = start..end;
    let global = document_bytes(&range, offset);
    let limit = usize::MAX - offset;
    kani::assert(
        global.is_ok() == (start <= limit && end <= limit),
        "jlreq-law-assertion:both-ends-fit",
    );
    match global {
        Ok(bytes) => kani::assert(
            paragraph_bytes(&bytes, offset).is_ok_and(|back| back == range),
            "jlreq-law-assertion:recover-source-bytes",
        ),
        Err(error) => kani::assert(
            error.range() == Some(range.clone()),
            "jlreq-law-assertion:preserve-overflow-location",
        ),
    }
    let local = paragraph_bytes(&range, offset);
    kani::assert(
        local.is_ok() == (start >= offset && end >= offset),
        "jlreq-law-assertion:both-ends-after-origin",
    );
    match local {
        Ok(bytes) => kani::assert(
            document_bytes(&bytes, offset).is_ok_and(|back| back == range),
            "jlreq-law-assertion:recover-document-bytes",
        ),
        Err(error) => kani::assert(
            error.range() == Some(range),
            "jlreq-law-assertion:preserve-underflow-location",
        ),
    }
    kani::cover!(
        offset > 0 && start < end && end == limit,
        "jlreq-law-branch:last-byte"
    );
    kani::cover!(
        start < end && start <= limit && end > limit,
        "jlreq-law-branch:end-past-limit"
    );
    kani::cover!(
        start < offset && offset < end,
        "jlreq-law-branch:straddles-origin"
    );
    kani::cover!(
        start == offset && start < end,
        "jlreq-law-branch:starts-on-origin"
    );
    kani::cover!(true, "jlreq-law-reached");
}
