// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The functions of this module against the Lean models `proofs/lean/THEOREMS.toml` proves their theorems about: `half_rounded_up` against `Jlreq.Contract.halfRoundedUp` and `Jlreq.Ruby.halve`, `search_phonetic_expansion` against `Jlreq.Bisect.bisect` and `Jlreq.Bisect.probes`, and the ruby arithmetic against `Jlreq.Ruby`: `ruby_span_overhang` against `halve`, `base_distribution_plan_from_extent` against `groupShares`, `apportion_phonetic_expansion` against `assign`, and `build_phonetic_jukugo_plan` against `twoStep` and `gaps`.
//!
//! `just lean-vectors` evaluates each model over fixed inputs and writes each input and its answer as a row of the file under `proofs/lean/vectors/` named for the function.
//! Where a function answers every row as its model does, what the theorems say of the model they say of the function at those inputs.
//!
//! For `half_rounded_up`, the model's theorem `halfRoundedUp_i32` is why the saturating addition here never changes an answer, and on an input that is not negative the answer is also the part `halve` puts first under `leading`, which is what `halve_leading_halfRoundedUp` says.
//!
//! It writes the searches the same way, to `proofs/lean/vectors/search_phonetic_expansion.tsv`, each with the model's answer and every total the model asks the predicate about.
//! The search is held to both: to the answer, and to asking about those totals in that order, then once more about its answer unless that is zero or the widest total, as `proofs/lean/Jlreq/Bisect.lean` says it does.
//! So what `probes_within` and `probes_length` say of the totals the model asks about, they say of the totals the search asks `build_phonetic_jukugo_plan` about at those inputs.
//!
//! The ruby functions read shaped text and a paragraph, and each test builds the fixture a row describes: base characters `日` and ruby characters `あ`, each a cluster of its own as wide as the row says, so that the lengths the function measures are the sums of those advances.
//! The group-share test supplies the checked sum of its base advances as a typed body extent to the production distribution primitive.
//! Its model link covers this fixture's share arithmetic; retained-source classification and complete layout refinement have separate obligations.
//! Each function is held to its model within the bounds `proofs/lean/Jlreq/Ruby.lean` says it computes exactly, which the rows keep to: no side or gap the functions other than `apportion_phonetic_expansion` clamp to an `i32`.

use alloc::vec::Vec;
use core::ops::RangeInclusive;

use crate::axis::WideExtent;
use crate::construct::{Ruby, RubyKind, RubyRun};
use crate::paragraph::Paragraph;
use crate::pipeline::composition::LineContext;
use crate::style::{Remainder, Style};

use super::super::vector_input::{VectorError, VectorLine, VectorText, rows};
use super::BaseDistributionInput;
use super::{
    PhoneticEdges, PhoneticJukugoRun, apportion_phonetic_expansion,
    base_distribution_plan_from_extent, build_phonetic_jukugo_plan, half_rounded_up,
    ruby_span_overhang, search_phonetic_expansion,
};

/// The vectors of `half_rounded_up`, as the oracle wrote them: a line naming the columns, then to a line an input, the model's half of it, and the part `halve` puts first of an input that is not negative, or `none`.
const VECTORS: &str = include_str!("../../../../../proofs/lean/vectors/half_rounded_up.tsv");

#[test]
fn mono_reading_obeys_the_proved_alignment_in_each_writing_mode() -> Result<(), VectorError> {
    use crate::WritingMode;
    use crate::style::RubyAlignment;

    const PLACEMENTS: &str =
        include_str!("../../../../../proofs/lean/vectors/ruby_reading_plan.tsv");
    const WIDTH: i32 = 500;
    for input in rows(PLACEMENTS, "vertical\tshoulder\tspare\tleading", 47)? {
        let [vertical, shoulder, spare, leading] = input.fields()?;
        let mode = if input.flag("vertical", vertical)? {
            WritingMode::VerticalRl
        } else {
            WritingMode::HorizontalTb
        };
        let alignment = if input.flag("shoulder", shoulder)? {
            RubyAlignment::Katatsuki
        } else {
            RubyAlignment::Nakatsuki
        };
        let style = Style::builder()
            .ruby_alignment(alignment)
            .build()
            .map_err(|error| input.error("style", input.text, error))?;
        let text = input.shaped(
            "reading",
            VectorText {
                character: 'ち',
                advances: &[WIDTH],
                em: WIDTH,
            },
        )?;
        let base = i64::from(WIDTH) + i64::from(input.number::<i32>("spare", spare)?);
        let plan = super::ruby_reading_plan(
            &style,
            mode,
            super::RubyReading {
                text: &text,
                range: &(0..text.source().len()),
                distribution: None,
            },
            WideExtent::from_wide(base),
        )
        .map_err(|error| input.error("placement", input.text, error))?;
        input.equal(
            &plan.leading.units(),
            &input.number::<i64>("leading", leading)?,
            "§3.3.5 mono-ruby placement",
        )?;
    }
    Ok(())
}

