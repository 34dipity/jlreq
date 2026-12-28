// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

use crate::axis::InlineExtent;
use crate::construct::{Construct, Ruby, RubyKind, RubyRun};
use crate::limits::{ComposeError, InvariantId};
use crate::model::{Cluster, Frame, ShapedText, Size};
use crate::paragraph::Paragraph;
use crate::style::Style;
use alloc::vec;

use super::{RubySpacingContext, ruby_spacing_slots};

const SOURCE: &str = "日本";
const FIRST_END: usize = "日".len();
const EM: i32 = 1_000;
const MEASURE: i32 = 10_000;

#[test]
fn only_the_three_operand_classes_qualify_beside_a_formula_sign() {
    for class in u8::MIN..=u8::MAX {
        assert_eq!(
            super::is_formula_operand_class(class),
            [21_u8, 24, 27].contains(&class),
            "{class}"
        );
    }
}

#[test]
fn ruby_bisection_covers_the_full_nonnegative_width() {
    for first in [0, 1, 1_i64 << 62_u32, i64::MAX] {
        let mut calls = vec::Vec::new();
        let answer = super::search_phonetic_expansion(i64::MAX, |total| {
            calls.push(total);
            (total >= first).then_some(total)
        });
        assert_eq!(answer, Some(first));
        assert!(calls.len() <= 66);
        assert!(calls.iter().all(|total| *total >= 0));
    }
}

fn shaped() -> Result<ShapedText, crate::InputError> {
    let size = Size::square(EM)?;
    ShapedText::new(
        SOURCE,
        size,
        Frame::FullEm,
        [
            Cluster::new(0..FIRST_END, size.inline()),
            Cluster::new(FIRST_END..SOURCE.len(), size.inline()),
        ],
    )
}

#[test]
fn malformed_private_clusters_are_refused_before_classification_and_composition() {
    for range in [
        0..0,
        core::ops::Range {
            start: FIRST_END,
            end: 0,
        },
        0..SOURCE.len().checked_add(1).expect("short fixture"),
        1..FIRST_END,
        0..FIRST_END.checked_sub(1).expect("multibyte fixture"),
    ] {
        let mut text = shaped().expect("valid source fixture");
        text.clusters = vec![Cluster::new(range.clone(), InlineExtent::from_units(EM))];
        let mut paragraph = Paragraph::builder(
            shaped().expect("valid source fixture"),
            InlineExtent::from_units(MEASURE),
        )
        .build()
        .expect("valid paragraph fixture");
        let slots = ruby_spacing_slots(
            &text,
            &(0..usize::MAX),
            RubySpacingContext {
                style: &Style::jlreq_2020(),
                mode: paragraph.writing_mode(),
                ordinary: super::RUBY_JIS_INTERNAL_WEIGHT,
            },
        );
        assert!(
            matches!(
                slots,
                Err(ComposeError::Invariant(InvariantId::ClusterSourceInvalid))
            ),
            "malformed range {range:?} must be a typed source refusal"
        );
        paragraph.text = text;
        assert_eq!(
            crate::compose(&paragraph, &Style::jlreq_2020()),
            Err(ComposeError::Invariant(InvariantId::ClusterSourceInvalid)),
            "malformed range {range:?} must be refused before older source classifiers"
        );
    }
}

#[test]
fn the_composer_can_be_reused_after_a_source_refusal() {
    let mut broken = Paragraph::builder(
        shaped().expect("valid source fixture"),
        InlineExtent::from_units(MEASURE),
    )
    .build()
    .expect("valid paragraph fixture");
    broken.text.clusters = vec![Cluster::new(1..FIRST_END, InlineExtent::from_units(EM))];
    let valid = Paragraph::builder(
        shaped().expect("valid source fixture"),
        InlineExtent::from_units(MEASURE),
    )
    .build()
    .expect("valid paragraph fixture");
    let mut composer = crate::Composer::new();
    assert_eq!(
        composer.compose(&broken, &Style::jlreq_2020()),
        Err(ComposeError::Invariant(InvariantId::ClusterSourceInvalid))
    );
    assert_eq!(
        composer.compose(&valid, &Style::jlreq_2020()),
        crate::compose(&valid, &Style::jlreq_2020())
    );
}

