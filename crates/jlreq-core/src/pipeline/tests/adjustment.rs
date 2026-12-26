// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Inter-character spacing and line adjustment: the class lookup, boundary spaces, and the reduction and expansion ladders.

use alloc::{format, string::String, vec, vec::Vec};

use crate::construct::{Construct, RubyKind, RubyRun};
use crate::model::{Cluster, ClusterRole, Frame, ShapedText, Size, WritingMode};
use crate::paragraph::Paragraph;
use crate::pipeline::adjustment::{
    ReductionBoundary, append_special_reduction_sites, boundary_expansion_site,
    distribute_adjustment, distribute_reduction, expansion_ceiling, expansion_complex_at,
    jidori_plan, line_end_space_after, prepare_line_adjustments, push_reduction_site,
    quarter_rounded_up, reduction_sites,
};
use crate::pipeline::composition::{ComplexIdentity, ComplexKind, ExpansionSite, ReductionSite};
use crate::pipeline::ruby::{
    boundary_space_after_with_style, class_of_cluster, class_of_cluster_with_style,
    contextual_punctuation_is_solid, formula_endpoint_needs_quarter, formula_outer_boundary_space,
    half_rounded_up, is_inseparable_character, is_japanese_formula_neighbor,
    is_sentence_final_one_em, is_western_word_space, ordinary_boundary_space_after_with_style,
    table_one_cell_is_blank,
};
use crate::spec::ClassPair;
use crate::style::{AmbiguousContext, GroupedNumeralQualification, Remainder, Style};

use super::{mapped_text, ruby, styled_line, text};

#[derive(Debug)]
enum AdjustmentFixtureError {
    Input(crate::InputError),
    Compose(crate::ComposeError),
    Style(crate::style::StyleError),
    Body {
        actual: Option<crate::InlineExtent>,
        expected: Option<crate::InlineExtent>,
    },
    Difference {
        actual: String,
        expected: String,
    },
}

impl core::fmt::Display for AdjustmentFixtureError {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Style(error) => error.fmt(formatter),
            Self::Input(error) => error.fmt(formatter),
            Self::Compose(error) => error.fmt(formatter),
            Self::Body { actual, expected } => {
                write!(formatter, "source body {actual:?}, expected {expected:?}")
            },
            Self::Difference { actual, expected } => {
                write!(formatter, "actual {actual}, expected {expected}")
            },
        }
    }
}

impl From<crate::InputError> for AdjustmentFixtureError {
    fn from(error: crate::InputError) -> Self {
        Self::Input(error)
    }
}

impl From<crate::style::StyleError> for AdjustmentFixtureError {
    fn from(error: crate::style::StyleError) -> Self {
        Self::Style(error)
    }
}

impl From<crate::ComposeError> for AdjustmentFixtureError {
    fn from(error: crate::ComposeError) -> Self {
        Self::Compose(error)
    }
}

fn matching<T: core::fmt::Debug + PartialEq + ?Sized>(
    actual: &T,
    expected: &T,
) -> Result<(), AdjustmentFixtureError> {
    if actual == expected {
        Ok(())
    } else {
        Err(AdjustmentFixtureError::Difference {
            actual: format!("{actual:?}"),
            expected: format!("{expected:?}"),
        })
    }
}

/// The space after a cluster under the default style.
fn space_after(paragraph: &Paragraph, ordinal: usize) -> i32 {
    boundary_space_after_with_style(paragraph, &Style::default(), ordinal)
}

#[test]
fn source_member_body_distinguishes_line_and_structural_tabs() -> Result<(), AdjustmentFixtureError>
{
    use crate::axis::{BlockExtent, InlineExtent};
    use crate::model::ShapedText;
    use crate::paragraph::Break;
    use crate::pipeline::adjustment::source_member_body_advance;

    for mode in WritingMode::ALL {
        for (constructs, breaks, expected) in [
            (Vec::new(), Vec::new(), InlineExtent::zero()),
            (
                vec![Construct::formula(0..2)],
                Vec::new(),
                InlineExtent::zero(),
            ),
            (
                vec![Construct::warichu(0..2)],
                Vec::new(),
                InlineExtent::from_units(400),
            ),
            (
                vec![Construct::furiwake(0..2, 2, BlockExtent::zero())],
                vec![Break::allowed(1)],
                InlineExtent::from_units(400),
            ),
            (
                vec![Construct::tate_chu_yoko(0..2)],
                Vec::new(),
                if mode == WritingMode::VerticalRl {
                    InlineExtent::from_units(700)
                } else {
                    InlineExtent::zero()
                },
            ),
        ] {
            let shaped = ShapedText::new(
                "\t+",
                Size::new(
                    InlineExtent::from_units(1_000),
                    BlockExtent::from_units(700),
                )?,
                Frame::Proportional,
                [
                    Cluster::new(0..1, InlineExtent::from_units(400)),
                    Cluster::new(1..2, InlineExtent::from_units(400)),
                ],
            )?;
            let paragraph = Paragraph::builder(shaped, InlineExtent::from_units(10_000))
                .constructs(constructs)
                .breaks(breaks)
                .writing_mode(mode)
                .tab_stops([crate::TabStop::new(
                    InlineExtent::from_units(2_000),
                    crate::TabAlignment::Start,
                )?])
                .build()?;
            for (ordinal, wanted) in [(0, Some(expected)), (usize::MAX, None)] {
                let actual = source_member_body_advance(&paragraph, ordinal);
                if actual != wanted {
                    return Err(AdjustmentFixtureError::Body {
                        actual,
                        expected: wanted,
                    });
                }
            }
        }
    }
    Ok(())
}

#[test]
fn source_member_body_uses_actual_axes_without_group_charges() {
    use crate::axis::{BlockExtent, InlineExtent};
    use crate::model::ShapedText;
    use crate::pipeline::adjustment::source_member_body_advance;

    let shaped = ShapedText::new(
        "++",
        Size::new(
            InlineExtent::from_units(1_000),
            BlockExtent::from_units(700),
        )
        .expect("positive member axes"),
        Frame::Proportional,
        [
            Cluster::new(0..1, InlineExtent::from_units(400)),
            Cluster::new(1..2, InlineExtent::from_units(400)),
        ],
    )
    .expect("valid source members");
    let cases = [
        (Vec::new(), WritingMode::VerticalRl, 400_i32),
        (
            vec![Construct::formula(0..2)],
            WritingMode::VerticalRl,
            1_000_i32,
        ),
        (
            vec![Construct::tate_chu_yoko(0..2)],
            WritingMode::VerticalRl,
            700_i32,
        ),
        (
            vec![Construct::tate_chu_yoko(0..2)],
            WritingMode::HorizontalTb,
            400_i32,
        ),
    ];
    for (constructs, mode, expected) in cases {
        let paragraph = Paragraph::builder(shaped.clone(), InlineExtent::from_units(10_000))
            .constructs(constructs)
            .writing_mode(mode)
            .build()
            .expect("valid member structure");
        for ordinal in 0..shaped.clusters().len() {
            assert_eq!(
                source_member_body_advance(&paragraph, ordinal),
                Some(InlineExtent::from_units(expected))
            );
        }
    }
}

