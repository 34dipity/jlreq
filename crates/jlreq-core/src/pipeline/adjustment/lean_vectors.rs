// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Compare `weighted_shares_into` with unit weights against `Jlreq.Distribute.cappedRoundRobin` and `distribute_reduction_with_scratch` against `Jlreq.Distribute.distributeWeighted`.
//!
//! `just lean-vectors` evaluates each model over fixed distributions and writes each distribution and the model's shares as a row of `proofs/lean/vectors/weighted_shares_into.tsv` and of `proofs/lean/vectors/distribute_reduction_with_scratch.tsv`.
//! The rows stay inside the domain on which the model's documentation in `proofs/lean/Jlreq/Distribute.lean` says each function computes what its model does, and reach its edges.
//! For the round robin, the ceilings above zero hold no more than `i64::MAX` between them.
//! For the weighted distribution, every ceiling is an `i32` that is not negative, as every caller's is, and the amount times every weight is an `i64`; the test gives each site a boundary of its own among adjustments that start at zero, and reads each share back from its site's adjustment.
//! Where a function answers a row as its model does, what the theorems say of the model they say of the function at that input.
//!
//! The round robin uses weight one for every site.
//! `distribute_reduction_with_scratch` answers every row as its model does.

use alloc::{vec, vec::Vec};

use crate::pipeline::composition::{DistributionScratch, ReductionSite};
use crate::pipeline::vector_input::{VectorError, VectorLine, rows};
use crate::style::ReductionTable;

use super::{
    distribute_adjustment_with_scratch, distribute_reduction_with_scratch, weighted_shares_into,
};

/// The round robin's vectors, as the oracle wrote them: a line naming the columns, then one distribution and the model's shares to a line.
const ROUND_ROBIN: &str =
    include_str!("../../../../../proofs/lean/vectors/weighted_shares_into.tsv");

/// The weighted distribution's vectors, as the oracle wrote them: a line naming the columns, then one distribution and the model's shares to a line.
const WEIGHTED: &str =
    include_str!("../../../../../proofs/lean/vectors/distribute_reduction_with_scratch.tsv");

const LEAST_ROWS: usize = 3_500;

fn reduction_table(input: VectorLine<'_>, table: &str) -> Result<ReductionTable, VectorError> {
    match table {
        "3" => Ok(ReductionTable::Table3),
        "4" => Ok(ReductionTable::Table4),
        "5" => Ok(ReductionTable::Table5),
        _ => Err(input.error("table", table, "unknown order")),
    }
}

fn expansion_styles() -> impl Iterator<Item = crate::style::Style> {
    use crate::style::{IterationMarkAtLineHead, KinsokuLevel, Style};

    KinsokuLevel::ALL.into_iter().flat_map(|level| {
        IterationMarkAtLineHead::ALL
            .into_iter()
            .map(move |answer| Style {
                kinsoku_level: level,
                iteration_mark_at_line_head: answer,
                ..Style::jlreq_2020()
            })
    })
}

fn grouped_pair(
    input: VectorLine<'_>,
    key: &str,
    left: i32,
    right: i32,
) -> Result<crate::paragraph::Paragraph, VectorError> {
    use crate::axis::InlineExtent;
    use crate::model::{Cluster, ClusterRole, Frame, ShapedText, Size};
    use crate::paragraph::Paragraph;

    let size = |em| Size::square(em).map_err(|error| input.error("em", input.text, error));
    let sign = input.require(
        "key",
        char::from_u32(input.number("key", key)?),
        "invalid sign",
    )?;
    let source = alloc::format!("1{sign}");
    let end = source.len();
    let digit = Cluster::new(0..1, InlineExtent::from_units(left.div_euclid(2)))
        .with_frame(Frame::HalfEm)
        .with_role(ClusterRole::GroupedNumeral);
    let mark = Cluster::new(1..end, InlineExtent::from_units(right)).with_size(size(right)?);
    let text = ShapedText::new(source, size(left)?, Frame::FullEm, [digit, mark])
        .map_err(|error| input.error("text", input.text, error))?;
    Paragraph::builder(text, InlineExtent::from_units(3_000))
        .build()
        .map_err(|error| input.error("paragraph", input.text, error))
}