#[test]
fn malformed_lean_vector_input_reports_ruby_errors() {
    let input = VectorLine {
        number: 23,
        text: "1\t2",
    };
    let error = input
        .fields::<3>()
        .expect_err("missing field must return an error");
    assert_eq!(
        (error.line, error.context, error.token.as_str()),
        (23, "row", "1\t2")
    );
    assert_eq!(
        span(input, "2..=1").expect_err("reversed span").context,
        "fits"
    );
    assert_eq!(
        span(input, "1..2").expect_err("noninclusive span").context,
        "fits"
    );
    assert_eq!(
        search(VectorLine {
            number: 31,
            text: "2\t0..=1\tbad\t0,2"
        })
        .expect_err("invalid search answer")
        .context,
        "total"
    );
    assert_eq!(
        phonetic_runs(input, 0, &[1], &[])
            .expect_err("missing reading width")
            .context,
        "widths"
    );
    assert_eq!(
        phonetic_runs(input, usize::MAX, &[1], &[EM.into()])
            .expect_err("compound end overflow")
            .context,
        "counts"
    );
}

#[test]
fn half_rounded_up_answers_every_row_as_the_lean_model_does() -> Result<(), VectorError> {
    for input in rows(VECTORS, "value\thalf\tleading", 300)? {
        let [value, half, leading] = input.fields()?;
        let value: i32 = input.number("value", value)?;
        input.equal(
            &half_rounded_up(value),
            &input.number::<i32>("half", half)?,
            format_args!("half_rounded_up({value}) differs from the Lean model"),
        )?;
        if leading != "none" {
            input.equal(
                &half_rounded_up(value),
                &input.number::<i32>("leading", leading)?,
                format_args!("half_rounded_up({value}) differs from what halve puts first"),
            )?;
        }
    }
    Ok(())
}

/// The searches, as the oracle wrote them: a line naming the columns, then to a line the widest total, the totals the predicate holds at, the model's answer, and every total the model asks about.
const SEARCH_VECTORS: &str =
    include_str!("../../../../../proofs/lean/vectors/search_phonetic_expansion.tsv");

/// The columns the oracle writes for the searches, in its order.
const SEARCH_COLUMNS: &str = "maximum_expansion\tfits\ttotal\tprobes";

/// One search of the vectors.
#[derive(Debug)]
struct Search {
    /// The widest total, the `hi` of the model's interval, whose `lo` is zero.
    maximum_expansion: i64,
    /// The closed intervals the predicate holds on.
    fits: Vec<RangeInclusive<i64>>,
    /// The model's answer.
    total: Option<i64>,
    /// Every total the model asks the predicate about, in order.
    probes: Vec<i64>,
}

/// A closed interval of one field, written as Rust writes an inclusive range.
fn span(input: VectorLine<'_>, text: &str) -> Result<RangeInclusive<i64>, VectorError> {
    let (first, last) = text
        .split_once("..=")
        .ok_or_else(|| input.error("fits", text, "expected first..=last"))?;
    let first = input.number("fits", first)?;
    let last = input.number("fits", last)?;
    if first > last {
        return Err(input.error("fits", text, "range start exceeds its end"));
    }
    Ok(first..=last)
}

/// One row of the searches' vectors.
fn search(input: VectorLine<'_>) -> Result<Search, VectorError> {
    let [maximum_expansion, fits, answer, probes] = input.fields()?;
    Ok(Search {
        maximum_expansion: input.number("maximum_expansion", maximum_expansion)?,
        fits: VectorLine::items(fits)
            .into_iter()
            .map(|text| span(input, text))
            .collect::<Result<Vec<_>, VectorError>>()?,
        total: if answer == "none" {
            None
        } else {
            Some(input.number("total", answer)?)
        },
        probes: input.numbers("probes", probes)?,
    })
}