#[test]
fn reduction_site_special_cases_are_a_closed_table() {
    use crate::style::ReductionTable;

    let cases = [
        (5, 5, ReductionTable::Table3, vec![(0, 4), (1, 4)]),
        (5, 5, ReductionTable::Table4, vec![(0, 2), (1, 2)]),
        (5, 5, ReductionTable::Table5, vec![]),
        (6, 5, ReductionTable::Table3, vec![(1, 4)]),
        (6, 5, ReductionTable::Table4, vec![(1, 2)]),
        (6, 5, ReductionTable::Table5, vec![]),
        (7, 5, ReductionTable::Table3, vec![(0, 5), (1, 4)]),
        (7, 5, ReductionTable::Table4, vec![(1, 2)]),
        (7, 5, ReductionTable::Table5, vec![(0, 3)]),
    ];
    for (before, after, table, expected) in cases {
        let mut sites = Vec::new();
        assert!(append_special_reduction_sites(
            table,
            ReductionBoundary {
                classes: ClassPair::new(before, after),
                components: [300_i32, 200_i32],
                weights: [400_i32, 800_i32],
            },
            9,
            &mut sites
        ));
        assert_eq!(
            sites
                .iter()
                .map(|site| {
                    let component = usize::from(site.weight == 800_i32);
                    (component, site.stage)
                })
                .collect::<Vec<_>>(),
            expected,
            "{before}/{after} {table:?}"
        );
        assert!(sites.iter().all(|site| site.boundary == 9));
    }
    let mut sites = Vec::new();
    assert!(!append_special_reduction_sites(
        ReductionTable::Table3,
        ReductionBoundary {
            classes: ClassPair::new(19, 19),
            components: [300_i32, 200_i32],
            weights: [400_i32, 800_i32],
        },
        9,
        &mut sites
    ));
    assert_eq!(sites, []);
}

#[test]
fn reduction_rounding_and_site_guards_preserve_exact_units() {
    assert_eq!(quarter_rounded_up(0), 0_i32);
    assert_eq!(quarter_rounded_up(1), 1_i32);
    assert_eq!(quarter_rounded_up(4), 1_i32);
    assert_eq!(quarter_rounded_up(5), 2_i32);

    let mut sites = Vec::new();
    let site = ReductionSite {
        boundary: 2,
        weight: 10,
        capacity: 1,
        stage: 1,
        discrete: true,
    };
    push_reduction_site(
        &mut sites,
        ReductionSite {
            capacity: 0,
            discrete: false,
            ..site
        },
    );
    push_reduction_site(
        &mut sites,
        ReductionSite {
            stage: 0,
            discrete: false,
            ..site
        },
    );
    assert_eq!(sites, []);
    push_reduction_site(&mut sites, site);
    assert_eq!(
        sites,
        [ReductionSite {
            boundary: 2,
            weight: 10,
            capacity: 1,
            stage: 1,
            discrete: true,
        }]
    );

    let mut adjustments = [7_i32, 11_i32];
    distribute_reduction(0, &sites, Remainder::Leading, &mut adjustments);
    assert_eq!(adjustments, [7_i32, 11_i32]);
    distribute_adjustment(0, &[(0, 1_i32, None)], Remainder::Leading, &mut adjustments);
    assert_eq!(adjustments, [7_i32, 11_i32]);
}

#[test]
fn line_adjustment_stages_do_not_promote_bounded_stage_one_sites()
-> Result<(), AdjustmentFixtureError> {
    let paragraph = Paragraph::builder(
        mapped_text("A 〉", Frame::Proportional, |ordinal, cluster| {
            if ordinal == 1 {
                Cluster::new(cluster.range(), crate::axis::InlineExtent::from_units(200))
            } else {
                cluster
            }
        })?,
        crate::axis::InlineExtent::from_units(4_000),
    )
    .constructs([Construct::formula(0..2)])
    .build()?;
    matching(
        &boundary_expansion_site(&paragraph, &Style::default(), 1),
        &ExpansionSite::Site {
            weight: 1_000_i32,
            bounded: Some((300_i32, 1)),
            residual: false,
        },
    )?;

    let mut adjustments = vec![99_i32];
    prepare_line_adjustments(
        styled_line(&paragraph, &Style::default(), &(0..3)),
        1_000,
        &mut adjustments,
    )?;
    matching(adjustments.as_slice(), &[0_i32, 300_i32, 0_i32])?;

    prepare_line_adjustments(
        styled_line(&paragraph, &Style::default(), &(0..3)),
        0,
        &mut adjustments,
    )?;
    matching(adjustments.as_slice(), &[0_i32, 0_i32, 0_i32])?;

    let reducible = Paragraph::builder(
        mapped_text("A B", Frame::Proportional, |_, cluster| cluster)?,
        crate::axis::InlineExtent::from_units(3_000),
    )
    .build()?;
    let mut three = vec![99_i32, 99_i32, 99_i32];
    prepare_line_adjustments(
        styled_line(&reducible, &Style::default(), &(0..3)),
        -100,
        &mut three,
    )?;
    matching(three.as_slice(), &[0_i32, -100_i32, 0_i32])?;

    let head_space = Paragraph::builder(
        mapped_text(" A", Frame::Proportional, |_, cluster| cluster)?,
        crate::axis::InlineExtent::from_units(3_000),
    )
    .build()?;
    prepare_line_adjustments(
        styled_line(&head_space, &Style::default(), &(0..2)),
        -100,
        &mut adjustments,
    )?;
    matching(adjustments.as_slice(), &[0_i32, 0_i32])?;
    Ok(())
}

#[test]
fn tab_is_not_a_character_adjacency_for_spacing_or_adjustment() -> Result<(), AdjustmentFixtureError>
{
    use crate::paragraph::{TabAlignment, TabStop};

    let tabbed = Paragraph::builder(
        mapped_text("、\t「", Frame::FullEm, |ordinal, cluster| {
            if ordinal == 1 {
                cluster.with_frame(Frame::Proportional)
            } else {
                cluster
            }
        })?,
        crate::axis::InlineExtent::from_units(4_000),
    )
    .tab_stops([TabStop::new(
        crate::axis::InlineExtent::from_units(2_000),
        TabAlignment::Start,
    )?])
    .build()?;
    matching(&space_after(&tabbed, 0), &0_i32)?;
    matching(&space_after(&tabbed, 1), &0_i32)?;
    matching(
        &reduction_sites(&tabbed, &Style::default(), 0, 3)
            .iter()
            .all(|site| !matches!(site.boundary, 0 | 1)),
        &true,
    )?;
    let mut adjustments = Vec::new();
    prepare_line_adjustments(
        styled_line(&tabbed, &Style::default(), &(0..3)),
        1_000,
        &mut adjustments,
    )?;
    matching(adjustments.as_slice(), &[0_i32, 0_i32, 0_i32])?;
    Ok(())
}

#[test]
fn reductions_reject_empty_lines_and_distribute_exactly() {
    let closing = Paragraph::builder(
        text("〉").expect("fixture text has complete source clusters"),
        crate::axis::InlineExtent::from_units(2_000),
    )
    .build()
    .expect("valid closing bracket");
    assert_eq!(reduction_sites(&closing, &Style::default(), 1, 1), []);

    let sites = [
        ReductionSite {
            boundary: 0,
            weight: 1,
            capacity: 1,
            stage: 1,
            discrete: false,
        },
        ReductionSite {
            boundary: 1,
            weight: 3,
            capacity: 3,
            stage: 1,
            discrete: false,
        },
    ];
    let mut leading = [0_i32, 0_i32];
    distribute_reduction(3, &sites, Remainder::Leading, &mut leading);
    assert_eq!(leading, [-1_i32, -2_i32]);
    let mut trailing = [0_i32, 0_i32];
    distribute_reduction(3, &sites, Remainder::Trailing, &mut trailing);
    assert_eq!(trailing, [0_i32, -3_i32]);

    let expansion_sites = [(0, 1_i32, Some(1_i32)), (1, 3_i32, Some(3_i32))];
    let mut expansion_leading = [0_i32, 0_i32];
    distribute_adjustment(
        3,
        &expansion_sites,
        Remainder::Leading,
        &mut expansion_leading,
    );
    assert_eq!(expansion_leading, [1_i32, 2_i32]);
    let mut expansion_trailing = [0_i32, 0_i32];
    distribute_adjustment(
        3,
        &expansion_sites,
        Remainder::Trailing,
        &mut expansion_trailing,
    );
    assert_eq!(expansion_trailing, [0_i32, 3_i32]);
}

