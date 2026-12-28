// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

use super::{Composer, NOTHING, Node, UNREACHED};

#[test]
fn classification_links_a_construct_only_to_a_changed_listed_class() {
    use crate::axis::InlineExtent;
    use crate::construct::Construct;
    use crate::model::{Cluster, Frame, ShapedText, Size};
    use crate::paragraph::Paragraph;
    use crate::style::AmbiguousContext::{HighestClass, LowestClass};
    use crate::style::Style;
    use crate::trace::Fact;
    for (frame, choice, formula, class, listed, construct) in [
        (Frame::Proportional, HighestClass, false, 27_u8, None, None),
        (Frame::FullEm, LowestClass, true, 17_u8, None, None),
        (
            Frame::Proportional,
            HighestClass,
            true,
            17_u8,
            Some(27_u8),
            Some(0_usize),
        ),
    ] {
        let cell = Cluster::new(0..1, InlineExtent::from_units(500));
        let text = ShapedText::new("=", Size::square(1_000).expect("one em"), frame, [cell])
            .expect("one sign");
        let paragraph = Paragraph::builder(text, InlineExtent::from_units(2_000))
            .constructs(formula.then(|| Construct::formula(0..1)))
            .build()
            .expect("one sign with an optional formula");
        let style = Style::builder()
            .ambiguous_context(choice)
            .build()
            .expect("a style");
        assert_eq!(
            super::cluster_classification(&paragraph, &style, 0),
            Fact::ClusterClassified {
                ordinal: 0,
                class,
                listed,
                construct,
            }
        );
    }
}

fn origin() -> Node {
    Node {
        cost: NOTHING,
        edge: NOTHING,
        previous: 0,
        line_count: 0,
    }
}

fn assert_invalid_path(nodes: impl IntoIterator<Item = Node>) {
    let mut work = Composer::new();
    work.nodes.extend(nodes);
    assert_eq!(
        work.backtrack(),
        Err(crate::ComposeError::Invariant(
            crate::InvariantId::SearchOriginMissing
        ))
    );
    assert_eq!(work.chosen, []);
}

fn predecessor(previous: usize) -> Node {
    Node {
        previous,
        ..origin()
    }
}

#[test]
fn backtracking_never_fabricates_a_line_for_an_unreached_endpoint() {
    assert_invalid_path([
        origin(),
        Node {
            cost: UNREACHED,
            ..origin()
        },
    ]);
}

#[test]
fn backtracking_rejects_a_predecessor_outside_the_search_graph() {
    assert_invalid_path([
        origin(),
        Node {
            line_count: 1,
            ..predecessor(usize::MAX)
        },
    ]);
}

#[test]
fn backtracking_discards_a_suffix_if_the_previous_edge_forms_a_cycle() {
    assert_invalid_path([0, 1, 1].map(predecessor));
}

#[test]
fn backtracking_rejects_a_forward_edge_even_when_the_path_reaches_the_origin() {
    assert_invalid_path([0, 2, 0, 1].map(predecessor));
}

#[test]
fn backtracking_can_visit_every_candidate_including_the_origin() {
    let mut work = Composer::new();
    work.nodes.extend([0, 0, 1, 2].map(predecessor));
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
    assert_eq!(work.chosen, []);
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