#[test]
fn a_ruby_boundary_needs_a_real_preceding_cluster() {
    let text = shaped().expect("two measured characters");
    let paragraph = Paragraph::builder(text.clone(), text.size().inline())
        .build()
        .expect("valid paragraph");
    let context = super::LineContext {
        index: 0,
        start: 0,
        end: 2,
    };
    let style = Style::default();
    for before in [2, usize::MAX.checked_sub(1).expect("one less"), usize::MAX] {
        assert_eq!(
            super::ruby_boundary_separation_after(context.with_style(&paragraph, &style), before),
            Err(ComposeError::Invariant(InvariantId::ClusterSourceInvalid)),
            "{before}"
        );
    }
}

#[test]
fn both_roles_keep_the_slots_of_each_source_in_both_modes() {
    use super::RubySpacingSlots;
    use crate::model::{ClusterRole, WritingMode};

    let size = Size::square(500).expect("positive size");
    let style = Style::jlreq_2020();
    for mode in WritingMode::ALL {
        for role in [
            None,
            Some(ClusterRole::UnitSymbol),
            Some(ClusterRole::QuantitySymbol),
        ] {
            for (source, split) in [("cm", "c".len()), ("日本", "日".len())] {
                let clusters = [0..split, split..source.len()].map(|range| {
                    let cluster = Cluster::new(range, size.inline());
                    match role {
                        Some(label) => cluster.with_role(label),
                        None => cluster,
                    }
                });
                let text = ShapedText::new(source, size, Frame::Proportional, clusters)
                    .expect("two measured characters");
                let actual = ruby_spacing_slots(
                    &text,
                    &(0..source.len()),
                    RubySpacingContext {
                        style: &style,
                        mode,
                        ordinary: 2,
                    },
                )
                .expect("two complete characters");
                match actual {
                    RubySpacingSlots::Solid => assert_eq!(source, "cm", "{mode:?} {role:?}"),
                    RubySpacingSlots::Distributable(weights) => {
                        assert_eq!(source, "日本", "{mode:?} {role:?}");
                        assert_eq!(weights, [2_i32], "{mode:?} {role:?}");
                    },
                }
            }
        }
    }
}

#[test]
fn serial_readings_require_a_nonempty_base_inside_the_line() {
    let paragraph = Paragraph::builder(
        shaped().expect("two characters"),
        InlineExtent::from_units(MEASURE),
    )
    .build()
    .expect("valid paragraph");
    let style = Style::jlreq_2020();
    let ranges = || (0..=3).flat_map(|start| (0..=3).map(move |end| start..end));
    for base in ranges() {
        for line in ranges() {
            let expected = match (base.start, base.end, line.start, line.end) {
                (0, 1, 0, 1 | 2) | (1, 2, 0 | 1, 2) => {
                    Ok(crate::axis::WideExtent::from_wide(1_000))
                },
                (0, 2, 0, 2) => Ok(crate::axis::WideExtent::from_wide(2_000)),
                _ => Err(super::MemberRefusal::InvalidSource),
            };
            assert_eq!(
                super::serial_ruby_base_width(&paragraph, &style, &base, &line),
                expected,
                "{base:?} on {line:?}"
            );
        }
    }
}

#[test]
fn a_ruby_base_cannot_end_in_the_middle_of_a_cluster() {
    let text = shaped().expect("two measured characters");
    let paragraph = Paragraph::builder(text.clone(), text.size().inline())
        .build()
        .expect("valid paragraph");
    let split = FIRST_END.checked_add(1).expect("partial character");
    let result = super::base_distribution_plan_from_extent(
        &paragraph,
        &Style::default(),
        &super::BaseDistributionInput {
            base_range: &(0..split),
            annotation: &text,
            annotation_range: &(0..SOURCE.len()),
            distribution: crate::style::GroupRubyDistribution::Jis,
            body_extent: crate::axis::WideExtent::zero(),
        },
    );
    assert!(
        matches!(
            result,
            Err(ComposeError::Invariant(InvariantId::ClusterSourceInvalid))
        ),
        "{result:?}"
    );
}