#[test]
fn weighted_reductions_keep_one_level_and_round_only_fractional_shares() {
    let uncapped = [
        ReductionSite {
            boundary: 0,
            weight: 2,
            capacity: 100,
            stage: 1,
            discrete: false,
        },
        ReductionSite {
            boundary: 1,
            weight: 1,
            capacity: 100,
            stage: 1,
            discrete: false,
        },
        ReductionSite {
            boundary: 2,
            weight: 1,
            capacity: 100,
            stage: 1,
            discrete: false,
        },
    ];
    let mut leading = [0_i32; 3];
    distribute_reduction(6_i64, &uncapped, Remainder::Leading, &mut leading);
    assert_eq!(leading, [-3_i32, -2_i32, -1_i32]);
    let mut trailing = [0_i32; 3];
    distribute_reduction(6_i64, &uncapped, Remainder::Trailing, &mut trailing);
    assert_eq!(trailing, [-3_i32, -1_i32, -2_i32]);

    let capped = [
        ReductionSite {
            boundary: 0,
            weight: 1,
            capacity: 1,
            stage: 1,
            discrete: false,
        },
        ReductionSite {
            boundary: 1,
            weight: 1,
            capacity: 100,
            stage: 1,
            discrete: false,
        },
        ReductionSite {
            boundary: 2,
            weight: 2,
            capacity: 100,
            stage: 1,
            discrete: false,
        },
    ];
    let mut reductions = [0_i32; 3];
    distribute_reduction(40_i64, &capped, Remainder::Leading, &mut reductions);
    assert_eq!(reductions, [-1_i32, -13_i32, -26_i32]);
}

#[test]
fn weighted_expansions_keep_one_level_and_round_only_fractional_shares() {
    let uncapped = [
        (0_usize, 2_i32, None),
        (1_usize, 1_i32, None),
        (2_usize, 1_i32, None),
    ];
    let mut leading = [0_i32; 3];
    distribute_adjustment(6_i64, &uncapped, Remainder::Leading, &mut leading);
    assert_eq!(leading, [3_i32, 2_i32, 1_i32]);
    let mut trailing = [0_i32; 3];
    distribute_adjustment(6_i64, &uncapped, Remainder::Trailing, &mut trailing);
    assert_eq!(trailing, [3_i32, 1_i32, 2_i32]);

    let capped = [
        (0_usize, 1_i32, Some(1_i32)),
        (1_usize, 1_i32, Some(100_i32)),
        (2_usize, 2_i32, Some(100_i32)),
    ];
    let mut expansions = [0_i32; 3];
    distribute_adjustment(40_i64, &capped, Remainder::Leading, &mut expansions);
    assert_eq!(expansions, [1_i32, 13_i32, 26_i32]);
}

#[test]
fn expansion_ceiling_rounds_each_policy_and_ignores_other_pairs() {
    use crate::style::JapaneseLatinExpansionCeiling;

    for (ceiling, expected) in [
        (JapaneseLatinExpansionCeiling::HalfEm, 4_i32),
        (JapaneseLatinExpansionCeiling::ThirdEm, 3_i32),
        (JapaneseLatinExpansionCeiling::Rigid, 2_i32),
    ] {
        let style = Style::builder()
            .japanese_latin_expansion_ceiling(ceiling)
            .build()
            .expect("valid style");
        assert_eq!(
            expansion_ceiling(&style, ClassPair::new(19, 27), 7, 99),
            expected
        );
        assert_eq!(
            expansion_ceiling(&style, ClassPair::new(27, 19), 7, 99),
            expected
        );
        assert_eq!(
            expansion_ceiling(&style, ClassPair::new(19, 19), 7, 99),
            99_i32
        );
    }
    let thirds = Style::builder()
        .japanese_latin_expansion_ceiling(JapaneseLatinExpansionCeiling::ThirdEm)
        .build()
        .expect("valid thirds style");
    assert_eq!(
        expansion_ceiling(&thirds, ClassPair::new(19, 27), 2, 99),
        1_i32
    );
    assert_eq!(
        expansion_ceiling(&thirds, ClassPair::new(19, 27), 6, 99),
        2_i32
    );
    for pair in [ClassPair::new(19, 27), ClassPair::new(27, 19)] {
        assert_eq!(
            expansion_ceiling(&thirds, pair, i32::MAX, 99),
            715_827_883_i32
        );
    }
}

#[test]
fn expansion_complex_identity_covers_every_kind_member_and_edge() {
    let script = Paragraph::builder(
        text("日本外").expect("fixture text has complete source clusters"),
        crate::axis::InlineExtent::from_units(5_000),
    )
    .constructs([Construct::script(
        0..6,
        text("注").expect("fixture text has complete source clusters"),
    )])
    .build()
    .expect("valid script complex");
    for ordinal in 0..2 {
        assert_eq!(
            expansion_complex_at(&script, ordinal),
            Some(ComplexIdentity {
                kind: ComplexKind::Ornamented,
                construct: 0,
                member: 0,
            })
        );
    }
    assert_eq!(expansion_complex_at(&script, 2), None);
    assert_eq!(expansion_complex_at(&script, 3), None);

    let mono = ruby(
        RubyKind::Mono,
        0..6,
        "にほ",
        vec![RubyRun::new(0..3, 0..3), RubyRun::new(3..6, 3..6)],
    )
    .expect("fixture ruby has valid base and reading associations");
    let mono_paragraph = Paragraph::builder(
        text("日本外").expect("fixture text has complete source clusters"),
        crate::axis::InlineExtent::from_units(5_000),
    )
    .constructs([Construct::ruby(mono)])
    .build()
    .expect("valid mono ruby complex");
    for (ordinal, member) in [(0, 0), (1, 1)] {
        assert_eq!(
            expansion_complex_at(&mono_paragraph, ordinal),
            Some(ComplexIdentity {
                kind: ComplexKind::SimpleRuby,
                construct: 0,
                member,
            })
        );
    }
    assert_eq!(expansion_complex_at(&mono_paragraph, 2), None);
}

#[test]
fn group_and_turned_expansion_complexes_share_one_identity() {
    for (kind, expected, runs) in [
        (
            RubyKind::Group,
            ComplexKind::SimpleRuby,
            vec![RubyRun::new(0..6, 0..6)],
        ),
        (
            RubyKind::Jukugo,
            ComplexKind::JukugoRuby,
            vec![RubyRun::new(0..3, 0..3), RubyRun::new(3..6, 3..6)],
        ),
    ] {
        let ruby = ruby(kind, 0..6, "にほ", runs)
            .expect("fixture ruby has valid base and reading associations");
        let paragraph = Paragraph::builder(
            text("日本").expect("fixture text has complete source clusters"),
            crate::axis::InlineExtent::from_units(4_000),
        )
        .constructs([Construct::ruby(ruby)])
        .build()
        .expect("valid group-like ruby complex");
        for ordinal in 0..2 {
            assert_eq!(
                expansion_complex_at(&paragraph, ordinal),
                Some(ComplexIdentity {
                    kind: expected,
                    construct: 0,
                    member: 0,
                })
            );
        }
    }

    let horizontal = Paragraph::builder(
        text("12").expect("fixture text has complete source clusters"),
        crate::axis::InlineExtent::from_units(3_000),
    )
    .constructs([Construct::tate_chu_yoko(0..2)])
    .build()
    .expect("valid horizontal tate-chu-yoko");
    assert_eq!(expansion_complex_at(&horizontal, 0), None);
    let vertical = Paragraph::builder(
        text("12日").expect("fixture text has complete source clusters"),
        crate::axis::InlineExtent::from_units(4_000),
    )
    .constructs([Construct::tate_chu_yoko(0..2)])
    .writing_mode(WritingMode::VerticalRl)
    .build()
    .expect("valid vertical tate-chu-yoko");
    for ordinal in 0..2 {
        assert_eq!(
            expansion_complex_at(&vertical, ordinal),
            Some(ComplexIdentity {
                kind: ComplexKind::TateChuYoko,
                construct: 0,
                member: 0,
            })
        );
    }
    assert_eq!(expansion_complex_at(&vertical, 2), None);
}