#[test]
fn search_phonetic_expansion_asks_and_answers_as_the_lean_model_does() -> Result<(), VectorError> {
    for input in rows(SEARCH_VECTORS, SEARCH_COLUMNS, 1_300)? {
        let row = search(input)?;
        let mut asked = Vec::new();
        let answered = search_phonetic_expansion(row.maximum_expansion, |expansion| {
            asked.push(expansion);
            row.fits
                .iter()
                .any(|span| span.contains(&expansion))
                .then_some(expansion)
        });
        input.equal(
            &answered,
            &row.total,
            format_args!(
                "search_phonetic_expansion answers the plan built at {answered:?} for {row:?}"
            ),
        )?;
        let mut expected = row.probes.clone();
        expected.extend(
            row.total
                .filter(|answer| *answer != 0 && *answer != row.maximum_expansion),
        );
        input.equal(
            &asked, &expected,
            format_args!("search_phonetic_expansion asks about other totals than the Lean model and then its answer for {row:?}"),
        )?;
    }
    Ok(())
}

/// The vectors of `apportion_phonetic_expansion`: to a line a remainder, a total, and each base character of a compound as the count of its ruby characters and their width set solid, then what the model's first step assigns each.
const APPORTION_VECTORS: &str =
    include_str!("../../../../../proofs/lean/vectors/apportion_phonetic_expansion.tsv");

/// The vectors of `build_phonetic_jukugo_plan`: to a line a remainder, whether the compound is at the line head and whether at its end, a total and the compound, then the space the model's two steps open at each boundary of the compound.
const PLAN_VECTORS: &str =
    include_str!("../../../../../proofs/lean/vectors/build_phonetic_jukugo_plan.tsv");

/// The vectors of `base_distribution_plan_from_extent`: to a line a distribution, a remainder, the advances of the base characters and of the ruby characters, the surplus by which the ruby is the longer, then the space the model opens at each boundary of the base characters.
const GROUP_VECTORS: &str =
    include_str!("../../../../../proofs/lean/vectors/base_distribution_plan.tsv");

/// The vectors of `ruby_span_overhang`: to a line a remainder, the advance of a base character and those of its ruby characters, then the two parts the model makes of the length by which the reading is the longer.
const OVERHANG_VECTORS: &str =
    include_str!("../../../../../proofs/lean/vectors/ruby_span_overhang.tsv");

/// The advance of a fixture's base character that no row gives one, and of the ruby characters' em.
const EM: i32 = 1_000;

/// A style that differs from the default in its remainder alone.
fn style(input: VectorLine<'_>, remainder: Remainder) -> Result<Style, VectorError> {
    Style::builder()
        .remainder(remainder)
        .build()
        .map_err(|error| input.error("style", input.text, error))
}

/// A paragraph of base characters `日` as wide as `advances` says, on lines as wide as an `i32` allows.
#[cfg(test)]
fn base(input: VectorLine<'_>, advances: &[i32]) -> Result<Paragraph, VectorError> {
    Paragraph::builder(
        input.shaped(
            "base",
            VectorText {
                character: '日',
                advances,
                em: EM,
            },
        )?,
        crate::axis::InlineExtent::from_units(i32::MAX),
    )
    .build()
    .map_err(|error| input.error("base", input.text, error))
}

/// The base characters of a compound from the cluster `first` on, one cluster each, as §F.3 weighs them: each with the count of its ruby characters and their width set solid, and a ruby em as wide as an `i32` allows, which lets each reading reach as far over its neighbors as any row needs.
fn phonetic_runs(
    input: VectorLine<'_>,
    first: usize,
    counts: &[usize],
    widths: &[i64],
) -> Result<Vec<PhoneticJukugoRun>, VectorError> {
    if counts.len() != widths.len() {
        return Err(input.error("widths", input.text, "each base requires a count and width"));
    }
    counts
        .iter()
        .zip(widths)
        .enumerate()
        .map(|(offset, (count, solid))| {
            let start = first
                .checked_add(offset)
                .ok_or_else(|| input.error("counts", input.text, "compound start overflow"))?;
            let end = start
                .checked_add(1)
                .ok_or_else(|| input.error("counts", input.text, "compound end overflow"))?;
            Ok(PhoneticJukugoRun {
                base: start..end,
                base_source: start..end,
                annotation: 0..0,
                base_start: 0,
                base_end: 0,
                annotation_start: 0,
                annotation_width: *solid,
                ruby_em: i32::MAX,
                annotation_count: *count,
            })
        })
        .collect()
}

