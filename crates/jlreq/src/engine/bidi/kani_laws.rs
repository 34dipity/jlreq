// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Native proofs of the line-view adapter's complete byte-domain checks.

use super::{
    StorageLengths, Utf8Boundaries, checked_line_range, cluster_offset, extend_reading_range,
    include_anchor, line_offset, prefer_outer_range,
};

#[kani::proof]
fn a_reading_range_retains_both_cluster_ranges() {
    let held_start: usize = kani::any();
    let held_end: usize = kani::any();
    let start: usize = kani::any();
    let end: usize = kani::any();
    let merged = extend_reading_range(&(held_start..held_end), &(start..end));
    kani::assert(
        merged.start == held_start.min(start),
        "jlreq-law-assertion:reading-start-is-the-exact-minimum",
    );
    kani::assert(
        merged.end == held_end.max(end),
        "jlreq-law-assertion:reading-end-is-the-exact-maximum",
    );
    kani::assert(
        !(held_start < held_end && start < end)
            || merged.start < merged.end
                && merged.start <= start
                && end <= merged.end
                && merged.start <= held_start
                && held_end <= merged.end,
        "jlreq-law-assertion:valid-reading-clusters-remain-covered",
    );
    kani::cover!(
        held_end == start && held_start < held_end && start < end,
        "jlreq-law-branch:adjacent-reading-clusters-join"
    );
    kani::cover!(
        start < held_start && held_end < end,
        "jlreq-law-branch:an-outer-reading-cluster-expands-both-ends"
    );
    kani::cover!(
        merged.start == 0 && merged.end == usize::MAX,
        "jlreq-law-branch:reading-range-extremes-are-reachable"
    );
    kani::cover!(true, "jlreq-law-reached");
}

#[kani::proof]
fn annotation_anchor_starts_are_the_coordinate_minima() {
    use jlreq_core::InlineOffset;
    let held_logical: i32 = kani::any();
    let held_visual: i32 = kani::any();
    let logical: i32 = kani::any();
    let visual: i32 = kani::any();
    let has_current: bool = kani::any();
    let held = has_current.then_some((
        InlineOffset::from_units(held_logical),
        InlineOffset::from_units(held_visual),
    ));
    let selected = include_anchor(
        held,
        InlineOffset::from_units(logical),
        InlineOffset::from_units(visual),
    );
    kani::assert(
        selected.0.units()
            == if has_current {
                held_logical.min(logical)
            } else {
                logical
            },
        "jlreq-law-assertion:annotation-logical-anchor-is-the-exact-minimum",
    );
    kani::assert(
        selected.1.units()
            == if has_current {
                held_visual.min(visual)
            } else {
                visual
            },
        "jlreq-law-assertion:annotation-visual-anchor-is-the-exact-minimum",
    );
    kani::assert(
        selected.0.units() <= logical && selected.1.units() <= visual,
        "jlreq-law-assertion:selected-anchor-starts-precede-each-candidate",
    );
    kani::cover!(
        !has_current,
        "jlreq-law-branch:first-annotation-anchor-is-retained"
    );
    kani::cover!(
        has_current && held_logical < logical && held_visual > visual,
        "jlreq-law-branch:logical-and-visual-minima-come-from-different-anchors"
    );
    kani::cover!(
        selected.0.units() == i32::MIN && selected.1.units() == i32::MAX,
        "jlreq-law-branch:annotation-anchor-extreme-coordinates-are-reachable"
    );
    kani::cover!(true, "jlreq-law-reached");
}