#[test]
fn boundary_expansion_sites_cover_spaces_constructs_classes_and_weights() {
    let western = |advance: i32, following: &str| {
        let source = alloc::format!(" {following}");
        Paragraph::builder(
            mapped_text(&source, Frame::Proportional, |ordinal, cluster| {
                if ordinal == 0 {
                    Cluster::new(
                        cluster.range(),
                        crate::axis::InlineExtent::from_units(advance),
                    )
                } else {
                    cluster
                }
            })
            .expect("mapped fixture preserves source clusters"),
            crate::axis::InlineExtent::from_units(5_000),
        )
        .build()
        .expect("valid western-space fixture")
    };
    assert_eq!(
        boundary_expansion_site(&western(200_i32, "A"), &Style::default(), 0),
        ExpansionSite::Site {
            weight: 1_000_i32,
            bounded: Some((300_i32, 1)),
            residual: true,
        }
    );
    assert_eq!(
        boundary_expansion_site(&western(200_i32, "〜"), &Style::default(), 0),
        ExpansionSite::Site {
            weight: 1_000_i32,
            bounded: Some((300_i32, 1)),
            residual: true,
        }
    );
    assert_eq!(
        boundary_expansion_site(&western(1_000_i32, "A"), &Style::default(), 0),
        ExpansionSite::Site {
            weight: 1_000_i32,
            bounded: None,
            residual: true,
        }
    );
    assert_eq!(
        boundary_expansion_site(&western(200_i32, "〉"), &Style::default(), 0),
        ExpansionSite::Site {
            weight: 1_000_i32,
            bounded: Some((300_i32, 1)),
            residual: false,
        }
    );
}

#[test]
fn formula_and_inseparable_interiors_withhold_expansion() {
    use crate::style::JapaneseLatinExpansionCeiling;
    let plain_formula_pair = Paragraph::builder(
        mapped_text("日A", Frame::FullEm, |ordinal, cluster| {
            if ordinal == 1 {
                cluster.with_frame(Frame::Proportional)
            } else {
                cluster
            }
        })
        .expect("mapped fixture preserves source clusters"),
        crate::axis::InlineExtent::from_units(4_000),
    )
    .build()
    .expect("valid Japanese/Latin pair");
    assert!(matches!(
        boundary_expansion_site(&plain_formula_pair, &Style::default(), 0),
        ExpansionSite::Site { .. }
    ));
    let internal_formula = Paragraph::builder(
        plain_formula_pair.text.clone(),
        crate::axis::InlineExtent::from_units(4_000),
    )
    .constructs([Construct::formula(0..4)])
    .build()
    .expect("valid internal formula pair");
    assert_eq!(
        boundary_expansion_site(&internal_formula, &Style::default(), 0),
        ExpansionSite::None
    );

    for source in ["——", "〳〵"] {
        let paragraph = Paragraph::builder(
            text(source).expect("fixture text has complete source clusters"),
            crate::axis::InlineExtent::from_units(4_000),
        )
        .build()
        .expect("valid inseparable pair");
        assert_eq!(
            boundary_expansion_site(&paragraph, &Style::default(), 0),
            ExpansionSite::None
        );
    }
    let different = Paragraph::builder(
        text("—…").expect("fixture text has complete source clusters"),
        crate::axis::InlineExtent::from_units(4_000),
    )
    .build()
    .expect("valid different inseparable pair");
    assert!(matches!(
        boundary_expansion_site(&different, &Style::default(), 0),
        ExpansionSite::Site { .. }
    ));
    let rigid = Style::builder()
        .japanese_latin_expansion_ceiling(JapaneseLatinExpansionCeiling::Rigid)
        .build()
        .expect("valid rigid expansion style");
    assert_eq!(
        boundary_expansion_site(&plain_formula_pair, &rigid, 0),
        ExpansionSite::None
    );
}

#[test]
fn grouped_numerals_space_only_permitted_percent_signs() -> Result<(), AdjustmentFixtureError> {
    use crate::axis::InlineExtent;
    use crate::style::{KinsokuLevel, ReductionTable};

    for sign in ["%", "％", "℃"] {
        let pair = mapped_text(&format!("1{sign}"), Frame::FullEm, |index, cluster| {
            if index == 0 {
                cluster
                    .with_frame(Frame::HalfEm)
                    .with_role(ClusterRole::GroupedNumeral)
            } else {
                cluster
            }
        })?;
        let paragraph = Paragraph::builder(pair, InlineExtent::from_units(3_000)).build()?;
        for level in [
            KinsokuLevel::Strict,
            KinsokuLevel::Loose,
            KinsokuLevel::VeryLoose,
        ] {
            let permitted = level != KinsokuLevel::Strict && sign != "℃";
            for (table, stage) in [
                (ReductionTable::Table3, 6_u8),
                (ReductionTable::Table4, 4),
                (ReductionTable::Table5, 0),
            ] {
                let style = Style::builder()
                    .kinsoku_level(level)
                    .reduction_table(table)
                    .build()?;
                matching(
                    &ordinary_boundary_space_after_with_style(&paragraph, &style, 0),
                    &if permitted { 250_i32 } else { 0_i32 },
                )?;
                let adjustable = permitted && stage > 0;
                let reductions = reduction_sites(&paragraph, &style, 0, 2)
                    .into_iter()
                    .map(|site| (site.capacity, site.stage))
                    .collect::<Vec<_>>();
                matching(
                    &reductions,
                    &if adjustable {
                        vec![(125_i32, stage)]
                    } else {
                        Vec::new()
                    },
                )?;
                let expansion = if adjustable {
                    ExpansionSite::Site {
                        weight: 1_000_i32,
                        bounded: Some((250_i32, 2)),
                        residual: false,
                    }
                } else {
                    ExpansionSite::None
                };
                matching(&boundary_expansion_site(&paragraph, &style, 0), &expansion)?;
            }
        }
    }
    Ok(())
}

#[test]
fn permitted_line_heads_select_expansion_rows_and_columns() -> Result<(), AdjustmentFixtureError> {
    use crate::style::{
        GroupedNumeralBeforeWestern, IterationMarkAtLineHead, KinsokuLevel, RelaxationMechanism,
    };

    let third = ExpansionSite::Site {
        weight: 1_000_i32,
        bounded: Some((250_i32, 3)),
        residual: false,
    };
    let residual = ExpansionSite::Site {
        weight: 1_000_i32,
        bounded: None,
        residual: true,
    };
    let site = |source: &str, style: &Style| -> Result<_, AdjustmentFixtureError> {
        let paragraph =
            Paragraph::builder(text(source)?, crate::axis::InlineExtent::from_units(4_000))
                .build()?;
        Ok(boundary_expansion_site(&paragraph, style, 0))
    };
    for method in RelaxationMechanism::ALL {
        let base = Style::builder().relaxation_mechanism(method);
        let permitted = base
            .iteration_mark_at_line_head(IterationMarkAtLineHead::Permitted)
            .build()?;
        for mark in ["々", "ー", "ぁ", "ァ"] {
            matching(&site(&format!("{mark}—"), &permitted)?, &third)?;
            matching(&site(&format!("。{mark}"), &permitted)?, &residual)?;
        }
        matching(&site("〻—", &permitted)?, &residual)?;
        matching(&site("々—", &base.build()?)?, &residual)?;
        let newspaper = base.kinsoku_level(KinsokuLevel::VeryLoose).build()?;
        matching(&site("々—", &newspaper)?, &third)?;
    }
    let strictest = Style::builder()
        .kinsoku_level(KinsokuLevel::VeryStrict)
        .relaxation_mechanism(RelaxationMechanism::Matrix)
        .grouped_numeral_before_western(GroupedNumeralBeforeWestern::Unbreakable)
        .build()?;
    for mark in ["々", "ー", "ぁ", "ァ"] {
        matching(&site(&format!("{mark}—"), &strictest)?, &residual)?;
        matching(
            &site(&format!("。{mark}"), &strictest)?,
            &ExpansionSite::None,
        )?;
    }
    Ok(())
}

