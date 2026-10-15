// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! `check_coverage` against `Jlreq.Partition.tiles`, and `clamp` against `Jlreq.Contract.clampSigned` at 32 bits, the Lean models `proofs/lean/THEOREMS.toml` proves their theorems about.
//!
//! `just lean-vectors` evaluates the model over fixed lists of line ranges, each against the length of a source, and writes each with the model's answer as a row of `proofs/lean/vectors/check_coverage.tsv`.
//! This test hands each list to `check_coverage` as the ranges of a layout's lines and requires it to report a fault exactly where the model says the ranges do not tile the source from `0`.
//! Where it does, the two theorems say of `check_coverage` at those inputs that the lines it passes hold every byte of the source once and in order, and that lines holding every byte once and in order, none of them empty, are ones it passes.
//!
//! The rows at the edges reach `usize::MAX` of a 64-bit target, which is where the vectors are checked.
//! A narrower target, such as the `wasm32-wasip1` the core's suite also runs on, has no `usize` that large, so the coverage test passes over a row naming a number its `usize` cannot hold rather than panic on reading it.
//!
//! `just lean-vectors` writes the clamp's vectors the same way: fixed `i64` inputs, each with the model's clamp of it into 32 bits, as rows of `proofs/lean/vectors/clamp.tsv`.
//! Where `clamp` answers every row as the model does, what `clampSigned_idem`, `clampSigned_mono` and `clampSigned_clampSigned_of_le` say of the model they say of `clamp` at those inputs: clamping its answer again changes nothing, it keeps the order of its inputs, and where an input is an `i64` operation's exact result saturated into `i64`, its answer is that exact result clamped into `i32`.

use alloc::{string::String, vec::Vec};
use core::fmt::{Debug, Display, Formatter};
use core::ops::Range;
use core::str::FromStr;

use crate::layout::Line;

use super::{Report, check_coverage, clamp};

/// The vectors, as the oracle wrote them: a line naming the columns, then one list of line ranges, the length of the source, and the model's answer to a line.
const VECTORS: &str = include_str!("../../../../proofs/lean/vectors/check_coverage.tsv");

/// The columns the oracle writes, in its order.
const COLUMNS: &str = "lines\tsource\ttiles";

#[derive(Debug)]
struct VectorError {
    line: usize,
    context: &'static str,
    token: String,
    reason: String,
}

impl Display for VectorError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> core::fmt::Result {
        write!(
            formatter,
            "line {}, {} token {:?}: {}",
            self.line, self.context, self.token, self.reason
        )
    }
}

impl core::error::Error for VectorError {}

struct VectorLine<'a> {
    number: usize,
    text: &'a str,
}

impl<'a> VectorLine<'a> {
    fn error(&self, context: &'static str, token: &str, reason: impl Display) -> VectorError {
        VectorError {
            line: self.number,
            context,
            token: String::from(token),
            reason: alloc::format!("{reason}"),
        }
    }

    fn require<T>(
        &self,
        context: &'static str,
        value: Option<T>,
        reason: &str,
    ) -> Result<T, VectorError> {
        value.ok_or_else(|| self.error(context, self.text, reason))
    }

    fn fields<const N: usize>(&self) -> Result<[&'a str; N], VectorError> {
        self.text
            .split('\t')
            .collect::<Vec<_>>()
            .try_into()
            .map_err(|fields: Vec<&str>| {
                self.error(
                    "row",
                    self.text,
                    alloc::format!("expected {N} fields, found {}", fields.len()),
                )
            })
    }

    fn number<T>(&self, context: &'static str, token: &str) -> Result<T, VectorError>
    where
        T: FromStr,
        T::Err: Display,
    {
        token
            .parse()
            .map_err(|error| self.error(context, token, error))
    }

    fn flag(&self, context: &'static str, token: &str) -> Result<bool, VectorError> {
        match token {
            "true" => Ok(true),
            "false" => Ok(false),
            _ => Err(self.error(context, token, "expected true or false")),
        }
    }

    fn equal<T: Debug + PartialEq>(
        &self,
        actual: &T,
        expected: &T,
        reason: impl Display,
    ) -> Result<(), VectorError> {
        if actual == expected {
            Ok(())
        } else {
            Err(self.error(
                "comparison",
                self.text,
                alloc::format!("{reason}: actual {actual:?}, expected {expected:?}"),
            ))
        }
    }
}

fn rows<'a>(
    vectors: &'a str,
    columns: &str,
    least: usize,
) -> Result<Vec<VectorLine<'a>>, VectorError> {
    const FIRST_DATA_LINE: usize = 2;
    let mut lines = vectors.lines();
    let header = VectorLine {
        number: 1,
        text: lines.next().unwrap_or(""),
    };
    header.equal(
        &header.text,
        &columns,
        "the vectors open with the columns this test reads",
    )?;
    let rows: Vec<_> = (FIRST_DATA_LINE..)
        .zip(lines)
        .map(|(number, text)| VectorLine { number, text })
        .collect();
    header.equal(
        &(rows.len() > least),
        &true,
        alloc::format!("expected more than {least} rows, found {}", rows.len()),
    )?;
    Ok(rows)
}

/// A parsed number, or none where it is larger than this target's `usize`.
fn number(input: &VectorLine<'_>, text: &str) -> Result<Option<usize>, VectorError> {
    let wide: u64 = input.number("coverage number", text)?;
    match usize::try_from(wide) {
        Ok(value) => Ok(Some(value)),
        Err(_) => Ok(None),
    }
}