#[test]
fn boundary_expansion_site_uses_the_size_of_the_permitted_sign() -> Result<(), VectorError> {
    use super::ExpansionSite;
    use crate::style::{KinsokuLevel, Style};

    const SIGNS: &str = include_str!("../../../../../proofs/lean/vectors/grouped_signs.tsv");
    const HEADER: &str = "level\ttable\tkey\tleft\tright\tspace\tshrink\tlower\tgrow\tupper";
    for input in rows(SIGNS, HEADER, 215)? {
        let [
            level,
            table,
            key,
            left,
            right,
            space,
            shrink,
            lower,
            grow,
            upper,
        ] = input.fields()?;
        let levels = KinsokuLevel::ALL;
        let index = input.number::<usize>("level", level)?;
        let style = Style {
            kinsoku_level: input.require("level", levels.get(index).copied(), "unknown level")?,
            reduction_table: reduction_table(input, table)?,
            ..Style::jlreq_2020()
        };
        let right = input.number::<i32>("right", right)?;
        let pair = grouped_pair(input, key, input.number("left", left)?, right)?;
        input.equal(
            &super::boundary_space_after_with_style(&pair, &style, 0),
            &input.number::<i32>("space", space)?,
            "initial gap",
        )?;
        let decrease = input.number::<i32>("lower", lower)?;
        let expected = if decrease > 0_i32 {
            vec![(input.number::<u8>("shrink", shrink)?, right, decrease)]
        } else {
            Vec::new()
        };
        let actual = super::reduction_sites(&pair, &style, 0, 2)
            .into_iter()
            .map(|site| (site.stage, site.weight, site.capacity))
            .collect::<Vec<_>>();
        input.equal(&actual, &expected, "reduction of the gap")?;
        let increase = input.number::<i32>("upper", upper)?;
        let site = if increase > 0_i32 {
            ExpansionSite::Site {
                weight: right,
                bounded: Some((increase, input.number::<u8>("grow", grow)?)),
                residual: false,
            }
        } else {
            ExpansionSite::None
        };
        input.equal(
            &super::boundary_expansion_site(&pair, &style, 0),
            &site,
            "expansion of the gap",
        )?;
    }
    Ok(())
}

#[test]
fn expansion_class_uses_the_script_and_line_head_permission() -> Result<(), VectorError> {
    const CLASSES: &str = include_str!("../../../../../proofs/lean/vectors/expansion_classes.tsv");
    for input in rows(CLASSES, "class\tkey\tresolved", 37)? {
        let [class, key, expected] = input.fields()?;
        let class = input.number::<u8>("class", class)?;
        let key = input.number::<u32>("key", key)?;
        let character = input.require("key", char::from_u32(key), "invalid scalar")?;
        let actual = expansion_styles()
            .map(|style| super::expansion_class(&style, class, (key != 0).then_some(character)))
            .collect::<Vec<_>>();
        input.equal(
            &actual,
            &input.numbers::<u8>("resolved", expected)?,
            "E.2 class",
        )?;
    }
    Ok(())
}

fn expansion_pair(input: VectorLine<'_>) -> Result<crate::paragraph::Paragraph, VectorError> {
    use crate::model::{Cluster, ClusterRole, Frame, ShapedText, Size};
    use crate::paragraph::Paragraph;

    let [before, after, first, second, quantity, _] = input.fields()?;
    let scalar = |value| {
        let point = input.number::<u32>("scalar", value)?;
        input.require("scalar", char::from_u32(point), "invalid scalar")
    };
    let mut source = if first == "0" {
        alloc::string::String::from("1x")
    } else {
        alloc::string::String::from(scalar(first)?)
    };
    let boundary = source.len();
    source.push(scalar(second)?);
    let frame = |class: &str| {
        if class == "27" {
            Frame::Proportional
        } else {
            Frame::FullEm
        }
    };
    let size = Size::square(1_000).map_err(|error| input.error("em", input.text, error))?;
    let left = Cluster::new(0..boundary, size.inline()).with_frame(frame(before));
    let right = Cluster::new(boundary..source.len(), size.inline()).with_frame(frame(after));
    let start = if input.flag("quantity", quantity)? {
        left.with_role(ClusterRole::QuantitySymbol)
    } else {
        left
    };
    let text = ShapedText::new(source, size, Frame::FullEm, [start, right])
        .map_err(|error| input.error("clusters", input.text, error))?;
    Paragraph::builder(text, size.inline())
        .build()
        .map_err(|error| input.error("paragraph", input.text, error))
}