#[test]
fn quantities_withhold_expansion_only_from_their_symbol() {
    let plain_quantity = Paragraph::builder(
        mapped_text("A%", Frame::Proportional, |_, cluster| cluster)
            .expect("mapped fixture preserves source clusters"),
        crate::axis::InlineExtent::from_units(4_000),
    )
    .build()
    .expect("valid ordinary 27/13 pair");
    assert!(matches!(
        boundary_expansion_site(&plain_quantity, &Style::default(), 0),
        ExpansionSite::Site { .. }
    ));
    let role_quantity = Paragraph::builder(
        mapped_text("A%", Frame::Proportional, |ordinal, cluster| {
            if ordinal == 0 {
                cluster.with_role(ClusterRole::QuantitySymbol)
            } else {
                cluster
            }
        })
        .expect("mapped fixture preserves source clusters"),
        crate::axis::InlineExtent::from_units(4_000),
    )
    .build()
    .expect("valid role-qualified quantity pair");
    assert_eq!(
        boundary_expansion_site(&role_quantity, &Style::default(), 0),
        ExpansionSite::None
    );
    let digit_quantity = Paragraph::builder(
        mapped_text("1%", Frame::Proportional, |_, cluster| cluster)
            .expect("mapped fixture preserves source clusters"),
        crate::axis::InlineExtent::from_units(4_000),
    )
    .build()
    .expect("valid digit quantity pair");
    assert_eq!(
        boundary_expansion_site(&digit_quantity, &Style::default(), 0),
        ExpansionSite::None
    );
    let role_before_ideograph = Paragraph::builder(
        mapped_text("A日", Frame::Proportional, |ordinal, cluster| {
            if ordinal == 0 {
                cluster.with_role(ClusterRole::QuantitySymbol)
            } else {
                cluster
            }
        })
        .expect("mapped fixture preserves source clusters"),
        crate::axis::InlineExtent::from_units(4_000),
    )
    .build()
    .expect("valid quantity role before an ideograph");
    assert!(matches!(
        boundary_expansion_site(&role_before_ideograph, &Style::default(), 0),
        ExpansionSite::Site { .. }
    ));
}

#[test]
fn boundary_expansion_weights_follow_the_spacing_component() {
    let unequal_ideographs = Paragraph::builder(
        mapped_text("日本", Frame::FullEm, |ordinal, cluster| {
            if ordinal == 1 {
                cluster.with_size(Size::square(2_000).expect("positive size"))
            } else {
                cluster
            }
        })
        .expect("mapped fixture preserves source clusters"),
        crate::axis::InlineExtent::from_units(5_000),
    )
    .build()
    .expect("valid unequal ideographs");
    assert_eq!(
        boundary_expansion_site(&unequal_ideographs, &Style::default(), 0),
        ExpansionSite::Site {
            weight: 1_000_i32,
            bounded: Some((250_i32, 3)),
            residual: false,
        }
    );
    let annotated = Paragraph::builder(
        unequal_ideographs.text,
        crate::axis::InlineExtent::from_units(5_000),
    )
    .constructs([Construct::script(
        0..3,
        text("注").expect("fixture text has complete source clusters"),
    )])
    .build()
    .expect("valid unequal script boundary");
    assert_eq!(
        boundary_expansion_site(&annotated, &Style::default(), 0),
        ExpansionSite::Site {
            weight: 2_000_i32,
            bounded: Some((500_i32, 2)),
            residual: false,
        }
    );
}

#[cfg(test)]
fn assert_tate_chu_yoko_adjustment_uses_the_placed_gap(
    writing_mode: WritingMode,
) -> Result<(), super::FixtureError> {
    let reduced = Paragraph::builder(
        mapped_text("12・", Frame::FullEm, |ordinal, cluster| {
            if ordinal < 2 {
                cluster.with_frame(Frame::Proportional)
            } else {
                cluster
            }
        })?,
        crate::axis::InlineExtent::from_units(4_000),
    )
    .constructs([Construct::tate_chu_yoko(0..2)])
    .writing_mode(writing_mode)
    .build()?;
    super::equal(
        &space_after(&reduced, 1),
        &0_i32,
        "tate-chu-yoko reduction boundary",
    )?;
    super::equal(
        &reduction_sites(&reduced, &Style::default(), 0, 3)
            .iter()
            .all(|site| site.boundary != 1),
        &true,
        "Table 3 cannot reduce the natural zero before a middle dot",
    )?;

    let expanded = Paragraph::builder(
        mapped_text("12A", Frame::Proportional, |_, cluster| cluster)?,
        crate::axis::InlineExtent::from_units(4_000),
    )
    .constructs([Construct::tate_chu_yoko(0..2)])
    .writing_mode(writing_mode)
    .build()?;
    super::equal(
        &space_after(&expanded, 1),
        &0_i32,
        "tate-chu-yoko expansion boundary",
    )?;
    super::equal(
        &boundary_expansion_site(&expanded, &Style::default(), 1),
        &ExpansionSite::Site {
            weight: 1_000_i32,
            bounded: Some((500_i32, 2)),
            residual: false,
        },
        "Table 6 may open a naturally solid boundary",
    )?;

    let before_opening = Paragraph::builder(
        mapped_text("12〈", Frame::Proportional, |_, cluster| cluster)?,
        crate::axis::InlineExtent::from_units(4_000),
    )
    .constructs([Construct::tate_chu_yoko(0..2)])
    .writing_mode(writing_mode)
    .build()?;
    super::equal(
        &reduction_sites(&before_opening, &Style::default(), 0, 3),
        &vec![ReductionSite {
            boundary: 1,
            weight: 1_000,
            capacity: 500,
            stage: 5,
            discrete: false,
        }],
        "the run's stated half em belongs to its outer boundary",
    )?;
    Ok(())
}

#[test]
fn construct_classification_covers_every_special_owner() {
    let annotation = text("注").expect("fixture text has complete source clusters");
    let cases = [
        (
            Construct::ruby(
                ruby(RubyKind::Group, 0..3, "注", vec![RubyRun::new(0..3, 0..3)])
                    .expect("fixture ruby has valid base and reading associations"),
            ),
            22,
        ),
        (
            Construct::ruby(
                ruby(RubyKind::Jukugo, 0..3, "注", vec![RubyRun::new(0..3, 0..3)])
                    .expect("fixture ruby has valid base and reading associations"),
            ),
            23,
        ),
        (Construct::emphasis_dots(0..3, '・'), 21),
        (Construct::script(0..3, annotation.clone()), 21),
        (Construct::reference_mark(0..3, annotation), 20),
    ];
    for (construct, expected) in cases {
        let paragraph = Paragraph::builder(
            text("日").expect("fixture text has complete source clusters"),
            crate::axis::InlineExtent::from_units(1_000),
        )
        .constructs([construct])
        .build()
        .expect("valid owned cluster");
        assert_eq!(class_of_cluster(&paragraph, 0), expected);
    }

    let vertical_writing_mode = WritingMode::VerticalRl;
    let vertical = Paragraph::builder(
        text("12").expect("fixture text has complete source clusters"),
        crate::axis::InlineExtent::from_units(1_000),
    )
    .constructs([Construct::tate_chu_yoko(0..2)])
    .writing_mode(vertical_writing_mode)
    .build()
    .expect("valid tate-chu-yoko");
    assert_eq!(class_of_cluster(&vertical, 0), 30);
    assert_eq!(class_of_cluster(&vertical, 1), 30);
    assert_tate_chu_yoko_adjustment_uses_the_placed_gap(vertical_writing_mode)
        .expect("tate-chu-yoko adjustment keeps the placed gap");
}

