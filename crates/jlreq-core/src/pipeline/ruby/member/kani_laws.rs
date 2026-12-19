// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

use core::ops::Range;

use crate::axis::InlineExtent;
use crate::axis::WideExtent;
use crate::limits::ComposeError;
use crate::limits::InvariantId;

use super::super::RubyBaseTopology;
use super::MemberInput;
use super::MemberRefusal;
use super::MemberSource;
use super::RetainedMember;
use super::{append_measure, retain_member};

const MULTIPLE_MEMBERS: usize = 2;

struct RetentionSample {
    base: Range<usize>,
    line: Range<usize>,
    member: usize,
    body_units: i32,
    serial: bool,
    head: bool,
    word_space: bool,
}

fn retention_sample() -> RetentionSample {
    RetentionSample {
        base: kani::any::<usize>()..kani::any::<usize>(),
        line: kani::any::<usize>()..kani::any::<usize>(),
        member: kani::any::<usize>(),
        body_units: kani::any::<i32>(),
        serial: kani::any::<bool>(),
        head: kani::any::<bool>(),
        word_space: kani::any::<bool>(),
    }
}

fn actual_retention(sample: &RetentionSample) -> Result<RetainedMember, MemberRefusal> {
    retain_member(&MemberInput {
        source: MemberSource {
            base: &sample.base,
            line: &sample.line,
            member: sample.member,
        },
        body: InlineExtent::from_units(sample.body_units),
        topology: if sample.serial {
            RubyBaseTopology::Serial
        } else {
            RubyBaseTopology::FixedParallel
        },
        head_suppressed: sample.head,
        terminal_word_space: sample.word_space,
    })
}

fn expected_retention(sample: &RetentionSample) -> Option<(i32, bool)> {
    if sample.base.start >= sample.base.end
        || sample.line.start > sample.base.start
        || sample.base.end > sample.line.end
        || sample.member < sample.base.start
        || sample.member >= sample.base.end
    {
        return None;
    }
    let count = sample.base.end.checked_sub(sample.base.start)?;
    let next = sample.member.checked_add(1)?;
    let multiple_serial = sample.serial && count >= MULTIPLE_MEMBERS;
    let head = multiple_serial && sample.member == sample.line.start && sample.head;
    let tail = multiple_serial && next == sample.line.end && sample.word_space;
    Some((
        if head || tail { 0 } else { sample.body_units },
        next < sample.base.end && !head,
    ))
}

fn retention_matches(
    actual: &Result<RetainedMember, MemberRefusal>,
    expected: Option<(i32, bool)>,
) -> bool {
    match (actual, expected) {
        (Ok(retained), Some((body_units, keeps_boundary))) => {
            retained.body.units() == body_units && retained.keeps_boundary == keeps_boundary
        },
        (Err(refusal), None) => {
            *refusal == MemberRefusal::InvalidSource
                && ComposeError::from(*refusal)
                    == ComposeError::invariant(InvariantId::ClusterSourceInvalid)
        },
        (Ok(_), None) | (Err(_), Some(_)) => false,
    }
}

#[kani::proof]
fn retained_serial_members_keep_exact_source_policy_and_refusal() {
    let sample = retention_sample();
    let actual = actual_retention(&sample);
    let expected = expected_retention(&sample);
    let admitted = expected.is_some();
    let multiple = sample
        .base
        .end
        .checked_sub(sample.base.start)
        .is_some_and(|count| count >= MULTIPLE_MEMBERS);
    let last = sample.member.checked_add(1) == Some(sample.line.end);
    kani::assert(
        actual.is_ok() == admitted,
        "jlreq-law-assertion:ruby-member-validates-source-and-line",
    );
    kani::assert(
        retention_matches(&actual, expected),
        "jlreq-law-assertion:ruby-member-retains-exact-body-boundary-and-refusal",
    );
    kani::cover!(
        admitted && sample.serial && multiple && sample.member == sample.line.start && sample.head,
        "jlreq-law-branch:multi-serial-head-suppressed"
    );
    kani::cover!(
        admitted && sample.serial && multiple && last && sample.word_space,
        "jlreq-law-branch:multi-serial-terminal-word-space-suppressed"
    );
    kani::cover!(
        admitted && !multiple && sample.head && sample.word_space,
        "jlreq-law-branch:singleton-immutable-body-preserved"
    );
    kani::cover!(
        admitted && !sample.serial && multiple && sample.head && sample.word_space,
        "jlreq-law-branch:fixed-parallel-immutable-body-preserved"
    );
    kani::cover!(
        admitted && sample.body_units < 0 && expected.is_some_and(|(body, _)| body < 0),
        "jlreq-law-branch:negative-body-retained-without-new-clamp"
    );
    kani::cover!(
        admitted && sample.member > sample.line.start && !last && sample.word_space,
        "jlreq-law-branch:interior-word-space-retained"
    );
    kani::cover!(
        expected.is_some_and(|(_, boundary)| boundary),
        "jlreq-law-branch:internal-boundary-retained"
    );
    kani::cover!(
        admitted && sample.line.end == usize::MAX,
        "jlreq-law-branch:maximum-source-end"
    );
    kani::cover!(!admitted, "jlreq-law-branch:invalid-metadata-refused");
    kani::cover!(true, "jlreq-law-reached");
}

#[kani::proof]
fn retained_serial_measure_preserves_body_then_boundary_wide_clamps() {
    let held_units = kani::any::<i64>();
    let body_units = kani::any::<i32>();
    let boundary_units = kani::any::<i32>();
    let actual = append_measure(
        WideExtent::from_wide(held_units),
        InlineExtent::from_units(body_units),
        InlineExtent::from_units(boundary_units),
    );
    let lower = i128::from(i64::MIN);
    let upper = i128::from(i64::MAX);
    let body_end = (i128::from(held_units) + i128::from(body_units)).clamp(lower, upper);
    let expected = (body_end + i128::from(boundary_units)).clamp(lower, upper);
    kani::assert(
        i128::from(actual.units()) == expected,
        "jlreq-law-assertion:ruby-measure-keeps-both-ordered-wide-clamps",
    );
    kani::cover!(
        held_units == i64::MAX && body_units > 0 && boundary_units < 0,
        "jlreq-law-branch:positive-body-clamp-before-negative-boundary"
    );
    kani::cover!(
        held_units == i64::MIN && body_units < 0 && boundary_units > 0,
        "jlreq-law-branch:negative-body-clamp-before-positive-boundary"
    );
    kani::cover!(body_units < 0, "jlreq-law-branch:negative-native-body");
    kani::cover!(
        boundary_units < 0,
        "jlreq-law-branch:negative-native-boundary"
    );
    kani::cover!(
        body_units == 0 && boundary_units == 0,
        "jlreq-law-branch:zero-measure-increment"
    );
    kani::cover!(true, "jlreq-law-reached");
}
