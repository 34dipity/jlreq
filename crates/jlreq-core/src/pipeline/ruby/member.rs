// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

use core::ops::Range;

use crate::axis::Inline;
use crate::axis::InlineExtent;
use crate::axis::WideExtent;
use crate::limits::ComposeError;
use crate::limits::InvariantId;

use super::RubyBaseTopology;

const MINIMUM_RETAINED_SERIAL_MEMBERS: usize = 2;

#[cfg(kani)]
mod kani_laws;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::pipeline) enum MemberRefusal {
    InvalidSource,
}

impl From<MemberRefusal> for ComposeError {
    fn from(refusal: MemberRefusal) -> Self {
        match refusal {
            MemberRefusal::InvalidSource => Self::invariant(InvariantId::ClusterSourceInvalid),
        }
    }
}

pub(super) struct MemberSource<'a> {
    pub(super) base: &'a Range<usize>,
    pub(super) line: &'a Range<usize>,
    pub(super) member: usize,
}

pub(super) struct MemberInput<'a> {
    pub(super) source: MemberSource<'a>,
    pub(super) body: InlineExtent,
    pub(super) topology: RubyBaseTopology,
    pub(super) head_suppressed: bool,
    pub(super) terminal_word_space: bool,
}

pub(super) struct RetainedMember {
    pub(super) body: InlineExtent,
    pub(super) keeps_boundary: bool,
}

pub(super) fn source_is_valid(source: &MemberSource<'_>) -> bool {
    !source.base.is_empty()
        && source.line.start <= source.base.start
        && source.base.end <= source.line.end
        && source.base.contains(&source.member)
}

pub(super) fn retain_member(input: &MemberInput<'_>) -> Result<RetainedMember, MemberRefusal> {
    if !source_is_valid(&input.source) {
        return Err(MemberRefusal::InvalidSource);
    }
    let multiple_serial = matches!(input.topology, RubyBaseTopology::Serial)
        && input
            .source
            .base
            .end
            .checked_sub(input.source.base.start)
            .is_some_and(|count| count >= MINIMUM_RETAINED_SERIAL_MEMBERS);
    let next = input
        .source
        .member
        .checked_add(1)
        .ok_or(MemberRefusal::InvalidSource)?;
    let suppressed_head =
        multiple_serial && input.source.member == input.source.line.start && input.head_suppressed;
    let suppressed_tail =
        multiple_serial && next == input.source.line.end && input.terminal_word_space;
    Ok(RetainedMember {
        body: if suppressed_head || suppressed_tail {
            InlineExtent::zero()
        } else {
            input.body
        },
        keeps_boundary: next < input.source.base.end && !suppressed_head,
    })
}

pub(super) fn append_measure(
    held: WideExtent<Inline>,
    body: InlineExtent,
    boundary: InlineExtent,
) -> WideExtent<Inline> {
    held.clamped_add(WideExtent::from_extent(body))
        .clamped_add(WideExtent::from_extent(boundary))
}