fn split_character() -> Paragraph {
    let text = shaped().expect("valid source fixture");
    let advance = text.size().inline();
    let mut paragraph = Paragraph::builder(text, advance)
        .build()
        .expect("valid paragraph");
    paragraph.text.clusters = vec![Cluster::new(1..FIRST_END, advance)];
    paragraph
}

#[test]
fn split_utf8_cannot_supply_a_word_space() {
    let paragraph = split_character();
    assert!(!super::is_western_word_space(&paragraph, 0));
}

#[test]
fn split_utf8_cannot_supply_a_listed_class() {
    let paragraph = split_character();
    assert_eq!(super::listed_class_of_cluster(&paragraph, None, 0), None);
    assert_eq!(
        super::listed_class_of_cluster(&paragraph, None, usize::MAX),
        None
    );
    assert_eq!(
        crate::compose(&paragraph, &Style::jlreq_2020()),
        Err(ComposeError::Invariant(InvariantId::ClusterSourceInvalid))
    );
}

#[test]
fn malformed_private_annotation_clusters_are_refused_at_the_compose_boundary() {
    let mut reading = shaped().expect("valid reading fixture");
    reading.clusters = vec![
        Cluster::new(1..FIRST_END, InlineExtent::from_units(EM)),
        Cluster::new(FIRST_END..SOURCE.len(), InlineExtent::from_units(EM)),
    ];
    let ruby = Ruby::new(
        RubyKind::Group,
        0..SOURCE.len(),
        reading,
        [RubyRun::new(0..SOURCE.len(), 0..SOURCE.len())],
    )
    .expect("the declared run boundaries remain valid");
    let paragraph = Paragraph::builder(
        shaped().expect("valid source fixture"),
        InlineExtent::from_units(MEASURE),
    )
    .constructs([Construct::ruby(ruby)])
    .build()
    .expect("the base and run boundaries remain valid");
    assert_eq!(
        crate::compose(&paragraph, &Style::jlreq_2020()),
        Err(ComposeError::Invariant(InvariantId::ClusterSourceInvalid))
    );
}

#[test]
fn the_cluster_limit_is_refused_before_malformed_source_is_scanned() {
    let mut paragraph = Paragraph::builder(
        shaped().expect("valid source fixture"),
        InlineExtent::from_units(MEASURE),
    )
    .build()
    .expect("valid paragraph fixture");
    paragraph.text.clusters = vec![
        Cluster::new(0..0, InlineExtent::from_units(EM)),
        Cluster::new(FIRST_END..SOURCE.len(), InlineExtent::from_units(EM)),
    ];
    let observed = paragraph.text.clusters().len();
    let limit = observed.checked_sub(1).expect("two-cluster fixture");
    let mut composer =
        crate::Composer::with_limits(crate::CompositionLimits::default().with_max_clusters(limit));
    assert_eq!(
        composer.compose(&paragraph, &Style::jlreq_2020()),
        Err(ComposeError::ResourceLimit {
            resource: crate::CompositionResource::Clusters,
            limit,
            observed,
        }),
        "cluster-limit priority must prevent source validation of an over-limit paragraph"
    );
}

#[test]
fn an_empty_paragraph_still_succeeds_with_zero_static_limits() {
    let empty = ShapedText::new(
        "",
        Size::square(EM).expect("positive fixture size"),
        Frame::FullEm,
        [],
    )
    .expect("empty shaped source fixture");
    let paragraph = Paragraph::builder(empty, InlineExtent::from_units(MEASURE))
        .build()
        .expect("empty paragraph fixture");
    let limits = crate::CompositionLimits::default()
        .with_max_clusters(0)
        .with_max_break_candidates(0)
        .with_max_constructs(0)
        .with_max_tab_stops(0);
    assert_eq!(
        crate::Composer::with_limits(limits).compose(&paragraph, &Style::jlreq_2020()),
        Ok(crate::Layout::empty()),
        "the existing empty paragraph path must precede static resource refusal"
    );
}