/// A half-open interval of one field, written as Rust writes a range, or none where either end is larger than this target's `usize`.
fn range(input: &VectorLine<'_>, text: &str) -> Result<Option<Range<usize>>, VectorError> {
    let (start, end) = input.require(
        "coverage range",
        text.split_once(".."),
        "an interval is written start..end",
    )?;
    let start = number(input, start)?;
    let end = number(input, end)?;
    Ok(start.zip(end).map(|(start, end)| start..end))
}

/// One target-sized row of coverage vectors.
#[derive(Debug)]
struct CoverageRow {
    ranges: Vec<Range<usize>>,
    source: usize,
    tiles: bool,
}

/// Read a row, or skip it when a value exceeds this target's `usize`.
fn row(input: &VectorLine<'_>) -> Result<Option<CoverageRow>, VectorError> {
    let [ranges, source, tiles] = input.fields()?;
    let tiles = input.flag("coverage answer", tiles)?;
    let ranges = if ranges == "none" {
        Some(Vec::new())
    } else {
        ranges
            .split(',')
            .map(|text| range(input, text))
            .collect::<Result<Option<Vec<_>>, _>>()?
    };
    let source = number(input, source)?;
    Ok(ranges.zip(source).map(|(ranges, source)| CoverageRow {
        ranges,
        source,
        tiles,
    }))
}

/// A line holding the bytes `range` and nothing else, which is all `check_coverage` reads of it.
fn line(range: Range<usize>) -> Line {
    Line {
        range,
        inline_origin: crate::InlineOffset::zero(),
        block_origin: crate::BlockOffset::zero(),
        inline_extent: crate::InlineExtent::zero(),
        block_extent: crate::BlockExtent::zero(),
        clusters: Vec::new(),
        attachments: Vec::new(),
        trims: Vec::new(),
    }
}

#[test]
fn check_coverage_finds_a_fault_exactly_where_the_lean_model_says_the_lines_do_not_tile()
-> Result<(), VectorError> {
    const LEAST_ROWS: usize = 2_500;
    let mut admitted = 0_usize;
    let inputs = rows(VECTORS, COLUMNS, LEAST_ROWS)?;
    for input in &inputs {
        let Some(CoverageRow {
            ranges,
            source,
            tiles,
        }) = row(input)?
        else {
            continue;
        };
        admitted = input.require(
            "coverage row count",
            admitted.checked_add(1),
            "admitted row count overflow",
        )?;
        let laid: Vec<Line> = ranges.iter().cloned().map(line).collect();
        let mut report = Report::default();
        check_coverage(&laid, source, &mut report);
        input.equal(&report.is_sound(), &tiles, alloc::format!("check_coverage of lines {ranges:?} over a source of {source} byte(s) reports {:?}, where the Lean model's tiles is {tiles}", report.faults()))?;
    }
    let header = VectorLine {
        number: 1,
        text: COLUMNS,
    };
    header.equal(
        &(admitted > LEAST_ROWS),
        &true,
        alloc::format!("expected more than {LEAST_ROWS} target-sized rows, found {admitted}"),
    )
}

/// The clamp's vectors, as the oracle wrote them: a line naming the columns, then one input and the model's answer to a line.
const CLAMP_VECTORS: &str = include_str!("../../../../proofs/lean/vectors/clamp.tsv");

/// One row of the clamp's vectors, read as the `i64` input and the `i32` answer it holds.
fn narrowing(input: &VectorLine<'_>) -> Result<(i64, i32), VectorError> {
    let [value, clamped] = input.fields()?;
    Ok((
        input.number("clamp input", value)?,
        input.number("clamp answer", clamped)?,
    ))
}

#[test]
fn clamp_answers_every_row_as_the_lean_model_does() -> Result<(), VectorError> {
    const LEAST_ROWS: usize = 350;
    for input in rows(CLAMP_VECTORS, "value\tclamped", LEAST_ROWS)? {
        let (value, clamped) = narrowing(&input)?;
        input.equal(
            &clamp(value),
            &clamped,
            alloc::format!("clamp({value}) differs from the Lean model"),
        )?;
    }
    Ok(())
}

#[test]
fn coverage_comparisons_reject_different_oracle_answers() {
    let input = VectorLine {
        number: 1,
        text: "none\t0\ttrue",
    };
    input
        .equal(&true, &true, "matching answers")
        .expect("matching answers succeed");
    let error = input
        .equal(&false, &true, "different answers")
        .expect_err("different answers must fail");
    assert_eq!(
        (error.line, error.context, error.token.as_str()),
        (1, "comparison", input.text)
    );
    assert_eq!(
        error.reason,
        "different answers: actual false, expected true"
    );
}

#[test]
fn coverage_vectors_reject_malformed_values_instead_of_skipping_them() {
    const MALFORMED: [(&str, &str); 4] = [
        ("0..x\t1\ttrue", "coverage number token \"x\""),
        ("0:1\t1\ttrue", "coverage range token \"0:1\\t1\\ttrue\""),
        ("0..1\tx\ttrue", "coverage number token \"x\""),
        ("0..1\t1\tyes", "coverage answer token \"yes\""),
    ];
    for (text, expected) in MALFORMED {
        let input = VectorLine { number: 1, text };
        match row(&input) {
            Err(error) => {
                let diagnostic = alloc::format!("{error}");
                assert!(diagnostic.starts_with("line 1, "), "{diagnostic}");
                assert!(diagnostic.contains(expected), "{diagnostic}");
            },
            Ok(value) => panic!("malformed coverage row accepted: {text}: {value:?}"),
        }
    }
}