#[test]
fn apportion_phonetic_expansion_assigns_every_row_as_the_lean_model_does() -> Result<(), VectorError>
{
    for input in rows(
        APPORTION_VECTORS,
        "remainder\ttotal\tcounts\twidths\tassigned",
        2_500,
    )? {
        let line = input.text;
        let [rem, total, counts, widths, assigned] = input.fields()?;
        let runs = phonetic_runs(
            input,
            0,
            &input.numbers("counts", counts)?,
            &input.numbers("widths", widths)?,
        )?;
        input.equal(
            &apportion_phonetic_expansion(
                &runs,
                input.number("total", total)?,
                input.remainder(rem)?,
            ),
            &input.numbers::<i64>("assigned", assigned)?,
            format_args!(
                "apportion_phonetic_expansion differs from the Lean model's assign at {line}"
            ),
        )?;
    }
    Ok(())
}

/// Build the plan of one row of `build_phonetic_jukugo_plan`'s vectors, and require it to open the space the model's two steps open at each boundary of the compound, and nothing anywhere else.
///
/// The compound's base characters are clusters one em wide, one for each, with one more before them where the compound is not at the line head and one more after where it is not at the line end, all on one line.
/// The line lets each reading reach as far past the compound as an `i32` allows, and the widths of each row's ruby add up to no more than that, so the compound always fits and the plan is what the row's total opens.
fn check_plan(input: VectorLine<'_>) -> Result<(), VectorError> {
    let line = input.text;
    let [rem, head, tail, total, counts, widths, gaps] = input.fields()?;
    let (head, tail) = (input.flag("head", head)?, input.flag("tail", tail)?);
    let counts: Vec<usize> = input.numbers("counts", counts)?;
    let first = usize::from(!head);
    let end = first
        .checked_add(counts.len())
        .and_then(|end| end.checked_add(usize::from(!tail)))
        .ok_or_else(|| input.error("counts", input.text, "compound extent overflow"))?;
    let paragraph = base(input, &alloc::vec![EM; end])?;
    let runs = phonetic_runs(input, first, &counts, &input.numbers("widths", widths)?)?;
    let edges = PhoneticEdges {
        line: LineContext {
            start: 0,
            end,
            index: 0,
        },
        leading_allowance: i32::MAX,
        trailing_allowance: i32::MAX,
    };
    let plan = build_phonetic_jukugo_plan(
        crate::pipeline::composition::ParagraphInput {
            paragraph: &paragraph,
            style: &style(input, input.remainder(rem)?)?,
        },
        &runs,
        input.number("total", total)?,
        edges,
    )
    .ok_or_else(|| input.error("plan", line, "compound does not fit the fixture line"))?;
    let before_first = match first.checked_sub(1) {
        None => plan.leading_gap,
        Some(before) => plan.gap_after(before),
    };
    let mut opened = alloc::vec![before_first];
    opened.extend(runs.iter().map(|run| plan.gap_after(run.base.start)));
    let expected: Vec<i32> = input.numbers("gaps", gaps)?;
    input.equal(
        &opened,
        &expected,
        format_args!(
            "build_phonetic_jukugo_plan opens other gaps than the Lean model's two steps at {line}"
        ),
    )?;
    let everywhere = input.sum(
        "gaps",
        core::iter::once(plan.leading_gap)
            .chain(plan.gaps_after.iter().map(|(_, gap)| *gap))
            .map(i64::from),
    )?;
    input.equal(
        &everywhere,
        &input.sum("gaps", expected.into_iter().map(i64::from))?,
        format_args!(
            "build_phonetic_jukugo_plan opens space away from the compound's boundaries at {line}"
        ),
    )?;
    Ok(())
}

#[test]
fn build_phonetic_jukugo_plan_opens_every_row_as_the_lean_model_does() -> Result<(), VectorError> {
    let columns = "remainder\thead\ttail\ttotal\tcounts\twidths\tgaps";
    for input in rows(PLAN_VECTORS, columns, 2_500)? {
        check_plan(input)?;
    }
    Ok(())
}