#[test]
fn boundary_expansion_site_keeps_the_exceptions_and_the_third_stage_limit()
-> Result<(), VectorError> {
    use super::ExpansionSite;
    use crate::style::{ExpansionOrder, InseparableKind, Style};

    const SITES: &str = include_str!("../../../../../proofs/lean/vectors/occurrence_expansion.tsv");
    const HEADER: &str = "before\tafter\tfirst\tsecond\tquantity\tstages";
    for input in rows(SITES, HEADER, 125)? {
        let [before, after, _, _, _, expected] = input.fields()?;
        let pair = expansion_pair(input)?;
        for (ordinal, field) in [before, after].into_iter().enumerate() {
            let class = super::class_of_cluster_with_style(&pair, &Style::default(), ordinal);
            input.equal(&class, &input.number("class", field)?, "input class")?;
        }
        let mut actual = alloc::string::String::new();
        for base in expansion_styles() {
            for kind in InseparableKind::ALL {
                for order in ExpansionOrder::ALL {
                    let style = Style {
                        inseparable_kind: kind,
                        expansion_order: order,
                        ..base
                    };
                    actual.push(match super::boundary_expansion_site(&pair, &style, 0) {
                        ExpansionSite::None => '0',
                        ExpansionSite::Site {
                            weight: 1_000_i32,
                            bounded: Some((250_i32, 3)),
                            residual: false,
                        } => '3',
                        ExpansionSite::Site {
                            weight: 1_000_i32,
                            bounded: None,
                            residual: true,
                        } => '4',
                        ExpansionSite::Site { .. } => {
                            return Err(input.error(
                                "stages",
                                input.text,
                                "unexpected expansion site",
                            ));
                        },
                    });
                }
            }
        }
        input.equal(&actual.as_str(), &expected, "E.2 stage and limit")?;
    }
    Ok(())
}

#[test]
fn append_table_reduction_sites_preserves_the_two_punctuation_sizes() -> Result<(), VectorError> {
    use crate::axis::InlineExtent;
    use crate::model::{Cluster, Frame, ShapedText, Size};
    use crate::paragraph::Paragraph;
    use crate::style::Style;

    const DOTS: &str = include_str!("../../../../../proofs/lean/vectors/dot_spacing.tsv");
    const HEADER: &str = "table\tclass\tleft\tright\tbefore\tafter\tstages\tweights\tcapacities";
    for input in rows(DOTS, HEADER, 44)? {
        let [
            table,
            class,
            left,
            right,
            before,
            after,
            stages,
            weights,
            capacities,
        ] = input.fields()?;
        let style = Style::builder()
            .reduction_table(reduction_table(input, table)?)
            .build()
            .map_err(|error| input.error("style", input.text, error))?;
        let pair = match class {
            "5" => "・・",
            "6" => "。・",
            "7" => "、・",
            _ => return Err(input.error("class", class, "unexpected pair")),
        };
        let left = input.number::<i32>("left", left)?;
        let right = input.number::<i32>("right", right)?;
        let size = |em| Size::square(em).map_err(|error| input.error("em", input.text, error));
        let text = ShapedText::new(
            pair,
            size(left)?,
            Frame::HalfEm,
            [
                Cluster::new(0..3, InlineExtent::from_units(left.div_euclid(2))),
                Cluster::new(3..6, InlineExtent::from_units(right.div_euclid(2)))
                    .with_size(size(right)?),
            ],
        )
        .map_err(|error| input.error("text", pair, error))?;
        let paragraph = Paragraph::builder(text, InlineExtent::from_units(3000))
            .build()
            .map_err(|error| input.error("paragraph", pair, error))?;
        let mut sites = Vec::new();
        super::append_table_reduction_sites(
            super::ParagraphInput {
                paragraph: &paragraph,
                style: &style,
            },
            0,
            0,
            &mut sites,
        );
        input.equal(
            &super::boundary_space_after_with_style(&paragraph, &style, 0),
            &(input.number::<i32>("before", before)? + input.number::<i32>("after", after)?),
            "B.2 unadjusted punctuation spacing",
        )?;
        input.equal(
            &sites.iter().map(|site| site.stage).collect::<Vec<_>>(),
            &input.numbers::<u8>("stages", stages)?,
            "D.2 reduction priorities",
        )?;
        input.equal(
            &sites.iter().map(|site| site.weight).collect::<Vec<_>>(),
            &input.numbers::<i32>("weights", weights)?,
            "D.2 character sizes",
        )?;
        input.equal(
            &sites.iter().map(|site| site.capacity).collect::<Vec<_>>(),
            &input.numbers::<i32>("capacities", capacities)?,
            "D.2 reduction capacities",
        )?;
    }
    Ok(())
}