/// The frame trim reads the class without the style, so no style may change the sides that it trims.
#[test]
fn no_style_changes_what_a_full_em_frame_trims() {
    let styles = AmbiguousContext::ALL.map(|context| {
        GroupedNumeralQualification::ALL.map(|grouped| {
            let style = Style::builder().ambiguous_context(context);
            let style = style.grouped_numeral_qualification(grouped).build();
            style.expect("a valid style")
        })
    });
    let size = Size::square(1_000).expect("a positive size");
    let trims = |class| crate::spec::full_em_trim_weights(class, Frame::FullEm);
    for listing in crate::generated::appendix_a::LISTINGS {
        let scalars = listing.key.into_iter().filter(|&unit| unit != 0);
        let source: String = scalars.filter_map(char::from_u32).collect();
        for mode in WritingMode::ALL {
            let cluster = Cluster::new(0..source.len(), size.inline());
            let shaped = ShapedText::new(source.as_str(), size, Frame::FullEm, [cluster]);
            let paragraph = Paragraph::builder(shaped.expect("one cluster"), size.inline())
                .writing_mode(mode)
                .build()
                .expect("one line");
            let expected = trims(class_of_cluster(&paragraph, 0));
            for style in styles.as_flattened() {
                let class = class_of_cluster_with_style(&paragraph, style, 0);
                assert_eq!(trims(class), expected, "{source} under {style:?}");
            }
        }
    }
}

#[test]
fn contextual_punctuation_roles_are_solid_only_in_named_contexts() {
    let vertical = Paragraph::builder(
        mapped_text(
            "（）・、・",
            Frame::FullEm,
            |ordinal, cluster| match ordinal {
                0 | 1 => cluster.with_role(ClusterRole::WarichuBracket),
                2 => cluster.with_role(ClusterRole::DecimalPoint),
                3 => cluster.with_role(ClusterRole::DigitGroupSeparator),
                _ => cluster.with_role(ClusterRole::GroupedNumeral),
            },
        )
        .expect("mapped fixture preserves source clusters"),
        crate::axis::InlineExtent::from_units(10_000),
    )
    .writing_mode(WritingMode::VerticalRl)
    .build()
    .expect("valid contextual punctuation");
    let characters = ['（', '）', '・', '、', '・'];
    for (ordinal, character) in characters.into_iter().enumerate() {
        assert!(contextual_punctuation_is_solid(
            &vertical,
            &vertical.text.clusters()[ordinal],
            character
        ));
    }

    let horizontal = Paragraph::builder(
        mapped_text("・、A", Frame::FullEm, |ordinal, cluster| match ordinal {
            0 => cluster.with_role(ClusterRole::DecimalPoint),
            1 => cluster.with_role(ClusterRole::DigitGroupSeparator),
            _ => cluster.with_role(ClusterRole::WarichuBracket),
        })
        .expect("mapped fixture preserves source clusters"),
        crate::axis::InlineExtent::from_units(10_000),
    )
    .build()
    .expect("valid horizontal punctuation");
    assert!(!contextual_punctuation_is_solid(
        &horizontal,
        &horizontal.text.clusters()[0],
        '・'
    ));
    assert!(!contextual_punctuation_is_solid(
        &horizontal,
        &horizontal.text.clusters()[1],
        '、'
    ));
    assert!(!contextual_punctuation_is_solid(
        &horizontal,
        &horizontal.text.clusters()[2],
        'A'
    ));
}

#[test]
fn western_space_and_rounding_predicates_have_exact_edges() {
    let proportional = Paragraph::builder(
        mapped_text(" A", Frame::Proportional, |_, cluster| cluster)
            .expect("mapped fixture preserves source clusters"),
        crate::axis::InlineExtent::from_units(2_000),
    )
    .build()
    .expect("valid proportional text");
    assert!(is_western_word_space(&proportional, 0));
    assert!(!is_western_word_space(&proportional, 1));
    assert!(!is_western_word_space(&proportional, 2));

    let full_em = Paragraph::builder(
        text(" ").expect("fixture text has complete source clusters"),
        crate::axis::InlineExtent::from_units(1_000),
    )
    .build()
    .expect("valid full-em space");
    assert!(!is_western_word_space(&full_em, 0));
    let formula_role = Paragraph::builder(
        mapped_text(" ", Frame::Proportional, |_, cluster| {
            cluster.with_role(ClusterRole::Formula)
        })
        .expect("mapped fixture preserves source clusters"),
        crate::axis::InlineExtent::from_units(1_000),
    )
    .build()
    .expect("valid role-tagged space");
    assert!(!is_western_word_space(&formula_role, 0));

    let halves: [(i32, i32); 5] = [(0, 0), (1, 1), (2, 1), (3, 2), (4, 2)];
    for (value, expected) in halves {
        assert_eq!(half_rounded_up(value), expected);
    }

    let inseparable = crate::generated::appendix_a::LISTINGS
        .iter()
        .find(|listing| listing.class == crate::spec::INSEPARABLE && listing.key[1] == 0)
        .and_then(|listing| char::from_u32(listing.key[0]))
        .expect("Appendix A has a one-character cl-08 member");
    assert!(is_inseparable_character(inseparable));
    assert!(!is_inseparable_character('A'));
}

#[test]
fn line_end_spacing_obeys_style_edges() {
    use crate::style::{LineEndFullStopComma, LineEndPunctuation};

    let closing = Paragraph::builder(
        text("）").expect("fixture text has complete source clusters"),
        crate::axis::InlineExtent::from_units(2_000),
    )
    .build()
    .expect("valid closing bracket");
    let solid = Style::builder()
        .line_end_punctuation(LineEndPunctuation::Solid)
        .build()
        .expect("valid style");
    assert_eq!(line_end_space_after(&closing, &solid, 0), 0_i32);

    let comma = Paragraph::builder(
        text("、").expect("fixture text has complete source clusters"),
        crate::axis::InlineExtent::from_units(2_000),
    )
    .build()
    .expect("valid comma");
    let jis = Style::builder()
        .line_end_full_stop_comma(LineEndFullStopComma::Jis)
        .build()
        .expect("valid style");
    assert_eq!(line_end_space_after(&comma, &jis, 0), 0_i32);
}

#[test]
fn sentence_spacing_requires_the_declared_punctuation_role() {
    use crate::style::SentenceMedialDividingMark;

    let terminator = Paragraph::builder(
        mapped_text("!）", Frame::FullEm, |ordinal, cluster| {
            if ordinal == 0 {
                cluster.with_role(ClusterRole::SentenceTerminator)
            } else {
                cluster
            }
        })
        .expect("mapped fixture preserves source clusters"),
        crate::axis::InlineExtent::from_units(3_000),
    )
    .build()
    .expect("valid terminator");
    assert_eq!(
        ordinary_boundary_space_after_with_style(&terminator, &Style::default(), 0),
        0_i32
    );

    let medial = Paragraph::builder(
        mapped_text("!日", Frame::FullEm, |ordinal, cluster| {
            if ordinal == 0 {
                cluster.with_role(ClusterRole::SentenceMedial)
            } else {
                cluster
            }
        })
        .expect("mapped fixture preserves source clusters"),
        crate::axis::InlineExtent::from_units(3_000),
    )
    .build()
    .expect("valid medial mark");
    let quarter = Style::builder()
        .sentence_medial_dividing_mark(SentenceMedialDividingMark::QuarterEm)
        .build()
        .expect("valid style");
    assert_eq!(
        ordinary_boundary_space_after_with_style(&medial, &quarter, 0),
        250_i32
    );

    let unqualified = Paragraph::builder(
        text("!日").expect("fixture text has complete source clusters"),
        crate::axis::InlineExtent::from_units(3_000),
    )
    .build()
    .expect("valid unqualified dividing mark");
    assert_eq!(
        ordinary_boundary_space_after_with_style(&unqualified, &quarter, 0),
        0_i32
    );
    let wrong_class = Paragraph::builder(
        mapped_text("日日", Frame::FullEm, |ordinal, cluster| {
            if ordinal == 0 {
                cluster.with_role(ClusterRole::SentenceMedial)
            } else {
                cluster
            }
        })
        .expect("mapped fixture preserves source clusters"),
        crate::axis::InlineExtent::from_units(3_000),
    )
    .build()
    .expect("valid role on a non-dividing class");
    assert_eq!(
        ordinary_boundary_space_after_with_style(&wrong_class, &quarter, 0),
        0_i32
    );
}