#[test]
fn base_distribution_plan_from_extent_distributes_every_row_as_the_lean_model_does()
-> Result<(), VectorError> {
    let columns = "distribution\tremainder\tbase\treading\tsurplus\tshares";
    for input in rows(GROUP_VECTORS, columns, 550)? {
        let line = input.text;
        let [dist, rem, base_advances, reading, surplus, shares] = input.fields()?;
        let base_advances: Vec<i32> = input.numbers("base", base_advances)?;
        let reading: Vec<i32> = input.numbers("reading", reading)?;
        let base_length = input.sum("base", base_advances.iter().copied().map(i64::from))?;
        let reading_length = input.sum("reading", reading.iter().copied().map(i64::from))?;
        input.equal(
            &reading_length.checked_sub(base_length),
            &Some(input.number::<i64>("surplus", surplus)?),
            format_args!("the row's surplus is the length by which its ruby is the longer: {line}"),
        )?;
        let paragraph = base(input, &base_advances)?;
        let annotation = input.shaped(
            "reading",
            VectorText {
                character: 'あ',
                advances: &reading,
                em: EM,
            },
        )?;
        let plan = base_distribution_plan_from_extent(
            &paragraph,
            &style(input, input.remainder(rem)?)?,
            &BaseDistributionInput {
                base_range: &(0..paragraph.text().source().len()),
                annotation: &annotation,
                annotation_range: &(0..annotation.source().len()),
                distribution: input.distribution(dist)?,
                body_extent: WideExtent::from_wide(base_length),
            },
        )
        .map_err(|error| input.error("plan", line, error))?
        .ok_or_else(|| {
            input.error(
                "plan",
                line,
                "longer group reading requires a distribution plan",
            )
        })?;
        let count = base_advances.len();
        input.equal(
            &plan.base,
            &(0..count),
            format_args!("the plan is over every base character: {line}"),
        )?;
        let between = count
            .checked_sub(1)
            .ok_or_else(|| input.error("base", line, "group base is empty"))?;
        let mut opened = alloc::vec![plan.leading];
        opened.extend((0..between).map(|ordinal| plan.gap_after(ordinal)));
        opened.push(plan.trailing);
        input.equal(
            &opened,
            &input.numbers::<i32>("shares", shares)?,
            format_args!("base_distribution_plan_from_extent opens other space than the Lean model's groupShares at {line}"),
        )?;
        input.equal(
            &plan.gaps_after.len(), &between,
            format_args!("base_distribution_plan_from_extent opens a gap after no base character but the ones between two: {line}"),
        )?;
    }
    Ok(())
}

#[test]
fn ruby_span_overhang_splits_every_row_as_the_lean_model_does() -> Result<(), VectorError> {
    let columns = "remainder\tbase\treading\tleading\ttrailing";
    for input in rows(OVERHANG_VECTORS, columns, 650)? {
        let line = input.text;
        let [rem, base_advance, reading, leading, trailing] = input.fields()?;
        let paragraph = base(input, &[input.number("base", base_advance)?])?;
        let annotation = input.shaped(
            "reading",
            VectorText {
                character: 'あ',
                advances: &input.numbers("reading", reading)?,
                em: EM,
            },
        )?;
        let (base_range, annotation_range) = (
            0..paragraph.text().source().len(),
            0..annotation.source().len(),
        );
        let ruby = Ruby::new(
            RubyKind::Mono,
            base_range.clone(),
            annotation,
            [RubyRun::new(base_range.clone(), annotation_range.clone())],
        )
        .map_err(|error| input.error("ruby", line, error))?;
        let overhang = ruby_span_overhang(
            crate::pipeline::composition::ParagraphInput {
                paragraph: &paragraph,
                style: &style(input, input.remainder(rem)?)?,
            },
            &crate::pipeline::ruby::GroupRubyOnLine {
                ruby: &ruby,
                base: &(base_range),
                annotation: &(annotation_range),
                line: &(0..1),
            },
        )
        .map_err(|error| input.error("overhang", line, error))?;
        input.equal(
            &overhang.map_or((0_i32, 0_i32), |overhang| {
                (overhang.leading, overhang.trailing)
            }),
            &(
                input.number("leading", leading)?,
                input.number("trailing", trailing)?,
            ),
            format_args!(
                "ruby_span_overhang opens other space than the Lean model's halve at {line}"
            ),
        )?;
    }
    Ok(())
}