#[test]
fn line_end_space_after_obeys_each_punctuation_choice() -> Result<(), VectorError> {
    use crate::axis::InlineExtent;
    use crate::model::{Cluster, Frame, ShapedText, Size};
    use crate::paragraph::Paragraph;
    use crate::style::{LineEndFullStopComma, LineEndPunctuation, Style};

    const ENDS: &str = include_str!("../../../../../proofs/lean/vectors/line_end.tsv");
    const HEADER: &str = "table\tbracket\tcomma\tclass\tem\ttrailing";
    for input in rows(ENDS, HEADER, 191)? {
        let [table, bracket, comma, class, em, trailing] = input.fields()?;
        let style = Style::builder()
            .reduction_table(reduction_table(input, table)?)
            .line_end_punctuation(if input.flag("bracket", bracket)? {
                LineEndPunctuation::Solid
            } else {
                LineEndPunctuation::HalfEm
            })
            .line_end_full_stop_comma(if input.flag("comma", comma)? {
                LineEndFullStopComma::Jis
            } else {
                LineEndFullStopComma::Preferred
            })
            .build()
            .map_err(|error| input.error("style", input.text, error))?;
        let mark = match class {
            "2" => "」",
            "5" => "・",
            "6" => "。",
            "7" => "、",
            _ => return Err(input.error("class", class, "unexpected punctuation")),
        };
        let em = input.number::<i32>("em", em)?;
        let size = Size::square(em).map_err(|error| input.error("size", input.text, error))?;
        let advance = InlineExtent::from_units(em.div_euclid(2));
        let text = ShapedText::new(
            alloc::string::String::from(mark),
            size,
            Frame::HalfEm,
            [Cluster::new(0..mark.len(), advance)],
        )
        .map_err(|error| input.error("mark", mark, error))?;
        let paragraph = Paragraph::builder(text, size.inline())
            .build()
            .map_err(|error| input.error("paragraph", mark, error))?;
        input.equal(
            &super::line_end_space_after(&paragraph, &style, 0),
            &input.number::<i32>("trailing", trailing)?,
            "§B.2 and §D.1 trailing space before reduction",
        )?;
    }
    Ok(())
}