#[test]
fn sentence_terminator_role_stays_in_warichu() {
    let inside_warichu = Paragraph::builder(
        mapped_text("!　", Frame::FullEm, |ordinal, cluster| {
            if ordinal == 0 {
                cluster.with_role(ClusterRole::SentenceTerminator)
            } else {
                cluster
            }
        })
        .expect("mapped fixture preserves source clusters"),
        crate::axis::InlineExtent::from_units(3_000),
    )
    .constructs([Construct::warichu(0..1)])
    .build()
    .expect("valid sentence terminator inside warichu");
    assert_eq!(
        ordinary_boundary_space_after_with_style(&inside_warichu, &Style::default(), 0),
        0_i32
    );
    assert!(!is_sentence_final_one_em(
        &inside_warichu,
        &Style::default(),
        1
    ));
}

#[test]
fn table_one_blank_lookup_matches_every_generated_cell() {
    for before in (0_u8..=30).filter(|class| *class != 17 && *class != 18) {
        for after in (0_u8..=30).filter(|class| *class != 17 && *class != 18) {
            let cell = crate::generated::table1::cell(before, after)
                .expect("every transcribed table-one coordinate is indexed");
            assert_eq!(
                table_one_cell_is_blank(before, after),
                cell.terms.is_empty(),
                "cl-{before:02}/cl-{after:02}"
            );
        }
    }
    assert!(table_one_cell_is_blank(0, 0));
}

#[test]
fn formula_boundaries_distinguish_internal_tokens() {
    let internal = Paragraph::builder(
        mapped_text("A=B", Frame::Proportional, |_, cluster| cluster)
            .expect("mapped fixture preserves source clusters"),
        crate::axis::InlineExtent::from_units(5_000),
    )
    .constructs([Construct::formula(0..3)])
    .build()
    .expect("valid whole formula");
    assert_eq!(space_after(&internal, 0), 250_i32);
    assert_eq!(space_after(&internal, 1), 250_i32);
    let adjacent_symbols = Paragraph::builder(
        mapped_text("==", Frame::Proportional, |_, cluster| cluster)
            .expect("mapped fixture preserves source clusters"),
        crate::axis::InlineExtent::from_units(3_000),
    )
    .constructs([Construct::formula(0..2)])
    .build()
    .expect("valid adjacent formula symbols");
    assert_eq!(space_after(&adjacent_symbols, 0), 0_i32);

    let left_partial = Paragraph::builder(
        mapped_text("A=日", Frame::Proportional, |_, cluster| cluster)
            .expect("mapped fixture preserves source clusters"),
        crate::axis::InlineExtent::from_units(5_000),
    )
    .constructs([Construct::formula(0..2)])
    .build()
    .expect("valid formula touching only the paragraph start");
    assert_eq!(space_after(&left_partial, 0), 0_i32);
    let right_partial = Paragraph::builder(
        mapped_text("日=A", Frame::Proportional, |_, cluster| cluster)
            .expect("mapped fixture preserves source clusters"),
        crate::axis::InlineExtent::from_units(5_000),
    )
    .constructs([Construct::formula(3..5)])
    .build()
    .expect("valid formula touching only the paragraph end");
    assert_eq!(space_after(&right_partial, 1), 0_i32);
}

#[test]
fn formula_boundaries_distinguish_outer_neighbors() {
    let adjacent_formulas = Paragraph::builder(
        mapped_text("AB", Frame::Proportional, |_, cluster| cluster)
            .expect("mapped fixture preserves source clusters"),
        crate::axis::InlineExtent::from_units(3_000),
    )
    .constructs([Construct::formula(0..1), Construct::formula(1..2)])
    .build()
    .expect("valid adjacent formula constructs");
    assert_eq!(space_after(&adjacent_formulas, 0), 0_i32);

    let outer = Paragraph::builder(
        mapped_text("日A", Frame::FullEm, |ordinal, cluster| {
            if ordinal == 1 {
                cluster
                    .with_frame(Frame::Proportional)
                    .with_role(ClusterRole::Formula)
            } else {
                cluster
            }
        })
        .expect("mapped fixture preserves source clusters"),
        crate::axis::InlineExtent::from_units(4_000),
    )
    .constructs([Construct::formula(3..4)])
    .build()
    .expect("valid outer formula");
    assert_eq!(space_after(&outer, 0), 250_i32);

    let trailing_outer = Paragraph::builder(
        mapped_text("A日", Frame::FullEm, |ordinal, cluster| {
            if ordinal == 0 {
                cluster
                    .with_frame(Frame::Proportional)
                    .with_role(ClusterRole::Formula)
            } else {
                cluster
            }
        })
        .expect("mapped fixture preserves source clusters"),
        crate::axis::InlineExtent::from_units(4_000),
    )
    .constructs([Construct::formula(0..1)])
    .build()
    .expect("valid formula before a Japanese neighbor");
    assert_eq!(space_after(&trailing_outer, 0), 250_i32);
    let plain = Paragraph::builder(
        text("日本").expect("fixture text has complete source clusters"),
        crate::axis::InlineExtent::from_units(3_000),
    )
    .build()
    .expect("valid plain text");
    assert_eq!(space_after(&plain, 0), 0_i32);
}

#[test]
fn adjacent_math_tokens_are_solid() {
    let adjacent_symbol_and_operator = Paragraph::builder(
        mapped_text("A=+B", Frame::Proportional, |_, cluster| cluster)
            .expect("mapped fixture preserves source clusters"),
        crate::axis::InlineExtent::from_units(5_000),
    )
    .constructs([Construct::formula(0..4)])
    .build()
    .expect("valid adjacent formula symbol and operator");
    assert_eq!(space_after(&adjacent_symbol_and_operator, 0), 250_i32);
    assert_eq!(space_after(&adjacent_symbol_and_operator, 1), 0_i32);
    assert_eq!(space_after(&adjacent_symbol_and_operator, 2), 0_i32);
}

#[test]
fn japanese_formula_neighbor_exclusions_are_independent() {
    let source = "日 （）、。・+";
    let paragraph = Paragraph::builder(
        text(source).expect("fixture text has complete source clusters"),
        crate::axis::InlineExtent::from_units(20_000),
    )
    .build()
    .expect("valid neighbor set");
    assert!(is_japanese_formula_neighbor(
        &paragraph,
        &paragraph.text.clusters()[0]
    ));
    for cluster in &paragraph.text.clusters()[1..] {
        assert!(!is_japanese_formula_neighbor(&paragraph, cluster));
    }

    let proportional = Paragraph::builder(
        mapped_text("日", Frame::Proportional, |_, c| c)
            .expect("mapped fixture preserves source clusters"),
        crate::axis::InlineExtent::from_units(2_000),
    )
    .build()
    .expect("valid proportional neighbor");
    assert!(!is_japanese_formula_neighbor(
        &proportional,
        &proportional.text.clusters()[0]
    ));
}

#[test]
fn formula_outer_spacing_requires_a_japanese_neighbor_and_eligible_endpoint() {
    let eligible = Paragraph::builder(
        mapped_text("日A", Frame::FullEm, |ordinal, cluster| {
            if ordinal == 1 {
                cluster.with_frame(Frame::Proportional)
            } else {
                cluster
            }
        })
        .expect("mapped fixture preserves source clusters"),
        crate::axis::InlineExtent::from_units(4_000),
    )
    .build()
    .expect("valid eligible formula endpoint");
    assert!(formula_endpoint_needs_quarter(
        &eligible,
        &eligible.text.clusters()[1]
    ));
    assert_eq!(
        formula_outer_boundary_space(
            &eligible,
            &eligible.text.clusters()[0],
            &eligible.text.clusters()[1]
        ),
        250_i32
    );

    let rigid = Paragraph::builder(
        text("日A").expect("fixture text has complete source clusters"),
        crate::axis::InlineExtent::from_units(4_000),
    )
    .build()
    .expect("valid rigid formula endpoint");
    assert!(!formula_endpoint_needs_quarter(
        &rigid,
        &rigid.text.clusters()[1]
    ));
    assert_eq!(
        formula_outer_boundary_space(&rigid, &rigid.text.clusters()[0], &rigid.text.clusters()[1]),
        0_i32
    );

    let non_japanese = Paragraph::builder(
        mapped_text(" A", Frame::FullEm, |ordinal, cluster| {
            if ordinal == 1 {
                cluster.with_frame(Frame::Proportional)
            } else {
                cluster
            }
        })
        .expect("mapped fixture preserves source clusters"),
        crate::axis::InlineExtent::from_units(4_000),
    )
    .build()
    .expect("valid non-Japanese formula neighbor");
    assert_eq!(
        formula_outer_boundary_space(
            &non_japanese,
            &non_japanese.text.clusters()[0],
            &non_japanese.text.clusters()[1]
        ),
        0_i32
    );
}