#[kani::proof]
fn line_validation_and_level_selection_are_exact() {
    let start: usize = kani::any();
    let end: usize = kani::any();
    let source: usize = kani::any();
    let classes: usize = kani::any();
    let levels: usize = kani::any();
    let start_boundary: bool = kani::any();
    let end_boundary: bool = kani::any();
    let offset: usize = kani::any();
    let cluster_end: usize = kani::any();
    let range = start..end;
    let validated = checked_line_range(
        range.clone(),
        StorageLengths {
            source,
            classes,
            levels,
        },
        Utf8Boundaries {
            start: start_boundary,
            end: end_boundary,
        },
    );
    let admitted = source == classes
        && source == levels
        && start <= end
        && end <= source
        && start_boundary
        && end_boundary;
    kani::assert(
        validated.is_some() == admitted,
        "jlreq-law-assertion:line-validation-is-exact",
    );
    if let Some(held) = validated {
        kani::assert(
            held == range,
            "jlreq-law-assertion:line-validation-preserves-the-range",
        );
    }
    let selected = line_offset(&range, offset);
    kani::assert(
        selected.is_some() == (start <= offset && offset < end),
        "jlreq-law-assertion:level-selection-rejects-outside-offsets",
    );
    if let Some(local) = selected {
        kani::assert(
            local == offset - start && local < end - start,
            "jlreq-law-assertion:selected-level-is-in-the-line",
        );
    }
    let cluster = offset..cluster_end;
    let selected_cluster = cluster_offset(&range, &cluster);
    let admitted_cluster = start <= offset && offset < cluster_end && cluster_end <= end;
    kani::assert(
        selected_cluster.is_some() == admitted_cluster,
        "jlreq-law-assertion:cluster-selection-rejects-uncovered-ranges",
    );
    if let Some(local) = selected_cluster {
        kani::assert(
            local == offset - start && local < end - start,
            "jlreq-law-assertion:selected-cluster-level-is-in-the-line",
        );
    }
    kani::cover!(admitted, "jlreq-law-branch:valid-lines-are-reachable");
    kani::cover!(
        !admitted && source != classes,
        "jlreq-law-branch:malformed-native-classes-are-rejected"
    );
    kani::cover!(
        !admitted && source != levels,
        "jlreq-law-branch:malformed-native-levels-are-rejected"
    );
    kani::cover!(
        !admitted && !start_boundary,
        "jlreq-law-branch:split-utf8-start-is-rejected"
    );
    kani::cover!(
        !admitted && !end_boundary,
        "jlreq-law-branch:split-utf8-end-is-rejected"
    );
    kani::cover!(
        admitted && start == end,
        "jlreq-law-branch:empty-lines-are-valid"
    );
    kani::cover!(
        selected.is_some() && offset == usize::MAX - 1,
        "jlreq-law-branch:largest-valid-offset-is-selected"
    );
    kani::cover!(
        selected.is_none() && offset == usize::MAX,
        "jlreq-law-branch:largest-offset-is-rejected"
    );
    kani::cover!(
        admitted_cluster,
        "jlreq-law-branch:complete-clusters-are-selected"
    );
    kani::cover!(
        !admitted_cluster && cluster_end > end,
        "jlreq-law-branch:clusters-crossing-line-ends-are-rejected"
    );
    kani::cover!(true, "jlreq-law-reached");
}

#[kani::proof]
fn geometry_owner_replacement_preserves_outer_coverage() {
    let candidate_start: usize = kani::any();
    let candidate_end: usize = kani::any();
    let held_start: usize = kani::any();
    let held_end: usize = kani::any();
    let child_start: usize = kani::any();
    let child_end: usize = kani::any();
    let has_current: bool = kani::any();
    let candidate = candidate_start..candidate_end;
    let held = held_start..held_end;
    let child = child_start..child_end;
    let current = has_current.then_some(&held);
    let accepted = prefer_outer_range(&candidate, current, &child);
    let contains_child =
        candidate_start <= child_start && child_start <= child_end && child_end <= candidate_end;
    let candidate_width = candidate_end.checked_sub(candidate_start).unwrap_or(0);
    let held_width = held_end.checked_sub(held_start).unwrap_or(0);
    kani::assert(
        accepted == (contains_child && (!has_current || candidate_width > held_width)),
        "jlreq-law-assertion:outer-owner-selection-is-exact",
    );
    kani::assert(
        !accepted || candidate_start <= candidate_end,
        "jlreq-law-assertion:an-accepted-owner-has-valid-order",
    );
    kani::assert(
        !accepted || candidate_start <= child_start && child_end <= candidate_end,
        "jlreq-law-assertion:an-accepted-owner-covers-the-child",
    );
    kani::assert(
        !has_current || candidate_width != held_width || !accepted,
        "jlreq-law-assertion:equal-width-owners-preserve-the-current-owner",
    );
    kani::cover!(
        accepted && !has_current,
        "jlreq-law-branch:first-covering-owner-is-selected"
    );
    kani::cover!(
        accepted && has_current,
        "jlreq-law-branch:a-larger-covering-owner-replaces-the-inner-owner"
    );
    kani::cover!(
        !accepted && has_current && candidate_width == held_width,
        "jlreq-law-branch:equal-width-owners-keep-the-current-owner"
    );
    kani::cover!(
        !accepted && !contains_child,
        "jlreq-law-branch:non-covering-owners-are-rejected"
    );
    kani::cover!(
        accepted && candidate_end == usize::MAX,
        "jlreq-law-branch:an-owner-can-reach-the-largest-byte-offset"
    );
    kani::cover!(true, "jlreq-law-reached");
}