#[test]
fn unit_weights_match_the_lean_round_robin() -> Result<(), VectorError> {
    for input in rows(
        ROUND_ROBIN,
        "remainder\tamount\tceilings\tshares",
        LEAST_ROWS,
    )? {
        let [answer, amount, ceilings, expected] = input.fields()?;
        let amount: i64 = input.number("amount", amount)?;
        let ceilings: Vec<i64> = input.numbers("ceilings", ceilings)?;
        let mut scratch = DistributionScratch::new();
        scratch.weights.resize(ceilings.len(), 1_i32);
        scratch
            .capacities
            .extend(ceilings.iter().map(|c| (*c).max(0)));
        weighted_shares_into(amount, input.remainder(answer)?, &mut scratch);
        input.equal(
            &scratch.assigned,
            &input.numbers::<i64>("shares", expected)?,
            alloc::format!(
                "unit weights ({amount}, {ceilings:?}, {answer}) differ from the Lean model"
            ),
        )?;
    }
    Ok(())
}

#[test]
fn distribute_reduction_with_scratch_answers_every_row_as_the_lean_model_does()
-> Result<(), VectorError> {
    let mut scratch = DistributionScratch::new();
    for input in rows(
        WEIGHTED,
        "remainder\tamount\tweights\tceilings\tshares",
        LEAST_ROWS,
    )? {
        let [answer, amount, weights, ceilings, expected] = input.fields()?;
        let amount: i64 = input.number("amount", amount)?;
        let weights: Vec<i32> = input.numbers("weights", weights)?;
        let ceilings: Vec<i32> = input.numbers("ceilings", ceilings)?;
        let expected: Vec<i64> = input.numbers("shares", expected)?;
        input.equal(
            &weights.len(),
            &ceilings.len(),
            "every site has a weight and a ceiling",
        )?;
        let sites: Vec<ReductionSite> = weights
            .iter()
            .zip(&ceilings)
            .enumerate()
            .map(|(boundary, (weight, capacity))| ReductionSite {
                boundary,
                weight: *weight,
                capacity: *capacity,
                stage: 1,
                discrete: false,
            })
            .collect();
        let mut adjustments = vec![0_i32; sites.len()];
        distribute_reduction_with_scratch(
            amount,
            &sites,
            input.remainder(answer)?,
            super::AdjustmentAllocation {
                adjustments: &mut adjustments,
                scratch: &mut scratch,
            },
        );
        let shares: Vec<i64> = adjustments
            .iter()
            .map(|adjustment| {
                input.require(
                    "share",
                    i64::from(*adjustment).checked_neg(),
                    "an i32 adjustment has an i64 negation",
                )
            })
            .collect::<Result<_, _>>()?;
        input.equal(&shares, &expected, alloc::format!("distribute_reduction_with_scratch({amount}, weights {weights:?}, ceilings {ceilings:?}, {answer}) differs from the Lean model"))?;
    }
    Ok(())
}

#[test]
fn distribute_adjustment_with_scratch_preserves_the_model_with_and_without_caps()
-> Result<(), VectorError> {
    let mut scratch = DistributionScratch::new();
    for input in rows(
        WEIGHTED,
        "remainder\tamount\tweights\tceilings\tshares",
        LEAST_ROWS,
    )? {
        let [answer, amount, weights, ceilings, expected] = input.fields()?;
        let amount: i64 = input.number("amount", amount)?;
        let weights: Vec<i32> = input.numbers("weights", weights)?;
        let ceilings: Vec<i32> = input.numbers("ceilings", ceilings)?;
        let expected: Vec<i32> = input.numbers("shares", expected)?;
        input.equal(&weights.len(), &ceilings.len(), "matching site counts")?;
        for omit_full in [false, true] {
            let sites: Vec<_> = weights
                .iter()
                .zip(&ceilings)
                .enumerate()
                .map(|(index, (&weight, &cap))| {
                    let ceiling = (!omit_full || i64::from(cap) < amount).then_some(cap);
                    (index, weight, ceiling)
                })
                .collect();
            let mut adjustments = vec![0_i32; sites.len()];
            distribute_adjustment_with_scratch(
                amount,
                &sites,
                input.remainder(answer)?,
                super::AdjustmentAllocation {
                    adjustments: &mut adjustments,
                    scratch: &mut scratch,
                },
            );
            input.equal(
                &adjustments,
                &expected,
                alloc::format!("expansion of {amount} over {sites:?} from {answer}"),
            )?;
        }
    }
    Ok(())
}