#[test]
fn formula_endpoint_eligibility_distinguishes_math_from_grouped_numerals() {
    let math = Paragraph::builder(
        mapped_text("+", Frame::Proportional, |_, cluster| cluster)
            .expect("mapped fixture preserves source clusters"),
        crate::axis::InlineExtent::from_units(2_000),
    )
    .build()
    .expect("valid mathematical endpoint");
    assert!(!formula_endpoint_needs_quarter(
        &math,
        &math.text.clusters()[0]
    ));

    let grouped = Paragraph::builder(
        mapped_text("A", Frame::FullEm, |_, cluster| {
            cluster.with_role(ClusterRole::GroupedNumeral)
        })
        .expect("mapped fixture preserves source clusters"),
        crate::axis::InlineExtent::from_units(2_000),
    )
    .build()
    .expect("valid grouped-numeral endpoint");
    assert!(formula_endpoint_needs_quarter(
        &grouped,
        &grouped.text.clusters()[0]
    ));
}

#[test]
fn jidori_spares_ruby_run_interiors_and_uses_the_first_outside_boundary()
-> Result<(), AdjustmentFixtureError> {
    for (source, cells, expected) in [
        ("日本", 3, vec![0_i32, 1_000_i32]),
        ("日本語", 4, vec![0_i32, 1_000_i32, 0_i32]),
    ] {
        let base = "日本".len();
        let reading = "に";
        let group = ruby(
            RubyKind::Group,
            0..base,
            reading,
            vec![RubyRun::new(0..base, 0..reading.len())],
        )?;
        let paragraph = Paragraph::builder(text(source)?, crate::InlineExtent::from_units(6_000))
            .constructs([
                Construct::jidori(0..source.len(), cells),
                Construct::ruby(group),
            ])
            .build()?;
        let range = 0..source.chars().count();
        let plan = jidori_plan(
            styled_line(&paragraph, &Style::default(), &range),
            range,
            cells,
        )?;
        matching(&plan.extra_after, &expected)?;
    }
    Ok(())
}

#[test]
fn jidori_plan_distributes_surplus_only_inside_a_complete_range() {
    let paragraph = Paragraph::builder(
        text("日本語").expect("fixture text has complete source clusters"),
        crate::axis::InlineExtent::from_units(5_000),
    )
    .constructs([Construct::jidori(0..9, 4)])
    .build()
    .expect("valid jidori paragraph");
    let plan = jidori_plan(styled_line(&paragraph, &Style::default(), &(0..3)), 0..3, 4)
        .expect("valid complete jidori range");
    assert_eq!(plan.range, 0..3);
    assert_eq!(plan.extra_after, [500_i32, 500_i32, 0_i32]);
    assert_eq!(plan.extra_after(0), 500_i32);
    assert_eq!(plan.extra_after(1), 500_i32);
    assert_eq!(plan.extra_after(2), 0_i32);
    assert_eq!(plan.extra_after(3), 0_i32);
    for (start, end) in [(1, 3), (0, 2)] {
        let partial = crate::pipeline::jidori::plan_line(
            &paragraph,
            &Style::default(),
            crate::pipeline::composition::LineContext {
                start,
                end,
                index: 0,
            },
        )
        .expect("valid partial jidori range");
        assert!(partial.runs.is_empty());
        assert_eq!(
            partial.advances,
            [crate::InlineExtent::from_units(1_000); 2]
        );
    }

    let uneven = Paragraph::builder(
        mapped_text("日本語", Frame::FullEm, |ordinal, cluster| {
            if ordinal == 0 {
                Cluster::new(cluster.range(), crate::axis::InlineExtent::from_units(999))
            } else {
                cluster
            }
        })
        .expect("mapped fixture preserves source clusters"),
        crate::axis::InlineExtent::from_units(5_000),
    )
    .build()
    .expect("valid uneven jidori members");
    let trailing = Style::builder()
        .remainder(Remainder::Trailing)
        .build()
        .expect("valid trailing-remainder style");
    assert_eq!(
        jidori_plan(styled_line(&uneven, &trailing, &(0..3)), 0..3, 4)
            .expect("valid uneven jidori range")
            .extra_after,
        [500_i32, 501_i32, 0_i32]
    );

    let closing = Paragraph::builder(
        text("〉日").expect("fixture text has complete source clusters"),
        crate::axis::InlineExtent::from_units(4_000),
    )
    .build()
    .expect("valid jidori boundary spacing fixture");
    assert_eq!(space_after(&closing, 0), 500_i32);

    assert_eq!(
        jidori_plan(styled_line(&closing, &Style::default(), &(0..2)), 0..2, 3)
            .expect("valid spaced jidori range")
            .extra_after,
        [1_000_i32, 0_i32]
    );
}

#[test]
fn distinct_ornamented_complexes_lower_to_table_six_stage_three() {
    let paragraph = Paragraph::builder(
        text("日本").expect("fixture text has complete source clusters"),
        crate::axis::InlineExtent::from_units(2_000),
    )
    .constructs([
        Construct::script(
            0..3,
            text("注").expect("fixture text has complete source clusters"),
        ),
        Construct::script(
            3..6,
            text("記").expect("fixture text has complete source clusters"),
        ),
    ])
    .build()
    .expect("valid ornamented paragraph");
    assert_eq!(
        boundary_expansion_site(&paragraph, &Style::default(), 0),
        ExpansionSite::Site {
            weight: 1_000_i32,
            bounded: Some((250_i32, 3)),
            residual: false,
        }
    );
}

#[test]
fn extreme_capped_remainders_do_not_take_per_unit_work() {
    let sites = [
        ReductionSite {
            boundary: 0,
            weight: i32::MAX,
            capacity: i32::MAX,
            stage: 1,
            discrete: false,
        },
        ReductionSite {
            boundary: 1,
            weight: 1,
            capacity: i32::MAX,
            stage: 1,
            discrete: false,
        },
    ];
    let amount = i64::from(i32::MAX)
        .checked_mul(2)
        .expect("two full capacities fit in i64");
    let mut reductions = [0_i32, 0_i32];
    distribute_reduction(amount, &sites, Remainder::Leading, &mut reductions);
    assert_eq!(reductions, [-i32::MAX; 2]);

    let mut expansions = [0_i32, 0_i32];
    distribute_adjustment(
        amount,
        &[(0, i32::MAX, Some(i32::MAX)), (1, 1_i32, Some(i32::MAX))],
        Remainder::Trailing,
        &mut expansions,
    );
    assert_eq!(expansions, [i32::MAX; 2]);
}

#[test]
fn a_missing_nested_member_has_no_body_advance() -> Result<(), AdjustmentFixtureError> {
    use crate::pipeline::adjustment::{
        effective_cluster_body_advance, nested_cluster_body_advance,
    };

    let paragraph =
        Paragraph::builder(text("日")?, crate::axis::InlineExtent::from_units(3_000)).build()?;
    for ordinal in [1, usize::MAX] {
        matching(&nested_cluster_body_advance(&paragraph, ordinal), &0_i32)?;
        matching(&effective_cluster_body_advance(&paragraph, ordinal), &0_i32)?;
    }
    Ok(())
}
