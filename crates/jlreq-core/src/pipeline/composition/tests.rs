// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

use super::{Composer, NOTHING, Node, UNREACHED};

fn origin() -> Node {
    Node {
        cost: NOTHING,
        edge: NOTHING,
        previous: 0,
        line_count: 0,
    }
}

#[test]
fn backtracking_never_fabricates_a_line_for_an_unreached_endpoint() {
    let mut work = Composer::new();
    work.nodes.extend([
        origin(),
        Node {
            cost: UNREACHED,
            ..origin()
        },
    ]);
    assert_eq!(
        work.backtrack(),
        Err(crate::ComposeError::Invariant(
            crate::InvariantId::SearchOriginMissing
        ))
    );
    assert!(work.chosen.is_empty());
}

#[test]
fn backtracking_rejects_a_predecessor_outside_the_search_graph() {
    let mut work = Composer::new();
    work.nodes.extend([
        origin(),
        Node {
            previous: usize::MAX,
            line_count: 1,
            ..origin()
        },
    ]);
    assert_eq!(
        work.backtrack(),
        Err(crate::ComposeError::Invariant(
            crate::InvariantId::SearchOriginMissing
        ))
    );
    assert!(work.chosen.is_empty());
}

#[test]
fn backtracking_discards_a_suffix_if_the_previous_edge_forms_a_cycle() {
    let mut work = Composer::new();
    work.nodes.extend([
        origin(),
        Node {
            previous: 1,
            ..origin()
        },
        Node {
            previous: 1,
            ..origin()
        },
    ]);
    assert_eq!(
        work.backtrack(),
        Err(crate::ComposeError::Invariant(
            crate::InvariantId::SearchOriginMissing
        ))
    );
    assert!(work.chosen.is_empty());
}

#[test]
fn backtracking_rejects_a_forward_edge_even_when_the_path_reaches_the_origin() {
    let mut work = Composer::new();
    work.nodes.extend([0, 2, 0, 1].map(|previous| Node {
        previous,
        ..origin()
    }));
    assert_eq!(
        work.backtrack(),
        Err(crate::ComposeError::Invariant(
            crate::InvariantId::SearchOriginMissing
        ))
    );
    assert!(work.chosen.is_empty());
}

#[test]
fn backtracking_can_visit_every_candidate_including_the_origin() {
    let mut work = Composer::new();
    work.nodes.extend([0, 0, 1, 2].map(|previous| Node {
        previous,
        ..origin()
    }));
    work.backtrack().expect("strictly descending path");
    assert_eq!(work.chosen, [0, 1, 2, 3]);
}

fn one_cell() -> crate::Paragraph {
    let advance = crate::InlineExtent::from_units(1000);
    let text = crate::ShapedText {
        source: "A".into(),
        size: crate::Size::square(1000).expect("positive cell"),
        frame: crate::Frame::Proportional,
        clusters: alloc::vec![crate::Cluster::new(0..1, advance)],
    };
    crate::Paragraph::builder(text, advance)
        .build()
        .expect("one complete cluster")
}

#[test]
fn incomplete_candidates_need_the_endpoint_ordinal() {
    reject_missing_index(true);
}

#[test]
fn incomplete_candidates_need_the_endpoint_legality() {
    reject_missing_index(false);
}

fn reject_missing_index(missing_position: bool) {
    let paragraph = one_cell();
    let style = crate::Style::default();
    let mut work = Composer::new();
    work.prepare_candidates(&paragraph);
    work.prepare_indexes(&paragraph, &style);
    if missing_position {
        work.prepared.candidate_ordinals.truncate(1);
    } else {
        work.prepared.legal_candidates.truncate(1);
    }
    let result = work.search(
        super::ParagraphInput {
            paragraph: &paragraph,
            style: &style,
        },
        &mut crate::trace::Trace::off(),
        crate::Widow::Allow,
    );
    assert_eq!(
        result,
        Err(crate::ComposeError::Invariant(
            crate::InvariantId::SearchOriginMissing
        ))
    );
    assert!(work.chosen.is_empty());
}

#[test]
fn incomplete_candidates_cannot_place_a_missing_break() {
    let paragraph = one_cell();
    let mut work = Composer::new();
    let style = crate::Style::default();
    work.prepare_candidates(&paragraph);
    work.prepare_indexes(&paragraph, &style);
    work.chosen.extend([0, usize::MAX]);
    let answer = work.place(&paragraph, &style, &mut crate::trace::Trace::off());
    assert!(matches!(
        answer,
        Err(crate::ComposeError::Invariant(
            crate::InvariantId::SearchOriginMissing
        ))
    ));
}

#[test]
fn rendered_lines_reject_stale_cluster_endpoints() {
    let paragraph = one_cell();
    let style = crate::Style::default();
    let mut work = Composer::new();
    work.prepare_candidates(&paragraph);
    work.prepare_indexes(&paragraph, &style);
    let mut trace = crate::trace::Trace::off();
    let mut preparation = super::LinePreparation {
        paragraph: &paragraph,
        style: &style,
        context: super::LineContext {
            start: 0,
            end: 1,
            index: 0,
        },
        is_last: true,
    };
    let body = work
        .prepare_line_body(&preparation, &mut trace)
        .expect("one rendered cell");
    preparation.context.end = usize::MAX;
    let answer = work.finish_placed_line(
        &preparation,
        super::PositionedLine {
            body,
            block_origin: super::WideOffset::zero(),
        },
        &mut trace,
    );
    assert!(matches!(
        answer,
        Err(crate::ComposeError::Invariant(
            crate::InvariantId::ClusterSourceInvalid
        ))
    ));
}
