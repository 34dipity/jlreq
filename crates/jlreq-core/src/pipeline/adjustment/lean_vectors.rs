// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! `capped_round_robin_into` against `Jlreq.Distribute.cappedRoundRobin`, and `distribute_reduction_with_scratch` against `Jlreq.Distribute.distributeWeighted`, the Lean models `proofs/lean/THEOREMS.toml` proves the distribution's theorems about.
//!
//! `just lean-vectors` evaluates each model over fixed distributions and writes each distribution and the model's shares as a row of `proofs/lean/vectors/capped_round_robin_into.tsv` and of `proofs/lean/vectors/distribute_reduction_with_scratch.tsv`.
//! The rows stay inside the domain on which the model's documentation in `proofs/lean/Jlreq/Distribute.lean` says each function computes what its model does, and reach its edges.
//! For the round robin, the ceilings above zero hold no more than `i64::MAX` between them.
//! For the weighted distribution, every ceiling is an `i32` that is not negative, as every caller's is, and the amount times every weight is an `i64`; the test gives each site a boundary of its own among adjustments that start at zero, and reads each share back from its site's adjustment.
//! Where a function answers a row as its model does, what the theorems say of the model they say of the function at that input.
//!
//! `capped_round_robin_into` answers every row as its model does.
//! `distribute_reduction_with_scratch` answers every row as its model does.

use alloc::{vec, vec::Vec};

use crate::pipeline::composition::{DistributionScratch, ReductionSite};
use crate::pipeline::vector_input::{VectorError, VectorLine, rows};
use crate::style::ReductionTable;

use super::{
    capped_round_robin_into, distribute_adjustment_with_scratch, distribute_reduction_with_scratch,
};

/// The round robin's vectors, as the oracle wrote them: a line naming the columns, then one distribution and the model's shares to a line.
const ROUND_ROBIN: &str =
    include_str!("../../../../../proofs/lean/vectors/capped_round_robin_into.tsv");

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
fn capped_round_robin_into_answers_every_row_as_the_lean_model_does() -> Result<(), VectorError> {
    let mut shares = Vec::new();
    for input in rows(
        ROUND_ROBIN,
        "remainder\tamount\tceilings\tshares",
        LEAST_ROWS,
    )? {
        let [answer, amount, ceilings, expected] = input.fields()?;
        let amount: i64 = input.number("amount", amount)?;
        let ceilings: Vec<i64> = input.numbers("ceilings", ceilings)?;
        capped_round_robin_into(amount, &ceilings, input.remainder(answer)?, &mut shares);
        input.equal(&shares, &input.numbers::<i64>("shares", expected)?, alloc::format!("capped_round_robin_into({amount}, {ceilings:?}, {answer}) differs from the Lean model"))?;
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
